# AGENTS.md — Ambrilindo Workspace

Last verified against source: 2026-10-05. If code and this file disagree, trust the code.

## 1. What is here

Two **separate Django projects** (each has its own git repo). They share no DB and no code. They talk only over HTTP.

| Path | Role | Runs where |
|---|---|---|
| `ambrilindo/ambrilindo/` | Local tournament scoring app (karate: tatami, bagan, jury, scoreboard) | Operator laptop, LAN only |
| `ambrilindo_web/ambrilindo_web_pub/` | Public portal (registration, rankings, live brackets) | Fly.io, `www.ambrilindo.com` |

Names used below: **LOCAL** = `ambrilindo`, **WEB** = `ambrilindo_web_pub`.

## 2. Stack and run

| | LOCAL | WEB |
|---|---|---|
| Python / Django | 3.x / 5.2.2 | 3.11 / 5.2 |
| Server | Daphne (ASGI) | gunicorn + UvicornWorker (ASGI) |
| DB | SQLite `db.sqlite3` | SQLite (WAL); `SQLITE_PATH=/data/db.sqlite3` on Fly |
| Channel layer | InMemory | Redis if `REDIS_URL`, else InMemory |
| Settings | `ambrilindo/settings.py` | `ambrilindo_web/settings.py` |
| venv | `ambrilindo/venv` | `ambrilindo_web/venv` |
| Tests | none (`backend/tests.py` empty) | none |

OS is Windows + PowerShell. Run commands:

```powershell
# LOCAL (port 8000). .env must set HOSTED_API_TOKEN or startup fails.
cd ambrilindo\ambrilindo; ..\venv\Scripts\python manage.py runserver

# WEB (port 8001 = LOCAL's default sync target). Set DEBUG=true for local dev.
cd ambrilindo_web\ambrilindo_web_pub; ..\venv\Scripts\python manage.py runserver 8001

# Checks before saying "done"
python manage.py check
python manage.py makemigrations --check   # only if models changed
```

Deploy (WEB only): `Dockerfile` + `fly.toml`. The container runs `migrate` on start.

## 3. Code map

Each project has one Django app, `backend/`.

**LOCAL**
- `backend/views.py` (~9,800 lines). All views live here. Search it by function name; do not read the whole file.
- `backend/consumers.py`: 9 WebSocket consumers, one per tatami screen. Routes are in `backend/routing.py`.
- `backend/sync_service.py`: pushes and pulls data to and from WEB. Also picks the sync target.
- `backend/utils.py`: `SyncQueue` worker, `send_to_hosted`, `get_kode_realtime`, round/final label helpers.
- `backend/apps.py`: `ready()` starts the SyncQueue retry thread.
- `database/sync_target.json`: target server picked at runtime (`local` / `production` / `custom`). This overrides `HOSTED_BASE_URL`.
- `database/event_mapping.json`: maps local event ids to WEB event ids.

**WEB**
- `backend/views/__init__.py` (~3,500 lines) plus `api.py`, `sync.py`, `auth.py`, `kontingen.py`, `landing.py`, `penataran.py`, `tenis_meja.py`.
- `backend/decorators.py`: `@role_required('admin' | 'kontingen')`.
- `backend/utils/email.py` (Resend) and `backend/utils/fonnte.py` (Meta WhatsApp Cloud API; the name is legacy).
- `backend/signals.py`: deletes the `realtime_bagan:{bagan_id}` cache entry when a DetailBagan is saved or deleted.
- SSE endpoints: `landing.py` `bagan_live_sse`, `event_roster_live_sse`.

## 4. Sync contract (most fragile area)

Auth (since 2026-11-15, `backend/sync_auth.py` in WEB):
- **Desktop** sends `Authorization: License <license token>` + `X-Device-Id` (`SyncService::auth_headers` in `src-tauri/src/sync.rs`). WEB verifies its own Ed25519 signature, that the license is active on that device, and limits every sync endpoint to the events in `EventSyncGrant` (admin: Lisensi Desktop → "Event web"). Other events: 403 `event_not_granted`; the desktop queue then pauses 5 min.
- **Legacy** `Authorization: Bearer <API_TOKEN>` (old LOCAL Django, older desktop builds) still works while `SYNC_ALLOW_LEGACY_TOKEN=true` and can reach every event. Each call is logged in `SyncAuditLog`; switch the flag off once the admin page shows no legacy calls.
- Every lookup by `kode_realtime` must stay scoped to the allowed events (`sync_auth.scope_matches` / `bagan__event=event`).

**Live path (queued):** views call `send_to_hosted_async()` (`utils.py`). That writes a `SyncQueue` row, and a single worker sends rows in FIFO order.
- `api/status/`, `api/result/`, `api/final-result/`, `api/edit-bagan/` → handlers in `views/api.py`.
- Rows are skipped unless `Event.is_live_sync_enabled=True`.
- A network error stops the queue (strict FIFO). An HTTP 400/404, or 5 retries, sets the row to `abandoned`.
- A retry thread runs every 15 s.

**Bulk path (direct `requests`, in `sync_service.py`):**

| LOCAL function | WEB endpoint | WEB handler (`views/sync.py`) |
|---|---|---|
| `fetch_hosted_events` | GET `api/sync/events/` | `list_events_api` |
| `pull_athletes_from_hosted` | GET `api/sync/export-atlet/<pk>/` | `export_event_athletes_api` |
| `push_bagan_to_hosted` | POST `api/sync/push-bagan/` | `receive_bagan_sync` |
| `force_sync_results_to_hosted` | POST `api/sync/force-results/` | `force_sync_results_api` |
| `push_roster_to_hosted` | POST `api/sync/push-roster/` | `receive_roster_sync` |
| `push_tatami_live_status` | POST `api/sync/tatami-status/` | `update_tatami_status_api` |

**Match key:** `kode_realtime = "{event_code}-{bagan.pk}-{detail_bagan.pk}"`, built by `get_kode_realtime()` in LOCAL `utils.py`. WEB stores it on `Bagan` and `DetailBagan`.

**Schemas differ. Do not mix them up.**

| | LOCAL | WEB |
|---|---|---|
| `DetailBagan.atlet1/atlet2` FK | `Atlet` | `DetailAtlet` |
| Bagan rankings | `juara_1..3b` + `peringkat_5..8` | `juara_1..3b` only |
| DetailBagan-only fields | `kode`, `hantei`, `team`, `assigned_tatami` | `kode_realtime`, `running`, `ring`, `tanggal`, `umpire`, ... |

If you change a payload field, update the sender (LOCAL) and the receiver (WEB) in the same change.

**Desktop live queue (`src-tauri/src/db.rs` `enqueue_live_sync`, `sync.rs` `process_sync_queue`), verified 2026-11-15:**
- **Inserts must fill every column.** The real DB's `backend_syncqueue` was made by Django, with `retry_count`, `created_at` and `updated_at` all `NOT NULL` and no default. Always go through `enqueue_live_sync`, which fills them and logs a failed insert instead of swallowing it.
- **`api/result/` is queued only for a finished bout**, never for team child bouts. The web always marks a result finished.
- **The result payload carries:** `next_kode_realtime`, `target_slot`, `next_vr1/2` (from `live_next_target`, which mirrors the advancement rules), and a `msg_id` the web uses to drop resends.
- **`api/final-result/`** is sent only by a round-4 bout that crowns the category (not a pool semifinal, repechage or round robin).
- **One sender per DB at a time** (`queue_run_for` + `try_lock`). Rows are claimed atomically. A 403 with `code: event_not_granted` pauses only that event for 5 min (`EVENT_BLOCKS`); any other 401/403 (license refused) pauses the whole queue for 5 min. "Kirim sekarang" clears both.
- **FIFO per event (2026-11-19):** one event's held head never holds another event's rows. Before this, a 403 on a dummy event held all 235 PORPROV rows for a whole afternoon. The Sinkronisasi page lists other events' held heads (`get_sync_queue_heads`), with a button that turns their live sync off.
- **Referchange reaches the web by itself (2026-11-19):** generate / generate ulang / hapus referchange (app and LAN, `DatabaseManager::generate_repechage_and_queue` / `delete_repechage_and_queue`) queue an `api/sync/push-bagan/` row with the whole category (`SyncService::queue_category_push`), ahead of the referchange results. `replace_bouts` (referchange kodes) makes the web drop bouts no longer sent. The referchange bagan gets its own kode at insert, so `get_bagans` never renumbers the event's kodes. Live sync off or no linked event: nothing queued, the operator is told to send by hand.
- **Team matches (beregu), 2026-11-20:**
  - The tatami and the web follow the team match (the parent), never its bouts: `notify_match_running` maps a bout id to its parent, and a saved bout keeps the tatami on the parent.
  - Each saved bout queues a tatami-status with "· Beregu P3/5" in the label and `current_score` "2-1". The web stores it in `Tatami.current_score` and shows it on the live tatami card and the bracket's LIVE pill (SSE `team_progress`).
  - `finish_team_match` refuses a result the unplayed bouts could still turn, unless `allow_unplayed` is set (the "sisa partai tidak dimainkan" checkbox: kiken / disqualification).
  - A bout of a decided team match is locked.
  - "Reset control panel" (`reset_team_match`) clears every bout (the roster stays) and undoes a decided result through the normal reopen path: the winner is taken back and `api/reopen/` is queued. It is refused when the winner already played on. "Reset partai" is the old per-bout reset.
  - Test: `qa_team_match_reset_progress_and_guards`.
- **Force sync supersedes the queue:** after a successful "Kirim ulang semua hasil" (mirror push), the event's unsent rows queued before the push become `superseded` (counted under Terkirim, cleaned with synced rows), except the newest tatami-status per tatami (`supersede_queued_rows`). Tests: `sync_queue_tests.rs` (fake web, no Django).
- **Strict FIFO, retry until sent (2026-11-17):** the oldest `pending`/`failed` row of an event with live sync on goes first. Any failure (offline, 5xx, 400/404 "Ditolak web", other 4xx) leaves it `failed` at the head and nothing of that event behind it is sent; rows are never `abandoned` any more (old `abandoned` rows stay out of the queue). A 404 because the bagan was not pushed yet goes through after "Kirim bagan". "Lewati" (`mark_sync_item_synced`) is the only way past a row the web will never accept. There is no per-row send or delete.
- **Worker (`spawn_sync_worker`):** 2 s tick. With "Kirim otomatis" on (`sync_target.json` `auto_send`, default on, kept by `set_sync_config`) it sends, backing off 2, 4, 8 … 60 s after a failed head; saves still kick a send at once. Off: nothing is sent until "Kirim sekarang" (`send_sync_queue_now` → `SyncService::send_now`). Every tick it emits `sync_queue_changed` when `queue_fingerprint` changes, so the Sinkronisasi page never polls.
- **No global DB mutex (2026-11-22, C2):** `DesktopState.db` (`lib.rs`) and `AppState.db` (`server.rs`) use `Arc<tokio::sync::RwLock<DatabaseManager>>` with `db_snapshot()` cloning the lightweight handle (`SqlitePool` + paths) and dropping the read lock immediately — never hold a DB lock across queries, exports, or web HTTP calls. Switching DBs prepares via `DatabaseManager::connect_and_prepare` outside the write lock, swaps atomically, closes the old pool in the background, and clears `live_tatami_cache` + `tatami_claim::clear_all()` (`server::announce_database_switched`). SQLite pool uses WAL, `max_connections(16)`, `busy_timeout(15s)`, `acquire_timeout(10s)`. Bulk web sync (`pull_athletes_from_hosted`, `push_bagan_to_hosted`, `push_roster_to_hosted`, `force_sync_results_to_hosted`) uses a per-DB `try_acquire_bulk_sync` guard so overlapping calls fail fast without stalling LAN tablets. Synchronous Excel generation/parsing and file dialogs run on `spawn_blocking`.
- **Write transactions use `BEGIN IMMEDIATE`.** A deferred transaction loses a save with SQLITE_BUSY_SNAPSHOT ("database is locked") when the worker or concurrent LAN requests write at the same time. Multi-write helpers (`delete_contingent`, `delete_perguruan`, `notify_match_running`, `save_kop_surat`, `get_team_match_info` lazy bout init, `assign_bout_athletes`, `add_team_bout`, `delete_team_bout`, `set_bout_status`, `set_bout_judges`, `reset_bout_panel`, `snapshot_bout_panel`) all run inside `BEGIN IMMEDIATE`.
- **HTTP:** one shared client (`TimedClient`, per-request timeout). The worker is a task on the Tauri async runtime, not its own thread.
- **End-to-end tests against a real local web** (throw-away DB, never production):
  ```
  cargo test --lib web_e2e -- --ignored --test-threads=1
  ```
  Run from `src-tauri/`. Needs `../ambrilindo_web/ambrilindo_web_pub` + venv, or `AMBRILINDO_WEB_DIR`.

## 5. Auth and roles

- **LOCAL:** session login. `Role` is OneToOne with User; `role_type` is one of `admin`, `admin_tatami`, `jury`. View-only screens use the session keys `view_only_role`, `view_only_tatami_pk`, `view_only_event_pk` (set in `views.py` `auth()`). Auth checks are inline in each view.
- **WEB:** session login with `EmailBackend` (`backend/backends.py`). Roles are boolean flags on `UserType` (`is_admin`, `is_manager`, `is_wasit`, `is_admin_table`, ...). Template views use `@role_required`. Machine-to-machine endpoints use `check_auth()` and `@csrf_exempt`.

## 6. Conventions

- Domain terms are Bahasa Indonesia: `bagan` (bracket), `atlet`, `utusan` / `kontingen` (delegation), `perguruan` (club), `nomor_tanding` (event category), `tatami`, `wasit` (referee), `juara`. Keep these names; do not translate them.
- Almost every FK is `null=True`. Guard every dereference: `if obj.fk and obj.fk.field`.
- No DRF. Responses use `JsonResponse({'status': 'success', ...})` or `JsonResponse({'error': '...'}, status=4xx)`.
- Wildcard imports (`from .models import *`, `from .views import *`) are used everywhere. Check for name collisions before adding a new top-level name.
- Comments and log messages are often in Indonesian. Match the language of the surrounding code.
- Static files: WhiteNoise. WEB media goes to S3 when `AWS_STORAGE_BUCKET_NAME` and `AWS_ACCESS_KEY_ID` are set (`USE_S3=false` forces local storage).
- **UI Consistency Rule (MANDATORY)**: All views, channels, tables, and modal dialogs across the desktop app (`ambrilindo_desktop`) MUST strictly adhere to the unified design system established in `data-atlet` (`RosterView.svelte`):
  - **Outer Frame**: `h-full flex flex-col p-6 select-none bg-[#14161b] text-zinc-200 overflow-hidden font-sans relative`.
  - **Header Bar**: Upper-case bold title (`text-xl font-black text-white tracking-tight`), count pill badge (`px-2 py-0.5 rounded text-[11px] font-mono font-bold bg-white/[0.06] text-zinc-300 border border-white/[0.1]`), subtitle (`text-xs text-zinc-400 mt-1 font-normal`), primary action button (`h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md`), secondary button (`h-9 px-3.5 bg-white/[0.04] text-zinc-200 border border-white/[0.1] font-semibold text-xs rounded-xl`).
  - **KPI Stats Cards**: 5-column responsive strip (`grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 gap-3 my-4 shrink-0`), card container (`bg-[#181a20] border border-white/[0.08] rounded-xl p-3 flex flex-col justify-between`), title (`text-[10px] font-bold tracking-wider uppercase`), number (`text-2xl font-black font-mono text-white`), unit suffix (`text-[10px] font-mono text-zinc-500`).
  - **Toolbar**: Quick status filter pills (`px-3 py-1.5 rounded-lg text-xs font-semibold transition border`), fuzzy select / select dropdowns, search input with clear button (`w-56 bg-[#181a20] text-xs text-white pl-8 pr-7 py-1.5 rounded-xl border border-white/[0.1] focus:border-white`).
  - **Bulk Action Floating Bar**: When items are checked (`bg-[#181a20] border border-white/20 rounded-xl px-4 py-2 mb-3 flex items-center justify-between shadow-lg`).
  - **Data Table**: Container (`flex-1 overflow-y-auto min-h-0 rounded-2xl border border-white/[0.08] bg-[#181a20] shadow-lg flex flex-col`), sticky table header (`bg-[#111215] text-zinc-400 font-mono text-[11px] uppercase tracking-wider sticky top-0 z-10 border-b border-white/[0.08]`), row hover (`hover:bg-white/[0.02]`), row selection (`bg-white/[0.04]`), action icon buttons (`p-1.5 text-zinc-400 hover:text-white rounded-lg hover:bg-white/[0.08] transition`).
  - **Pagination Footer**: `bg-[#111215] border-t border-white/[0.08] px-4 py-2.5 flex items-center justify-between text-xs text-zinc-400 shrink-0`.
  - **Modals**: Backdrop (`fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-xs`), container (`bg-[#181a20] border border-white/10 rounded-2xl p-6 shadow-2xl`), primary button (`h-9 px-4 bg-white text-black hover:bg-zinc-200 font-bold text-xs rounded-xl shadow-md`).
  - **Never deviate or introduce random divergent UI styles unless the user explicitly requests changes.**
  - **Approved exceptions (2026-11-15, user request):** the Tatami channel (`TatamiManagerView.svelte`) uses a card grid, one card per tatami, instead of the data table (venues have few tatami). The shell has no event rail any more: events are switched from the header of `ChannelSidebar.svelte`, and navigation items use icons with plain labels ("Atlet", "Nomor tanding"), not `#slug` names. The landing (`LandingGateway.svelte`) uses two role cards with network settings collapsed. The Atlet channel (`RosterView.svelte`) merges the KPI cards and status pills into one row of clickable stat cards (they are the filter), puts search first, uses sentence-case 12px table headers, secondary info as muted text instead of badges, and a star button for seed; table text is selectable. The Kontingen (`ContingentManagerView.svelte`), Perguruan (`PerguruanManagerView.svelte`) and Nomor tanding (`NomorTandingView.svelte`) channels follow the same pattern. The Jadwal channel (`TimetableEditorView.svelte`) keeps its grid editor but adds place mode (click a category in the pool, then an empty cell), a per-tatami ⋮ menu, actionable "Belum terjadwal"/"Bentrok" stats, and registers with `src/lib/unsavedGuard.svelte.ts` so the shell asks before leaving unsaved edits. HTML5 drag-and-drop does not work in the Tauri window (Tauri file-drop default), so use click-based pick-and-place. Wasit dan juri (`WasitManagerView.svelte`) follows the list pattern (stat-card filters Semua/Aktif/Non-aktif/Tanpa foto; columns Wasit, Asal, Lisensi, Status). Hasil group: the "Buku hasil" channel was removed (the booklet lives in the Cetak hub, `PrintCenterView.svelte`; `ResultsBookletView.svelte` stays for Cetak and the LAN `/results-booklet` route). Juara per bagan and Juara umum use stat-card filters / a medal tally, sentence-case headers and muted secondary text. Sinkronisasi web (`SyncMonitorView.svelte`) shows setup as three numbered cards (Server web, Event web, Live sync switch), one bulk row (Tarik atlet / Kirim bagan / Kirim roster / Kirim ulang semua hasil), and the queue with the "Kirim otomatis" switch, "Kirim sekarang", one status line (all sent / sending / held at #id with the reason and next retry / switch off), stat-card filters and icon+text status; rows offer only "Lewati" and the payload view. The page is live (reloads on `sync_queue_changed`), with no auto-refresh option or refresh button; no `alert()`. Data master (`DataMasterView.svelte`) has clickable count cards instead of the 8 shortcut cards (the sidebar already links every channel), a compact backup card, and a plain list of clean-up rows, with Reset total and Hapus event set apart. Drawing manual (`ManualDrawingModal.svelte`) is a **free feature (no license check)**. It has its own "Manual" button in the sidebar's Bagan header, separate from the licensed "Drawing" button. It covers one prestasi category with at most 64 athletes, drawn as 1, 2 or 4 pools (default as the random drawing: ≤16 → 1, ≤32 → 2, else 4; each pool 2–16 athletes). With 2+ pools the save also creates the "- Final" bagan (pool = 0) through `insert_pool_set`, the same helper the random drawing uses, so pool winners advance exactly as there. The placement step is a bracket per pool (pool tabs; 16 besar → final, SVG connectors): click an athlete in the list, then a round-1 slot (empty slot = BYE). Later rounds are a live preview from `preview_manual_drawing_bagan`, with BYE winners shown already advanced. Same-kontingen/perguruan bouts get a warning but can still be saved. A bout that could never be played (one side empty while the other still has a bout to win, `unreachable_bouts` in `bracket.rs`) is marked "Tanpa lawan", and the save is blocked in both the UI and the backend. The backend reuses `build_bracket_from_assignment`, so BYEs and VR match the random drawing. Apply it to the remaining list channels too.
  - **Cetak hub and Tatami stop (2026-11-16, user request):** Cetak (`PrintCenterView.svelte`) holds every printout: a document picker (Buku hasil turnamen / Roster Bagan), the Kop surat & venue editor (moved out of Jadwal; line 1 of "Alamat venue" is the venue printed on brackets, `src/lib/venue.ts`), and a day filter for the "Lampiran resmi" brackets (`get_bagan_days`). Both documents are `ResultsBookletView` (`mode="hasil" | "roster_bagan"`), so they share the customizable cover (stored per document, `cover_settings.ts`) and "Simpan PDF" (portrait + landscape in one file). The roster page is `RosterSheet.svelte`, the single source also used by Jadwal → "Roster 1 halaman". Bracket pages follow the roster (`get_bracket_groups`: Day 1 Tatami 1 in row order, Day 1 Tatami 2, … Day 2), each group behind a simple fixed cover ("BAGAN: DAY 1 - TATAMI 1", event, date); Roster Bagan prints one group. Jadwal no longer has Buku Tatami or Kop Surat menus (its old booklet code is unreachable). In Buku hasil each REFERCHANGE bracket follows its own category (`booklet_bracket_order`), and the medal summary (`get_summary_bagan`) ignores REFERCHANGE bagans (their bronze is written to the main bagan). The Tatami channel shows the running bout (category, partai, AKA/AO) and a "Hentikan" button (`clear_tatami_running`, in both `lib.rs` and the `server.rs` dispatcher), which closes the control panel holding that tatami; a panel closing without a finished save clears its own running match the same way.
  - **No Redundant "AI-Style" Subtitles / Taglines (MANDATORY)**: DO NOT automatically pair every title, card, modal header, or button with a boilerplate explanatory subtitle or small tagline (e.g. Card: "Tatami 1" -> Tagline: "Buka panel wasit tatami 1" or Title: "Pilih Mode" -> Tagline: "Silakan pilih salah satu mode"). Tournament software is an operational console, not a marketing website. Keep headings, cards, and buttons utilitarian, crisp, confident, and direct. Only show secondary text when it conveys essential, dynamic domain data (e.g., athlete contingent under an athlete's name, or active filter status).

## 7. Rules for agents

1. **Verify before you claim.** Open or grep the file before you name a function, route, field or env var, and cite `path:line`. Mark anything you could not check as UNVERIFIED.
2. **COMPLEX changes need a plan and user approval before you edit.** A change is COMPLEX if it touches any of:
   - auth, sessions or roles
   - `check_auth` or either API token
   - any `/api/*` sync endpoint, or the sending code in `sync_service.py` / `utils.py`
   - a model change that needs a migration
   - email or WhatsApp sending
   - S3 or storage config
   - both projects at once

   Everything else is SIMPLE; go ahead.
3. **Risk scan every touched area:**
   - null-FK dereferences
   - bare `except Exception` that silently swallows errors
   - N+1 queries (use `select_related` / `prefetch_related`)
   - missing auth checks
   - secrets written to logs

   Report what you find under "Noticed while in here:". Do not fix unrelated items without asking first.
4. **Never print, log or commit secrets.** That covers `.env` values, tokens and keys. Neither `.env` file is in git; keep it that way.
5. **No throwaway test files.** Only write scratch scripts for external state (DB, network, files). Put them in a scratch folder and delete them afterwards.
6. **Say how you verified.** Before calling a change done, state which check you ran (`manage.py check`, `makemigrations --check`, or a manual test), or say that you ran none.
7. **Tool note:** ripgrep-based search can return nothing inside the `ambrilindo/` tree. Fall back to PowerShell `Select-String`.

## 8. Known risks (verified 2026-10-05)

- **CRITICAL** — WEB `backend/utils/email.py:11` has a hardcoded Resend API key as the fallback default. Rotate the key and remove the literal.
- **CRITICAL** — LOCAL `ambrilindo/settings.py:28` has a hardcoded `SECRET_KEY`, plus `DEBUG=True` and `ALLOWED_HOSTS=['*']`. Acceptable on a LAN only. Never deploy it as-is.
- **HIGH** — WEB `settings.py:36`: `API_TOKEN` falls back to a known default string if no env var is set. `settings.py:25` does the same for `META_WA_VERIFY_TOKEN`.
- **HIGH** — WEB `UserType.pw` (`models.py:360`) is a plain `CharField`. It may store plaintext passwords (usage UNVERIFIED).
- **MEDIUM** — `db.sqlite3` is tracked in git in both repos, as are LOCAL `database/*/db.sqlite3`. WEB `scratch/` is tracked even though `.gitignore` lists it.
- **MEDIUM** — WEB runs SQLite with 2 gunicorn workers. WAL mode plus a 20 s timeout reduces write-lock contention during live events but does not remove it.
- **LOW** — LOCAL `SyncQueue` uses the status `abandoned` (`utils.py:103`), which is not in `STATUS_CHOICES` (`models.py:311`).
- **LOW** — LOCAL `Event.event_code` is a property that writes to the DB when read (`models.py:14-19`).
