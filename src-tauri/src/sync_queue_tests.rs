//! The live sync sender against a small fake web (no Django needed): strict FIFO per event,
//! a 403 `event_not_granted` pausing only its event, and force sync superseding old rows.

use crate::sync::{test_auth, SyncService};
use sqlx::SqlitePool;
use std::sync::{Arc, Mutex};

/// Credentials and pauses are process-wide: one of these tests at a time.
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Answers by the payload: `DENY` -> 403 event_not_granted, `NOTFOUND` -> 404, `STRANGER` -> 200
/// with a champion it does not know, else 200.
/// Records every body it received, in order.
async fn fake_web() -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let body = loop {
                    let Ok(n) = sock.read(&mut chunk).await else { return };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break String::from_utf8_lossy(&buf[end + 4..end + 4 + len]).to_string();
                        }
                    }
                };
                if body.contains("SLOW") {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                }
                let (status, reply) = if body.contains("DENY") {
                    ("403 Forbidden", r#"{"error":"Event ini belum diizinkan untuk lisensi Anda.","code":"event_not_granted"}"#)
                } else if body.contains("NOTFOUND") {
                    ("404 Not Found", r#"{"error":"Partai tidak ditemukan"}"#)
                } else if body.contains("STRANGER") {
                    ("200 OK", r#"{"status":"success","unresolved_champions":1}"#)
                } else {
                    ("200 OK", r#"{"status":"success"}"#)
                };
                log.lock().unwrap().push(body);
                let resp = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    (url, seen)
}

/// Two events with live sync on (all others off) and an empty queue; returns their ids.
async fn two_events(pool: &SqlitePool) -> (i64, i64) {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM backend_event ORDER BY id LIMIT 2").fetch_all(pool).await.unwrap();
    assert_eq!(ids.len(), 2, "the DB copy needs two events");
    sqlx::query("DELETE FROM backend_syncqueue").execute(pool).await.unwrap();
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 0").execute(pool).await.unwrap();
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 1 WHERE id IN (?, ?)")
        .bind(ids[0])
        .bind(ids[1])
        .execute(pool)
        .await
        .unwrap();
    (ids[0], ids[1])
}

async fn enqueue(pool: &SqlitePool, event: i64, endpoint: &str, payload: &str) -> i64 {
    sqlx::query(
        "INSERT INTO backend_syncqueue (event_id, endpoint, payload, status, retry_count, created_at, updated_at) \
         VALUES (?, ?, ?, 'pending', 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
    )
    .bind(event)
    .bind(endpoint)
    .bind(payload)
    .execute(pool)
    .await
    .unwrap()
    .last_insert_rowid()
}

async fn status_of(pool: &SqlitePool, id: i64) -> String {
    sqlx::query_scalar("SELECT status FROM backend_syncqueue WHERE id = ?").bind(id).fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn event_not_granted_pauses_only_that_event() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = Some(&t.path);
    let (web, seen) = fake_web().await;
    SyncService::set_sync_config(path, "custom", Some(web)).unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (a, b) = two_events(&pool).await;

    let a1 = enqueue(&pool, a, "api/status/", r#"{"k":"DENY-a1"}"#).await;
    let a2 = enqueue(&pool, a, "api/status/", r#"{"k":"a2"}"#).await;
    let b1 = enqueue(&pool, b, "api/status/", r#"{"k":"b1"}"#).await;
    let b2 = enqueue(&pool, b, "api/result/", r#"{"k":"b2"}"#).await;

    SyncService::process_sync_queue(&pool, path).await.unwrap();
    assert_eq!(status_of(&pool, a1).await, "failed", "refused head");
    assert_eq!(status_of(&pool, a2).await, "pending", "the refused event waits behind its head");
    assert_eq!(status_of(&pool, b1).await, "synced", "the other event is not held");
    assert_eq!(status_of(&pool, b2).await, "synced");
    assert!(SyncService::auth_status().blocked_reason.is_none(), "no global pause for one event");
    assert_eq!(SyncService::active_event_blocks().iter().map(|x| x.0).collect::<Vec<_>>(), vec![a], "event paused");

    // While paused the event is not tried again; new rows of the other event still go.
    let b3 = enqueue(&pool, b, "api/status/", r#"{"k":"b3"}"#).await;
    let before = seen.lock().unwrap().len();
    SyncService::process_sync_queue(&pool, path).await.unwrap();
    assert_eq!(status_of(&pool, b3).await, "synced");
    assert_eq!(seen.lock().unwrap().len(), before + 1, "only b3 was sent, the paused event was not retried");

    let heads = SyncService::get_queue_heads(&pool).await.unwrap();
    assert_eq!(heads.len(), 1, "{heads:?}");
    assert_eq!((heads[0].event_id, heads[0].item_id, heads[0].waiting), (Some(a), a1, 2));
    assert!(heads[0].paused_until.is_some(), "the page can show the pause");

    // "Kirim sekarang" clears the pause and tries the head again.
    SyncService::send_now(&pool, path).await.unwrap();
    assert_eq!(seen.lock().unwrap().iter().filter(|x| x.contains("DENY-a1")).count(), 2, "retried after Kirim sekarang");
    test_auth::set(None);
}

/// "Kirim ulang semua hasil": a champion the web does not know yet is sent once more, also when
/// the web keeps saying so; otherwise everything goes once. A normal push is never repeated.
#[tokio::test]
async fn unknown_champions_are_sent_once_more() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = Some(&t.path);
    let (web, seen) = fake_web().await;
    SyncService::set_sync_config(path, "custom", Some(web)).unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (bagan, ev): (i64, i64) = sqlx::query_as("SELECT id, event_id FROM backend_bagan LIMIT 1").fetch_one(&pool).await.unwrap();
    SyncService::set_event_mapping(path, ev, 999, "Uji", "custom").unwrap();
    let sent = || std::mem::take(&mut *seen.lock().unwrap());

    SyncService::force_sync_results_to_hosted(&pool, path, ev).await.unwrap();
    assert_eq!(sent().len(), 1, "everybody known: sent once");

    sqlx::query("UPDATE backend_bagan SET nama_bagan = 'STRANGER' WHERE id = ?").bind(bagan).execute(&pool).await.unwrap();
    SyncService::force_sync_results_to_hosted(&pool, path, ev).await.unwrap();
    let twice = sent();
    assert_eq!(twice.len(), 2, "once more, never again");
    assert_eq!(twice[0], twice[1], "the same content");

    SyncService::push_bagan_to_hosted(&pool, path, ev, Some(vec![bagan])).await.unwrap();
    assert_eq!(sent().len(), 1, "a normal push is not repeated");
    test_auth::set(None);
}

#[tokio::test]
async fn refused_head_holds_only_its_event() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = Some(&t.path);
    let (web, seen) = fake_web().await;
    SyncService::set_sync_config(path, "custom", Some(web)).unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (a, b) = two_events(&pool).await;

    let a1 = enqueue(&pool, a, "api/result/", r#"{"k":"NOTFOUND-a1"}"#).await;
    let a2 = enqueue(&pool, a, "api/result/", r#"{"k":"a2"}"#).await;
    let b1 = enqueue(&pool, b, "api/result/", r#"{"k":"b1"}"#).await;

    let (synced, failed) = SyncService::process_sync_queue(&pool, path).await.unwrap();
    assert_eq!((synced, failed), (1, 1));
    assert_eq!(status_of(&pool, a1).await, "failed");
    assert_eq!(status_of(&pool, a2).await, "pending", "strict FIFO inside the event");
    assert_eq!(status_of(&pool, b1).await, "synced");
    assert!(SyncService::active_event_blocks().is_empty(), "a 404 is not a pause");
    assert!(!seen.lock().unwrap().iter().any(|x| x.contains("\"a2\"")), "nothing of the held event jumped ahead");
    test_auth::set(None);
}

/// A row saved for a healthy event while a pass is busy with another event's refused head is
/// sent by that same run (the rerun), not left for the worker's back-off.
#[tokio::test]
async fn row_saved_during_a_pass_is_sent_despite_another_held_event() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = t.path.clone();
    let (web, _seen) = fake_web().await;
    SyncService::set_sync_config(Some(&path), "custom", Some(web)).unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (a, b) = two_events(&pool).await;

    let a1 = enqueue(&pool, a, "api/result/", r#"{"k":"NOTFOUND-SLOW-a1"}"#).await;
    let first = {
        let (pool, path) = (pool.clone(), path.clone());
        tokio::spawn(async move { SyncService::process_sync_queue(&pool, Some(&path)).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(150)).await; // the pass is waiting on a1
    let b1 = enqueue(&pool, b, "api/result/", r#"{"k":"b1"}"#).await;
    // A save kicks a send; the run in progress takes it as "look again".
    assert_eq!(SyncService::process_sync_queue(&pool, Some(&path)).await.unwrap(), (0, 0), "another run is busy");
    first.await.unwrap().unwrap();
    assert_eq!(status_of(&pool, a1).await, "failed");
    assert_eq!(status_of(&pool, b1).await, "synced", "the rerun sent the healthy event's new row");
    test_auth::set(None);
}

/// Starts a pass over a slow row with three rows waiting behind it, and returns once the slow
/// row is being sent: (the pass, the waiting row ids, what the web received).
async fn busy_pass(
    pool: &SqlitePool,
    path: &std::path::PathBuf,
    event: i64,
) -> (tokio::task::JoinHandle<Result<(usize, usize), String>>, Vec<i64>, Arc<Mutex<Vec<String>>>) {
    let (web, seen) = fake_web().await;
    SyncService::set_sync_config(Some(path), "custom", Some(web)).unwrap();
    let slow = enqueue(pool, event, "api/result/", r#"{"k":"SLOW"}"#).await;
    let mut waiting = Vec::new();
    for k in ["w1", "w2", "w3"] {
        waiting.push(enqueue(pool, event, "api/result/", &format!(r#"{{"k":"{k}"}}"#)).await);
    }
    let pass = {
        let (pool, path) = (pool.clone(), path.clone());
        tokio::spawn(async move { SyncService::process_sync_queue(&pool, Some(&path)).await })
    };
    for _ in 0..100 {
        if status_of(pool, slow).await == "processing" {
            return (pass, waiting, seen);
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("the pass never started sending");
}

/// The server is changed while a pass is running: the rows still waiting go to the new server.
/// Sent to the old one they would be marked synced and never reach the new one.
#[tokio::test]
async fn server_changed_during_a_pass_applies_to_the_waiting_rows() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (a, _) = two_events(&pool).await;
    let (pass, waiting, old_seen) = busy_pass(&pool, &t.path, a).await;

    let (new_web, new_seen) = fake_web().await;
    SyncService::set_sync_config(Some(&t.path), "custom", Some(new_web)).unwrap();
    pass.await.unwrap().unwrap();

    assert_eq!(old_seen.lock().unwrap().len(), 1, "the old server gets only the row already on its way");
    let got = new_seen.lock().unwrap().clone();
    assert!(got.len() == 3 && ["w1", "w2", "w3"].iter().zip(&got).all(|(k, b)| b.contains(k)), "the new server gets the rest, in order: {got:?}");
    for id in waiting {
        assert_eq!(status_of(&pool, id).await, "synced");
    }
    test_auth::set(None);
}

/// "Kirim otomatis" switched off while a pass is running: the waiting rows stay queued.
/// "Kirim sekarang" pressed while that pass is still busy sends them all the same.
#[tokio::test]
async fn auto_send_off_stops_a_running_pass() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (a, _) = two_events(&pool).await;

    let (pass, waiting, seen) = busy_pass(&pool, &t.path, a).await;
    SyncService::set_auto_send(Some(&t.path), false).unwrap();
    pass.await.unwrap().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1, "nothing more is sent once the switch is off");
    for id in &waiting {
        assert_eq!(status_of(&pool, *id).await, "pending");
    }
    SyncService::send_now(&pool, Some(&t.path)).await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), 4, "Kirim sekarang sends them with the switch off");

    SyncService::set_auto_send(Some(&t.path), true).unwrap();
    let (pass, waiting, seen) = busy_pass(&pool, &t.path, a).await;
    SyncService::set_auto_send(Some(&t.path), false).unwrap();
    SyncService::send_now(&pool, Some(&t.path)).await.unwrap(); // the pass is busy: it takes this over
    pass.await.unwrap().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 4, "Kirim sekarang is not lost to the running pass");
    for id in &waiting {
        assert_eq!(status_of(&pool, *id).await, "synced");
    }

    // That one "Kirim sekarang" does not switch automatic sending back on.
    let later = enqueue(&pool, a, "api/result/", r#"{"k":"later"}"#).await;
    SyncService::process_sync_queue(&pool, Some(&t.path)).await.unwrap();
    assert_eq!(status_of(&pool, later).await, "pending");
    test_auth::set(None);
}

/// The license goes away while a pass is running: the waiting rows are not sent with the old one.
#[tokio::test]
async fn credentials_removed_during_a_pass_stop_it() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let (a, _) = two_events(&pool).await;
    let (pass, waiting, seen) = busy_pass(&pool, &t.path, a).await;
    test_auth::set(Some(test_auth::Mode::None));
    pass.await.unwrap().unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1);
    for id in waiting {
        assert_eq!(status_of(&pool, id).await, "pending");
    }
    test_auth::set(None);
}

#[tokio::test]
async fn force_sync_supersedes_old_rows_but_keeps_latest_tatami_status() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let (a, b) = two_events(&pool).await;

    let s1 = enqueue(&pool, a, "api/status/", r#"{"k":1}"#).await;
    let r1 = enqueue(&pool, a, "api/result/", r#"{"k":2}"#).await;
    let f1 = enqueue(&pool, a, "api/final-result/", r#"{"k":3}"#).await;
    let t1_old = enqueue(&pool, a, "api/sync/tatami-status/", r#"{"tatami_number":1,"is_active":true}"#).await;
    let t2 = enqueue(&pool, a, "api/sync/tatami-status/", r#"{"tatami_number":2,"is_active":true}"#).await;
    let t1_new = enqueue(&pool, a, "api/sync/tatami-status/", r#"{"tatami_number":1,"is_active":false}"#).await;
    let busy = enqueue(&pool, a, "api/status/", r#"{"k":4}"#).await;
    sqlx::query("UPDATE backend_syncqueue SET status = 'processing' WHERE id = ?").bind(busy).execute(&pool).await.unwrap();
    sqlx::query("UPDATE backend_syncqueue SET status = 'failed' WHERE id = ?").bind(s1).execute(&pool).await.unwrap();
    let other = enqueue(&pool, b, "api/status/", r#"{"k":5}"#).await;
    let max_id = other;
    let after = enqueue(&pool, a, "api/result/", r#"{"k":6}"#).await;

    let n = SyncService::supersede_queued_rows(&pool, a, max_id).await.unwrap();
    assert_eq!(n, 4, "status, result, final-result and the older tatami 1 status");
    for id in [s1, r1, f1, t1_old] {
        assert_eq!(status_of(&pool, id).await, "superseded", "row {id}");
    }
    for id in [t2, t1_new] {
        assert_eq!(status_of(&pool, id).await, "pending", "newest tatami status per tatami is kept: {id}");
    }
    assert_eq!(status_of(&pool, busy).await, "processing", "a row being sent is left alone");
    assert_eq!(status_of(&pool, other).await, "pending", "other events untouched");
    assert_eq!(status_of(&pool, after).await, "pending", "rows queued after the push started are still sent");

    let stats = SyncService::get_queue_stats(&pool, Some(a)).await.unwrap();
    assert_eq!((stats.pending_count, stats.failed_count, stats.synced_count), (4, 0, 4), "{stats:?}");
}

/// Generating a referchange queues its category's push (bracket before its results, retried
/// while offline); the new bagan gets its own kode, so no other bagan's kode moves; live sync
/// off queues nothing.
#[tokio::test]
async fn generated_referchange_is_queued_for_the_web() {
    use crate::qa_tests::{category_bagans, is_referchange, make_category, play_category};
    use serde_json::{json, Value};
    let _g = LOCK.lock().await;
    let Some(s) = crate::test_support::server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let db_path = s.dir.join("db.sqlite3");
    const EV: i64 = 17;
    // Never production: an unreachable local target, and nothing is sent by itself.
    SyncService::set_sync_config(Some(&db_path), "custom", Some("http://127.0.0.1:9".into())).unwrap();
    SyncService::set_auto_send(Some(&db_path), false).unwrap();
    SyncService::set_event_mapping(Some(&db_path), EV, 999, "Uji", "custom").unwrap();
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 1 WHERE id = ?").bind(EV).execute(&pool).await.unwrap();

    let cat = make_category(&s, EV, "QA KIRIM BABAK TAMBAHAN", 16).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": EV, "categoryIds": [cat], "shuffleType": "random" })).await;
    play_category(&s, EV, cat).await;
    let kodes = || async {
        sqlx::query_as::<_, (i64, Option<String>)>("SELECT id, kode FROM backend_bagan WHERE event_id = ? ORDER BY id")
            .bind(EV).fetch_all(&pool).await.unwrap()
    };
    let main_id = category_bagans(&s, EV, cat).await[0]["id"].as_i64().unwrap();
    let push_rows = || async {
        sqlx::query_scalar::<_, String>("SELECT payload FROM backend_syncqueue WHERE event_id = ? AND endpoint = 'api/sync/push-bagan/' ORDER BY id")
            .bind(EV).fetch_all(&pool).await.unwrap()
    };
    let before_rows = push_rows().await.len();

    let res = s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_id })).await;
    assert!(res.to_string().contains("antrean"), "operator is told: {res}");
    let rep = category_bagans(&s, EV, cat).await.into_iter().find(is_referchange).expect("referchange");
    let rep_kode = rep["kode"].as_str().unwrap_or("").to_string();
    assert!(!rep_kode.is_empty(), "referchange has its own kode");
    let rows = push_rows().await;
    assert_eq!(rows.len(), before_rows + 1, "one push queued");
    let p: Value = serde_json::from_str(rows.last().unwrap()).unwrap();
    assert_eq!(p["event_pk"], 999);
    let sent: Vec<&str> = p["bagans"].as_array().unwrap().iter().filter_map(|b| b["kode"].as_str()).collect();
    assert!(sent.contains(&rep_kode.as_str()), "referchange in the push: {sent:?}");
    assert_eq!(p["replace_bouts"], json!([rep_kode]), "only the referchange's web bouts are replaced");

    // Delete + generate again (a kode gap now exists): no other bagan's kode moves.
    let others_before: Vec<_> = kodes().await.into_iter().filter(|(id, _)| *id != rep["id"].as_i64().unwrap()).collect();
    s.ok("delete_repechage_bagan", json!({ "baganId": rep["id"], "force": true })).await;
    assert_eq!(push_rows().await.len(), before_rows + 2, "delete queues the category so the web drops it");
    s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_id })).await;
    let after = kodes().await;
    for (id, k) in &others_before {
        assert_eq!(after.iter().find(|(i, _)| i == id).map(|(_, k)| k.clone()), Some(k.clone()), "kode of bagan {id} unchanged");
    }

    // Live sync off: generate ulang queues nothing.
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 0 WHERE id = ?").bind(EV).execute(&pool).await.unwrap();
    let n = push_rows().await.len();
    let res = s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_id })).await;
    assert_eq!(push_rows().await.len(), n, "live sync off: nothing queued");
    assert!(res.to_string().contains("manual"), "operator told to send by hand: {res}");
}

/// The notes of what live sync missed live in the DB file, and a push clears only what was
/// noted before it started.
#[tokio::test]
async fn unsent_notes_survive_a_restart_and_a_push_in_progress() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = Some(&t.path);
    let (a, _) = two_events(&pool).await;
    let (bagan, bouts): (i64, Vec<i64>) = {
        let b: i64 = sqlx::query_scalar(
            "SELECT b.id FROM backend_bagan b JOIN backend_detailbagan d ON d.bagan_id = b.id WHERE b.event_id = ? GROUP BY b.id HAVING COUNT(*) >= 2 LIMIT 1",
        )
        .bind(a)
        .fetch_one(&pool)
        .await
        .unwrap();
        (b, sqlx::query_scalar("SELECT id FROM backend_detailbagan WHERE bagan_id = ? ORDER BY id LIMIT 2").bind(b).fetch_all(&pool).await.unwrap())
    };
    let note = |id: i64| {
        let pool = pool.clone();
        async move { SyncService::note_unsent(&mut pool.acquire().await.unwrap(), a, "partai", id, false).await }
    };
    note(bouts[0]).await;

    // A second pool on the same file, as after a restart.
    let again = SqlitePool::connect(&format!("sqlite://{}", t.path.display())).await.unwrap();
    assert_eq!(SyncService::get_unsent_changes(&again, a).await.unwrap().results, 1, "kept in the DB");
    again.close().await;

    // The web answers a push of the bagan only after a second bout was noted.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    SyncService::set_sync_config(path, "custom", Some(url)).unwrap();
    SyncService::set_event_mapping(path, a, 1, "Web", "custom").unwrap();
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let web = async {
        let (mut sock, _) = listener.accept().await.unwrap();
        note(bouts[1]).await;
        let body = r#"{"status":"success","message":"ok"}"#;
        // Read the whole request first, or closing the socket could reset the connection.
        let mut buf = Vec::new();
        let mut chunk = [0u8; 65536];
        loop {
            let n = sock.read(&mut chunk).await.unwrap();
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf);
            if let Some(head) = text.find("\r\n\r\n") {
                let len: usize = text[..head]
                    .lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                    .unwrap_or(0);
                if buf.len() >= head + 4 + len {
                    break;
                }
            }
            assert!(n > 0, "request ended early");
        }
        let resp = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        sock.write_all(resp.as_bytes()).await.unwrap();
    };
    let (sent, ()) = tokio::join!(SyncService::push_bagan_to_hosted(&pool, path, a, Some(vec![bagan])), web);
    test_auth::set(None);
    sent.expect("push");
    let left: Vec<i64> = sqlx::query_scalar("SELECT ref_id FROM ambrilindo_unsent WHERE event_id = ?").bind(a).fetch_all(&pool).await.unwrap();
    assert_eq!(left, vec![bouts[1]], "only what was noted during the push stays");
}

/// "Hapus event" with "hapus juga di web": the web goes first, and the event stays when the web
/// cannot be reached, refuses, is not linked, or also belongs to another event here.
#[tokio::test]
async fn event_is_deleted_here_only_after_the_web_agreed() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = Some(&t.path);
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    // Events 1 and 2 of the fixture are still used by athletes of another event.
    let (used, _) = two_events(&pool).await;
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM backend_event ORDER BY id LIMIT 4").fetch_all(&pool).await.unwrap();
    let (a, b) = (ids[2], ids[3]);
    let here = |id: i64| {
        let pool = pool.clone();
        async move { sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM backend_event WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap() }
    };
    let rows = |id: i64| {
        let pool = pool.clone();
        async move { sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM backend_nomortanding WHERE event_id = ?").bind(id).fetch_one(&pool).await.unwrap() }
    };
    let (rows_a, rows_b) = (rows(a).await, rows(b).await);

    // Nobody answers there.
    SyncService::set_sync_config(path, "custom", Some("http://127.0.0.1:9".into())).unwrap();
    assert!(SyncService::delete_event_and_web(&t.db, a).await.is_err(), "not linked");
    SyncService::set_event_mapping(path, a, 901, "Web A", "custom").unwrap();
    let e = SyncService::delete_event_and_web(&t.db, a).await.unwrap_err();
    assert!(e.contains("belum dihapus") && e.contains("internet"), "{e}");
    assert_eq!((here(a).await, rows(a).await), (1, rows_a), "offline: nothing deleted here");

    let (web, seen) = fake_web().await;
    SyncService::set_sync_config(path, "custom", Some(web)).unwrap();
    SyncService::set_event_mapping(path, a, 901, "Web A", "custom").unwrap();

    // Another event here shares the web event: its brackets would go too.
    SyncService::set_event_mapping(path, b, 901, "Web A", "custom").unwrap();
    let e = SyncService::delete_event_and_web(&t.db, a).await.unwrap_err();
    assert!(e.contains("event web yang sama"), "{e}");
    assert!(seen.lock().unwrap().is_empty(), "the web was not asked");
    SyncService::set_event_mapping(path, b, 902, "Web B", "custom").unwrap();

    // It could not be deleted here: the web is not touched either.
    if t.db.check_delete_event(used).await.is_err() {
        SyncService::set_event_mapping(path, used, 903, "Web C", "custom").unwrap();
        let e = SyncService::delete_event_and_web(&t.db, used).await.unwrap_err();
        assert!(e.contains("di web juga belum"), "{e}");
        assert!(seen.lock().unwrap().is_empty(), "the web was not asked");
        assert_eq!(here(used).await, 1);
    }

    // The web refuses.
    let (deny, name): (i64, String) = sqlx::query_as("SELECT id, nama_nomor_tanding FROM backend_nomortanding WHERE event_id = ? LIMIT 1").bind(a).fetch_one(&pool).await.unwrap();
    let rename = |to: String| sqlx::query("UPDATE backend_nomortanding SET nama_nomor_tanding = ? WHERE id = ?").bind(to).bind(deny).execute(&pool);
    rename("DENY".into()).await.unwrap();
    let e = SyncService::delete_event_and_web(&t.db, a).await.unwrap_err();
    assert!(e.contains("belum diizinkan"), "{e}");
    assert_eq!((here(a).await, rows(a).await), (1, rows_a), "refused: nothing deleted here");
    rename(name).await.unwrap();

    // Live sync off does not matter, and a waiting row never follows the deletion.
    SyncService::toggle_live_sync(&pool, a, false).await.unwrap();
    enqueue(&pool, a, "api/tatami-status/", r#"{"k":"late","tatami_number":7}"#).await;
    seen.lock().unwrap().clear();
    let done = SyncService::delete_event_and_web(&t.db, a).await.unwrap();
    assert_eq!(done.deleted_web_bagans, Some(0));
    assert_eq!((here(a).await, rows(a).await), (0, 0));
    assert_eq!((here(b).await, rows(b).await), (1, rows_b), "the other event is untouched");
    SyncService::process_sync_queue(&pool, path).await.unwrap();
    let sent = seen.lock().unwrap().clone();
    assert!(!sent.iter().any(|x| x.contains("late")), "{sent:?}");
    let roster: serde_json::Value = serde_json::from_str(sent.iter().find(|x| x.contains("\"days\"")).unwrap()).unwrap();
    assert_eq!(roster["event_id"], 901);
    assert!(roster["tatamis"].as_array().unwrap().iter().any(|x| x["tatami_number"] == 7 && x["is_active"] == false), "{roster}");
    test_auth::set(None);
}

/// Festival classes merged after they were scheduled reach the web as one class, in the place of
/// the first, with everybody's athletes; also when Jadwal was not saved again.
#[tokio::test]
async fn merged_festival_classes_reach_the_web_as_one() {
    let _g = LOCK.lock().await;
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.db.get_pool_cloned().unwrap();
    let path = Some(&t.path);
    test_auth::set(Some(test_auth::Mode::Legacy("test".into())));
    let ev: Option<i64> = sqlx::query_scalar(
        "SELECT d.event_id FROM backend_timetablecell c JOIN backend_timetablerow r ON r.id = c.row_id JOIN backend_timetableday d ON d.id = r.day_id
          WHERE c.nomor_tanding_id IS NOT NULL AND r.row_type = 'slot' GROUP BY d.event_id HAVING COUNT(DISTINCT c.nomor_tanding_id) > 2 LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    let ev = ev.expect("an event with a Jadwal");
    let (web, seen) = fake_web().await;
    SyncService::set_sync_config(path, "custom", Some(web)).unwrap();
    SyncService::set_event_mapping(path, ev, 901, "Web", "custom").unwrap();
    let push = || async {
        seen.lock().unwrap().clear();
        SyncService::push_roster_to_hosted(&pool, path, ev).await.unwrap();
        let v: serde_json::Value = serde_json::from_str(seen.lock().unwrap().last().unwrap()).unwrap();
        let mut out: Vec<(String, i64)> = Vec::new();
        for c in v["days"].as_array().unwrap().iter().flat_map(|d| d["rows"].as_array().unwrap()).flat_map(|r| r["cells"].as_array().unwrap()) {
            out.push((c["nomor_tanding_name"].as_str().unwrap().to_string(), c["total_atlets"].as_i64().unwrap()));
        }
        out
    };
    let before = push().await;
    let ids: Vec<(i64, String)> = sqlx::query_as(
        "SELECT DISTINCT n.id, n.nama_nomor_tanding FROM backend_timetablecell c JOIN backend_timetablerow r ON r.id = c.row_id
           JOIN backend_timetableday d ON d.id = r.day_id JOIN backend_nomortanding n ON n.id = c.nomor_tanding_id WHERE d.event_id = ? AND r.row_type = 'slot' ORDER BY n.id LIMIT 2",
    )
    .bind(ev)
    .fetch_all(&pool)
    .await
    .unwrap();
    let ((a, a_name), (b, b_name)) = (ids[0].clone(), ids[1].clone());
    let entries = |list: &[(String, i64)], name: &str| list.iter().find(|x| x.0 == name).map(|x| x.1);
    let sum = entries(&before, &a_name).unwrap() + entries(&before, &b_name).unwrap();

    let file = t.path.parent().unwrap().join(format!("festival_roster_{ev}.json"));
    let state = |format: &str| serde_json::json!({ "tatami_assignments": {}, "athlete_pairings": {}, "format": format, "mix_groups": [{ "primary_category_id": a, "secondary_category_ids": [b], "bagan_name": "GABUNGAN" }] }).to_string();
    std::fs::write(&file, state("roster")).unwrap();
    let after = push().await;
    assert_eq!(entries(&after, &b_name), None, "the merged class is gone");
    assert_eq!(entries(&after, &a_name), Some(sum), "its athletes play in the first class");
    assert_eq!(after.iter().filter(|x| x.0 == a_name).count(), before.iter().filter(|x| x.0 == a_name).count(), "listed as often as before");

    // Only the merged class was scheduled: the class takes its place.
    sqlx::query("UPDATE backend_timetablecell SET nomor_tanding_id = NULL WHERE nomor_tanding_id = ?").bind(a).execute(&pool).await.unwrap();
    let moved = push().await;
    assert_eq!((entries(&moved, &a_name), entries(&moved, &b_name)), (Some(sum), None));

    // With festival brackets nothing is merged.
    std::fs::write(&file, state("bagan")).unwrap();
    assert!(entries(&push().await, &b_name).is_some());
    test_auth::set(None);
}

/// A phone that joins without a link to an event starts with the one open on the main laptop.
#[tokio::test]
async fn devices_hear_which_event_is_open() {
    let Some(srv) = crate::test_support::server_on_real_copy().await else { return };
    let open = || async {
        let v: serde_json::Value = reqwest::get(format!("{}/api/events", srv.base)).await.unwrap().json().await.unwrap();
        v["data"].as_array().unwrap().iter().filter(|e| e["is_open"] == true).map(|e| e["id"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    let oldest = srv.state.db_snapshot().await.get_events().await.unwrap().pop().unwrap();
    crate::server::set_host_event(Some((oldest.id, oldest.nama_event.unwrap())));
    assert_eq!(open().await, vec![oldest.id]);
    crate::server::set_host_event(Some((oldest.id, "Database lain".into())));
    assert!(open().await.is_empty(), "the same id in another database is another event");
    crate::server::set_host_event(None);
}
