# Langkah Berikutnya — Audit & Penuntasan Menyeluruh Ambrilindo Desktop & Web (22 Nov 2026)

Dokumen handoff dari sesi audit menyeluruh (`/grill-me` + `/plan`) pada **22 November 2026**. Dirancang agar agen atau sesi berikutnya bisa langsung melanjutkan dari **Fase 2 → Fase 6** tanpa mengulang audit atau bertanya ulang keputusan desain.

---

## 1. Keputusan Desain yang Sudah Disepakati User (Jangan Tanya Ulang)

| # | Area | Keputusan Final |
|---|---|---|
| 1 | Cakupan | Tuntaskan **seluruh Pilar 1–6** (Desktop + Web) bertahap per fase |
| 2 | Model Bracket (A3 & A4) | Kolom eksplisit `bagan_kind`, `pool_index`, `round_robin` di Desktop & Web + backfill otomatis DB lama; **tidak membuat baris Babak 5 kosong** & hitung progress dari partai nyata saja |
| 3 | Aturan Scoring WKF | Lengkapi penuh: simpan Senshu & penalti C1–H ke DB, pencabutan/peringatan Senshu di Atoshibaraku (≤15 dtk), Kiken/Shikkaku Kumite (8-0), tiebreaker skor Kata (drop high/low), plus semua bug fatal scoring |
| 4 | Keamanan LAN Desktop | Hardening zero-friction + **PIN Venue opsional** (default mati untuk Wi-Fi tertutup, nyala 1 klik di Host + otomatis tersemat di QR); perintah destruktif massal selalu Host-only, CORS diperketat, takeover tatami wajib konfirmasi |
| 5 | Berita Acara & Cetak | Simpan konfigurasi Berita Acara per event di DB (`ambrilindo_berita_acara`: Nomor Surat, Tanggal Pengesahan, Catatan Sanksi, daftar penanda tangan opsional/bisa kosong) + tombol unggah Logo Kop Surat di tab Cetak; **hapus semua data fiktif hardcoded** |
| 6 | Lisensi (K1) | Masa tenggang offline **48 jam khusus scoring Kata/Kumite** + banner peringatan H-7 & H-3; Drawing & Sinkron Web tetap terkunci ketat saat kedaluwarsa; bereskan semua bug teknis lisensi |
| 7 | Target Hosting Web (K2) | **VPS Nevacloud** (Docker Compose + Caddy + Redis) sebagai produksi utama; `fly.toml` dirapikan sebagai cadangan |
| 8 | Kebijakan Web (K3 & Dokumen) | Default `SYNC_ALLOW_LEGACY_TOKEN=false`, dokumen sensitif (KTP/berkas/bukti bayar) dilindungi endpoint terautentikasi sambil menjaga foto event/galeri/logo tetap publik, keluarkan `db.sqlite3` & `scratch/` dari git tracking Web |
| 9 | Live Sync Mutasi Bagan | Otomatis antrekan `push-bagan` kategori saat Live Sync aktif untuk Edit Bagan, Drawing/Drawing Ulang, Generate/Hapus Referchange (termasuk hapus perunggu lama di Web), dan Hapus Bagan Kategori |
| 10 | Data Lokal & Fixture Test | **Jangan sentuh** `ambrilindo_desktop/tournament_data/`; gunakan fixture test terisolasi (`src-tauri/tests/fixtures/qa_fixture.sqlite3`) |

> **Urutan Deploy Produksi Wajib:** Deploy **`ambrilindo_web_pub`** ke VPS Nevacloud **DULU**, baru build & bagikan `.exe` **`ambrilindo_desktop`** terbaru.

---

## 2. Status Selesai & Terverifikasi di `main` (Fase 1 + Helper Awal Fase 2)

Verifikasi terakhir pada `ambrilindo_desktop`:
- `cargo test --lib`: **110/110 lulus (0 gagal)**
- `npm.cmd run check` (`svelte-check`): **0 error, 0 warning**
- `npm.cmd run test` (`vitest`): **25/25 lulus**

### Yang Sudah Selesai di `ambrilindo_desktop`:
1. **Isolasi Fixture Test & Proxy Loopback:**
   - Snapshot immutable `src-tauri/tests/fixtures/qa_fixture.sqlite3` + `test_support.rs` (`FIXTURE_DB`, `SqliteConnectOptions::new().filename`, `.no_proxy()`).
   - `sync.rs`: `shared_loopback_http_client()` memakai `.no_proxy()` untuk `127.0.0.1` / `localhost`.
2. **Eliminasi 2 Crash `panic = "abort"` Rust 2024 (`driftsort`):**
   - `bracket.rs`: `split_athletes_into_pools` memakai pre-computed deterministic total order + pertimbangkan konflik kontingen/perguruan untuk priority; hapus `.unwrap()` rawan panic; `slot_line` pakai `saturating_sub`; `build_bracket_from_assignment` abaikan `group_key.is_empty()`.
   - `db.rs`: `calculate_round_robin_matrix_and_standings` pakai mini-league deterministik (tidak panic pada siklus 3-way tie) + parse skor `f64` untuk desimal Kata.
3. **Skema A3 (`bagan_kind`, `pool_index`), A4 (tanpa Babak 5), WKF Columns & Berita Acara:**
   - `db.rs` `connect_and_prepare`: `SqliteConnectOptions::new().filename(&path)`, perbaiki index `idx_timetablecell_row_tatami` + index `ambrilindo_bout_panel*`, tidak lagi menghapus `assigned_tatami_id` pada partai selesai saat mount, auto-ALTER + auto-backfill `bagan_kind` & `pool_index`, auto-ALTER `senshu`/`penalties1`/`penalties2`/`win_reason`, tabel `ambrilindo_berita_acara` + `get_berita_acara_config` / `save_berita_acara_config`.
   - `bracket.rs` & `db.rs`: hentikan penulisan baris `round = 5` tak terpakai; `get_timetable_editor_data` hitung progress dari partai nyata saja (bisa mencapai 100% `selesai`); `get_results_booklet_data` hapus semua nama penanda tangan palsu / tanggal `4 November 2026` / fallback Samarinda.
4. **Logika Turnamen & Integritas DB:**
   - `db.rs`: `get_detail_bagan` filter `COALESCE(d.team, 0) = 0 AND round != 5` (cegah bocor anak beregu); `get_tatami_matches` cegah bentrok `tatami.id` vs `tatami_number`; `get_bagans` tidak mutasi `kode` saat GET; `get_bagan_podium` `ORDER BY` deterministik; `create_round_robin_bagan` cek lisensi `Drawing`, `ensure_no_results`, `pool = 1`, `bagan_kind = 'round_robin'`; `get_summary_juara`/`get_summary_bagan` cegah 4-pool Final dinobatkan "Tanpa Lawan", perbaiki word-boundary `"BOB"` (tidak kena `"BOBOT"`), `is_selesai` cek `effective_j1.is_some()`; `save_match_result` guard empty winner, simpan WKF metadata, baca `ring_number` sebelum nulling tatami; `generate_repechage_bracket` warisi `has_vr`; `get_bob_candidates`/`create_bob_bagan` (kecualikan pool/rep/fest, dukung Kata/Kumite & `has_vr`, dedup juara, tolak >16, numeric `MAX(kode)`, clean redraw); `get_team_match_info`/`reset_team_match` (hapus `.contains("3")`, hentikan auto-restore VR, tally `selesai = 1`, jaga `has_vr` saat reset); `delete_perguruan` nullify `backend_wasit`; `delete_athlete` cek podium FK; `mix_festival_categories` bersihkan bagan/timetable sebelum hapus kategori; `get_festival_booklet_data` perbaiki ``ORDER BY `order` `` & filter tatami; `save_contingent_logo` validasi magic bytes PNG/JPG/WebP (tolak SVG/XSS); `backup_database` atomic `VACUUM INTO ?` temp + rename.
   - `referee.rs`: normalisasi lokasi word-boundary (tidak merusak Jawa Timur/Sukabumi/Kotabaru, tanpa bentrok palsu Bali/Balikpapan), deteksi dual-corner AKA+AO, fallback `nama_perguruan` + 2 unit test baru.
   - `audio.rs`: tanpa `.expect()` panic, lazy/re-init `OutputStream`, batas 8 sink.
   - `excel_exporter.rs` & `db.rs`: pakai `tatami_number`, filter baris kosong/Babak 5/anak beregu/MEMBER_%, `"3"` → `"DRAW"`, multi-group Festival winners.
   - `models.rs` & `src/lib/types.ts`: sinkronisasi field `bagan_kind`, `pool_index`, WKF metadata, `BeritaAcaraConfig`, `FestivalMixGroup`, `TimetableCell.part`.
5. **Helper Frontend Awal Fase 2 (Sudah Lulus `svelte-check` & `vitest`):**
   - `src/lib/judgeSticks.ts` (rumus WKF Art. 6 majority lower value, `StickTracker.reset()` emit, `isHantei` di history)
   - `src/lib/drawingOrder.ts` (`ageRank` break on first match, `"OPEN"` di akhir, DB-scoped key)
   - `src/lib/liveDraft.ts` (DB-scoped key `setDraftDbScope`, `force` flush, `draftHasProgress` lengkap)
   - `src/lib/sounds.ts` (singleton `AudioContext`, `audioUnlocked` hanya jika `play()` sukses)
   - `src/lib/bracket_layout.ts` (`bagan_kind`, perbaiki cabang kosong `bronzeFromRepechage`, `getMatchForSlot`)
   - `src/lib/vrLink.ts` (`postServer` return `boolean` + timeout, `matchId`, nested `payload.tatami`, clear string kosong)
   - `src/lib/festival_mix_helper.ts` (regex berat `UNDER-21`, hyphenated ages, `PA`/`PI`, isolasi ketat, recompute quality)
   - `src/lib/auto_schedule.ts` (guard empty `tatamis`, `isDisjointSplitPair`)
   - `src/lib/refereeSeats.ts` (`bitmap.close()` pada error canvas)

---

## 3. Sisa Pekerjaan untuk Dilanjutkan (Fase 2 → Fase 6)

### Fase 2 (Lanjutan) — Live Scoring WKF, Scoreboard, LAN Portals & Drawing Modals
- **`ControlPanelView.svelte` & `src/routes/control-panel/+page.svelte`:**
  - Tambah `loadMatchData({ silent: true })` agar simpan partai anak / edit roster / tambah-hapus partai Beregu **tidak meng-unmount `ControlPanelView`** dan tidak mengosongkan TV scoreboard.
  - Kirim & pulihkan `senshu`, `penalties1`, `penalties2`, `win_reason` ke `save_match_result` dan `liveDraft.ts`; cabut/peringatkan Senshu saat penalti di `timerMs <= 15000` (Atoshibaraku); tambah tombol **Kiken/Shikkaku** Kumite (8-0); tambah **tiebreaker skor Kata** (drop high/low); perbaiki 7-juri Kata (jangan potong ke 5) & mount race; perbaiki klik pemenang preselected 8-0/Hansoku (jangan toggle OFF); validasi `match_id` pada `judge_score` & VR; guard `handleGlobalKeydown` (claim/license/modals/textarea/Ctrl); hapus heuristik `assigned < 20` & `eventId: 1`; bersihkan timer & Tauri `listen()` saat unmount; `keepalive: true` / `sendBeacon` pada `beforeunload`; label babak dinamis.
- **`ScoreboardDisplay.svelte` & `src/routes/scoreboard/+page.svelte`:**
  - Filter ketat `BroadcastChannel` (hanya `tatami_live_state` milik tatami tersebut, cegah `bracket_updated` memicu transisi di semua TV); pindahkan countdown ke Web Worker (`ticker.ts`); dinamis `JUDGE_REVEAL_MS` untuk 5/7 juri; cegah double-alarm & buzzer 8-0 saat buka partai selesai; tambah `onClose`, initial HTTP fetch, Tauri buzzer listener, clear string kosong, URL logo mode Client.
- **LAN Portals:**
  - `jury/[tatami]/+page.svelte`: kirim `match_id`, perbaiki `confirmedByDesk` untuk `0.0` (`deskVal !== ""`), hentikan polling 2.5s+4s saat WS hidup, timeout + error feedback, reset hanya saat `match_id` berubah.
  - `wasit-vr/[tatami]/+page.svelte` & `coach-supervisor/[tatami]/+page.svelte` & landing pages: tambah pilihan `+1/+2/+3` di Wasit VR, pulihkan `sending`/`pending` bila `postServer` gagal, pakai `getHostBaseUrl()` & pesan offline jujur.
  - `lo-kata/[tatami]/+page.svelte`: cek pengulangan Kata lintas pool (Pool A–D → Final/Referchange) + rollback saat HTTP gagal.
  - `chief-referee`, `tatami-manager`, `marshalling`, `VenueWebPortal`, `RefereePicker` (`c.rank === 0`), `PortalExitButton`, `JudgeStickMonitor` (`isHantei`), hapus kebocoran `AudioContext` di `chief-referee`/`marshalling`/`LiveDrawingView`.
- **Drawing & Festival Modals:**
  - `DrawingBaganModal` (kecualikan kategori terkunci saat default pre-select), `DrawingFestivalModal` (`isLocked`), `FestivalRosterView` (index terfilter + prefix `"FESTIVAL "` Mix Manual), `FestivalAutoMixModal` (cegah duplikat lintas proposal & isolasi Quick Merge), `FestivalSmartMixModal` (kecualikan 0 atlet), `ManualDrawingModal` (`poolCount` setelah load), `BobDrawingModal` (pilih Kata/Kumite & filter `is_completed`), `LiveDrawingView` (keyboard/autoNext/urutan pool), `timetable_split.ts`.

### Fase 3 — LAN Server, WebSocket Stability, Paritas Command & Sync Engine Desktop
- **`server.rs`, `lib.rs`, `tatami_claim.rs`:**
  - Hapus double-broadcast WS & perbaiki `_origin` + sequential `live_tatami_cache` (`resetCache`, invalidasi pada `notify_match_running`/`save_match_result`/`finish_team_match`); kirim `resync_required` pada `RecvError::Lagged`; write timeout pada `socket.send`; `announce_database_switched` selalu broadcast ke WS DAN Tauri; inisialisasi `tracing_subscriber`; graceful shutdown saat jendela `"main"` ditutup.
  - Pindahkan `claim_tatami` **sebelum** `notify_match_running`; konfirmasi eksplisit untuk `force: true` takeover + broadcast `tatami_displaced`; cleanup claim saat window ditutup programatik.
  - Paritas command: daftarkan `create_round_robin_bagan`, `get_round_robin_data`, `get_available_ips`, `generate_qr_svg`, `get_berita_acara_config`, `save_berita_acara_config`, `get_network_info`, `play_buzzer` (local); perbaiki `GET /api/tatami-panel/:id` (hapus `event_id = 1`); tambah `snapshot_bout_panel`, `process_sync_queue`, `bracket_updated`, `referee_updated` yang hilang; ketatkan validasi ID di `dispatch_command_api`; naikkan body limit `/api/command/:cmd` ke 16 MB; case-insensitive MIME; hentikan cache `immutable` 1 tahun untuk SPA fallback; `open_festival_control_panel` reuse window; `get_running_scoreboards` semua label `scoreboard-*`.
- **`api_client.ts`, `liveSync.ts`, `media_helper.ts`, `cover_settings.ts`, `print_helper.ts`:**
  - Reaktif `connectionState` (`$state`), `AbortController` timeout 15s, `wss://`, tutup WS lama saat ganti host, tangani `resync_required` & `database_switched` (`clearMediaLogoCache`, `setDraftDbScope`).
- **`sync.rs` & `db.rs`:**
  - Atomic temp+rename + `Mutex` untuk `sync_target.json` & `event_mapping.json` + custom URL-scoped key; serialize `force_sync_results_to_hosted` dengan worker antrean; timeout 30s untuk queued `push-bagan` & resolve `event_pk` dinamis; per-event backoff; bersihkan `EVENT_BLOCKS`/`AUTH_BLOCKED_UNTIL` saat DB switch/license/target/mapping berubah; auto-queue `push-bagan` (dan cleared bronze `final-result` pada referchange generate) saat Live Sync aktif untuk Edit Bagan, Drawing/Drawing Ulang, Referchange, Hapus Bagan Kategori; kirim `bagan_kind`, `pool_index`, `round_robin` di payload `push-bagan`.

### Fase 4 — Desktop UI/UX, Berita Acara, Cetak/PDF, Modal Portal & Dead Code
- Perbaiki 7 bug CRITICAL UI: `SyncMonitorView` (pakai `$lib/api_client` + guard Client Mode), `BaganView` (guard Edit Mode + reset state + callback Referchange + `onShowToast` + Round-Robin window), `PortConflictModal` (`() => onRetry()`), `WasitManagerView` (`$effect` on `eventId`), `LicensePanel` (reaktif `clientMode` + banner H-7/H-3 & grace), `TatamiManagerView` (link `/admin-control/${tNum}` + QR URL Coach/Wasit VR + hapus polling 3s), `TimetableEditorView` (reset Kop & Undo + hapus hari jaga dirty + live `total_conflicts` + `Math.max+1` tatami + hapus ~2.500 baris dead code).
- Perbaiki `+page.svelte` (restore `databaseSummary`, `appMode="host"` setelah sukses, 0-event tanpa `|| 1`, clear filter), `ServerStatusBadge`, `QrCodeModal`, `LandingGateway`, pagination 4 list view, `NomorTandingView` filter/Festival, `SummaryJuaraView`, `SummaryBaganView`, `DataMasterView`, `unsavedGuard.svelte.ts` (`try/finally`), `FuzzySelect`, `dragDropEnabled: false` di `tauri.conf.json`.
- **Berita Acara & Cetak/PDF:** Tambah editor Berita Acara & unggah Logo Kop Surat di `PrintCenterView.svelte`; perbaiki `ResultsBookletView.svelte` (pindahkan `#page-back-cover` ke akhir & hapus halaman kosong, `cover.lampiranDays`, `printCombined`, Jump Menu, preview landscape, nested `@page`), `RosterSheet` (`#seq` break), `FestivalBracketSheet`, `pdf_export.rs` (multi-path Edge/Chrome, percent-encode `file:///`, atomic counter, semaphore, `spawn_blocking`, `safe_asset_name`).
- Shared `use:portal`, ESC/backdrop/disabled-submit di semua modal, hapus semua `alert()`/`confirm()` native & double toast, hapus dead code (`TatamiView.svelte`, `MonitorPickerModal.svelte`, dll.).

### Fase 5 — Keamanan LAN Desktop, PIN Venue Opsional & Lisensi K1
- Tutup path traversal `get_media_data_url` & symlink `media_file_api`; CORS allowlist; kunci perintah destruktif massal ke Host-only (403 dari LAN); hardening `/api/export/html-to-pdf`; implementasi toggle **PIN Venue opsional** (default OFF, otomatis tersemat `?pin=` di QR); CSP & scoped capabilities di `tauri.conf.json`.
- **`license.rs` (K1):** Masa tenggang offline **48 jam** khusus `Module::Kata`/`Module::Kumite` + peringatan H-7/H-3; `current()` selalu cek expiry & clock rollback; perbaiki offline self-brick `clock_tampered`; atomic write `license.json`; `deactivate()` cek 2xx; tegakkan disiplin Kata/Kumite di operator tambahan & endpoint LAN; cegah `.env` legacy token mem-bypass lisensi expired/revoked.

### Fase 6 — Ambrilindo Web (`ambrilindo_web_pub`) — ~80% Sudah Selesai & Lulus 101/101 Tes di `main`!

**Sudah selesai & di-push di `ambrilindo_web_pub` (`main`):**
- **Models & Migrasi (`0082`, `0083`):** `DetailAtlet.display_nama` (prioritas `beregu.nama_regu`), `Atlet.kode_atlet` `UniqueConstraint` per-event, `Bagan.bagan_kind`/`pool_index`/`round_robin` + backfill otomatis, hapus DDL runtime `ensure_utusanglobal_logo_col()`, perbaiki `__str__` & `youtube_embed_url`.
- **Seluruh Kontrak Sinkron (`sync.py`, `api.py`, `signals.py`):** `receive_bagan_sync` (validasi dict/int, skor `0`, `bagan_kind`, prune-only, `running=False`), `receive_result` (`vr1/vr2` per slot, skor `0`, cross-bagan SSE), `receive_final_result` (unresolved champion & Referchange cache), `receive_status` (filter `running=True`, invalidasi cache, clear `current_score`), `receive_reopen` (rankings cache, `ring`, `target_slot`), `receive_roster_sync` & `update_tatami_status_api`, `edit_bagan`, `force_sync_results_api`, `export_event_athletes_api`.
- **VPS Nevacloud & Live UI:** `docker-compose.yml` (`REDIS_URL`), `Dockerfile` (non-root + 1 Uvicorn worker), `Caddyfile` (SSE `flush_interval -1` & strip `Fly-Client-Ip`), `fly.toml` (`min_machines_running = 1`), hentikan SSE thundering herd (`landing.py`, `event_detail.html`, `event_detail_bagan.html`, `event_roster.html`), perbaiki `updatePodiumDom` reopen, `drawConnectors`, label tab hari, `medal_bagans()`, konsistensi ranking `atlet_detail`/`kontingen_detail`.
- **Keamanan Web (Bagian 1):** `SYNC_ALLOW_LEGACY_TOKEN=False`, `TRUST_FLY_HEADERS=False`, `invalidate_license_cache()` di deactivate, `MustResetPasswordMiddleware`, `decorators.py` event-scoped role, kunci `tenis_meja.py` + `consumers.py` + Excel exports + `cari_atlet_global` (C6) + `meta_webhook` HMAC, `convert_image_to_webp` & helper validasi upload.

**Sisa Fase 6 (tinggal bagian 2 di `ambrilindo_web_pub`):**
1. Proteksi `@login_required` + `@role_required` + event scoping untuk `manager_*` (`views/__init__.py`) dan `penataran.py` (`admin_pelatih`, `admin_wasit`, `pelatih_index`, `wasit_index`) + null-FK & upload validation.
2. Anti fee-tampering server-side di `kontingen.py` (hitung `harga` dari `Biaya`/`NomorTanding`, jangan percaya POST `nama|harga`), tegakkan `UserType.locked`, cegah overwrite `UtusanGlobal.logo`.
3. OTP hardening di `auth.py` (`secrets.randbelow`, `hmac.compare_digest`, lockout 5x, rate limit, exact phone/email tanpa bocor `user_id`).
4. Sisa XSS: ganti `.innerHTML` di `event_detail_atlet.html`, `tambah_atlet_individu.html`, `tambah_atlet_beregu.html`, `scoresheet.html`, plus `html.escape()` di `email.py`.
5. Endpoint `/private-media/<path>` terautentikasi untuk `berkas_atlet/`, `bukti_pembayaran/`, KTP + blokir akses langsung `/media/` untuk dokumen privat (foto event/galeri/logo tetap publik).
6. Konversi destructive GET endpoints (`admin_detail_event_hapus`, `approve`, `decline`, hapus kategori/biaya/status/atlet/beregu, `logoutfunc`) ke `@require_POST` + update form template dengan CSRF.
7. Perbaikan kualitas kode: `today = date.today()` runtime, `hapus-admin` double delete, `username.split('@')`, `fonnte.py` (hapus `load_dotenv(override=True)` & token log), `email.py` (hapus personal email hardcoded), `_round_title` Round-Robin.
8. Git cleanup Web: tambah `db.sqlite3`/`*.sqlite3` ke `.gitignore` dan `git rm --cached` `db.sqlite3` & `scratch/`.
9. Tambah unit test regresi di `backend/tests_fase6_regressions.py` untuk semua item sisa di atas.

---

## 4. Perintah Verifikasi Cepat untuk Sesi Berikutnya

```powershell
# Desktop Frontend
Push-Location ambrilindo_desktop
npm.cmd run check
npm.cmd run test
Pop-Location

# Desktop Rust (100% independen dari tournament_data/db.sqlite3)
Push-Location ambrilindo_desktop/src-tauri
cargo test --lib
Pop-Location

# Web (pakai SQLite temp, jangan sentuh db.sqlite3 asli)
Push-Location ambrilindo_web/ambrilindo_web_pub
$env:SQLITE_PATH="$env:TEMP\web_test.sqlite3"; $env:DEBUG="true"
..\venv\Scripts\python manage.py check
..\venv\Scripts\python manage.py test backend
Pop-Location

# End-to-end Desktop <-> Web (setelah Fase 3 + Fase 6 selesai)
Push-Location ambrilindo_desktop/src-tauri
cargo test --lib web_e2e -- --ignored --test-threads=1
Pop-Location
```
