//! End-to-end assurance tests: the real Axum router (what LAN devices call) on a private
//! copy of the tournament database, scenario = PORPROV VIII KALTIM 2026 (event 17).
//! Run: `cargo test --lib qa_` from `src-tauri/`.

use crate::test_support::{server_on_real_copy, TestServer};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const PORPROV: i64 = 17;

pub(crate) fn ids(v: &Value) -> Vec<i64> {
    v.as_array().map(|a| a.iter().filter_map(|x| x["id"].as_i64()).collect()).unwrap_or_default()
}

pub(crate) async fn bagans(s: &TestServer, event: i64) -> Vec<Value> {
    s.ok("get_bagans", json!({ "eventId": event })).await.as_array().cloned().unwrap_or_default()
}

pub(crate) async fn details(s: &TestServer, bagan: i64) -> Vec<Value> {
    s.ok("get_detail_bagan", json!({ "baganId": bagan })).await.as_array().cloned().unwrap_or_default()
}

/// Draw every category of the event that is still undrawn; returns the drawn category ids.
pub(crate) async fn draw_remaining(s: &TestServer, event: i64) -> Vec<i64> {
    let eligible = s.ok("get_drawing_eligible_categories", json!({ "eventId": event })).await;
    let cats: Vec<i64> = eligible
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["bagan_count"].as_i64() == Some(0))
        .filter_map(|c| c["id"].as_i64())
        .collect();
    if !cats.is_empty() {
        s.ok("execute_drawing_bagan", json!({ "eventId": event, "categoryIds": cats, "shuffleType": "random" })).await;
    }
    cats
}

/// Referchange brackets hold only athletes beaten by the finalists and crown no juara 1.
pub(crate) fn is_referchange(b: &Value) -> bool {
    let n = b["nama_bagan"].as_str().unwrap_or("").to_uppercase();
    n.contains("REFERCHANGE") || n.contains("REPECHAGE")
}

pub(crate) fn playable(m: &Value) -> bool {
    m["selesai"].as_bool() == Some(false) && m["atlet1_id"].is_i64() && m["atlet2_id"].is_i64()
}

/// Play one bout: Aka wins 3–1 (kata: 5 judges, Aka higher).
pub(crate) async fn play(s: &TestServer, bagan: &Value, m: &Value) -> (u16, Value) {
    let kata = bagan["tipe_tanding"].as_str() == Some("1");
    let mut input = json!({
        "match_id": m["id"], "bagan_id": bagan["id"],
        "score1": if kata { "40.5" } else { "3" }, "score2": if kata { "39.0" } else { "1" },
        "pemenang": "1", "vr1": false, "vr2": false, "hantei": false, "selesai": true,
    });
    if kata {
        input["kata1"] = json!("HEIAN SHODAN");
        input["kata2"] = json!("HEIAN NIDAN");
        input["juri_scores1"] = json!(r#"["8.1","8.1","8.1","8.1","8.1"]"#);
        input["juri_scores2"] = json!(r#"["7.8","7.8","7.8","7.8","7.8"]"#);
    }
    s.cmd("save_match_result", json!({ "input": input })).await
}

/// Plays every bagan of the event to the end. Returns failures as (bagan, match, error).
pub(crate) async fn play_all(s: &TestServer, event: i64) -> Vec<String> {
    let mut errors = Vec::new();
    for _ in 0..12 {
        let mut progressed = false;
        for b in bagans(s, event).await {
            let bid = b["id"].as_i64().unwrap();
            for m in details(s, bid).await.iter().filter(|m| playable(m)) {
                let (code, body) = play(s, &b, m).await;
                if code == 200 {
                    progressed = true;
                } else {
                    errors.push(format!("{} match {} r{}: {code} {body}", b["nama_bagan"], m["id"], m["round"]));
                }
            }
        }
        if !progressed {
            break;
        }
    }
    errors
}

#[tokio::test]
async fn qa_porprov_draw_and_play_everything() {
    let Some(s) = server_on_real_copy().await else { return };

    let drawn = draw_remaining(&s, PORPROV).await;
    let all = bagans(&s, PORPROV).await;
    let cats: Vec<Value> = s.ok("get_categories", json!({ "eventId": PORPROV })).await.as_array().cloned().unwrap();
    eprintln!("drawn now: {} categories, bagans total: {}, categories: {}", drawn.len(), all.len(), cats.len());
    let with_bagan: HashSet<i64> = all.iter().filter_map(|b| b["nomor_tanding_id"].as_i64()).collect();
    for c in &cats {
        assert!(with_bagan.contains(&c["id"].as_i64().unwrap()), "category without bagan after drawing: {}", c["nama_nomor_tanding"]);
    }

    // structure: nobody twice in the same round of a bagan
    for b in &all {
        let mut per_round: HashMap<i64, Vec<i64>> = HashMap::new();
        for m in details(&s, b["id"].as_i64().unwrap()).await {
            let r = m["round"].as_i64().unwrap_or(0);
            for k in ["atlet1_id", "atlet2_id"] {
                if let Some(a) = m[k].as_i64() {
                    per_round.entry(r).or_default().push(a);
                }
            }
        }
        for (r, list) in per_round {
            let uniq: HashSet<_> = list.iter().collect();
            assert_eq!(uniq.len(), list.len(), "{} round {r}: athlete twice {list:?}", b["nama_bagan"]);
        }
    }

    let errors = play_all(&s, PORPROV).await;
    assert!(errors.is_empty(), "matches that could not be saved:\n{}", errors.join("\n"));

    // every bagan finished, with sane podium from its own category
    let (mut golds, mut bronzes) = (0, 0);
    for b in bagans(&s, PORPROV).await.into_iter().filter(|b| !is_referchange(b)) {
        let name = b["nama_bagan"].clone();
        let left: Vec<_> = details(&s, b["id"].as_i64().unwrap()).await.into_iter().filter(playable).collect();
        assert!(left.is_empty(), "{name}: {} matches still open", left.len());
        let j1 = b["juara_1_id"].as_i64();
        let j2 = b["juara_2_id"].as_i64();
        assert!(j1.is_some(), "{name}: no juara 1 after all matches played");
        assert!(j2.is_some() && j1 != j2, "{name}: juara 2 missing or equal to juara 1");
        let roster = s.ok("get_category_athletes", json!({ "categoryId": b["nomor_tanding_id"] })).await;
        let roster: HashSet<i64> = ids(&roster).into_iter().collect();
        let placed: HashSet<i64> = details(&s, b["id"].as_i64().unwrap()).await.iter().flat_map(|m| [m["atlet1_id"].as_i64(), m["atlet2_id"].as_i64()]).flatten().collect();
        if placed.len() >= 3 {
            assert!(b["juara_3a_id"].is_i64(), "{name}: {} entries but no juara 3", placed.len());
        }
        eprintln!("{name}: 1={} 2={} 3a={} 3b={}", b["juara_1_id"], b["juara_2_id"], b["juara_3a_id"], b["juara_3b_id"]);
        for k in ["juara_1_id", "juara_2_id", "juara_3a_id", "juara_3b_id"] {
            if let Some(a) = b[k].as_i64() {
                assert!(roster.contains(&a), "{name}: {k}={a} is not an athlete of this category");
            }
        }
        golds += 1;
        bronzes += ["juara_3a_id", "juara_3b_id"].iter().filter(|k| b[**k].is_i64()).count() as i64;
    }

    let summary = s.ok("get_summary_juara", json!({ "eventId": PORPROV })).await;
    assert_eq!(summary["total_gold"].as_i64(), Some(golds), "medal tally gold vs finished bagans: {summary}");
    let per_contingent: i64 = summary["utusan_standings"].as_array().unwrap().iter().map(|r| r["gold"].as_i64().unwrap_or(0)).sum();
    assert_eq!(per_contingent, golds, "sum of contingent golds must equal total");
    assert_eq!(summary["total_silver"].as_i64(), Some(golds), "one silver per finished bagan: {summary}");
    assert_eq!(summary["total_bronze"].as_i64(), Some(bronzes), "bronzes vs podium 3a/3b: {summary}");
    let rows = summary["utusan_standings"].as_array().unwrap();
    for (k, total) in [("silver", golds), ("bronze", bronzes)] {
        let sum: i64 = rows.iter().map(|r| r[k].as_i64().unwrap_or(0)).sum();
        assert_eq!(sum, total, "sum of contingent {k} must equal total");
    }
    // ranking: gold first, then silver, then bronze
    for w in rows.windows(2) {
        let key = |r: &Value| (r["gold"].as_i64(), r["silver"].as_i64(), r["bronze"].as_i64());
        assert!(key(&w[0]) >= key(&w[1]), "standings out of order: {} before {}", w[0]["nama"], w[1]["nama"]);
    }
}

/// Every drawable entry (individuals, or the team entry for beregu; `MEMBER_*` rows are
/// team members and are never drawn) is in its bracket, and no two entries from the same
/// contingent meet in round 1 when the field makes that avoidable.
#[tokio::test]
async fn qa_porprov_every_entry_drawn_and_contingents_separated() {
    let Some(s) = server_on_real_copy().await else { return };
    draw_remaining(&s, PORPROV).await;
    let pool = s.pool().await;
    for b in bagans(&s, PORPROV).await.into_iter().filter(|b| !is_referchange(b)) {
        let name = b["nama_bagan"].as_str().unwrap_or("").to_string();
        let entries: Vec<(i64, Option<i64>)> = sqlx::query_as(
            "SELECT id, utusan_id FROM backend_atlet WHERE nomor_tanding_id = ? AND (additional_code IS NULL OR additional_code NOT LIKE 'MEMBER_%')",
        )
        .bind(b["nomor_tanding_id"].as_i64())
        .fetch_all(&pool)
        .await
        .unwrap();
        let utusan: HashMap<i64, Option<i64>> = entries.iter().cloned().collect();
        let matches = details(&s, b["id"].as_i64().unwrap()).await;
        let placed: HashSet<i64> = matches.iter().flat_map(|m| [m["atlet1_id"].as_i64(), m["atlet2_id"].as_i64()]).flatten().collect();
        let missing: Vec<_> = utusan.keys().filter(|a| !placed.contains(a)).collect();
        assert!(missing.is_empty(), "{name}: entries not in the bracket: {missing:?}");
        let strangers: Vec<_> = placed.iter().filter(|a| !utusan.contains_key(a)).collect();
        assert!(strangers.is_empty(), "{name}: bracket holds ids that are not entries of this category: {strangers:?}");

        // same-contingent clash in round 1 is avoidable when no contingent has more than half the field
        let mut per: HashMap<Option<i64>, usize> = HashMap::new();
        for u in utusan.values() {
            *per.entry(*u).or_default() += 1;
        }
        let biggest = per.iter().filter(|(k, _)| k.is_some()).map(|(_, n)| *n).max().unwrap_or(0);
        if biggest * 2 <= utusan.len() {
            let first = first_real_round(&matches);
            for m in matches.iter().filter(|m| m["round"].as_i64() == Some(first) && m["atlet1_id"].is_i64() && m["atlet2_id"].is_i64()) {
                if let (Some(a), Some(c)) = (m["atlet1_id"].as_i64(), m["atlet2_id"].as_i64()) {
                    let (ua, uc) = (utusan[&a], utusan[&c]);
                    assert!(ua.is_none() || ua != uc, "{name}: first-round match {} pairs two entries of contingent {ua:?}", m["id"]);
                }
            }
        }
    }
}

fn first_real_round(ms: &[Value]) -> i64 {
    ms.iter()
        .filter(|m| m["atlet1_id"].is_i64() || m["atlet2_id"].is_i64())
        .filter_map(|m| m["round"].as_i64())
        .min()
        .unwrap_or(1)
}

fn in_round(ms: &[Value], round: i64, atlet: i64) -> Option<Value> {
    ms.iter()
        .find(|m| m["round"].as_i64() == Some(round) && (m["atlet1_id"].as_i64() == Some(atlet) || m["atlet2_id"].as_i64() == Some(atlet)))
        .cloned()
}

async fn save(s: &TestServer, b: &Value, m: &Value, winner: &str, selesai: bool) -> (u16, Value) {
    s.cmd(
        "save_match_result",
        json!({ "input": {
            "match_id": m["id"], "bagan_id": b["id"], "score1": "2", "score2": "1",
            "pemenang": winner, "vr1": false, "vr2": false, "hantei": false, "selesai": selesai,
        }}),
    )
    .await
}

/// Operator mistakes at the table: wrong winner, correcting a result, editing or redrawing
/// a category that already has results, and the deliberate delete + redraw path.
#[tokio::test]
async fn qa_porprov_result_and_bracket_guards() {
    let Some(s) = server_on_real_copy().await else { return };
    draw_remaining(&s, PORPROV).await;
    let b = bagans(&s, PORPROV)
        .await
        .into_iter()
        .find(|b| b["nama_bagan"].as_str() == Some("KUMITE -60 KG PUTRA"))
        .expect("-60 kg putra bagan");
    let bid = b["id"].as_i64().unwrap();
    let cat = b["nomor_tanding_id"].as_i64().unwrap();
    let ms = details(&s, bid).await;
    let r1 = first_real_round(&ms);
    let m1 = ms.iter().find(|m| m["round"].as_i64() == Some(r1) && playable(m)).cloned().expect("a real first-round bout");
    let (aka, ao) = (m1["atlet1_id"].as_i64().unwrap(), m1["atlet2_id"].as_i64().unwrap());

    // 1. a winner that is neither AKA nor AO is refused, nothing is saved
    let (code, body) = save(&s, &b, &m1, "9", true).await;
    assert_ne!(code, 200, "winner '9' must be refused: {body}");
    let (code, _) = save(&s, &b, &m1, "1", true).await;
    assert_eq!(code, 200);
    let ms = details(&s, bid).await;
    assert!(in_round(&ms, r1 + 1, aka).is_some(), "AKA winner must advance to the next round");

    // 2. correcting the result before the next bout is played moves the right athlete on
    let (code, body) = save(&s, &b, &m1, "2", true).await;
    assert_eq!(code, 200, "correction before next bout must be allowed: {body}");
    let ms = details(&s, bid).await;
    assert!(in_round(&ms, r1 + 1, aka).is_none(), "old winner must be removed from the next round after correction");
    let next = in_round(&ms, r1 + 1, ao).expect("corrected winner must be in the next round");

    // 3. once the next bout is finished, the earlier result is locked
    if playable(&next) {
        let (code, _) = save(&s, &b, &next, "1", true).await;
        assert_eq!(code, 200);
        let (code, body) = save(&s, &b, &m1, "1", true).await;
        assert_ne!(code, 200, "changing a result already used by a finished later bout must be refused: {body}");
    }

    // 4. redraw and manual edit of a category with results are refused
    let (code, body) = s.cmd("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat] })).await;
    assert_ne!(code, 200, "redraw with results must be refused: {body}");
    let (code, body) = s
        .cmd("update_bagan_details", json!({ "baganId": bid, "matchups": [{ "match_id": m1["id"], "atlet1_id": ao, "atlet2_id": aka }] }))
        .await;
    assert_ne!(code, 200, "swapping athletes of a finished bout must be refused: {body}");
    let (code, body) = s.cmd("update_bagan_details", json!({ "baganId": bid, "matchups": [{ "match_id": "x" }] })).await;
    assert_eq!(code, 400, "malformed bracket edit must be a 400, not a silent success: {body}");

    // 5. delete needs force when results exist; force + redraw works without FK errors
    let (code, body) = s.cmd("delete_category_bagans", json!({ "eventId": PORPROV, "categoryId": cat })).await;
    assert_ne!(code, 200, "deleting a bagan with results needs force: {body}");
    s.ok("delete_category_bagans", json!({ "eventId": PORPROV, "categoryId": cat, "force": true })).await;
    assert!(bagans(&s, PORPROV).await.iter().all(|x| x["nomor_tanding_id"].as_i64() != Some(cat)));
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat] })).await;
    let again = bagans(&s, PORPROV).await.into_iter().find(|x| x["nomor_tanding_id"].as_i64() == Some(cat)).expect("redrawn");
    assert!(details(&s, again["id"].as_i64().unwrap()).await.iter().all(|m| m["selesai"].as_bool() == Some(false) || !playable(m)));
}

// ---- realtime (WebSocket) -------------------------------------------------------

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMsg};

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn ws(s: &TestServer, channel: &str, tatami: i64) -> Ws {
    connect_async(format!("{}/ws/{channel}/{tatami}", s.ws_base)).await.expect("ws connect").0
}

async fn send(w: &mut Ws, v: Value) {
    w.send(WsMsg::Text(v.to_string().into())).await.unwrap();
}

/// Next JSON message of the given type within `ms`, skipping others; None on timeout.
async fn recv_type(w: &mut Ws, ty: &str, ms: u64) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(ms);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, w.next()).await {
            Ok(Some(Ok(WsMsg::Text(t)))) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                if v["type"] == ty {
                    return Some(v);
                }
            }
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

#[tokio::test]
async fn qa_realtime_tatami_relay_and_bracket_broadcast() {
    let Some(s) = server_on_real_copy().await else { return };
    let mut panel = ws(&s, "admin-control", 1).await;
    let mut board = ws(&s, "scoring-board", 1).await;
    let mut other_tatami = ws(&s, "scoring-board", 2).await;
    let mut overview = ws(&s, "bracket", 0).await;

    // an idle tatami still answers (tablets treat silence as a dead link)
    send(&mut board, json!({ "type": "request_tatami_state", "tatami": 9 })).await;
    let r = recv_type(&mut board, "tatami_state_none", 2000).await;
    assert!(r.is_some(), "idle tatami must answer request_tatami_state");

    // live score from the control panel reaches its tatami and the overview, not tatami 2,
    // and is not echoed back to the sender
    let live = json!({ "type": "tatami_live_state", "payload": { "tatami": 1, "score_aka": 3, "score_ao": 1 } });
    send(&mut panel, live).await;
    let got = recv_type(&mut board, "tatami_live_state", 2000).await.expect("scoreboard gets live state");
    assert_eq!(got["payload"]["score_aka"], 3);
    assert!(recv_type(&mut overview, "tatami_live_state", 2000).await.is_some(), "overview gets every tatami");
    assert!(recv_type(&mut other_tatami, "tatami_live_state", 400).await.is_none(), "tatami 2 must not get tatami 1 traffic");
    assert!(recv_type(&mut panel, "tatami_live_state", 400).await.is_none(), "sender must not get its own message back");

    // a tablet that (re)connects later is served the cached live state
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let mut late = ws(&s, "jury-panel", 1).await;
    send(&mut late, json!({ "type": "request_tatami_state", "tatami": 1 })).await;
    let cached = recv_type(&mut late, "tatami_live_state", 2000).await.expect("late tablet gets cached state");
    assert_eq!(cached["payload"]["score_aka"], 3);

    // a bracket change made over HTTP reaches all devices
    draw_remaining(&s, PORPROV).await;
    let b = bagans(&s, PORPROV).await.into_iter().find(|b| b["nama_bagan"].as_str() == Some("KUMITE -84 KG PUTRA")).unwrap();
    s.ok("update_bagan_details", json!({ "baganId": b["id"], "namaBagan": "KUMITE -84 KG PUTRA", "matchups": [] })).await;
    for (name, w) in [("tatami 1", &mut board), ("tatami 2", &mut other_tatami), ("overview", &mut overview)] {
        assert!(recv_type(w, "bracket_updated", 2000).await.is_some(), "{name} must get bracket_updated");
    }

    // so does a deleted category
    s.ok("delete_category", json!({ "categoryId": b["nomor_tanding_id"] })).await;
    assert!(recv_type(&mut overview, "bracket_updated", 2000).await.is_some(), "deleting a category must reach every device");
}

// ---- kumite beregu (team) --------------------------------------------------------

/// Categories with English names: team bouts, drawing list, age groups and festival gender.
#[tokio::test]
async fn qa_english_category_names() {
    let Some(s) = server_on_real_copy().await else { return };
    for (name, want) in [("MALE TEAM KUMITE SENIOR QA", 5), ("FEMALE TEAM KUMITE SENIOR QA", 3), ("U14 TEAM KUMITE BOYS QA", 3)] {
        let cat = make_category(&s, PORPROV, name, 4).await;
        let list = s.ok("get_drawing_eligible_categories", json!({ "eventId": PORPROV })).await;
        let row = list.as_array().unwrap().iter().find(|c| c["id"].as_i64() == Some(cat)).cloned().expect("in the drawing list");
        assert_eq!(row["is_beregu"], true, "{name}");
        s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
        let bagan = category_bagans(&s, PORPROV, cat).await.remove(0);
        let bout = details(&s, bagan["id"].as_i64().unwrap()).await.into_iter().find(playable).expect("a team bout");
        let info = s.ok("get_team_match_info", json!({ "matchId": bout["id"] })).await;
        assert_eq!(info["is_team_match"], true, "{name}");
        assert_eq!(info["bouts"].as_array().unwrap().len(), want, "{name}");
    }

    let single = make_category(&s, PORPROV, "FEMALE KUMITE UNDER 12 -35 KG QA", 4).await;
    let data = s.ok("get_timetable_editor_data", json!({ "eventId": PORPROV })).await;
    let row = data["categories"].as_array().unwrap().iter().find(|c| c["id"].as_i64() == Some(single)).cloned().expect("on the timetable");
    assert_eq!(row["age_group"], "Pra Pemula");
}

#[tokio::test]
async fn qa_porprov_team_kumite_bouts() {
    let Some(s) = server_on_real_copy().await else { return };
    draw_remaining(&s, PORPROV).await;
    let b = bagans(&s, PORPROV).await.into_iter().find(|b| b["nama_bagan"].as_str() == Some("KUMITE BEREGU PUTRA")).unwrap();
    let bid = b["id"].as_i64().unwrap();
    let cat = b["nomor_tanding_id"].as_i64().unwrap();
    let ms = details(&s, bid).await;
    let r1 = first_real_round(&ms);
    let parent = ms.iter().find(|m| m["round"].as_i64() == Some(r1) && playable(m)).cloned().expect("a team bout");
    let pid = parent["id"].as_i64().unwrap();

    let info = s.ok("get_team_match_info", json!({ "matchId": pid })).await;
    assert_eq!(info["is_team_match"], true);
    let bouts = info["bouts"].as_array().unwrap().clone();
    assert_eq!(bouts.len(), 5, "putra team kumite has 5 bouts by default: {}", bouts.len());
    let aka_c: Vec<i64> = ids(&info["candidate_atlets_aka"]);
    let ao_c: Vec<i64> = ids(&info["candidate_atlets_ao"]);
    assert!(aka_c.len() >= 3 && ao_c.len() >= 3, "each team offers its members: aka {aka_c:?} ao {ao_c:?}");

    // opening the match again must not create a second set of bouts
    let again = s.ok("get_team_match_info", json!({ "matchId": pid })).await;
    assert_eq!(again["bouts"].as_array().unwrap().len(), 5, "re-opening a team match duplicated its bouts");

    // lineup: three bouts with members, one with a custom (typed) name
    for (i, bt) in bouts.iter().take(3).enumerate() {
        s.ok("assign_bout_athletes", json!({ "input": { "bout_id": bt["bout_id"], "aka_atlet_id": aka_c[i], "ao_atlet_id": ao_c[i] } })).await;
    }
    let entries_before: i64 = s.ok("get_drawing_eligible_categories", json!({ "eventId": PORPROV })).await
        .as_array().unwrap().iter().find(|c| c["id"].as_i64() == Some(cat)).unwrap()["athlete_count"].as_i64().unwrap();
    s.ok("assign_bout_athletes", json!({ "input": { "bout_id": bouts[3]["bout_id"], "aka_custom_name": "Pengganti Darurat", "ao_atlet_id": ao_c[0] } })).await;
    let cats = s.ok("get_drawing_eligible_categories", json!({ "eventId": PORPROV })).await;
    let c = cats.as_array().unwrap().iter().find(|c| c["id"].as_i64() == Some(cat)).unwrap().clone();
    assert_eq!(c["athlete_count"].as_i64(), Some(entries_before), "a typed substitute must not become a new team entry: {c}");
    assert_eq!(c["athletes_not_in_bagan"].as_i64(), Some(0), "a typed substitute must not show as 'not in bagan': {c}");

    // bouts: AKA wins 2, AO wins 1 -> AKA team wins and advances
    for (bt, w) in bouts.iter().take(3).zip(["1", "1", "2"]) {
        let (code, body) = s.cmd("save_match_result", json!({ "input": {
            "match_id": bt["bout_id"], "bagan_id": bid, "score1": if w == "1" { "3" } else { "0" }, "score2": if w == "2" { "2" } else { "1" },
            "pemenang": w, "vr1": false, "vr2": false, "hantei": false, "selesai": true }})).await;
        assert_eq!(code, 200, "bout save: {body}");
    }
    let info = s.ok("get_team_match_info", json!({ "matchId": pid })).await;
    assert_eq!((info["team_aka_score"].as_i64(), info["team_ao_score"].as_i64()), (Some(2), Some(1)));
    // 2-1 with two bouts to go is not decided yet: only with the operator's confirmation
    let (code, body) = s.cmd("finish_team_match", json!({ "parentMatchId": pid })).await;
    assert_ne!(code, 200, "undecided 2-1 refused: {body}");
    s.ok("finish_team_match", json!({ "parentMatchId": pid, "allowUnplayed": true })).await;
    let ms = details(&s, bid).await;
    let p = ms.iter().find(|m| m["id"].as_i64() == Some(pid)).unwrap();
    assert_eq!(p["pemenang"], "1");
    assert!(in_round(&ms, r1 + 1, parent["atlet1_id"].as_i64().unwrap()).is_some(), "winning team must advance");

    // a full tie is never handed to AKA silently
    let next = ms.iter().find(|m| m["round"].as_i64() == Some(r1) && playable(m) && m["id"].as_i64() != Some(pid)).cloned().expect("second team bout");
    let nid = next["id"].as_i64().unwrap();
    let nb = s.ok("get_team_match_info", json!({ "matchId": nid })).await["bouts"].as_array().unwrap().clone();
    for (bt, w) in nb.iter().take(2).zip(["1", "2"]) {
        s.cmd("save_match_result", json!({ "input": { "match_id": bt["bout_id"], "bagan_id": bid, "score1": "1", "score2": "1",
            "pemenang": w, "vr1": false, "vr2": false, "hantei": false, "selesai": true }})).await;
    }
    let (code, body) = s.cmd("finish_team_match", json!({ "parentMatchId": nid })).await;
    assert_ne!(code, 200, "1-1 with equal points must ask for a deciding bout: {body}");
    let extra = s.ok("add_team_bout", json!({ "parentMatchId": nid })).await;
    assert!(extra["bout_id"].as_i64().is_some(), "deciding bout can be added");
    s.ok("finish_team_match", json!({ "parentMatchId": nid, "winnerOverride": "2", "allowUnplayed": true })).await;
}

// ---- referee panel & chief referee approval -----------------------------------------

#[tokio::test]
async fn qa_porprov_bout_panel_approval_flow() {
    let Some(s) = server_on_real_copy().await else { return };
    draw_remaining(&s, PORPROV).await;
    let pool = s.pool().await;
    let wasits: Vec<i64> = sqlx::query_scalar("SELECT id FROM backend_wasit WHERE event_id = ? ORDER BY id LIMIT 6")
        .bind(PORPROV).fetch_all(&pool).await.unwrap();
    assert!(wasits.len() >= 6, "PORPROV has referees");
    let b = bagans(&s, PORPROV).await.into_iter().find(|b| b["nama_bagan"].as_str() == Some("KUMITE -75 KG PUTRA")).unwrap();
    let ms = details(&s, b["id"].as_i64().unwrap()).await;
    let m = ms.iter().find(|m| playable(m)).cloned().unwrap();
    let mid = m["id"].as_i64().unwrap();
    let seats = json!([
        { "posisi": "referee", "wasit_id": wasits[0] }, { "posisi": "judge_1", "wasit_id": wasits[1] },
        { "posisi": "judge_2", "wasit_id": wasits[2] }, { "posisi": "judge_3", "wasit_id": wasits[3] },
        { "posisi": "judge_4", "wasit_id": wasits[4] },
    ]);

    s.ok("set_event_referee_settings", json!({ "eventId": PORPROV, "requireChiefApproval": true })).await;

    // a draft (not submitted) bout cannot be sent for approval
    let st = s.ok("request_bout_approval", json!({ "matchId": mid, "tatamiNumber": 1 })).await;
    assert_eq!(st["required"], true);
    assert_ne!(st["status"], "pending", "an unsubmitted panel must not reach the chief referee: {st}");

    // two tablets: the second save with the old version is refused
    let rev0 = s.ok("get_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1 })).await["rev"].as_i64();
    s.ok("save_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1, "seats": seats, "expectedRev": rev0 })).await;
    let (code, body) = s.cmd("save_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1, "seats": seats, "expectedRev": rev0 })).await;
    assert_ne!(code, 200, "stale panel save from a second tablet must be refused: {body}");

    // submit -> request -> pending -> reject (back to draft with the note)
    let rev = s.ok("get_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1 })).await["rev"].as_i64();
    s.ok("submit_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1, "seats": seats, "expectedRev": rev })).await;
    let st = s.ok("request_bout_approval", json!({ "matchId": mid, "tatamiNumber": 1 })).await;
    assert_eq!(st["status"], "pending");
    let queue = s.ok("get_approval_queue", json!({ "eventId": PORPROV })).await.to_string();
    assert!(queue.contains(&format!("{mid}")), "pending bout must be in the chief referee queue");
    s.ok("decide_bout_approval", json!({ "matchId": mid, "approve": false, "note": "Juri 2 satu daerah dengan AKA" })).await;
    let st = s.ok("request_bout_approval", json!({ "matchId": mid, "tatamiNumber": 1 })).await;
    assert_eq!(st["status"], "draft");
    assert_eq!(st["reject_note"], "Juri 2 satu daerah dengan AKA");

    // deciding again on a bout that is no longer pending is refused
    let (code, _) = s.cmd("decide_bout_approval", json!({ "matchId": mid, "approve": true })).await;
    assert_ne!(code, 200, "approve of a non-pending bout must be refused");

    // resubmit -> approve
    let rev = s.ok("get_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1 })).await["rev"].as_i64();
    s.ok("submit_bout_panel", json!({ "matchId": mid, "tatamiNumber": 1, "seats": seats, "expectedRev": rev })).await;
    s.ok("request_bout_approval", json!({ "matchId": mid, "tatamiNumber": 1 })).await;
    s.ok("decide_bout_approval", json!({ "matchId": mid, "approve": true })).await;
    let st = s.ok("request_bout_approval", json!({ "matchId": mid, "tatamiNumber": 1 })).await;
    assert_eq!(st["status"], "approved");

    // the approved officials are busy for other tatami while the bout is unfinished
    let busy = s.ok("get_referee_busy", json!({ "eventId": PORPROV })).await.to_string();
    assert!(busy.contains(&format!("{}", wasits[0])), "referee of an approved, unfinished bout must show busy: {busy:.300}");
}

// ---- results, booklet, Excel -------------------------------------------------------

#[tokio::test]
async fn qa_porprov_reports_after_full_tournament() {
    let Some(s) = server_on_real_copy().await else { return };
    draw_remaining(&s, PORPROV).await;
    assert!(play_all(&s, PORPROV).await.is_empty());
    let all = bagans(&s, PORPROV).await;
    let pool = s.pool().await;
    let name_of = |id: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT nama_atlet FROM backend_atlet WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap()
        }
    };

    // booklet: every category, same totals as the medal summary, all bouts finished
    let book = s.ok("get_results_booklet_data", json!({ "eventId": PORPROV })).await;
    let summary = s.ok("get_summary_juara", json!({ "eventId": PORPROV })).await;
    for k in ["total_gold", "total_silver", "total_bronze"] {
        assert_eq!(book[k], summary[k], "booklet {k} differs from medal summary");
    }
    let non_rep_count = all
        .iter()
        .filter(|b| {
            let n = b["nama_bagan"].as_str().unwrap_or("").to_uppercase();
            !n.contains("REFERCHANGE") && !n.contains("REPECHAGE")
        })
        .count();
    assert_eq!(
        book["category_winners"].as_array().unwrap().len(),
        non_rep_count,
        "booklet lists every non-referchange category"
    );
    let ba = &book["berita_acara"];
    assert_eq!(ba["total_partai"], ba["partai_selesai"], "berita acara: all bouts finished: {ba}");
    assert_eq!(ba["total_kontingen"].as_i64(), Some(10), "10 kab/kota");

    // Excel: opens, and lists every gold medallist
    let r = s.http.get(format!("{}/api/export-excel/{PORPROV}", s.base)).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let bytes = r.bytes().await.unwrap().to_vec();
    use calamine::Reader;
    let mut wb: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).expect("valid xlsx");
    let sheets = wb.sheet_names().to_owned();
    assert!(sheets.len() >= 2, "multi-sheet workbook: {sheets:?}");
    let mut text = String::new();
    for sh in &sheets {
        if let Ok(range) = wb.worksheet_range(sh) {
            for row in range.rows() {
                for c in row {
                    text.push_str(&c.to_string());
                    text.push('|');
                }
            }
        }
    }
    let text = text.to_uppercase();
    for b in all.iter().filter(|b| !is_referchange(b)) {
        let gold = name_of(b["juara_1_id"].as_i64().unwrap()).await.to_uppercase();
        assert!(text.contains(&gold), "Excel misses gold medallist {gold} of {}", b["nama_bagan"]);
    }

    // marshalling and per-tatami views still load after the event is done
    s.ok("get_marshalling_overview", json!({ "eventId": PORPROV })).await;
    s.ok("get_summary_bagan", json!({ "eventId": PORPROV })).await;
}

/// Manual / browser QA: the real router + the built frontend (`npm run build`) on
/// http://127.0.0.1:8010 (QA_PORT to change), backed by a fresh copy of the tournament
/// database. Never touches the real database.
///   cargo test --lib qa_serve_for_manual_testing -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn qa_serve_for_manual_testing() {
    let port = std::env::var("QA_PORT").unwrap_or_else(|_| "8010".into());
    let Some(s) = crate::test_support::server_on_real_copy_at(&format!("127.0.0.1:{port}")).await else { return };
    // logos and photos, copied next to the DB copy (read only from the real folder)
    fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
        let _ = std::fs::create_dir_all(to);
        for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
            let target = to.join(e.file_name());
            if e.path().is_dir() {
                copy_dir(&e.path(), &target);
            } else {
                let _ = std::fs::copy(e.path(), target);
            }
        }
    }
    copy_dir(std::path::Path::new("../tournament_data/media"), &s.dir.join("media"));
    eprintln!("QA server on {} (DB copy). Ctrl+C to stop.", s.base);
    tokio::time::sleep(std::time::Duration::from_secs(4 * 3600)).await;
}

#[tokio::test]
async fn qa_tatami_numbers_are_unique_per_event() {
    let Some(s) = server_on_real_copy().await else { return };
    // the real event may already have tatami: work above the highest number
    let a = free_tatami_number(&s, PORPROV).await;
    let (b, c) = (a + 1, a + 2);
    let t1 = s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": a })).await;
    let t2 = s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": b })).await;
    let (code, body) = s.cmd("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": a })).await;
    assert_ne!(code, 200, "a second tatami {a} in the same event must be refused: {body}");
    let (code, _) = s.cmd("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": 0 })).await;
    assert_ne!(code, 200, "tatami 0 must be refused");
    let (code, body) = s.cmd("update_tatami_number", json!({ "tatamiId": t2["id"], "newNumber": a })).await;
    assert_ne!(code, 200, "renumbering onto a taken number must be refused: {body}");
    s.ok("update_tatami_number", json!({ "tatamiId": t2["id"], "newNumber": c })).await;
    s.ok("update_tatami_number", json!({ "tatamiId": t1["id"], "newNumber": a })).await; // unchanged number is fine
    // other events may reuse the number
    let other = free_tatami_number(&s, 16).await.max(free_tatami_number(&s, PORPROV).await);
    s.ok("create_tatami", json!({ "eventId": 16, "tatamiNumber": other })).await;
    s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": other })).await;
}

/// Lowest tatami number above every tatami the event already has.
async fn free_tatami_number(s: &TestServer, event_id: i64) -> i64 {
    let (max,): (Option<i64>,) = sqlx::query_as("SELECT MAX(tatami_number) FROM backend_tatami WHERE event_id = ?")
        .bind(event_id)
        .fetch_one(&s.pool().await)
        .await
        .unwrap();
    max.unwrap_or(0) + 1
}

/// A tablet that connects before the control panel broadcasts (or after a host restart)
/// gets the live state built from the DB: a kata bout must say kata even before the LO
/// has chosen the kata names.
#[tokio::test]
async fn qa_live_state_from_db_knows_kata_before_kata_names() {
    let Some(s) = server_on_real_copy().await else { return };
    draw_remaining(&s, PORPROV).await;
    let t = free_tatami_number(&s, PORPROV).await;
    s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": t })).await;
    s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": t + 1 })).await;
    for (bagan, tatami, want) in [("KATA PERORANGAN PUTRI", t, true), ("KUMITE -61 KG PUTRI", t + 1, false)] {
        let b = bagans(&s, PORPROV).await.into_iter().find(|b| b["nama_bagan"].as_str() == Some(bagan)).unwrap();
        let m = details(&s, b["id"].as_i64().unwrap()).await.into_iter().find(|m| playable(m)).unwrap();
        assert!(m["kata1"].is_null(), "precondition: no kata chosen yet");
        s.ok("notify_match_running", json!({ "matchId": m["id"], "tatami": tatami })).await;
        let mut w = ws(&s, "jury-panel", tatami).await;
        send(&mut w, json!({ "type": "request_tatami_state", "tatami": tatami })).await;
        let st = recv_type(&mut w, "tatami_live_state", 2000).await.expect("live state");
        assert_eq!(st["payload"]["isKata"], want, "{bagan}: {st}");
        assert_eq!(st["payload"]["category"], bagan);
    }
}

/// The roster counts entries: for a team category that is the teams, not every member row.
#[tokio::test]
async fn qa_timetable_counts_teams_not_members() {
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.pool();
    let teams: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT nomor_tanding_id, COUNT(*) FROM backend_atlet WHERE event_id = ? AND nomor_tanding_id IS NOT NULL
           AND (additional_code IS NULL OR additional_code NOT LIKE 'MEMBER_%') GROUP BY nomor_tanding_id",
    )
    .bind(PORPROV)
    .fetch_all(&pool)
    .await
    .unwrap();
    let teams: HashMap<i64, i64> = teams.into_iter().collect();
    let data = t.db.get_timetable_editor_data(PORPROV).await.expect("timetable");
    let mut checked_team_cat = false;
    for c in &data.categories {
        let want = teams.get(&c.id).copied().unwrap_or(0);
        assert_eq!(c.atlet_count, want, "{}: roster count must exclude MEMBER_ rows", c.nama);
        if c.nama.to_uppercase().contains("BEREGU") && want > 0 {
            checked_team_cat = true;
            assert_eq!(c.matches, want - 1, "{}: matches follow the team count", c.nama);
        }
    }
    assert!(checked_team_cat, "PORPROV must have a team category to check");
    for day in &data.days {
        for row in &day.rows {
            for cell in &row.cells {
                if let Some(id) = cell.nomor_tanding_id {
                    if !cell.is_festival {
                        assert_eq!(cell.atlet_count, teams.get(&id).copied().unwrap_or(0), "cell {:?}", cell.nomor_tanding_nama);
                    }
                }
            }
        }
    }
}

// ---- one category on two tatamis (pool atas / pool bawah / final) -------------------

#[test]
fn split_part_math() {
    use crate::db::{count_bouts_in_part, is_pool_split, missing_split_parts, pick_part_bagans, split_part_share};
    // 9 entries, 8 bouts, 40 minutes: halves 5 + 4, bouts 4 + 3 + final 1
    assert_eq!(split_part_share(9, 8, 40, "top"), (5, 4, 20));
    assert_eq!(split_part_share(9, 8, 40, "bottom"), (4, 3, 15));
    assert_eq!(split_part_share(9, 8, 40, "final"), (2, 1, 5));
    assert_eq!(split_part_share(9, 8, 40, "top_final"), (5, 5, 25));
    assert_eq!(split_part_share(9, 8, 40, "nonsense"), (9, 8, 40));

    assert!(missing_split_parts(&[]).is_empty(), "not scheduled at all is not 'missing parts'");
    assert!(missing_split_parts(&[None]).is_empty());
    assert_eq!(missing_split_parts(&[Some("top"), Some("bottom")]), vec!["final"]);
    assert!(missing_split_parts(&[Some("top_final"), Some("bottom")]).is_empty());
    assert_eq!(missing_split_parts(&[Some("bottom_final")]), vec!["top"]);

    // 16-slot quadrant bracket: rounds of 8, 4, 2, 1 (+ a round-5 bout)
    let mut bouts = vec![];
    for (r, n) in [(1, 8), (2, 4), (3, 2), (4, 1), (5, 1)] {
        for u in 1..=n {
            bouts.push((r, u));
        }
    }
    let (t, b, f) = (count_bouts_in_part(&bouts, "top"), count_bouts_in_part(&bouts, "bottom"), count_bouts_in_part(&bouts, "final"));
    assert_eq!((t, b, f), (7, 7, 2));
    assert_eq!(count_bouts_in_part(&bouts, "bottom_final"), 9);

    // Pool A/B + Final (+ repechage): each part prints its own bagans
    let pooled = vec![
        (10, "X - Final".to_string(), 0),
        (11, "X - Pool A".to_string(), 2),
        (12, "X - Pool B".to_string(), 2),
        (13, "X - REPECHAGE".to_string(), 0),
    ];
    assert!(is_pool_split(&pooled));
    assert_eq!(pick_part_bagans(&pooled, Some("top")), vec![11]);
    assert_eq!(pick_part_bagans(&pooled, Some("bottom_final")), vec![12, 10, 13]);
    assert_eq!(pick_part_bagans(&pooled, None), vec![10, 11, 12, 13]);
    // one bracket (a repechage bagan may also have pool 0): both halves print that bracket
    let single = vec![(20, "Y".to_string(), 1), (21, "Y - REPECHAGE".to_string(), 0)];
    assert!(!is_pool_split(&single));
    assert_eq!(pick_part_bagans(&single, Some("top")), vec![20]);
    assert_eq!(pick_part_bagans(&single, Some("final")), vec![20, 21]);
}

#[tokio::test]
async fn qa_split_category_over_two_tatamis() {
    use crate::models::{SaveTimetableCellInput, SaveTimetableDayInput, SaveTimetablePayload, SaveTimetableRowInput};
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let pool = t.pool();
    // a drawn single-bracket category with enough entries
    let (nt, name, bagan): (i64, String, i64) = sqlx::query_as(
        "SELECT n.id, n.nama_nomor_tanding, b.id FROM backend_nomortanding n JOIN backend_bagan b ON b.nomor_tanding_id = n.id
          WHERE n.event_id = ? AND n.nama_nomor_tanding = 'KATA PERORANGAN PUTRA' LIMIT 1",
    )
    .bind(PORPROV)
    .fetch_one(&pool)
    .await
    .expect("PORPROV kata perorangan putra is drawn");
    let mut tatamis: Vec<(i64,)> = sqlx::query_as("SELECT id FROM backend_tatami WHERE event_id = ? ORDER BY tatami_number").bind(PORPROV).fetch_all(&pool).await.unwrap();
    while tatamis.len() < 2 {
        let n = 100 + tatamis.len() as i32;
        tatamis.push((t.db.create_tatami(PORPROV, n).await.unwrap().id,));
    }
    let (t1, t2) = (tatamis[0].0, tatamis[1].0);
    let day = t.db.add_timetable_day(PORPROV).await.unwrap().id;
    // the real timetable may already schedule it (whole) on another day: start from none
    sqlx::query("DELETE FROM backend_timetablecell WHERE nomor_tanding_id = ?").bind(nt).execute(&pool).await.unwrap();

    let cell = |tatami: i64, part: Option<&str>| SaveTimetableCellInput {
        tatami_id: tatami,
        nomor_tanding_id: Some(nt),
        custom_text: String::new(),
        part: part.map(str::to_string),
    };
    let row = |cells: Vec<SaveTimetableCellInput>| SaveTimetableRowInput {
        id: None,
        order: 0,
        row_type: "slot".into(),
        time_label: String::new(),
        label_text: String::new(),
        cells,
    };
    let save = |rows: Vec<SaveTimetableRowInput>| SaveTimetablePayload { days: vec![SaveTimetableDayInput { day_id: day, tanggal: None, rows }] };

    // session 1: pool atas on T1, pool bawah on T2; session 2: final on T1
    t.db.save_timetable_data(PORPROV, save(vec![row(vec![cell(t1, Some("top")), cell(t2, Some("bottom"))]), row(vec![cell(t1, Some("final"))])]))
        .await
        .unwrap();

    let data = t.db.get_timetable_editor_data(PORPROV).await.unwrap();
    let whole = data.categories.iter().find(|c| c.id == nt).unwrap().clone();
    let d = data.days.iter().find(|d| d.id == day).unwrap();
    let s1 = &d.rows[0];
    assert!(s1.conflicts.is_empty(), "two halves of one category are not an athlete clash: {:?}", s1.conflicts);
    let top = s1.cells.iter().find(|c| c.tatami_id == t1).unwrap();
    let bottom = s1.cells.iter().find(|c| c.tatami_id == t2).unwrap();
    let fin = d.rows[1].cells.iter().find(|c| c.tatami_id == t1).unwrap();
    assert_eq!((top.part.as_deref(), bottom.part.as_deref(), fin.part.as_deref()), (Some("top"), Some("bottom"), Some("final")));
    assert_eq!(top.atlet_count + bottom.atlet_count, whole.atlet_count, "halves share the entries");
    assert_eq!(top.matches + bottom.matches + fin.matches, whole.matches, "parts share the bouts");
    assert!(top.est_duration_minutes < whole.est_duration_minutes);

    // Buku Tatami: T1 prints the pool atas and the final, T2 the pool bawah, each of this bracket
    let b1 = t.db.get_tatami_booklet_data(PORPROV, day, t1).await.unwrap();
    let b2 = t.db.get_tatami_booklet_data(PORPROV, day, t2).await.unwrap();
    let names1: Vec<&str> = b1.ordered_categories.iter().map(|c| c.category_name.as_str()).collect();
    assert_eq!(names1, vec![format!("{name} (POOL ATAS)"), format!("{name} (FINAL)")]);
    assert_eq!(b2.ordered_categories[0].category_name, format!("{name} (POOL BAWAH)"));
    for c in b1.ordered_categories.iter().chain(&b2.ordered_categories) {
        assert_eq!(c.bagan_id, Some(bagan));
    }
    let total = b1.ordered_categories[0].matches.len() as i64;
    let counted: i64 = b1.ordered_categories.iter().chain(&b2.ordered_categories).map(|c| c.matches_count).sum();
    assert_eq!(counted, total, "every bout of the bracket is on exactly one tatami");
    assert!(!b1.unscheduled_list.iter().any(|u| u.starts_with(&name)), "{:?}", b1.unscheduled_list);

    // final not placed yet: it is listed as unscheduled
    t.db.save_timetable_data(PORPROV, save(vec![row(vec![cell(t1, Some("top")), cell(t2, Some("bottom"))])])).await.unwrap();
    let b1 = t.db.get_tatami_booklet_data(PORPROV, day, t1).await.unwrap();
    assert!(b1.unscheduled_list.contains(&format!("{name} (FINAL)")), "{:?}", b1.unscheduled_list);

    // a part on a cell without a category, or an unknown part, is not stored
    t.db.save_timetable_data(PORPROV, save(vec![row(vec![
        SaveTimetableCellInput { tatami_id: t1, nomor_tanding_id: None, custom_text: "ISHOMA".into(), part: Some("top".into()) },
        cell(t2, Some("middle")),
    ])]))
    .await
    .unwrap();
    let parts: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT c.part FROM backend_timetablecell c JOIN backend_timetablerow r ON r.id = c.row_id WHERE r.day_id = ?",
    )
    .bind(day)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(parts.iter().all(|p| p.is_none()), "{parts:?}");
}

/// Manual drawing: the operator's round-1 pairings are kept exactly, BYEs are advanced by
/// the bracket engine, the old bagan of the category is replaced, and an incomplete
/// placement is refused.
#[tokio::test]
async fn qa_manual_drawing_keeps_operator_placement() {
    let Some(s) = server_on_real_copy().await else { return };

    let eligible = s.ok("get_drawing_eligible_categories", json!({ "eventId": PORPROV })).await;
    let Some(cat) = eligible.as_array().unwrap().iter().find(|c| {
        let n = c["athlete_count"].as_i64().unwrap_or(0);
        (3..=16).contains(&n) && c["finished_matches"].as_i64().unwrap_or(0) == 0
    }) else {
        eprintln!("no category with 3..=16 athletes and no results; skipping");
        return;
    };
    let cat_id = cat["id"].as_i64().unwrap();

    let athletes = ids(&s.ok("get_manual_drawing_athletes", json!({ "categoryId": cat_id })).await);
    assert_eq!(athletes.len() as i64, cat["athlete_count"].as_i64().unwrap(), "pool = category athletes");

    // Incomplete placement is refused.
    let partial: Vec<Value> = athletes.iter().skip(1).enumerate()
        .map(|(i, id)| json!({ "atlet_id": id, "match_num": i / 2 + 1, "position": i % 2 + 1 }))
        .collect();
    let (code, _) = s.cmd("execute_manual_drawing_bagan", json!({ "eventId": PORPROV, "categoryId": cat_id, "slots": partial, "hasVr": false })).await;
    assert_ne!(code, 200, "a placement that leaves an athlete out must be refused");

    // A placement that can never finish is refused: for <= 8 athletes, packing them into the
    // top bouts leaves the bottom half empty, so the final would have no opponent.
    let order: Vec<i64> = athletes.iter().rev().copied().collect();
    if order.len() <= 8 {
        let packed: Vec<Value> = order.iter().enumerate()
            .map(|(i, id)| json!({ "atlet_id": id, "match_num": i / 2 + 1, "position": i % 2 + 1 }))
            .collect();
        let (code, body) = s.cmd("execute_manual_drawing_bagan", json!({ "eventId": PORPROV, "categoryId": cat_id, "slots": packed, "hasVr": false })).await;
        assert_ne!(code, 200, "an unfinishable bracket must be refused: {body}");
    }

    // Spread the athletes over the bracket (bit-reversed slot order, like seeding), in
    // reverse name order so it is clearly the operator's placement and not a random draw.
    const SPREAD: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
    let mut by_slot: Vec<Option<i64>> = vec![None; 16];
    for (k, id) in order.iter().enumerate() {
        by_slot[SPREAD[k]] = Some(*id);
    }
    let slots: Vec<Value> = by_slot.iter().enumerate()
        .filter_map(|(i, id)| id.map(|id| json!({ "atlet_id": id, "match_num": i / 2 + 1, "position": i % 2 + 1 })))
        .collect();
    s.ok("execute_manual_drawing_bagan", json!({ "eventId": PORPROV, "categoryId": cat_id, "slots": slots, "hasVr": false })).await;

    let cat_bagans: Vec<Value> = bagans(&s, PORPROV).await.into_iter()
        .filter(|b| b["nomor_tanding_id"].as_i64() == Some(cat_id))
        .collect();
    assert_eq!(cat_bagans.len(), 1, "old bagans of the category are replaced by one");
    let rows = details(&s, cat_bagans[0]["id"].as_i64().unwrap()).await;
    assert_eq!(rows.len(), 15, "8 + 4 + 2 + final (no unused round-5 bronze row)");

    for j in 0..8 {
        if let (Some(a), Some(b)) = (by_slot[2 * j], by_slot[2 * j + 1]) {
            let r1 = rows.iter().find(|m| m["round"].as_i64() == Some(1) && m["urutan"].as_i64() == Some(j as i64 + 1)).unwrap();
            assert_eq!((r1["atlet1_id"].as_i64(), r1["atlet2_id"].as_i64()), (Some(a), Some(b)), "partai {} as placed", j + 1);
        }
    }
    for id in &order {
        let n = rows.iter().filter(|m| m["atlet1_id"].as_i64() == Some(*id) || m["atlet2_id"].as_i64() == Some(*id)).count();
        assert_eq!(n, 1, "athlete {id} appears once (BYE advanced, not duplicated)");
    }

    // The manual bagan can be played to the end and gets a champion.
    let bagan_id = cat_bagans[0]["id"].as_i64().unwrap();
    for _ in 0..6 {
        let open: Vec<Value> = details(&s, bagan_id).await.into_iter().filter(playable).collect();
        if open.is_empty() {
            break;
        }
        for m in &open {
            let (code, body) = play(&s, &cat_bagans[0], m).await;
            assert_eq!(code, 200, "play bout {}: {body}", m["id"]);
        }
    }
    let after = bagans(&s, PORPROV).await.into_iter().find(|b| b["id"].as_i64() == Some(bagan_id)).unwrap();
    assert!(after["juara_1_id"].as_i64().is_some(), "manual bagan finished without a juara 1");
}

/// Buku hasil: a referchange bracket is printed right after its own category's bracket,
/// not at the end (it has no kode, so the medal summary sorts it last or leaves it out).
#[tokio::test]
async fn qa_booklet_puts_referchange_after_its_category() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let summary = s.ok("get_summary_bagan", json!({ "eventId": PORPROV })).await;
    let main_ids: Vec<i64> = summary["bagans"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| !b["nama_bagan"].as_str().unwrap_or("").to_uppercase().contains("REFERCHANGE"))
        .filter_map(|b| b["id"].as_i64())
        .collect();
    assert!(main_ids.len() >= 2, "the real event needs at least two brackets");
    let first = main_ids[0];
    let (nt, name): (Option<i64>, Option<String>) =
        sqlx::query_as("SELECT nomor_tanding_id, nama_bagan FROM backend_bagan WHERE id = ?")
            .bind(first)
            .fetch_one(&pool)
            .await
            .unwrap();
    let Some(nt) = nt else { return };
    // the category may already have one: the order must hold either way
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM backend_bagan WHERE nomor_tanding_id = ? AND UPPER(nama_bagan) LIKE '%REFERCHANGE%' ORDER BY id LIMIT 1",
    )
    .bind(nt)
    .fetch_optional(&pool)
    .await
    .unwrap();
    let rep_id = match existing {
        Some(id) => id,
        None => sqlx::query_scalar(
            "INSERT INTO backend_bagan (event_id, nama_bagan, nomor_tanding_id, round_robin, pool, is_bob, has_vr)
             VALUES (?, ?, ?, 0, 3, 0, 0) RETURNING id",
        )
        .bind(PORPROV)
        .bind(format!("{} - REFERCHANGE", name.unwrap_or_default()))
        .bind(nt)
        .fetch_one(&pool)
        .await
        .unwrap(),
    };

    let items: Vec<crate::models::SummaryBaganItem> = serde_json::from_value(summary["bagans"].clone()).unwrap();
    let ordered = {
        let db = s.state.db_snapshot().await;
        db.booklet_bracket_order(PORPROV, &items).await
    };
    let pos = |id: i64| ordered.iter().position(|b| b.id == id);
    let main_pos = pos(first).expect("main bracket in the booklet");
    assert_eq!(pos(rep_id), Some(main_pos + 1), "referchange must follow its own category");
    assert_eq!(ordered.iter().filter(|b| b.id == rep_id).count(), 1, "referchange printed once");
}

/// Stopping a tatami (Tatami channel) clears its running match; a closing control panel
/// only clears the match it was running, not one another window opened since.
#[tokio::test]
async fn qa_clear_tatami_running_match() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let tatami = free_tatami_number(&s, PORPROV).await;
    s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": tatami })).await;
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT d.id FROM backend_detailbagan d JOIN backend_bagan b ON d.bagan_id = b.id
         WHERE b.event_id = ? AND d.selesai = 0 ORDER BY d.id LIMIT 2",
    )
    .bind(PORPROV)
    .fetch_all(&pool)
    .await
    .unwrap();
    if ids.len() < 2 {
        return;
    }
    let running = || async {
        let v: Option<i64> = sqlx::query_scalar("SELECT detail_bagan_id FROM backend_tatami WHERE event_id = ? AND tatami_number = ?")
            .bind(PORPROV)
            .bind(tatami)
            .fetch_one(&s.pool().await)
            .await
            .unwrap();
        v
    };

    s.ok("notify_match_running", json!({ "matchId": ids[0], "tatami": tatami })).await;
    assert_eq!(running().await, Some(ids[0]));
    // a panel that ran another match leaves this one alone
    s.ok("clear_tatami_running", json!({ "tatami": tatami, "matchId": ids[1] })).await;
    assert_eq!(running().await, Some(ids[0]));
    // the panel of the running match clears it
    s.ok("clear_tatami_running", json!({ "tatami": tatami, "matchId": ids[0] })).await;
    assert_eq!(running().await, None);
    // stop from the Tatami channel clears whatever runs
    s.ok("notify_match_running", json!({ "matchId": ids[1], "tatami": tatami })).await;
    s.ok("clear_tatami_running", json!({ "tatami": tatami, "eventId": PORPROV })).await;
    assert_eq!(running().await, None);
    let tatamis = s.ok("get_tatamis", json!({ "eventId": PORPROV })).await;
    let row = tatamis.as_array().unwrap().iter().find(|t| t["tatami_number"].as_i64() == Some(tatami)).unwrap().clone();
    assert!(row["detail_bagan_id"].is_null());
}

/// Buku hasil / Roster Bagan: brackets come in roster order (Day 1 Tatami 1, Day 1 Tatami 2,
/// ..., Day 2), and a referchange never comes before its category's main bracket.
#[tokio::test]
async fn qa_bracket_groups_follow_the_roster() {
    let Some(s) = server_on_real_copy().await else { return };
    let groups = s.ok("get_bracket_groups", json!({ "eventId": PORPROV })).await;
    let groups = groups.as_array().cloned().unwrap_or_default();
    let keys: Vec<(i64, i64)> = groups
        .iter()
        .map(|g| (g["day_order"].as_i64().unwrap(), g["tatami_number"].as_i64().unwrap()))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "groups must run day by day, tatami by tatami");
    sorted.dedup();
    assert_eq!(keys.len(), sorted.len(), "one group per day and tatami");

    let pool = s.pool().await;
    for g in &groups {
        let ids: Vec<i64> = g["bagan_ids"].as_array().unwrap().iter().filter_map(|v| v.as_i64()).collect();
        for (pos, id) in ids.iter().enumerate() {
            let (name, nt): (Option<String>, Option<i64>) =
                sqlx::query_as("SELECT nama_bagan, nomor_tanding_id FROM backend_bagan WHERE id = ?")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            if !name.unwrap_or_default().to_uppercase().contains("REFERCHANGE") {
                continue;
            }
            for later in &ids[pos + 1..] {
                let (later_name, later_nt): (Option<String>, Option<i64>) =
                    sqlx::query_as("SELECT nama_bagan, nomor_tanding_id FROM backend_bagan WHERE id = ?")
                        .bind(later)
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                assert!(
                    later_nt != nt || later_name.unwrap_or_default().to_uppercase().contains("REFERCHANGE"),
                    "referchange {id} printed before its own main bracket {later}"
                );
            }
        }
    }
}

// ---- categories split into pools ----------------------------------------------------

/// Adds `n` entries to a new tournament category of `event` (spread over 12 new contingents).
pub(crate) async fn make_category(s: &TestServer, event: i64, name: &str, n: usize) -> i64 {
    let cat = s.ok("create_category", json!({ "input": { "event_id": event, "nama_nomor_tanding": name, "is_bob": false, "has_vr": false } })).await;
    let cat_id = cat["id"].as_i64().expect("category id");
    add_entries(s, event, cat_id, name, 0, n).await;
    cat_id
}

async fn add_entries(s: &TestServer, event: i64, cat_id: i64, name: &str, from: usize, n: usize) {
    let mut contingents = Vec::new();
    for u in 0..12 {
        let c = s.ok("create_contingent", json!({ "eventId": event, "namaUtusan": format!("{name} K{from}-{u}") })).await;
        contingents.push(c["id"].as_i64().unwrap());
    }
    for i in from..from + n {
        s.ok("create_athlete", json!({ "input": {
            "event_id": event, "nama_atlet": format!("{name} ATLET {i:03}"), "is_priority": false,
            "utusan_id": contingents[i % 12], "nomor_tanding_id": cat_id,
        } })).await;
    }
}

pub(crate) async fn category_bagans(s: &TestServer, event: i64, cat_id: i64) -> Vec<Value> {
    bagans(s, event).await.into_iter().filter(|b| b["nomor_tanding_id"].as_i64() == Some(cat_id)).collect()
}

/// Plays every bout of one category (Aka always wins) until nothing is left to play.
pub(crate) async fn play_category(s: &TestServer, event: i64, cat_id: i64) {
    for _ in 0..12 {
        let mut progressed = false;
        for b in category_bagans(s, event, cat_id).await {
            for m in details(s, b["id"].as_i64().unwrap()).await.iter().filter(|m| playable(m)) {
                let (code, body) = play(s, &b, m).await;
                assert_eq!(code, 200, "{} r{}: {body}", b["nama_bagan"], m["round"]);
                progressed = true;
            }
        }
        if !progressed {
            return;
        }
    }
}

pub(crate) fn bout(ms: &[Value], round: i64, urutan: i64) -> Value {
    ms.iter().find(|m| m["round"].as_i64() == Some(round) && m["urutan"].as_i64() == Some(urutan)).cloned().expect("bout")
}

pub(crate) fn winner_loser(m: &Value) -> (i64, i64) {
    let (a1, a2) = (m["atlet1_id"].as_i64().unwrap(), m["atlet2_id"].as_i64().unwrap());
    if m["pemenang"].as_str() == Some("1") { (a1, a2) } else { (a2, a1) }
}

pub(crate) fn pool_named<'a>(bs: &'a [Value], suffix: &str) -> &'a Value {
    bs.iter().find(|b| b["nama_bagan"].as_str().unwrap_or("").ends_with(suffix)).unwrap_or_else(|| panic!("no bagan {suffix}"))
}

/// 33–64 entries: four pools whose winners play semifinals (A vs B, C vs D) in the Final
/// bagan; its semifinal losers are the bronzes, and the web is told the same placement.
#[tokio::test]
async fn qa_four_pool_category_plays_semifinals_in_final_bagan() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 1 WHERE id = ?").bind(PORPROV).execute(&pool).await.unwrap();

    let cat = make_category(&s, PORPROV, "QA EMPAT POOL", 40).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bs = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(bs.len(), 5, "final + 4 pools");
    let final_b = bs.iter().find(|b| b["pool"].as_i64() == Some(0)).expect("final bagan").clone();
    let final_id = final_b["id"].as_i64().unwrap();

    play_category(&s, PORPROV, cat).await;

    let mut pool_winners = Vec::new();
    let mut pool_losers = Vec::new();
    for suffix in ["Pool A", "Pool B", "Pool C", "Pool D"] {
        let p = pool_named(&bs, suffix);
        let r4 = bout(&details(&s, p["id"].as_i64().unwrap()).await, 4, 1);
        assert_eq!(r4["selesai"].as_bool(), Some(true), "{suffix} round 4 played");
        let (w, l) = winner_loser(&r4);
        pool_winners.push(w);
        pool_losers.push((l, r4["id"].as_i64().unwrap(), p["id"].as_i64().unwrap()));
    }
    let fm = details(&s, final_id).await;
    let (semi1, semi2, fin) = (bout(&fm, 3, 1), bout(&fm, 3, 2), bout(&fm, 4, 1));
    assert_eq!((semi1["atlet1_id"].as_i64(), semi1["atlet2_id"].as_i64()), (Some(pool_winners[0]), Some(pool_winners[1])), "semi 1 = A vs B");
    assert_eq!((semi2["atlet1_id"].as_i64(), semi2["atlet2_id"].as_i64()), (Some(pool_winners[2]), Some(pool_winners[3])), "semi 2 = C vs D");
    let (s1w, s1l) = winner_loser(&semi1);
    let (s2w, s2l) = winner_loser(&semi2);
    assert_eq!((fin["atlet1_id"].as_i64(), fin["atlet2_id"].as_i64()), (Some(s1w), Some(s2w)), "final = semi winners");
    let (j1, j2) = winner_loser(&fin);

    let podium: (Option<i64>, Option<i64>, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT juara_1_id, juara_2_id, juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
            .bind(final_id).fetch_one(&pool).await.unwrap();
    assert_eq!(podium, (Some(j1), Some(j2), Some(s1l), Some(s2l)), "final bagan podium");
    for (l, _, _) in &pool_losers {
        assert!(![j1, j2, s1l, s2l].contains(l), "quarterfinal loser {l} must not be on the podium");
    }
    // live sync: each pool winner is sent to the right semifinal slot of the Final bagan
    let code: String = sqlx::query_scalar("SELECT COALESCE(kode_event, 'EV' || id) FROM backend_event WHERE id = ?")
        .bind(PORPROV).fetch_one(&pool).await.unwrap();
    let rows: Vec<String> = sqlx::query_scalar("SELECT payload FROM backend_syncqueue WHERE endpoint = 'api/result/' AND event_id = ?")
        .bind(PORPROV).fetch_all(&pool).await.unwrap();
    let payloads: Vec<Value> = rows.iter().filter_map(|p| serde_json::from_str(p).ok()).collect();
    for (i, (_, match_id, pool_bagan)) in pool_losers.iter().enumerate() {
        let kr = format!("{code}-{pool_bagan}-{match_id}");
        let p = payloads.iter().rev().find(|p| p["kode_realtime"] == kr.as_str()).unwrap_or_else(|| panic!("no result row for {kr}"));
        let semi = if i < 2 { &semi1 } else { &semi2 };
        assert_eq!(p["next_kode_realtime"], format!("{code}-{final_id}-{}", semi["id"]).as_str(), "pool {i} next bout");
        assert_eq!(p["target_slot"], if i % 2 == 0 { "atlet1" } else { "atlet2" }, "pool {i} slot");
    }
    // only the Final bagan's final sends the podium, never a pool's round 4
    let finals: Vec<String> = sqlx::query_scalar("SELECT payload FROM backend_syncqueue WHERE endpoint = 'api/final-result/' AND event_id = ?")
        .bind(PORPROV).fetch_all(&pool).await.unwrap();
    for (_, _, pool_bagan) in &pool_losers {
        let prefix = format!("{code}-{pool_bagan}-");
        assert!(!finals.iter().any(|p| p.contains(&prefix)), "pool bagan {pool_bagan} sent a podium");
    }
    assert!(finals.iter().any(|p| p.contains(&format!("{code}-{final_id}-{}", fin["id"]))), "final sends the podium");
}

/// 17–32 entries: two pools whose winners meet in the final; the pools' losing
/// semifinalists are the bronzes (unchanged behaviour).
#[tokio::test]
async fn qa_two_pool_category_meets_in_final() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat = make_category(&s, PORPROV, "QA DUA POOL", 20).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bs = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(bs.len(), 3, "final + 2 pools");
    play_category(&s, PORPROV, cat).await;

    let mut wl = Vec::new();
    for suffix in ["Pool A", "Pool B"] {
        let p = pool_named(&bs, suffix);
        wl.push(winner_loser(&bout(&details(&s, p["id"].as_i64().unwrap()).await, 4, 1)));
    }
    let final_id = bs.iter().find(|b| b["pool"].as_i64() == Some(0)).unwrap()["id"].as_i64().unwrap();
    let fin = bout(&details(&s, final_id).await, 4, 1);
    assert_eq!((fin["atlet1_id"].as_i64(), fin["atlet2_id"].as_i64()), (Some(wl[0].0), Some(wl[1].0)), "final = A vs B");
    let (j1, j2) = winner_loser(&fin);
    let podium: (Option<i64>, Option<i64>, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT juara_1_id, juara_2_id, juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
            .bind(final_id).fetch_one(&pool).await.unwrap();
    assert_eq!(podium, (Some(j1), Some(j2), Some(wl[0].1), Some(wl[1].1)));
}

/// More than 64 entries cannot be drawn: the drawing is refused as a whole and the
/// category's existing bagans stay as they were (no athlete silently left out).
#[tokio::test]
async fn qa_drawing_refuses_more_than_64_entries() {
    let Some(s) = server_on_real_copy().await else { return };
    let cat = make_category(&s, PORPROV, "QA BESAR", 20).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let before: Vec<i64> = category_bagans(&s, PORPROV, cat).await.iter().filter_map(|b| b["id"].as_i64()).collect();

    add_entries(&s, PORPROV, cat, "QA BESAR", 20, 50).await;
    let (code, body) = s.cmd("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    assert_ne!(code, 200, "70 entries must be refused: {body}");
    assert!(body.to_string().contains("70 atlet"), "error names the category size: {body}");
    let after: Vec<i64> = category_bagans(&s, PORPROV, cat).await.iter().filter_map(|b| b["id"].as_i64()).collect();
    assert_eq!(before, after, "existing bagans untouched");
}

/// With a referchange, the main bracket's Juara 3A/3B come from the referchange only (empty
/// until it is decided), never from the semifinal losers.
#[tokio::test]
async fn qa_referchange_decides_bronze_of_main_bracket() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let rep: Option<(i64, i64)> = sqlx::query_as(
        "SELECT r.nomor_tanding_id, m.id FROM backend_bagan r JOIN backend_bagan m
           ON m.nomor_tanding_id = r.nomor_tanding_id AND m.id != r.id
          WHERE r.event_id = ? AND UPPER(r.nama_bagan) LIKE '%REFERCHANGE%'
            AND UPPER(m.nama_bagan) NOT LIKE '%REFERCHANGE%'
            AND NOT EXISTS (SELECT 1 FROM backend_detailbagan d WHERE d.bagan_id = r.id AND d.selesai = 1)
          LIMIT 1",
    )
    .bind(PORPROV)
    .fetch_optional(&pool)
    .await
    .unwrap();
    let Some((nt, main_id)) = rep else { return };
    // pretend the semifinal losers were written as bronze
    let some_athlete: i64 = sqlx::query_scalar("SELECT id FROM backend_atlet WHERE nomor_tanding_id = ? LIMIT 1")
        .bind(nt)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE backend_bagan SET juara_3a_id = ?, juara_3b_id = ? WHERE id = ?")
        .bind(some_athlete)
        .bind(some_athlete)
        .bind(main_id)
        .execute(&pool)
        .await
        .unwrap();

    s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_id })).await;

    let (rep_a, rep_b): (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT juara_3a_id, juara_3b_id FROM backend_bagan WHERE nomor_tanding_id = ? AND (UPPER(nama_bagan) LIKE '%REFERCHANGE%' OR UPPER(nama_bagan) LIKE '%REPECHAGE%')",
    )
    .bind(nt)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (main_a, main_b): (Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
            .bind(main_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((main_a, main_b), (rep_a, rep_b), "main bracket bronze must mirror the referchange");
}

/// Live sync sends the podium whenever a bout changes it, not only after the final: the
/// semifinal losers' bronze, and again when a semifinal result is corrected. A bout that does
/// not change the podium (round 1) sends none.
#[tokio::test]
async fn qa_podium_sent_when_it_changes() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 1 WHERE id = ?").bind(PORPROV).execute(&pool).await.unwrap();
    let cat = make_category(&s, PORPROV, "QA PODIUM LIVE", 8).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bs = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(bs.len(), 1, "one bracket, no pools");
    let b = bs[0].clone();
    let bid = b["id"].as_i64().unwrap();
    let code: String = sqlx::query_scalar("SELECT COALESCE(kode_event, 'EV' || id) FROM backend_event WHERE id = ?")
        .bind(PORPROV).fetch_one(&pool).await.unwrap();
    let prefix = format!("\"{code}-{bid}-");
    let podiums = || async {
        let rows: Vec<String> = sqlx::query_scalar("SELECT payload FROM backend_syncqueue WHERE endpoint = 'api/final-result/' AND event_id = ? ORDER BY id")
            .bind(PORPROV).fetch_all(&pool).await.unwrap();
        rows.into_iter().filter(|p| p.contains(&prefix)).map(|p| serde_json::from_str::<Value>(&p).unwrap()).collect::<Vec<_>>()
    };

    // Everything before the final, in bracket order.
    let mut first = true;
    loop {
        let ms = details(&s, bid).await;
        let Some(m) = ms.iter().filter(|m| playable(m) && m["round"].as_i64().unwrap_or(0) < 4)
            .min_by_key(|m| (m["round"].as_i64(), m["urutan"].as_i64())).cloned() else { break };
        let (c, body) = play(&s, &b, &m).await;
        assert_eq!(c, 200, "play {}: {body}", m["id"]);
        if first {
            assert!(podiums().await.is_empty(), "a round-{} bout sent a podium", m["round"]);
            first = false;
        }
    }
    let ms = details(&s, bid).await;
    let (semi1, semi2) = (bout(&ms, 3, 1), bout(&ms, 3, 2));
    assert!(semi1["selesai"].as_bool() == Some(true) && semi2["selesai"].as_bool() == Some(true), "both semifinals played");
    assert_ne!(bout(&ms, 4, 1)["selesai"].as_bool(), Some(true), "final not played yet");

    let sent = podiums().await;
    let last = sent.last().expect("bronze sent after the semifinals");
    assert_eq!(last["juara_1"], "", "no champion before the final: {last}");
    assert_ne!(last["juara_3a"], "", "bronze sent: {last}");
    let bronze_before = last["juara_3a"].clone();

    // Correct semifinal 1: the other athlete wins, so the bronze changes on the web too.
    let input = json!({
        "match_id": semi1["id"], "bagan_id": bid, "score1": "1", "score2": "3",
        "pemenang": "2", "vr1": false, "vr2": false, "hantei": false, "selesai": true,
    });
    let (c, body) = s.cmd("save_match_result", json!({ "input": input })).await;
    assert_eq!(c, 200, "correct semifinal: {body}");
    let sent = podiums().await;
    let last = sent.last().unwrap();
    assert_ne!(last["juara_3a"], bronze_before, "corrected bronze sent: {last}");
}

/// A5/A6: a LAN command without an event id is refused (400) instead of reading or changing
/// event 1, and nothing is written.
#[tokio::test]
async fn qa_lan_commands_need_an_event_id() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let count = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM backend_tatami WHERE event_id = 1").fetch_one(&pool).await.unwrap()
    };
    let before = count().await;

    let (c, body) = s.cmd("create_tatami", json!({ "tatamiNumber": 9 })).await;
    assert_eq!(c, 400, "create_tatami without eventId: {body}");
    assert_eq!(count().await, before, "no tatami written to event 1");

    for (cmd, payload) in [
        ("get_categories", json!({})),
        ("get_bagans", json!({ "eventId": null })),
        ("get_tatami_panel_overview", json!({ "eventId": PORPROV })),
    ] {
        let (c, body) = s.cmd(cmd, payload).await;
        assert_eq!(c, 400, "{cmd} without its id: {body}");
    }
    // With the id the same command works.
    let (c, body) = s.cmd("get_categories", json!({ "eventId": PORPROV })).await;
    assert_eq!(c, 200, "get_categories with eventId: {body}");
}

/// Deleting a referchange removes only that bagan: the main bracket and its results stay, and
/// its Juara 3A/3B go back to the semifinal losers (sent to the web as a podium).
#[tokio::test]
async fn qa_delete_referchange_keeps_main_bracket() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 1 WHERE id = ?").bind(PORPROV).execute(&pool).await.unwrap();
    let cat = make_category(&s, PORPROV, "QA HAPUS BABAK TAMBAHAN", 16).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let main = category_bagans(&s, PORPROV, cat).await[0].clone();
    let main_id = main["id"].as_i64().unwrap();
    play_category(&s, PORPROV, cat).await;
    let ms = details(&s, main_id).await;
    let semi_losers = (winner_loser(&bout(&ms, 3, 1)).1, winner_loser(&bout(&ms, 3, 2)).1);
    let finished_main = ms.iter().filter(|m| m["selesai"].as_bool() == Some(true)).count();

    s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_id })).await;
    play_category(&s, PORPROV, cat).await;
    let rep = category_bagans(&s, PORPROV, cat).await.into_iter().find(is_referchange).expect("referchange");
    let rep_id = rep["id"].as_i64().unwrap();
    let podium_rows = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM backend_syncqueue WHERE endpoint = 'api/final-result/' AND event_id = ?")
            .bind(PORPROV).fetch_one(&pool).await.unwrap()
    };
    let rows_before = podium_rows().await;

    // The main bracket cannot be deleted through this command.
    let (c, _) = s.cmd("delete_repechage_bagan", json!({ "baganId": main_id, "force": true })).await;
    assert_ne!(c, 200, "main bagan refused");
    // A played referchange needs the explicit confirmation.
    let (c, _) = s.cmd("delete_repechage_bagan", json!({ "baganId": rep_id })).await;
    assert_ne!(c, 200, "played referchange kept without force");
    let (c, body) = s.cmd("delete_repechage_bagan", json!({ "baganId": rep_id, "force": true })).await;
    assert_eq!(c, 200, "delete referchange: {body}");

    let left = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(left.iter().map(|b| b["id"].as_i64().unwrap()).collect::<Vec<_>>(), vec![main_id], "only the main bagan is left");
    let ms = details(&s, main_id).await;
    assert_eq!(ms.iter().filter(|m| m["selesai"].as_bool() == Some(true)).count(), finished_main, "main results kept");
    let bronze: (Option<i64>, Option<i64>) = sqlx::query_as("SELECT juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
        .bind(main_id).fetch_one(&pool).await.unwrap();
    assert_eq!(bronze, (Some(semi_losers.0), Some(semi_losers.1)), "juara 3 = semifinal losers again");
    assert!(podium_rows().await > rows_before, "corrected podium queued for the web");
}

/// Same with 2 pools: after deleting the referchange, Juara 3A/3B are each pool's round-4 loser
/// again, on the Final bagan.
#[tokio::test]
async fn qa_delete_referchange_two_pools_restores_pool_bronze() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat = make_category(&s, PORPROV, "QA HAPUS BABAK TAMBAHAN DUA POOL", 20).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bs = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(bs.len(), 3, "final + 2 pools");
    let final_id = bs.iter().find(|b| b["pool"].as_i64() == Some(0)).unwrap()["id"].as_i64().unwrap();
    play_category(&s, PORPROV, cat).await;
    let losers: Vec<i64> = pool_round4_losers(&s, &bs).await;

    s.ok("generate_repechage_bracket", json!({ "mainBaganId": final_id })).await;
    play_category(&s, PORPROV, cat).await;
    let rep = category_bagans(&s, PORPROV, cat).await.into_iter().find(is_referchange).expect("referchange");
    let (c, body) = s.cmd("delete_repechage_bagan", json!({ "baganId": rep["id"], "force": true })).await;
    assert_eq!(c, 200, "delete referchange: {body}");
    assert_eq!(category_bagans(&s, PORPROV, cat).await.len(), 3, "final and pools kept");
    let bronze: (Option<i64>, Option<i64>) = sqlx::query_as("SELECT juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
        .bind(final_id).fetch_one(&pool).await.unwrap();
    assert_eq!(bronze, (Some(losers[0]), Some(losers[1])), "juara 3 = pool A / B round-4 losers");
}

/// Round-4 losers of Pool A and Pool B, in that order.
async fn pool_round4_losers(s: &TestServer, bs: &[Value]) -> Vec<i64> {
    let mut out = Vec::new();
    for suffix in ["Pool A", "Pool B"] {
        let p = pool_named(bs, suffix);
        out.push(winner_loser(&bout(&details(s, p["id"].as_i64().unwrap()).await, 4, 1)).1);
    }
    out
}

/// Manual drawing slots for athletes split into pools (pool 1..), spread so no bout is left
/// without an opponent.
fn manual_pool_slots(pools: &[&[i64]]) -> Vec<Value> {
    const SPREAD: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
    pools
        .iter()
        .enumerate()
        .flat_map(|(p, ids)| {
            ids.iter().enumerate().map(move |(k, id)| {
                let i = SPREAD[k];
                json!({ "atlet_id": id, "match_num": i / 2 + 1, "position": i % 2 + 1, "pool": p + 1 })
            })
        })
        .collect()
}

/// Manual drawing with 2 pools creates Pool A, Pool B and a Final, exactly like the random
/// drawing: the pool winners meet in the Final, the pools' round-4 losers are the bronzes.
#[tokio::test]
async fn qa_manual_drawing_two_pools_creates_final() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat = make_category(&s, PORPROV, "QA MANUAL DUA POOL", 10).await;
    let ids = ids(&s.ok("get_manual_drawing_athletes", json!({ "categoryId": cat })).await);
    let slots = manual_pool_slots(&[&ids[..5], &ids[5..]]);

    let preview = s.ok("preview_manual_drawing_bagan", json!({ "categoryId": cat, "slots": slots, "poolCount": 2 })).await;
    let preview_pools: HashSet<i64> = preview["matches"].as_array().unwrap().iter().map(|m| m["pool"].as_i64().unwrap()).collect();
    assert_eq!(preview_pools, HashSet::from([1, 2]), "preview per pool");

    s.ok("execute_manual_drawing_bagan", json!({ "eventId": PORPROV, "categoryId": cat, "slots": slots, "hasVr": false, "poolCount": 2 })).await;
    let bs = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(bs.len(), 3, "final + 2 pools: {bs:?}");
    let final_b = bs.iter().find(|b| b["pool"].as_i64() == Some(0)).expect("final bagan").clone();
    assert!(final_b["nama_bagan"].as_str().unwrap().ends_with("- Final"));
    for suffix in ["Pool A", "Pool B"] {
        assert_eq!(pool_named(&bs, suffix)["pool"].as_i64(), Some(2), "{suffix} pool column = pool count");
    }
    // Each pool holds exactly the athletes placed there.
    for (suffix, expected) in [("Pool A", &ids[..5]), ("Pool B", &ids[5..])] {
        let p = pool_named(&bs, suffix);
        // Lone athletes are already advanced on BYEs, so look at every round.
        let got: HashSet<i64> = details(&s, p["id"].as_i64().unwrap()).await.iter()
            .flat_map(|m| [m["atlet1_id"].as_i64(), m["atlet2_id"].as_i64()])
            .flatten()
            .collect();
        let mut got: Vec<i64> = got.into_iter().collect();
        got.sort();
        let mut want = expected.to_vec();
        want.sort();
        assert_eq!(got, want, "{suffix} athletes as placed");
    }

    play_category(&s, PORPROV, cat).await;
    let losers = pool_round4_losers(&s, &bs).await;
    let fin = bout(&details(&s, final_b["id"].as_i64().unwrap()).await, 4, 1);
    let winners: Vec<i64> = {
        let mut w = Vec::new();
        for suffix in ["Pool A", "Pool B"] {
            let p = pool_named(&bs, suffix);
            w.push(winner_loser(&bout(&details(&s, p["id"].as_i64().unwrap()).await, 4, 1)).0);
        }
        w
    };
    assert_eq!((fin["atlet1_id"].as_i64(), fin["atlet2_id"].as_i64()), (Some(winners[0]), Some(winners[1])), "final = pool winners");
    let bronze: (Option<i64>, Option<i64>) = sqlx::query_as("SELECT juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
        .bind(final_b["id"].as_i64().unwrap()).fetch_one(&pool).await.unwrap();
    assert_eq!(bronze, (Some(losers[0]), Some(losers[1])), "bronze = pools' round-4 losers");
}

/// Manual drawing with 4 pools: Final semifinals are A vs B and C vs D.
#[tokio::test]
async fn qa_manual_drawing_four_pools_semifinals_in_final() {
    let Some(s) = server_on_real_copy().await else { return };
    let cat = make_category(&s, PORPROV, "QA MANUAL EMPAT POOL", 12).await;
    let ids = ids(&s.ok("get_manual_drawing_athletes", json!({ "categoryId": cat })).await);
    let slots = manual_pool_slots(&[&ids[..3], &ids[3..6], &ids[6..9], &ids[9..]]);
    s.ok("execute_manual_drawing_bagan", json!({ "eventId": PORPROV, "categoryId": cat, "slots": slots, "hasVr": false, "poolCount": 4 })).await;
    let bs = category_bagans(&s, PORPROV, cat).await;
    assert_eq!(bs.len(), 5, "final + 4 pools");
    let final_id = bs.iter().find(|b| b["pool"].as_i64() == Some(0)).unwrap()["id"].as_i64().unwrap();
    play_category(&s, PORPROV, cat).await;
    let mut winners = Vec::new();
    for suffix in ["Pool A", "Pool B", "Pool C", "Pool D"] {
        let p = pool_named(&bs, suffix);
        let ms = details(&s, p["id"].as_i64().unwrap()).await;
        // The pool's champion: winner of its last played bout.
        let last = ms.iter().filter(|m| m["selesai"].as_bool() == Some(true)).max_by_key(|m| m["round"].as_i64()).unwrap();
        winners.push(winner_loser(last).0);
    }
    let fm = details(&s, final_id).await;
    let (semi1, semi2) = (bout(&fm, 3, 1), bout(&fm, 3, 2));
    assert_eq!((semi1["atlet1_id"].as_i64(), semi1["atlet2_id"].as_i64()), (Some(winners[0]), Some(winners[1])), "semi 1 = A vs B");
    assert_eq!((semi2["atlet1_id"].as_i64(), semi2["atlet2_id"].as_i64()), (Some(winners[2]), Some(winners[3])), "semi 2 = C vs D");
}

/// Manual pool placements the save must refuse.
#[tokio::test]
async fn qa_manual_drawing_pool_refusals() {
    let Some(s) = server_on_real_copy().await else { return };
    let cat = make_category(&s, PORPROV, "QA MANUAL POOL TOLAK", 5).await;
    let ids = ids(&s.ok("get_manual_drawing_athletes", json!({ "categoryId": cat })).await);
    let run = |slots: Vec<Value>, pools: i64| {
        let s = &s;
        async move { s.cmd("execute_manual_drawing_bagan", json!({ "eventId": PORPROV, "categoryId": cat, "slots": slots, "hasVr": false, "poolCount": pools })).await }
    };
    let (c, body) = run(manual_pool_slots(&[&ids[..4], &ids[4..]]), 2).await;
    assert_ne!(c, 200, "a pool with one athlete never reaches the Final");
    assert!(body.to_string().contains("minimal 2 atlet"), "{body}");
    let (c, _) = run(manual_pool_slots(&[&ids[..3], &ids[2..]]), 2).await;
    assert_ne!(c, 200, "an athlete in two pools");
    let (c, _) = run(manual_pool_slots(&[&ids[..2], &ids[2..4], &ids[4..]]), 3).await;
    assert_ne!(c, 200, "3 pools is not supported");
    let (c, _) = run(manual_pool_slots(&[&ids[..3], &ids[3..4]]), 2).await;
    assert_ne!(c, 200, "an athlete not placed");
    assert!(category_bagans(&s, PORPROV, cat).await.is_empty(), "nothing written");
}

/// Team match control panel (beregu), on the PORPROV copy's KUMITE BEREGU PUTRA round-2 bout
/// 30606 (Kukar 2-1 Mahulu, saved as finished with P4-P5 unplayed, Kukar moved to 30610):
/// "Reset control panel" clears every bout and undoes the result (winner taken back, web told);
/// the tatami holds the team match, with its progress for the web; an undecided 2-1 needs the
/// operator's confirmation; a decided team match locks its bouts.
#[tokio::test]
async fn qa_team_match_reset_progress_and_guards() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let parent: i64 = 30606;
    let Some((bid, done)) = sqlx::query_as::<_, (i64, bool)>("SELECT bagan_id, selesai FROM backend_detailbagan WHERE id = ?")
        .bind(parent).fetch_optional(&pool).await.unwrap() else { return };
    if !done {
        return; // the copy no longer holds the finished 2-1 (already reset)
    }
    sqlx::query("UPDATE backend_event SET is_live_sync_enabled = 1 WHERE id = ?").bind(PORPROV).execute(&pool).await.unwrap();
    let rows_since = |since: i64, endpoint: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT payload FROM backend_syncqueue WHERE id > ? AND endpoint = ? ORDER BY id")
                .bind(since).bind(endpoint).fetch_all(&pool).await.unwrap()
        }
    };
    let max_q = || async { sqlx::query_scalar::<_, i64>("SELECT COALESCE(MAX(id), 0) FROM backend_syncqueue").fetch_one(&pool).await.unwrap() };

    // A bout of a decided team match is locked.
    let bouts = s.ok("get_team_match_info", json!({ "matchId": parent })).await["bouts"].as_array().unwrap().clone();
    let b1 = bouts[0]["bout_id"].as_i64().unwrap();
    let (code, body) = s.cmd("save_match_result", json!({ "input": { "match_id": b1, "bagan_id": bid, "score1": "1", "score2": "0",
        "pemenang": "1", "vr1": false, "vr2": false, "hantei": false, "selesai": true }})).await;
    assert_ne!(code, 200, "a bout of a finished team match is locked: {body}");

    // Reset control panel: result undone, bouts cleared, winner out of round 3, web told.
    let q0 = max_q().await;
    s.ok("reset_team_match", json!({ "parentMatchId": parent })).await;
    let ms = details(&s, bid).await;
    let p = ms.iter().find(|m| m["id"].as_i64() == Some(parent)).unwrap();
    assert_eq!((p["selesai"].as_bool(), p["pemenang"].is_null()), (Some(false), true), "team result undone: {p}");
    let semi = ms.iter().find(|m| m["id"].as_i64() == Some(30610)).unwrap();
    assert!(semi["atlet1_id"].is_null(), "winner taken back from the semifinal: {semi}");
    let info = s.ok("get_team_match_info", json!({ "matchId": parent })).await;
    assert!(info["bouts"].as_array().unwrap().iter().all(|b| b["selesai"] == false && b["pemenang"].is_null()), "every bout cleared: {info}");
    assert!(!info["bouts"].as_array().unwrap().iter().any(|b| b["atlet1_id"].is_null() && b["atlet2_id"].is_null()), "roster kept");
    let reopen = rows_since(q0, "api/reopen/").await;
    assert_eq!(reopen.len(), 1, "web told to reopen");
    assert!(reopen[0].contains(&format!("-{bid}-{parent}")), "reopen of the team match itself: {}", reopen[0]);

    // Running: a bout id runs as its team match (tatami + web status use the parent).
    let q1 = max_q().await;
    s.ok("notify_match_running", json!({ "matchId": b1, "tatami": 1 })).await;
    let held: Option<i64> = sqlx::query_scalar("SELECT detail_bagan_id FROM backend_tatami WHERE event_id = ? AND tatami_number = 1")
        .bind(PORPROV).fetch_one(&pool).await.unwrap();
    assert_eq!(held, Some(parent), "tatami holds the team match");
    let status = rows_since(q1, "api/status/").await;
    assert!(status.iter().all(|p| p.contains(&format!("-{bid}-{parent}\""))), "status uses the team match's kode: {status:?}");
    let ts = rows_since(q1, "api/sync/tatami-status/").await;
    assert!(ts.last().unwrap().contains("Beregu P1/5") && ts.last().unwrap().contains("\"current_score\":\"0-0\""), "progress 0-0: {:?}", ts.last());

    // Bouts 1-3: 2-1 for AKA; each save updates the web's progress.
    let q2 = max_q().await;
    for (bt, w) in bouts.iter().take(3).zip(["1", "1", "2"]) {
        s.ok("save_match_result", json!({ "input": { "match_id": bt["bout_id"], "bagan_id": bid, "score1": if w == "1" { "3" } else { "0" },
            "score2": if w == "2" { "2" } else { "1" }, "pemenang": w, "vr1": false, "vr2": false, "hantei": false, "selesai": true }})).await;
    }
    let held: Option<i64> = sqlx::query_scalar("SELECT detail_bagan_id FROM backend_tatami WHERE event_id = ? AND tatami_number = 1")
        .bind(PORPROV).fetch_one(&pool).await.unwrap();
    assert_eq!(held, Some(parent), "tatami stays on the team match between bouts");
    let ts = rows_since(q2, "api/sync/tatami-status/").await;
    assert_eq!(ts.len(), 3, "one progress update per saved bout");
    assert!(ts[2].contains("Beregu P4/5") && ts[2].contains("\"current_score\":\"2-1\""), "{}", ts[2]);
    assert!(rows_since(q2, "api/result/").await.is_empty(), "bouts are never sent as results");

    // 2-1 with P4-P5 to go is not decided: refused unless the operator confirms.
    let (code, body) = s.cmd("finish_team_match", json!({ "parentMatchId": parent, "winnerOverride": "1" })).await;
    assert_ne!(code, 200, "undecided 2-1 refused: {body}");
    assert!(body.to_string().contains("P4, P5"), "{body}");
    s.ok("finish_team_match", json!({ "parentMatchId": parent, "winnerOverride": "1", "allowUnplayed": true })).await;
    let ms = details(&s, bid).await;
    assert_eq!(ms.iter().find(|m| m["id"].as_i64() == Some(30610)).unwrap()["atlet1_id"], ms.iter().find(|m| m["id"].as_i64() == Some(parent)).unwrap()["atlet1_id"], "winner advances");

    // A winner who already played on blocks the reset.
    sqlx::query("UPDATE backend_detailbagan SET selesai = 1, pemenang = '1' WHERE id = 30610").execute(&pool).await.unwrap();
    let (code, body) = s.cmd("reset_team_match", json!({ "parentMatchId": parent })).await;
    assert_ne!(code, 200, "reset refused while the semifinal stands on it: {body}");
}

/// Plays one team match through its control panel path: AKA (or AO) wins the first three bouts,
/// then "Selesaikan Beregu". Returns the bout ids of the team match.
async fn play_team_match(s: &TestServer, bagan_id: i64, parent: i64, winner: &str) -> Vec<i64> {
    let info = s.ok("get_team_match_info", json!({ "matchId": parent })).await;
    assert_eq!(info["is_team_match"], true, "team match {parent}: {info}");
    let bouts: Vec<i64> = info["bouts"].as_array().unwrap().iter().map(|b| b["bout_id"].as_i64().unwrap()).collect();
    for bt in bouts.iter().take(3) {
        s.ok("save_match_result", json!({ "input": { "match_id": bt, "bagan_id": bagan_id,
            "score1": if winner == "1" { "3" } else { "0" }, "score2": if winner == "2" { "3" } else { "0" },
            "pemenang": winner, "vr1": false, "vr2": false, "hantei": false, "selesai": true }})).await;
    }
    // 3-0 with 2 bouts left is decided: no confirmation needed
    s.ok("finish_team_match", json!({ "parentMatchId": parent })).await;
    bouts
}

/// Kumite beregu down to its referchange: every team match (main bracket and referchange) is
/// played as a team match with its own bouts. The bouts (round 10, urutan 1..5) never count as
/// referchange bouts: the referchange is generated from the team results, its winners become
/// Juara 3A/3B of the main bracket, and "Reset control panel" on a referchange bronze match
/// takes that bronze back.
#[tokio::test]
async fn qa_team_kumite_through_referchange() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let Some(bid) = sqlx::query_scalar::<_, i64>("SELECT id FROM backend_bagan WHERE event_id = ? AND nama_bagan = 'KUMITE BEREGU PUTRA'")
        .bind(PORPROV).fetch_optional(&pool).await.unwrap() else { return };
    // Start from a clean round 2 (the copy may hold a finished 2-1 there).
    for m in details(&s, bid).await {
        if m["round"].as_i64() == Some(2) && m["selesai"] == true && m["team"] != true {
            s.ok("reset_team_match", json!({ "parentMatchId": m["id"] })).await;
        }
    }
    // Main bracket: AKA wins every team match, round by round.
    for _ in 0..4 {
        let ms = details(&s, bid).await;
        let open: Vec<i64> = ms.iter()
            .filter(|m| m["team"] != true && m["round"].as_i64().unwrap_or(0) <= 4 && playable(m))
            .map(|m| m["id"].as_i64().unwrap()).collect();
        if open.is_empty() { break; }
        for pid in open { play_team_match(&s, bid, pid, "1").await; }
    }
    let ms = details(&s, bid).await;
    let fin = bout(&ms, 4, 1);
    assert_eq!(fin["selesai"], true, "final played: {fin}");
    let champs: (Option<i64>, Option<i64>) = sqlx::query_as("SELECT juara_1_id, juara_2_id FROM backend_bagan WHERE id = ?")
        .bind(bid).fetch_one(&pool).await.unwrap();
    assert!(champs.0.is_some() && champs.1.is_some(), "juara 1/2 set: {champs:?}");

    // Referchange from the team results.
    let info = s.ok("get_repechage_info", json!({ "baganId": bid })).await;
    assert_eq!(info["can_generate"], true, "referchange can be generated: {info}");
    s.ok("generate_repechage_bracket", json!({ "mainBaganId": bid })).await;
    let cat = fin_category(&s, bid).await;
    let rep = bagans(&s, PORPROV).await.into_iter()
        .find(|b| b["nomor_tanding_id"] == cat && is_referchange(b)).expect("referchange bagan");
    let rid = rep["id"].as_i64().unwrap();
    let rep_ms = details(&s, rid).await;
    assert!(rep_ms.iter().all(|m| m["round"].as_i64().unwrap() < 10), "fresh referchange has only chain bouts");

    // Play the referchange as team matches (AO wins, to tell them apart from the main bracket).
    let mut first_rep_parent = None;
    for _ in 0..6 {
        let open: Vec<i64> = details(&s, rid).await.iter()
            .filter(|m| m["team"] != true && m["round"].as_i64().unwrap() < 10 && playable(m))
            .map(|m| m["id"].as_i64().unwrap()).collect();
        if open.is_empty() { break; }
        for pid in open {
            let bouts = play_team_match(&s, rid, pid, "2").await;
            assert_eq!(bouts.len(), 5, "referchange team match has its 5 bouts");
            first_rep_parent.get_or_insert(pid);
        }
    }
    let rep_ms = details(&s, rid).await;
    let chain: Vec<&Value> = rep_ms.iter().filter(|m| m["team"] != true).collect();
    assert!(chain.iter().all(|m| m["selesai"] == true || m["atlet1_id"].is_null() || m["atlet2_id"].is_null()), "every playable referchange match played");
    assert!(rep_ms.iter().filter(|m| m["team"] == true).all(|m| m["round"].as_i64() == Some(10)), "team bouts sit in round 10 only");
    // Bronze: the last match of each chain -> Juara 3A / 3B of the main bracket.
    let bronze: (Option<i64>, Option<i64>) = sqlx::query_as("SELECT juara_3a_id, juara_3b_id FROM backend_bagan WHERE id = ?")
        .bind(bid).fetch_one(&pool).await.unwrap();
    for (urutan, got) in [(1, bronze.0), (2, bronze.1)] {
        let last = chain.iter().filter(|m| m["urutan"].as_i64() == Some(urutan) && m["selesai"] == true)
            .max_by_key(|m| m["round"].as_i64()).copied();
        if let Some(last) = last {
            assert_eq!(got, last["atlet2_id"].as_i64(), "juara 3 of chain {urutan} = winner of its last team match: {last}");
        }
    }
    assert!(bronze.0.is_some() || bronze.1.is_some(), "bronze decided by the referchange: {bronze:?}");

    // Reports do not choke on team bouts inside a referchange.
    s.ok("get_results_booklet_data", json!({ "eventId": PORPROV })).await;
    s.ok("get_summary_juara", json!({ "eventId": PORPROV })).await;

    // "Reset control panel" on a referchange bronze match takes that bronze back.
    let last_a = chain.iter().filter(|m| m["urutan"].as_i64() == Some(1) && m["selesai"] == true)
        .max_by_key(|m| m["round"].as_i64()).copied();
    if let Some(last_a) = last_a {
        s.ok("reset_team_match", json!({ "parentMatchId": last_a["id"] })).await;
        let j3a: Option<i64> = sqlx::query_scalar("SELECT juara_3a_id FROM backend_bagan WHERE id = ?").bind(bid).fetch_one(&pool).await.unwrap();
        assert_ne!(j3a, last_a["atlet2_id"].as_i64(), "bronze 3A taken back after reset");
        let info = s.ok("get_team_match_info", json!({ "matchId": last_a["id"] })).await;
        assert!(info["bouts"].as_array().unwrap().iter().all(|b| b["selesai"] == false), "its bouts cleared");
        // and it can be played again
        play_team_match(&s, rid, last_a["id"].as_i64().unwrap(), "1").await;
        let j3a: Option<i64> = sqlx::query_scalar("SELECT juara_3a_id FROM backend_bagan WHERE id = ?").bind(bid).fetch_one(&pool).await.unwrap();
        assert_eq!(j3a, last_a["atlet1_id"].as_i64(), "replayed bronze match sets the new 3A");
    }
    let _ = first_rep_parent;
}

async fn fin_category(s: &TestServer, bagan_id: i64) -> Value {
    bagans(s, PORPROV).await.into_iter().find(|b| b["id"].as_i64() == Some(bagan_id)).unwrap()["nomor_tanding_id"].clone()
}

/// Juara umum: equal medals share a rank, the next follows without a gap (7, 7, 8, 8), in the
/// channel and the booklet alike.
#[tokio::test]
async fn qa_juara_umum_equal_medals_share_rank() {
    let Some(s) = server_on_real_copy().await else { return };
    let sum = s.ok("get_summary_juara", json!({ "eventId": PORPROV })).await;
    let book = s.ok("get_results_booklet_data", json!({ "eventId": PORPROV })).await;
    for (list, key) in [(&sum["utusan_standings"], "standings_kontingen"), (&sum["perguruan_standings"], "standings_perguruan")] {
        let rows = list.as_array().unwrap();
        for (i, r) in rows.iter().enumerate() {
            let medals = |x: &Value| (x["gold"].as_i64(), x["silver"].as_i64(), x["bronze"].as_i64());
            let rank = r["rank"].as_u64().unwrap() as usize;
            if i == 0 {
                assert_eq!(rank, 1);
            } else if medals(r) == medals(&rows[i - 1]) {
                assert_eq!(rank, rows[i - 1]["rank"].as_u64().unwrap() as usize, "tie shares the rank: {} / {}", rows[i - 1]["nama"], r["nama"]);
            } else {
                assert_eq!(rank, rows[i - 1]["rank"].as_u64().unwrap() as usize + 1, "next rank, no gap: {}", r["nama"]);
            }
            eprintln!("{key} {rank:>2} {} {:?}", r["nama"], medals(r));
        }
        let booklet: Vec<(Value, Value)> = book[key].as_array().unwrap().iter().map(|r| (r["nama"].clone(), r["rank"].clone())).collect();
        let channel: Vec<(Value, Value)> = rows.iter().map(|r| (r["nama"].clone(), r["rank"].clone())).collect();
        assert_eq!(booklet, channel, "booklet {key} follows the Juara umum channel");
    }
}

/// C2: Removing the global DB mutex lets fast LAN tablet reads complete in parallel while heavy
/// Excel workbook generation and results-booklet queries run concurrently.
#[tokio::test]
async fn qa_c2_parallel_lan_reads_not_blocked_by_heavy_ops() {
    let Some(s) = server_on_real_copy().await else { return };
    let base = s.base.clone();
    let http = s.http.clone();

    let heavy_excel = {
        let base = base.clone();
        let http = http.clone();
        tokio::spawn(async move {
            let r = http
                .post(format!("{base}/api/command/export_tournament_excel"))
                .json(&json!({ "eventId": PORPROV }))
                .send()
                .await
                .expect("excel request");
            assert_eq!(r.status().as_u16(), 200);
            let body: Value = r.json().await.expect("excel json");
            assert_eq!(body["status"], "success", "excel export failed: {body}");
            assert!(body["data"]["size"].as_u64().unwrap_or(0) > 0);
        })
    };

    let heavy_booklet = {
        let base = base.clone();
        let http = http.clone();
        tokio::spawn(async move {
            let r = http
                .post(format!("{base}/api/command/get_results_booklet_data"))
                .json(&json!({ "eventId": PORPROV }))
                .send()
                .await
                .expect("booklet request");
            assert_eq!(r.status().as_u16(), 200);
            let body: Value = r.json().await.expect("booklet json");
            assert_eq!(body["status"], "success", "booklet failed: {body}");
        })
    };

    // Fire 12 concurrent lightweight LAN reads while the heavy ops are in flight.
    let mut fast_tasks = tokio::task::JoinSet::new();
    for i in 0..12 {
        let base = base.clone();
        let http = http.clone();
        fast_tasks.spawn(async move {
            let (url, payload) = match i % 3 {
                0 => (format!("{base}/api/events"), None),
                1 => (format!("{base}/api/command/get_bagans"), Some(json!({ "eventId": PORPROV }))),
                _ => (format!("{base}/api/tatami/1/current-match?event={PORPROV}"), None),
            };
            let resp = match payload {
                Some(p) => http.post(&url).json(&p).send().await.expect("fast post"),
                None => http.get(&url).send().await.expect("fast get"),
            };
            assert_eq!(resp.status().as_u16(), 200, "fast read {url} failed");
        });
    }

    while let Some(res) = fast_tasks.join_next().await {
        res.expect("fast read task panicked");
    }
    heavy_excel.await.expect("heavy excel panicked");
    heavy_booklet.await.expect("heavy booklet panicked");
}

/// C2: Multiple tatamis saving match results simultaneously across separate brackets must never
/// hit SQLITE_BUSY or lose winner advancements.
#[tokio::test]
async fn qa_c2_concurrent_multi_tatami_saves() {
    let Some(s) = server_on_real_copy().await else { return };

    // Create 4 fresh 4-athlete brackets so each has 2 playable round-1/round-3 bouts.
    let mut targets: Vec<(i64, i64, i64)> = Vec::new(); // (bagan_id, match_id, atlet1_id)
    for idx in 0..4 {
        let cat = make_category(&s, PORPROV, &format!("QA C2 CONCURRENT SAVE {idx}"), 4).await;
        s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
        let bs = category_bagans(&s, PORPROV, cat).await;
        let bid = bs[0]["id"].as_i64().unwrap();
        for m in details(&s, bid).await {
            if playable(&m) {
                targets.push((bid, m["id"].as_i64().unwrap(), m["atlet1_id"].as_i64().unwrap()));
            }
        }
    }
    assert!(targets.len() >= 8, "expected at least 8 concurrent playable bouts, got {}", targets.len());

    let mut saves = tokio::task::JoinSet::new();
    for (bid, mid, a1) in targets.clone() {
        let base = s.base.clone();
        let http = s.http.clone();
        saves.spawn(async move {
            let r = http
                .post(format!("{base}/api/command/save_match_result"))
                .json(&json!({ "input": {
                    "match_id": mid,
                    "bagan_id": bid,
                    "score1": "3",
                    "score2": "1",
                    "pemenang": "1",
                    "vr1": false,
                    "vr2": false,
                    "hantei": false,
                    "selesai": true,
                }}))
                .send()
                .await
                .expect("save request");
            let code = r.status().as_u16();
            let body: Value = r.json().await.expect("save json");
            assert!(code == 200 && body["status"] == "success", "concurrent save failed for match {mid}: {code} {body}");
            (bid, mid, a1)
        });
    }

    let mut finished = Vec::new();
    while let Some(res) = saves.join_next().await {
        finished.push(res.expect("save task panicked"));
    }
    assert_eq!(finished.len(), targets.len());

    // Every bracket's next round (final) now holds both advancing AKA winners.
    let mut seen_bagans: HashSet<i64> = HashSet::new();
    for (bid, _, _) in &targets {
        if seen_bagans.insert(*bid) {
            let ms = details(&s, *bid).await;
            let fin = bout(&ms, 4, 1);
            assert!(fin["atlet1_id"].is_i64() && fin["atlet2_id"].is_i64(), "final of bagan {bid} must have both winners: {fin}");
        }
    }
}

/// C2: `set_bout_judges` checks `expected_rev` inside `BEGIN IMMEDIATE`, so simultaneous edits
/// with the same expected revision let exactly one win and reject the rest cleanly.
#[tokio::test]
async fn qa_c2_set_bout_judges_rev_is_atomic() {
    let Some(s) = server_on_real_copy().await else { return };
    let cat = make_category(&s, PORPROV, "QA C2 REV ATOMIC", 4).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bid = category_bagans(&s, PORPROV, cat).await[0]["id"].as_i64().unwrap();
    let mid = details(&s, bid).await.into_iter().find(playable).unwrap()["id"].as_i64().unwrap();

    let mut tasks = tokio::task::JoinSet::new();
    for i in 0..6 {
        let base = s.base.clone();
        let http = s.http.clone();
        let judges = if i % 2 == 0 { 2 } else { 4 };
        tasks.spawn(async move {
            let r = http
                .post(format!("{base}/api/command/set_bout_judges"))
                .json(&json!({
                    "matchId": mid,
                    "tatamiNumber": 1,
                    "judges": judges,
                    "kata": false,
                    "expectedRev": 0
                }))
                .send()
                .await
                .expect("set_bout_judges");
            let code = r.status().as_u16();
            let body: Value = r.json().await.unwrap_or(Value::Null);
            (code, body)
        });
    }

    let mut ok_count = 0;
    let mut conflict_count = 0;
    while let Some(res) = tasks.join_next().await {
        let (code, body) = res.expect("task panicked");
        if code == 200 && body["status"] == "success" {
            ok_count += 1;
        } else {
            conflict_count += 1;
        }
    }
    assert_eq!(ok_count, 1, "exactly one writer with expectedRev=0 may succeed");
    assert_eq!(conflict_count, 5, "the other 5 stale writers must be rejected");
}

/// C2: Concurrent `get_team_match_info` calls on an untouched team kumite match must initialize
/// child bouts inside `BEGIN IMMEDIATE` without creating duplicate `backend_matchup` rows.
#[tokio::test]
async fn qa_c2_team_match_lazy_init_no_duplicates() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat = make_category(&s, PORPROV, "QA C2 KUMITE BEREGU PUTRA", 4).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bid = category_bagans(&s, PORPROV, cat).await[0]["id"].as_i64().unwrap();
    let parent = details(&s, bid).await.into_iter().find(playable).unwrap()["id"].as_i64().unwrap();

    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..6 {
        let base = s.base.clone();
        let http = s.http.clone();
        tasks.spawn(async move {
            let r = http
                .post(format!("{base}/api/command/get_team_match_info"))
                .json(&json!({ "matchId": parent }))
                .send()
                .await
                .expect("team info request");
            let code = r.status().as_u16();
            let body: Value = r.json().await.expect("team info json");
            assert!(code == 200 && body["status"] == "success", "get_team_match_info failed: {code} {body}");
            body["data"]["bouts"].as_array().unwrap().len()
        });
    }

    while let Some(res) = tasks.join_next().await {
        let n = res.expect("team info task panicked");
        assert_eq!(n, 5, "every concurrent caller must see exactly 5 bouts");
    }

    let matchup_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backend_matchup WHERE detail_bagan_id = ?")
        .bind(parent)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(matchup_count, 5, "no duplicate backend_matchup rows may be inserted");
}

/// C2: Switching databases prepares outside the write lock, swaps cleanly, closes the old pool,
/// drops stale live_tatami_cache + tatami claims, and broadcasts reset events to LAN clients.
#[tokio::test]
async fn qa_c2_database_switch_clears_cache_and_notifies_lan() {
    let Some(s) = server_on_real_copy().await else { return };
    let Some(second) = crate::test_support::real_db_copy().await else { return };

    // Seed stale LAN state on tatami 9801 before the switch.
    let tatami = 9801_i64;
    s.state.live_tatami_cache.lock().await.insert(tatami, json!({ "tatami": tatami, "matchId": 123 }));
    assert!(crate::tatami_claim::claim(tatami, "owner-old", "Operator Lama", false).granted);

    let mut rx = s.state.broadcast_tx.subscribe();

    // Prepare outside write lock, swap inside write lock, close old pool, announce switch.
    let prepared = crate::db::DatabaseManager::connect_and_prepare(&second.path)
        .await
        .expect("prepare second db");
    let mut old = {
        let mut guard = s.state.db.write().await;
        std::mem::replace(&mut *guard, prepared)
    };
    if let Some(old_pool) = old.take_pool() {
        old_pool.close().await;
    }
    crate::server::announce_database_switched(None, &s.state.broadcast_tx, &s.state.live_tatami_cache).await;

    assert!(s.state.live_tatami_cache.lock().await.is_empty(), "live_tatami_cache must be cleared on DB switch");
    assert!(
        crate::tatami_claim::claim(tatami, "owner-new", "Operator Baru", false).granted,
        "stale tatami claim must be dropped on DB switch"
    );
    crate::tatami_claim::clear(tatami);

    let mut seen_types = HashSet::new();
    while let Ok(msg) = rx.try_recv() {
        if let Some(t) = msg.payload.get("type").and_then(|v| v.as_str()) {
            seen_types.insert(t.to_string());
        }
    }
    assert!(seen_types.contains("tatami_live_state"), "expected tatami_live_state close broadcast: {seen_types:?}");
    assert!(seen_types.contains("tatami_stopped"), "expected tatami_stopped broadcast: {seen_types:?}");
    assert!(seen_types.contains("bracket_updated"), "expected bracket_updated broadcast: {seen_types:?}");
    assert!(seen_types.contains("referee_updated"), "expected referee_updated broadcast: {seen_types:?}");

    // The server immediately serves requests from the newly mounted DB.
    let (code, _) = s.get("/api/events").await;
    assert_eq!(code, 200, "LAN server serves from new DB right after swap");
}

/// C2: Per-DB bulk sync try_lock rejects overlapping bulk syncs on the same DB cleanly while
/// allowing another DB path and releasing immediately on drop.
#[test]
fn qa_c2_bulk_sync_try_lock_rejects_overlap() {
    let db_a = std::path::PathBuf::from(format!("qa_bulk_a_{}.sqlite3", rand::random::<u64>()));
    let db_b = std::path::PathBuf::from(format!("qa_bulk_b_{}.sqlite3", rand::random::<u64>()));

    let guard_a = crate::sync::try_acquire_bulk_sync(Some(&db_a)).expect("first acquire succeeds");
    let err = crate::sync::try_acquire_bulk_sync(Some(&db_a)).expect_err("overlapping acquire must fail");
    assert!(err.contains("Sinkronisasi massal sedang berjalan"), "unexpected message: {err}");

    let _guard_b = crate::sync::try_acquire_bulk_sync(Some(&db_b)).expect("different DB path is independent");
    drop(guard_a);

    let _guard_a2 = crate::sync::try_acquire_bulk_sync(Some(&db_a)).expect("re-acquire after drop succeeds");
}

#[tokio::test]
async fn qa_phase2_detail_bagan_by_id_returns_team_child_bout() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let parent: i64 = 30606;
    let Some((bid,)) = sqlx::query_as::<_, (i64,)>("SELECT bagan_id FROM backend_detailbagan WHERE id = ?")
        .bind(parent).fetch_optional(&pool).await.unwrap() else { return };

    let info = s.ok("get_team_match_info", json!({ "matchId": parent })).await;
    let bout_id = info["bouts"][0]["bout_id"].as_i64().unwrap();

    // get_detail_bagan excludes team child bouts (team = 1)
    let bagan_rows = details(&s, bid).await;
    assert!(
        bagan_rows.iter().all(|m| m["id"].as_i64() != Some(bout_id)),
        "get_detail_bagan must keep team child bouts out of bracket tree"
    );

    // get_detail_bagan_by_id returns the team child bout with full details
    let child = s.ok("get_detail_bagan_by_id", json!({ "matchId": bout_id })).await;
    assert_eq!(child["id"].as_i64(), Some(bout_id));
    assert_eq!(child["team"].as_bool(), Some(true));
}

#[tokio::test]
async fn qa_phase2_category_kata_history_spans_pools_and_final() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat_id: i64 = sqlx::query_scalar("SELECT id FROM backend_nomortanding WHERE event_id = ? LIMIT 1")
        .bind(PORPROV).fetch_one(&pool).await.unwrap();
    let (a1,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_atlet (event_id, nomor_tanding_id, nama_atlet, is_priority) VALUES (?, ?, 'QA KATA ATHLETE', 0) RETURNING id"
    ).bind(PORPROV).bind(cat_id).fetch_one(&pool).await.unwrap();

    let (b_pool_a,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_bagan (event_id, nomor_tanding_id, nama_bagan, tipe_tanding, bagan_kind, pool, pool_index, round_robin, is_bob, has_vr)
         VALUES (?, ?, 'QA KATA TEST - Pool A', '1', 'pool', 2, 0, 0, 0, 0) RETURNING id"
    ).bind(PORPROV).bind(cat_id).fetch_one(&pool).await.unwrap();
    let (b_final,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_bagan (event_id, nomor_tanding_id, nama_bagan, tipe_tanding, bagan_kind, pool, round_robin, is_bob, has_vr)
         VALUES (?, ?, 'QA KATA TEST - Final', '1', 'final', 0, 0, 0, 0) RETURNING id"
    ).bind(PORPROV).bind(cat_id).fetch_one(&pool).await.unwrap();

    sqlx::query(
        "INSERT INTO backend_detailbagan (bagan_id, round, urutan, atlet1_id, kata1, vr1, vr2, hantei, selesai, team)
         VALUES (?, 1, 1, ?, 'KANKU DAI', 0, 0, 0, 1, 0),
                (?, 4, 1, ?, 'UNSU', 0, 0, 0, 1, 0)"
    )
    .bind(b_pool_a)
    .bind(a1)
    .bind(b_final)
    .bind(a1)
    .execute(&pool)
    .await
    .unwrap();

    let (code, body) = s.get(&format!("/api/category/{}/kata-history", cat_id)).await;
    assert_eq!(code, 200, "kata-history HTTP 200: {body}");
    let rows = body["data"].as_array().unwrap();
    let katas: Vec<&str> = rows
        .iter()
        .filter(|r| r["atlet1_id"].as_i64() == Some(a1))
        .filter_map(|r| r["kata1"].as_str())
        .collect();
    assert!(katas.contains(&"KANKU DAI"), "pool A kata missing: {katas:?}");
    assert!(katas.contains(&"UNSU"), "final kata missing: {katas:?}");
}

#[tokio::test]
async fn qa_phase2_festival_eligible_reports_finished_matches() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let (cat_id,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_nomortanding (event_id, nama_nomor_tanding, has_vr, is_bob)
         VALUES (?, 'FESTIVAL KATA QA PHASE2', 0, 0) RETURNING id"
    ).bind(PORPROV).fetch_one(&pool).await.unwrap();
    let (a1,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_atlet (event_id, nomor_tanding_id, nama_atlet, is_priority) VALUES (?, ?, 'FEST A', 0) RETURNING id"
    ).bind(PORPROV).bind(cat_id).fetch_one(&pool).await.unwrap();
    let (a2,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_atlet (event_id, nomor_tanding_id, nama_atlet, is_priority) VALUES (?, ?, 'FEST B', 0) RETURNING id"
    ).bind(PORPROV).bind(cat_id).fetch_one(&pool).await.unwrap();
    let (bagan_id,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_bagan (event_id, nomor_tanding_id, nama_bagan, tipe_tanding, bagan_kind, pool, round_robin, is_bob, has_vr)
         VALUES (?, ?, 'FESTIVAL KATA QA PHASE2', '1', 'festival', 1, 0, 0, 0) RETURNING id"
    ).bind(PORPROV).bind(cat_id).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO backend_detailbagan (bagan_id, round, urutan, atlet1_id, atlet2_id, pemenang, vr1, vr2, hantei, selesai, team)
         VALUES (?, 4, 1, ?, ?, '1', 0, 0, 0, 1, 0)"
    ).bind(bagan_id).bind(a1).bind(a2).execute(&pool).await.unwrap();

    let cats = s.ok("get_drawing_eligible_festival_categories", json!({ "eventId": PORPROV })).await;
    let found = cats.as_array().unwrap().iter().find(|c| c["id"].as_i64() == Some(cat_id)).unwrap();
    assert_eq!(found["finished_matches"].as_i64(), Some(1));
}

/// Requirement 1: Every Kumite repechage (perorangan and beregu) must have VR active on its
/// bracket (`has_vr = true`) and every `detail_bagan` (and team child bout), even when the main
/// category has VR disabled. Kata repechage must NOT have VR active.
#[tokio::test]
async fn qa_repechage_vr_kumite_active_kata_inactive() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;

    // 1. Kumite Perorangan (main category has_vr = false) -> repechage MUST have VR active
    let kumite_cat = make_category(&s, PORPROV, "KUMITE -67 KG PUTRA QA REP VR", 8).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [kumite_cat], "shuffleType": "random" })).await;
    let main_kumite = category_bagans(&s, PORPROV, kumite_cat).await.into_iter().find(|b| !is_referchange(b)).unwrap();
    let main_kumite_id = main_kumite["id"].as_i64().unwrap();
    assert_eq!(main_kumite["has_vr"].as_bool(), Some(false), "main kumite starts without VR");

    // Toggle VR on main category ON -> untouched unfinished bouts get vr1/vr2 = true
    s.ok("toggle_category_vr", json!({ "categoryId": kumite_cat, "hasVr": true })).await;
    let main_bouts_after_on = details(&s, main_kumite_id).await;
    assert!(
        main_bouts_after_on.iter().all(|m| m["vr1"].as_bool() == Some(true) && m["vr2"].as_bool() == Some(true)),
        "toggling category VR ON must give untouched unfinished bouts VR cards"
    );
    // Toggle back OFF before playing so main bracket is explicitly has_vr = false
    s.ok("toggle_category_vr", json!({ "categoryId": kumite_cat, "hasVr": false })).await;

    play_category(&s, PORPROV, kumite_cat).await;
    s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_kumite_id })).await;

    let rep_kumite = category_bagans(&s, PORPROV, kumite_cat)
        .await
        .into_iter()
        .find(|b| is_referchange(b))
        .expect("kumite repechage bagan");
    let rep_kumite_id = rep_kumite["id"].as_i64().unwrap();
    assert_eq!(rep_kumite["has_vr"].as_bool(), Some(true), "kumite repechage bagan MUST have has_vr = true");

    let rep_bouts = details(&s, rep_kumite_id).await;
    assert!(!rep_bouts.is_empty(), "kumite repechage must have bouts");
    for m in &rep_bouts {
        assert_eq!(m["vr1"].as_bool(), Some(true), "kumite repechage bout {} must have vr1 = true", m["id"]);
        assert_eq!(m["vr2"].as_bool(), Some(true), "kumite repechage bout {} must have vr2 = true", m["id"]);
    }

    // Play a first-round repechage bout and confirm advancing winner keeps vr1/vr2 = true on next bout
    if let Some(first_rep) = rep_bouts.iter().find(|m| playable(m)) {
        let (code, body) = play(&s, &rep_kumite, first_rep).await;
        assert_eq!(code, 200, "play repechage r1 failed: {body}");
        let after_adv = details(&s, rep_kumite_id).await;
        for next_m in after_adv.iter().filter(|m| m["selesai"] == false) {
            assert_eq!(next_m["vr1"].as_bool(), Some(true), "advanced repechage bout keeps vr1 = true");
            assert_eq!(next_m["vr2"].as_bool(), Some(true), "advanced repechage bout keeps vr2 = true");
        }
    }

    // Turning category VR OFF must NOT disable VR on the Kumite repechage bracket
    s.ok("toggle_category_vr", json!({ "categoryId": kumite_cat, "hasVr": false })).await;
    let rep_vr_still_on: bool = sqlx::query_scalar("SELECT COALESCE(has_vr, 0) FROM backend_bagan WHERE id = ?")
        .bind(rep_kumite_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(rep_vr_still_on, "Kumite repechage MUST stay has_vr = true even if category VR is toggled OFF");

    // 2. Kata Perorangan -> repechage MUST NOT have VR active
    let kata_cat = make_category(&s, PORPROV, "KATA PERORANGAN PUTRA QA REP VR", 8).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [kata_cat], "shuffleType": "random" })).await;
    let main_kata = category_bagans(&s, PORPROV, kata_cat).await.into_iter().find(|b| !is_referchange(b)).unwrap();
    let main_kata_id = main_kata["id"].as_i64().unwrap();
    play_category(&s, PORPROV, kata_cat).await;
    s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_kata_id })).await;

    let rep_kata = category_bagans(&s, PORPROV, kata_cat)
        .await
        .into_iter()
        .find(|b| is_referchange(b))
        .expect("kata repechage bagan");
    assert_eq!(rep_kata["has_vr"].as_bool(), Some(false), "kata repechage MUST have has_vr = false");
    for m in details(&s, rep_kata["id"].as_i64().unwrap()).await {
        assert_eq!(m["vr1"].as_bool(), Some(false), "kata repechage bout must have vr1 = false");
        assert_eq!(m["vr2"].as_bool(), Some(false), "kata repechage bout must have vr2 = false");
    }

    // 3. Kumite Beregu -> repechage bracket, parent bouts, and child bouts MUST all have VR active
    let team_cat = make_category(&s, PORPROV, "KUMITE BEREGU PUTRI QA REP VR", 8).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [team_cat], "shuffleType": "random" })).await;
    let main_team = category_bagans(&s, PORPROV, team_cat).await.into_iter().find(|b| !is_referchange(b)).unwrap();
    let main_team_id = main_team["id"].as_i64().unwrap();
    for _ in 0..4 {
        let open: Vec<i64> = details(&s, main_team_id)
            .await
            .into_iter()
            .filter(|m| m["team"] != true && playable(m))
            .map(|m| m["id"].as_i64().unwrap())
            .collect();
        if open.is_empty() { break; }
        for pid in open {
            play_team_match(&s, main_team_id, pid, "1").await;
        }
    }
    s.ok("generate_repechage_bracket", json!({ "mainBaganId": main_team_id })).await;
    let rep_team = category_bagans(&s, PORPROV, team_cat)
        .await
        .into_iter()
        .find(|b| is_referchange(b))
        .expect("kumite beregu repechage bagan");
    let rep_team_id = rep_team["id"].as_i64().unwrap();
    assert_eq!(rep_team["has_vr"].as_bool(), Some(true), "kumite beregu repechage MUST have has_vr = true");

    let rep_team_bouts = details(&s, rep_team_id).await;
    assert!(!rep_team_bouts.is_empty());
    for m in &rep_team_bouts {
        assert_eq!(m["vr1"].as_bool(), Some(true), "kumite beregu repechage parent bout vr1 = true");
        assert_eq!(m["vr2"].as_bool(), Some(true), "kumite beregu repechage parent bout vr2 = true");
    }
    let first_rep_team_parent = rep_team_bouts.iter().find(|m| playable(m)).unwrap()["id"].as_i64().unwrap();
    let tinfo = s.ok("get_team_match_info", json!({ "matchId": first_rep_team_parent })).await;
    for b in tinfo["bouts"].as_array().unwrap() {
        let child = s.ok("get_detail_bagan_by_id", json!({ "matchId": b["bout_id"] })).await;
        assert_eq!(child["vr1"].as_bool(), Some(true), "repechage team child bout vr1 = true");
        assert_eq!(child["vr2"].as_bool(), Some(true), "repechage team child bout vr2 = true");
    }
}

/// Requirements 2 & 3: Kumite Beregu Hikiwake tiebreak via accumulated small score (`skor kecil`),
/// plus deleting all bouts down to 0 stays at 0 (SERI) without auto-respawning bouts.
#[tokio::test]
async fn qa_team_kumite_hikiwake_small_score_and_zero_bouts() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat = make_category(&s, PORPROV, "KUMITE BEREGU PUTRI QA HIKIWAKE", 4).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bid = category_bagans(&s, PORPROV, cat).await[0]["id"].as_i64().unwrap();
    let open_parents: Vec<i64> = details(&s, bid)
        .await
        .into_iter()
        .filter(|m| m["team"] != true && playable(m))
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert!(open_parents.len() >= 2, "need at least 2 semifinal team matches");

    // Match A: 3 bouts -> AKA wins 2-0, AO wins 1-4, Hikiwake 3-3 -> wins 1-1 (1 draw), small score AKA 6 vs AO 7 -> AO wins!
    let p_a = open_parents[0];
    let info_a = s.ok("get_team_match_info", json!({ "matchId": p_a })).await;
    let bouts_a = info_a["bouts"].as_array().unwrap();
    assert_eq!(bouts_a.len(), 3, "Putri beregu starts with 3 bouts");

    s.ok("save_match_result", json!({ "input": {
        "match_id": bouts_a[0]["bout_id"], "bagan_id": bid,
        "score1": "2", "score2": "0", "pemenang": "1",
        "vr1": false, "vr2": false, "hantei": false, "selesai": true,
    }})).await;
    s.ok("save_match_result", json!({ "input": {
        "match_id": bouts_a[1]["bout_id"], "bagan_id": bid,
        "score1": "1", "score2": "4", "pemenang": "2",
        "vr1": false, "vr2": false, "hantei": false, "selesai": true,
    }})).await;
    s.ok("save_match_result", json!({ "input": {
        "match_id": bouts_a[2]["bout_id"], "bagan_id": bid,
        "score1": "3", "score2": "3", "pemenang": "3",
        "vr1": false, "vr2": false, "hantei": false, "selesai": true,
    }})).await;

    let agg = s.ok("get_team_match_info", json!({ "matchId": p_a })).await;
    assert_eq!(agg["team_aka_score"].as_i64(), Some(1));
    assert_eq!(agg["team_ao_score"].as_i64(), Some(1));
    assert_eq!(agg["team_draw_count"].as_i64(), Some(1));
    assert_eq!(agg["team_aka_points"].as_i64(), Some(6));
    assert_eq!(agg["team_ao_points"].as_i64(), Some(7));

    // finish_team_match WITHOUT override automatically picks AO ("2") via accumulated small score
    s.ok("finish_team_match", json!({ "parentMatchId": p_a })).await;
    let (pemenang, sc1, sc2, sk1, sk2, reason): (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT pemenang, score1, score2, scorekecil1, scorekecil2, win_reason FROM backend_detailbagan WHERE id = ?")
            .bind(p_a)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pemenang.as_deref(), Some("2"), "AO must win on accumulated small score (7 vs 6)");
    assert_eq!(sc1.as_deref(), Some("1"));
    assert_eq!(sc2.as_deref(), Some("1"));
    assert_eq!(sk1.as_deref(), Some("6"));
    assert_eq!(sk2.as_deref(), Some("7"));
    assert_eq!(reason.as_deref(), Some("small_score"));

    // Match B: delete ALL bouts down to 0 -> stays at 0 (no respawn), finish without override rejected
    let p_b = open_parents[1];
    let info_b = s.ok("get_team_match_info", json!({ "matchId": p_b })).await;
    for b in info_b["bouts"].as_array().unwrap() {
        s.ok("delete_team_bout", json!({ "boutId": b["bout_id"] })).await;
    }
    let after_zero = s.ok("get_team_match_info", json!({ "matchId": p_b })).await;
    assert_eq!(after_zero["bouts"].as_array().unwrap().len(), 0, "deleting all bouts must stay at 0 (not respawn)");
    assert_eq!(after_zero["active_bout_round"].as_i64(), Some(0));

    let (code_tie, _) = s.cmd("finish_team_match", json!({ "parentMatchId": p_b })).await;
    assert_ne!(code_tie, 200, "0 bouts without winnerOverride is SERI and must not auto-advance");

    // Adding a bout back starts cleanly at round 1
    let added = s.ok("add_team_bout", json!({ "parentMatchId": p_b })).await;
    assert_eq!(added["round"].as_i64(), Some(1));
}

/// Requirement 4: Team members can be assigned on Kumite Beregu bouts even before referees are
/// assigned or Chief Referee approves the panel (`draft` / no panel).
#[tokio::test]
async fn qa_team_kumite_pre_approval_lineup_allowed() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;
    let cat = make_category(&s, PORPROV, "KUMITE BEREGU PUTRA QA LINEUP", 4).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    let bid = category_bagans(&s, PORPROV, cat).await[0]["id"].as_i64().unwrap();
    let parent = details(&s, bid).await.into_iter().find(playable).unwrap();
    let parent_id = parent["id"].as_i64().unwrap();

    // Ensure no referee panel exists yet (unapproved / no referee assigned)
    let panel_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ambrilindo_bout_panel WHERE detail_bagan_id = ?")
        .bind(parent_id)
        .fetch_one(&pool)
        .await
        .unwrap_or(0);
    assert_eq!(panel_count, 0, "no referee panel assigned yet");

    // Add real team member candidates under AKA and AO contingents
    let (aka_utusan, ao_utusan): (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT a1.utusan_id, a2.utusan_id FROM backend_detailbagan d
         LEFT JOIN backend_atlet a1 ON d.atlet1_id = a1.id
         LEFT JOIN backend_atlet a2 ON d.atlet2_id = a2.id
         WHERE d.id = ?"
    )
    .bind(parent_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let (mem_aka,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_atlet (event_id, nomor_tanding_id, utusan_id, nama_atlet, is_priority, additional_code)
         VALUES (?, ?, ?, 'ANGGOTA AKA 1', 0, 'MEMBER_1') RETURNING id"
    ).bind(PORPROV).bind(cat).bind(aka_utusan).fetch_one(&pool).await.unwrap();
    let (mem_ao,): (i64,) = sqlx::query_as(
        "INSERT INTO backend_atlet (event_id, nomor_tanding_id, utusan_id, nama_atlet, is_priority, additional_code)
         VALUES (?, ?, ?, 'ANGGOTA AO 1', 0, 'MEMBER_1') RETURNING id"
    ).bind(PORPROV).bind(cat).bind(ao_utusan).fetch_one(&pool).await.unwrap();

    let info = s.ok("get_team_match_info", json!({ "matchId": parent_id })).await;
    let bout1_id = info["bouts"][0]["bout_id"].as_i64().unwrap();

    s.ok("assign_bout_athletes", json!({ "input": {
        "bout_id": bout1_id,
        "aka_atlet_id": mem_aka,
        "ao_atlet_id": mem_ao,
        "aka_custom_name": null,
        "ao_custom_name": null,
    }})).await;

    let updated = s.ok("get_team_match_info", json!({ "matchId": parent_id })).await;
    assert_eq!(updated["bouts"][0]["atlet1_id"].as_i64(), Some(mem_aka));
    assert_eq!(updated["bouts"][0]["atlet2_id"].as_i64(), Some(mem_ao));
    assert_eq!(updated["bouts"][0]["atlet1_nama"].as_str(), Some("ANGGOTA AKA 1"));
    assert_eq!(updated["bouts"][0]["atlet2_nama"].as_str(), Some("ANGGOTA AO 1"));
}

/// Requirement 5: Every Kumite mouse stick input is saved in real time to SQLite (including
/// 1-judge non-scoring presses, while match clock runs, YAME, Hantei, and Uji Stick).
#[tokio::test]
async fn qa_kumite_stick_log_persists_all_modes_including_single_judge() {
    let Some(s) = server_on_real_copy().await else { return };
    let match_id = 99001_i64;
    let tatami = 4_i32;

    let cases = [
        ("match", true, 1, "aka", 1, "a", "1 JURI (AKA YUKO)", "none"),
        ("yame", false, 2, "ao", 2, "k", "YAME · 1 JURI (AO WAZA)", "none"),
        ("hantei", false, 3, "aka", 1, "m", "HANTEI 1–0", "aka"),
        ("check", false, 4, "ao", 3, "x", "UJI J4 AO IPPON", "ao"),
    ];

    for (idx, (mode, running, judge, side, level, key_char, result, tone)) in cases.iter().enumerate() {
        let id = s.ok("record_stick_event", json!({ "input": {
            "event_id": PORPROV,
            "bagan_id": 1,
            "detail_bagan_id": match_id,
            "tatami_number": tatami,
            "session_id": "qa-session-1",
            "incident_id": (idx + 1) as i64,
            "mode": mode,
            "match_clock": "01:45",
            "wall_time": "10:15:00",
            "timer_running": running,
            "judge": judge,
            "side": side,
            "level": level,
            "key_char": key_char,
            "votes_json": format!("[{{\"side\":\"{side}\",\"level\":{level}}},null,null,null]"),
            "result": result,
            "tone": tone,
        }})).await;
        assert!(id.as_i64().unwrap_or(0) > 0, "record_stick_event must return inserted row id");
    }

    let logs = s.ok("get_stick_logs", json!({ "matchId": match_id, "tatamiNumber": tatami, "limit": 50 })).await;
    let rows = logs.as_array().expect("logs array");
    assert_eq!(rows.len(), 4, "all 4 modes including single-judge & uji stick must be persisted");
    // Newest-first ordering
    assert_eq!(rows[0]["mode"].as_str(), Some("check"));
    assert_eq!(rows[0]["key_char"].as_str(), Some("x"));
    assert_eq!(rows[1]["mode"].as_str(), Some("hantei"));
    assert_eq!(rows[2]["mode"].as_str(), Some("yame"));
    assert_eq!(rows[3]["mode"].as_str(), Some("match"));
    assert_eq!(rows[3]["timer_running"].as_bool(), Some(true));
    assert_eq!(rows[3]["result"].as_str(), Some("1 JURI (AKA YUKO)"));
}

/// Requirement 6: Coach VR tab stays synced with Control Panel across Kumite Beregu bouts —
/// live-state fallback resolves the active child bout (with VR enabled & fresh cards per bout)
/// and saving a child bout never wipes live_tatami_cache.
#[tokio::test]
async fn qa_coach_vr_team_live_state_and_bout_transition() {
    let Some(s) = server_on_real_copy().await else { return };
    let pool = s.pool().await;

    let cat = make_category(&s, PORPROV, "KUMITE BEREGU PUTRA QA COACH VR", 4).await;
    s.ok("execute_drawing_bagan", json!({ "eventId": PORPROV, "categoryIds": [cat], "shuffleType": "random" })).await;
    s.ok("toggle_category_vr", json!({ "categoryId": cat, "hasVr": true })).await;

    let bid = category_bagans(&s, PORPROV, cat).await[0]["id"].as_i64().unwrap();
    let parent = details(&s, bid).await.into_iter().find(playable).unwrap();
    let parent_id = parent["id"].as_i64().unwrap();

    let info = s.ok("get_team_match_info", json!({ "matchId": parent_id })).await;
    let bouts = info["bouts"].as_array().unwrap();
    let b1_id = bouts[0]["bout_id"].as_i64().unwrap();
    let b2_id = bouts[1]["bout_id"].as_i64().unwrap();

    // Use a real tatami of PORPROV (ensure tatami 1 exists and run notify_match_running like ControlPanel does)
    let tatami = 1_i64;
    let _ = sqlx::query(
        "INSERT OR IGNORE INTO backend_tatami (event_id, tatami_number) VALUES (?, ?)"
    )
    .bind(PORPROV).bind(tatami).execute(&pool).await;
    s.ok("notify_match_running", json!({ "matchId": b1_id, "tatami": tatami })).await;

    // Cold DB fallback for GET /api/tatami/1/live-state must return Bout 1 (child bout!) with VR active
    s.state.live_tatami_cache.lock().await.remove(&tatami);
    let (code, body) = s.get(&format!("/api/tatami/{tatami}/live-state")).await;
    assert_eq!(code, 200, "live-state HTTP 200: {body}");
    let d1 = &body["data"];
    assert_eq!(d1["matchId"].as_i64(), Some(b1_id), "must resolve active child bout ID, not parent");
    assert_eq!(d1["vrEnabled"].as_bool(), Some(true), "VR must be enabled on Coach VR fallback");
    assert_eq!(d1["aka"]["vr"].as_bool(), Some(false), "AKA card held -> live state vr=false (not used)");
    assert_eq!(d1["ao"]["vr"].as_bool(), Some(false), "AO card held -> live state vr=false (not used)");
    assert_eq!(d1["isTeamMatch"].as_bool(), Some(true));
    assert_eq!(d1["activeBoutRound"].as_i64(), Some(1));
    assert_eq!(d1["totalBouts"].as_i64(), Some(5));

    // Seed active live cache (as Control Panel does), confirm notify_match_running for same bout preserves it
    s.state.live_tatami_cache.lock().await.insert(tatami, json!({
        "tatami": tatami, "matchId": b1_id, "vrEnabled": true, "aka": { "vr": true }, "ao": { "vr": false }
    }));
    s.ok("notify_match_running", json!({ "matchId": b1_id, "tatami": tatami })).await;
    assert!(
        s.state.live_tatami_cache.lock().await.contains_key(&tatami),
        "notify_match_running for same bout must NOT wipe active live_tatami_cache"
    );

    // Save Bout 1 (AKA spends VR card) -> must NOT wipe live_tatami_cache either
    s.ok("save_match_result", json!({ "input": {
        "match_id": b1_id, "bagan_id": bid,
        "score1": "3", "score2": "1", "pemenang": "1",
        "vr1": false, "vr2": true, "hantei": false, "selesai": true,
    }})).await;
    assert!(
        s.state.live_tatami_cache.lock().await.contains_key(&tatami),
        "saving a team child bout must NOT wipe live_tatami_cache"
    );

    // Cold DB fallback now advances automatically to Bout 2 with fresh VR cards
    s.state.live_tatami_cache.lock().await.remove(&tatami);
    let (code2, body2) = s.get(&format!("/api/tatami/{tatami}/live-state")).await;
    assert_eq!(code2, 200, "live-state Bout 2 HTTP 200: {body2}");
    let d2 = &body2["data"];
    assert_eq!(d2["matchId"].as_i64(), Some(b2_id), "must advance to Bout 2 child ID");
    assert_eq!(d2["vrEnabled"].as_bool(), Some(true), "VR must stay enabled on Bout 2");
    assert_eq!(d2["aka"]["vr"].as_bool(), Some(false), "Bout 2 AKA starts with fresh VR card");
    assert_eq!(d2["ao"]["vr"].as_bool(), Some(false), "Bout 2 AO starts with fresh VR card");
    assert_eq!(d2["activeBoutRound"].as_i64(), Some(2));
}

/// The day and tatami filters of every laptop read the schedule again when somebody changes it.
#[tokio::test]
async fn qa_schedule_changes_tell_every_laptop() {
    let Some(s) = server_on_real_copy().await else { return };
    let mut rx = s.state.broadcast_tx.subscribe();
    let mut told = || {
        let mut n = 0;
        while let Ok(msg) = rx.try_recv() {
            n += usize::from(msg.payload["type"] == "bracket_updated");
        }
        n
    };
    let day = s.ok("add_timetable_day", json!({ "eventId": PORPROV })).await;
    assert_eq!(told(), 1, "add a day");
    s.ok("save_timetable_data", json!({ "eventId": PORPROV, "payload": { "days": [{ "day_id": day["id"], "tanggal": null, "rows": [] }] } })).await;
    assert_eq!(told(), 1, "save");
    s.ok("delete_timetable_day", json!({ "dayId": day["id"] })).await;
    assert_eq!(told(), 1, "delete a day");
    let tatami = s.ok("create_tatami", json!({ "eventId": PORPROV, "tatamiNumber": 91 })).await;
    told();
    s.ok("update_tatami_number", json!({ "tatamiId": tatami["id"], "newNumber": 92 })).await;
    assert_eq!(told(), 1, "renumber a tatami");
    s.ok("delete_tatami", json!({ "tatamiId": tatami["id"] })).await;
    assert_eq!(told(), 1, "delete a tatami");
}

/// Festival roster: categories stay where somebody put them; without that they are sorted.
#[tokio::test]
async fn qa_festival_roster_keeps_a_manual_order() {
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let ev: Option<i64> = sqlx::query_scalar(
        "SELECT event_id FROM backend_nomortanding WHERE UPPER(nama_nomor_tanding) LIKE '%FESTIVAL%' GROUP BY event_id ORDER BY COUNT(*) DESC LIMIT 1",
    )
    .fetch_optional(&t.pool())
    .await
    .unwrap();
    let Some(ev) = ev else { return };
    let order = |d: &crate::models::FestivalRosterData| -> HashMap<String, Vec<i64>> {
        d.sections.iter().map(|s| (s.tatami_id.to_string(), s.categories.iter().map(|c| c.id).collect())).collect()
    };
    let before = t.db.get_festival_roster_data(ev).await.unwrap();
    assert!(!before.manual_order);
    let sorted = order(&before);
    assert!(sorted.values().any(|v| v.len() > 1), "needs a tatami with several categories");
    let mut turned = sorted.clone();
    turned.values_mut().for_each(|v| v.reverse());
    let save = |tatami_assignments, manual_order| crate::models::FestivalRosterState {
        tatami_assignments,
        athlete_pairings: HashMap::new(),
        mix_groups: Vec::new(),
        format: None,
        manual_order,
    };

    // Jadwal moves categories without saying anything about their order: still sorted.
    t.db.save_festival_roster_state(ev, save(turned.clone(), None)).await.unwrap();
    assert_eq!(order(&t.db.get_festival_roster_data(ev).await.unwrap()), sorted);

    t.db.save_festival_roster_state(ev, save(turned.clone(), Some(true))).await.unwrap();
    let after = t.db.get_festival_roster_data(ev).await.unwrap();
    assert!(after.manual_order);
    assert_eq!(order(&after), turned);
    // A later save from Jadwal keeps the choice.
    t.db.save_festival_roster_state(ev, save(turned.clone(), None)).await.unwrap();
    assert_eq!(order(&t.db.get_festival_roster_data(ev).await.unwrap()), turned);

    t.db.save_festival_roster_state(ev, save(turned, Some(false))).await.unwrap();
    assert_eq!(order(&t.db.get_festival_roster_data(ev).await.unwrap()), sorted);
}

/// Kop surat: "" takes the logo away, a save that says nothing about the logo keeps it.
#[tokio::test]
async fn qa_kop_surat_logo_can_be_removed() {
    let Some(t) = crate::test_support::real_db_copy().await else { return };
    let ev: i64 = sqlx::query_scalar("SELECT id FROM backend_event ORDER BY id LIMIT 1").fetch_one(&t.pool()).await.unwrap();
    let save = |logo: Option<&str>| t.db.save_kop_surat(ev, "Panitia".into(), "GOR".into(), String::new(), logo.map(String::from));
    save(Some("/img/perguruan/forki.webp")).await.unwrap();
    save(None).await.unwrap();
    assert_eq!(t.db.get_kop_surat(ev).await.unwrap().unwrap().logo.as_deref(), Some("/img/perguruan/forki.webp"));
    save(Some("")).await.unwrap();
    assert_eq!(t.db.get_kop_surat(ev).await.unwrap().unwrap().logo, None);
}
