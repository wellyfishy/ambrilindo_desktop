use serde::{Deserialize, Serialize};
use sqlx::{Pool, Row, Sqlite};
use std::path::{Path, PathBuf};
use std::time::Instant;
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::{Mutex, OwnedMutexGuard, RwLock};
use tracing::{info, warn};
use std::sync::atomic::{AtomicI64, Ordering};

/// One HTTP client for every call to the web (connection pool and TLS roots are set up once
/// instead of per request; a client per queue item cost memory and a TLS setup every 12 s).
fn shared_http_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .pool_idle_timeout(std::time::Duration::from_secs(60))
            .pool_max_idle_per_host(2)
            .build()
            .unwrap_or_default()
    })
}

fn shared_loopback_http_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(std::time::Duration::from_secs(5))
            .pool_idle_timeout(std::time::Duration::from_secs(60))
            .pool_max_idle_per_host(2)
            .build()
            .unwrap_or_default()
    })
}

fn client_for_url(url: &str) -> &'static reqwest::Client {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
    {
        shared_loopback_http_client()
    } else {
        shared_http_client()
    }
}

/// The shared client with a per-request timeout (same call shape as `reqwest::Client`).
#[derive(Clone, Copy)]
pub struct TimedClient {
    timeout: std::time::Duration,
}

impl TimedClient {
    pub fn new(timeout: std::time::Duration) -> Self {
        Self { timeout }
    }
    pub fn get(&self, url: &str) -> reqwest::RequestBuilder {
        client_for_url(url).get(url).timeout(self.timeout)
    }
    pub fn post(&self, url: &str) -> reqwest::RequestBuilder {
        client_for_url(url).post(url).timeout(self.timeout)
    }
}

/// Authorization for one request to the web sync API.
pub struct SyncAuth {
    pub authorization: String,
    pub device_id: Option<String>,
    pub mode: &'static str,
}

impl SyncAuth {
    pub fn apply(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let rb = rb.header("Authorization", &self.authorization);
        match &self.device_id {
            Some(id) => rb.header("X-Device-Id", id),
            None => rb,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncAuthStatus {
    /// license | legacy | none
    pub mode: String,
    pub message: Option<String>,
    /// Set while the queue is paused because the web refused this computer (401/403).
    pub blocked_reason: Option<String>,
}

/// Tests pick the credentials the desktop sends (the real license is verified against the
/// production public key, and debug builds always have a legacy fallback token).
#[cfg(test)]
pub mod test_auth {
    use super::SyncAuth;
    #[derive(Clone)]
    pub enum Mode {
        License { token: String, device_id: String },
        Legacy(String),
        None,
    }
    static MODE: std::sync::Mutex<Option<Mode>> = std::sync::Mutex::new(None);
    pub fn set(mode: Option<Mode>) {
        *MODE.lock().unwrap() = mode;
        super::SyncService::clear_auth_block();
    }
    pub(super) fn get() -> Option<Result<SyncAuth, String>> {
        let mode = MODE.lock().unwrap().clone()?;
        Some(match mode {
            Mode::License { token, device_id } => Ok(SyncAuth { authorization: format!("License {token}"), device_id: Some(device_id), mode: "license" }),
            Mode::Legacy(t) => Ok(SyncAuth { authorization: format!("Bearer {t}"), device_id: None, mode: "legacy" }),
            Mode::None => Err("Sinkron web butuh lisensi aktif.".to_string()),
        })
    }
}

/// One queue sender per database at a time (see `process_sync_queue`).
struct QueueRun {
    lock: tokio::sync::Mutex<()>,
    rerun: std::sync::atomic::AtomicBool,
    /// "Kirim sekarang" was pressed: this run sends also when "Kirim otomatis" is off.
    manual: std::sync::atomic::AtomicBool,
}

fn queue_run_for(db_path: Option<&PathBuf>) -> Arc<QueueRun> {
    static RUNS: std::sync::Mutex<Vec<(String, Arc<QueueRun>)>> = std::sync::Mutex::new(Vec::new());
    let key = db_path.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let mut runs = RUNS.lock().unwrap();
    if let Some((_, r)) = runs.iter().find(|(k, _)| *k == key) {
        return r.clone();
    }
    let r = Arc::new(QueueRun { lock: tokio::sync::Mutex::new(()), rerun: std::sync::atomic::AtomicBool::new(false), manual: std::sync::atomic::AtomicBool::new(false) });
    runs.push((key, r.clone()));
    r
}

/// One bulk sync (Tarik atlet, Kirim bagan, Kirim roster, Kirim ulang semua hasil) per database at
/// a time, so overlapping clicks cannot race without ever holding up LAN tablets or live scoring.
fn bulk_sync_lock_for(db_path: Option<&PathBuf>) -> Arc<Mutex<()>> {
    static LOCKS: std::sync::Mutex<Vec<(String, Arc<Mutex<()>>)>> = std::sync::Mutex::new(Vec::new());
    let key = db_path.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let mut locks = LOCKS.lock().unwrap();
    if let Some((_, l)) = locks.iter().find(|(k, _)| *k == key) {
        return l.clone();
    }
    let l = Arc::new(Mutex::new(()));
    locks.push((key, l.clone()));
    l
}

pub(crate) fn try_acquire_bulk_sync(db_path: Option<&PathBuf>) -> Result<OwnedMutexGuard<()>, String> {
    bulk_sync_lock_for(db_path)
        .try_lock_owned()
        .map_err(|_| "Sinkronisasi massal sedang berjalan untuk database ini. Tunggu sampai selesai.".to_string())
}

/// Set by "Kirim sekarang" / switching "Kirim otomatis" on: the worker drops its back-off.
static WORKER_KICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// After a 401/403 the queue pauses this long instead of hammering the server every tick.
const AUTH_BLOCK_SECS: i64 = 300;
static AUTH_BLOCKED_UNTIL: AtomicI64 = AtomicI64::new(0);
static AUTH_BLOCK_REASON: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// A 403 `event_not_granted` pauses only that event: (local event id, 0 for rows without one;
/// paused until; reason). The other events' rows keep going.
static EVENT_BLOCKS: std::sync::Mutex<Vec<(i64, i64, String)>> = std::sync::Mutex::new(Vec::new());
/// Per-event transient failure backoff: (local_event_id, next_try_secs, fail_count).
static EVENT_BACKOFF: std::sync::Mutex<Vec<(i64, i64, u32)>> = std::sync::Mutex::new(Vec::new());
static CONFIG_IO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn atomic_write_json(path: &Path, val: &serde_json::Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let content = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    let tmp_name = format!(
        "{}.tmp.{}.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("config"),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let tmp_path = path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("Gagal menulis file sementara {}: {}", tmp_path.display(), e))?;
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Gagal menyimpan {}: {}", path.display(), e));
    }
    Ok(())
}

fn custom_url_scope_key(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/').to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    without_scheme
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncConfig {
    pub mode: String, // "local" | "production" | "custom"
    pub url: String,
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EventMapping {
    pub hosted_event_id: Option<i64>,
    pub hosted_event_name: Option<String>,
    pub target_mode: String,
    pub is_mismatch: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HostedEventOption {
    pub id: i64,
    pub nama_event: String,
    pub tanggal_mulai: Option<String>,
    pub tanggal_selesai: Option<String>,
    pub tempat: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PingResult {
    pub success: bool,
    pub status_code: Option<u16>,
    pub latency_ms: u64,
    pub message: String,
}

/// What happened while live sync was off and the web does not have yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnsentChanges {
    pub results: i64,
    pub categories: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncQueueStats {
    pub total_count: i64,
    pub failed_count: i64,
    pub pending_count: i64,
    pub synced_count: i64,
}

/// One event whose queue is held: the oldest row the web refused (FIFO per event), for the
/// Sinkronisasi page, which also shows heads of events other than the open one.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncQueueHead {
    pub event_id: Option<i64>,
    pub event_name: String,
    pub item_id: i64,
    pub endpoint: String,
    pub last_error: Option<String>,
    pub retry_count: i32,
    /// Rows of this event the web has not taken yet (pending + failed).
    pub waiting: i64,
    /// Set while the event is paused after a 403 `event_not_granted` (epoch seconds).
    pub paused_until: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncQueueEntry {
    pub id: i64,
    pub event_id: Option<i64>,
    pub endpoint: String,
    pub payload: String,
    pub status: String,
    pub retry_count: i32,
    pub last_error: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    // Parsed quick helpers for table display
    pub kode_realtime: Option<String>,
    pub ring: Option<i32>,
    pub round: Option<i32>,
    pub urutan: Option<i32>,
    pub score: Option<String>,
    pub winner: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PullResult {
    pub success: bool,
    pub message: String,
    pub created_count: usize,
    pub updated_count: usize,
    pub logo_count: usize,
}

pub struct SyncService;

impl SyncService {
    /// Resolves base directory for configuration files (adjacent to db or fallback tournament_data)
    fn get_config_dir(db_path: Option<&PathBuf>) -> PathBuf {
        if let Some(p) = db_path {
            if let Some(parent) = p.parent() {
                return parent.to_path_buf();
            }
        }
        PathBuf::from("tournament_data")
    }

    /// Resolves media directory for contingent logos
    fn get_media_dir(db_path: Option<&PathBuf>) -> PathBuf {
        Self::get_config_dir(db_path).join("media")
    }

    /// Shared legacy token (HOSTED_API_TOKEN) for web servers that still accept it during the move to
    /// license-based sync. Read from the environment or a `.env` next to the app; debug builds fall
    /// back to the local dev server's default. Release builds carry no token of their own.
    fn legacy_api_token() -> Option<String> {
        if let Ok(token) = std::env::var("HOSTED_API_TOKEN").or_else(|_| std::env::var("API_TOKEN")) {
            if !token.trim().is_empty() {
                return Some(token.trim().to_string());
            }
        }
        for path in [PathBuf::from(".env"), PathBuf::from("../.env"), PathBuf::from("tournament_data/.env")] {
            let Ok(content) = std::fs::read_to_string(&path) else { continue };
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('#') {
                    continue;
                }
                if let Some((key, val)) = trimmed.split_once('=') {
                    let k = key.trim();
                    if k == "HOSTED_API_TOKEN" || k == "API_TOKEN" {
                        let v = val.trim().trim_matches('"').trim_matches('\'').trim();
                        if !v.is_empty() {
                            return Some(v.to_string());
                        }
                    }
                }
            }
        }
        #[cfg(debug_assertions)]
        {
            return Some("ambrilindo-secret-api-token-dev".to_string());
        }
        #[allow(unreachable_code)]
        None
    }

    /// How this computer authenticates to the web sync API: the activated license (preferred; the web
    /// only lets it touch the events granted to that license), else the legacy shared token.
    pub fn auth_headers() -> Result<SyncAuth, String> {
        #[cfg(test)]
        if let Some(forced) = test_auth::get() {
            return forced;
        }
        if let Some((token, device_id)) = crate::license::sync_credentials() {
            return Ok(SyncAuth { authorization: format!("License {token}"), device_id: Some(device_id), mode: "license" });
        }
        let st = crate::license::current();
        if matches!(st.state.as_str(), "expired" | "invalid" | "clock_tampered") {
            return Err(st.message.unwrap_or_else(|| {
                "Lisensi tidak aktif atau kedaluwarsa. Sinkron web dikunci.".to_string()
            }));
        }
        if let Some(token) = Self::legacy_api_token() {
            return Ok(SyncAuth { authorization: format!("Bearer {token}"), device_id: None, mode: "legacy" });
        }
        Err("Sinkron web butuh lisensi aktif. Aktifkan lisensi di menu Lisensi.".to_string())
    }

    /// Error text for a non-2xx response, using the server's `error` message when it sent one.
    pub async fn http_error(resp: reqwest::Response) -> String {
        Self::http_error_with_code(resp).await.0
    }

    /// `http_error` plus the web's machine-readable `code` (e.g. `event_not_granted`), if any.
    async fn http_error_with_code(resp: reqwest::Response) -> (String, Option<String>) {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let body = serde_json::from_str::<serde_json::Value>(&text).ok();
        let field = |k: &str| {
            body.as_ref()
                .and_then(|v| v.get(k).and_then(|e| e.as_str()).map(str::to_string))
                .filter(|m| !m.trim().is_empty())
        };
        let msg = match field("error") {
            Some(m) => format!("HTTP {}: {}", status.as_u16(), m),
            None => format!("Server web mengembalikan status HTTP {}", status),
        };
        (msg, field("code"))
    }

    /// Current auth mode for the UI (`get_sync_auth_status`).
    pub fn auth_status() -> SyncAuthStatus {
        let blocked_until = AUTH_BLOCKED_UNTIL.load(Ordering::Relaxed);
        let blocked_reason = if blocked_until > now_secs() { AUTH_BLOCK_REASON.lock().ok().and_then(|g| g.clone()) } else { None };
        match Self::auth_headers() {
            Ok(a) => SyncAuthStatus { mode: a.mode.to_string(), message: None, blocked_reason },
            Err(m) => SyncAuthStatus { mode: "none".into(), message: Some(m), blocked_reason },
        }
    }

    /// Manual send/retry from the UI: try again right away instead of waiting out the back-off.
    pub fn clear_auth_block() {
        AUTH_BLOCKED_UNTIL.store(0, Ordering::Relaxed);
        if let Ok(mut g) = AUTH_BLOCK_REASON.lock() {
            *g = None;
        }
        if let Ok(mut g) = EVENT_BLOCKS.lock() {
            g.clear();
        }
        if let Ok(mut g) = EVENT_BACKOFF.lock() {
            g.clear();
        }
    }

    fn set_auth_block(reason: &str) {
        AUTH_BLOCKED_UNTIL.store(now_secs() + AUTH_BLOCK_SECS, Ordering::Relaxed);
        if let Ok(mut g) = AUTH_BLOCK_REASON.lock() {
            *g = Some(reason.to_string());
        }
    }

    fn set_event_block(event_key: i64, reason: &str) {
        if let Ok(mut g) = EVENT_BLOCKS.lock() {
            g.retain(|(e, _, _)| *e != event_key);
            g.push((event_key, now_secs() + AUTH_BLOCK_SECS, reason.to_string()));
        }
    }

    /// Events whose rows are paused right now (after a 403 `event_not_granted`):
    /// (local event id or 0, paused until, reason).
    pub fn active_event_blocks() -> Vec<(i64, i64, String)> {
        let now = now_secs();
        EVENT_BLOCKS
            .lock()
            .map(|mut g| {
                g.retain(|(_, until, _)| *until > now);
                g.clone()
            })
            .unwrap_or_default()
    }

    /// Loads sync target server configuration
    pub fn get_sync_config(db_path: Option<&PathBuf>) -> SyncConfig {
        let config_file = Self::get_config_dir(db_path).join("sync_target.json");
        let default_cfg = SyncConfig {
            mode: "local".to_string(),
            url: "http://127.0.0.1:8001".to_string(),
            label: "Dev Lokal (http://127.0.0.1:8001/)".to_string(),
        };

        if !config_file.exists() {
            // Also check legacy path fallback if present
            let legacy_path = Path::new("../ambrilindo/ambrilindo/database/sync_target.json");
            if legacy_path.exists() {
                if let Ok(content) = std::fs::read_to_string(legacy_path) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                        return Self::parse_config_value(val);
                    }
                }
            }
            return default_cfg;
        }

        match std::fs::read_to_string(&config_file) {
            Ok(content) => match serde_json::from_str::<serde_json::Value>(&content) {
                Ok(val) => Self::parse_config_value(val),
                Err(_) => default_cfg,
            },
            Err(_) => default_cfg,
        }
    }

    fn parse_config_value(val: serde_json::Value) -> SyncConfig {
        let mode = val.get("mode").and_then(|m| m.as_str()).unwrap_or("local");
        match mode {
            "production" => SyncConfig {
                mode: "production".to_string(),
                url: "https://www.ambrilindo.com".to_string(),
                label: "Live Production (https://www.ambrilindo.com/)".to_string(),
            },
            "custom" => {
                let mut url = val
                    .get("url")
                    .and_then(|u| u.as_str())
                    .unwrap_or("http://127.0.0.1:8001")
                    .trim()
                    .trim_end_matches('/')
                    .to_string();
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    url = format!("http://{}", url);
                }
                SyncConfig {
                    mode: "custom".to_string(),
                    url: url.clone(),
                    label: format!("Kustom ({})", url),
                }
            }
            _ => {
                let url = val
                    .get("url")
                    .and_then(|u| u.as_str())
                    .unwrap_or("http://127.0.0.1:8001")
                    .trim_end_matches('/')
                    .to_string();
                SyncConfig {
                    mode: "local".to_string(),
                    url,
                    label: "Dev Lokal (http://127.0.0.1:8001/)".to_string(),
                }
            }
        }
    }

    /// Sets sync target server configuration and persists to sync_target.json
    pub fn set_sync_config(
        db_path: Option<&PathBuf>,
        mode: &str,
        custom_url: Option<String>,
    ) -> Result<SyncConfig, String> {
        let dir = Self::get_config_dir(db_path);
        let _ = std::fs::create_dir_all(&dir);
        let config_file = dir.join("sync_target.json");

        let cfg = match mode {
            "production" => SyncConfig {
                mode: "production".to_string(),
                url: "https://www.ambrilindo.com".to_string(),
                label: "Live Production (https://www.ambrilindo.com/)".to_string(),
            },
            "custom" => {
                let mut url = custom_url
                    .unwrap_or_else(|| "http://127.0.0.1:8001".to_string())
                    .trim()
                    .trim_end_matches('/')
                    .to_string();
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    url = format!("http://{}", url);
                }
                SyncConfig {
                    mode: "custom".to_string(),
                    url: url.clone(),
                    label: format!("Kustom ({})", url),
                }
            }
            _ => SyncConfig {
                mode: "local".to_string(),
                url: "http://127.0.0.1:8001".to_string(),
                label: "Dev Lokal (http://127.0.0.1:8001/)".to_string(),
            },
        };

        let json_val = serde_json::json!({
            "mode": cfg.mode,
            "url": cfg.url,
            // Changing the server keeps the "Kirim otomatis" switch.
            "auto_send": Self::get_auto_send(db_path),
        });

        {
            let _lock = CONFIG_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            atomic_write_json(&config_file, &json_val)?;
        }
        Self::clear_auth_block();

        info!("Target sync berhasil diubah ke: {:?}", cfg);
        Ok(cfg)
    }

    /// Tests connectivity with target server URL
    pub async fn ping_server(url: &str) -> PingResult {
        let client = TimedClient::new(std::time::Duration::from_millis(3500));

        let target_url = format!("{}/api/sync/events/", url.trim_end_matches('/'));
        let auth = match Self::auth_headers() {
            Ok(a) => a,
            Err(message) => return PingResult { success: false, status_code: None, latency_ms: 0, message },
        };
        let start = Instant::now();

        match auth
            .apply(client.get(&target_url))
            .send()
            .await
        {
            Ok(resp) => {
                let latency_ms = start.elapsed().as_millis() as u64;
                let status = resp.status();
                if status.is_success() {
                    PingResult {
                        success: true,
                        status_code: Some(status.as_u16()),
                        latency_ms,
                        message: format!("Terhubung dengan sukses ({} ms)", latency_ms),
                    }
                } else {
                    PingResult {
                        success: false,
                        status_code: Some(status.as_u16()),
                        latency_ms,
                        message: Self::http_error(resp).await,
                    }
                }
            }
            Err(e) => {
                let latency_ms = start.elapsed().as_millis() as u64;
                let msg = if e.is_timeout() {
                    "Koneksi timeout setelah 3.5 detik".to_string()
                } else if e.is_connect() {
                    "Gagal menghubungkan ke server web. Pastikan server aktif.".to_string()
                } else {
                    format!("Error koneksi: {}", e)
                };
                PingResult {
                    success: false,
                    status_code: None,
                    latency_ms,
                    message: msg,
                }
            }
        }
    }

    /// Fetches all public events from hosted server
    pub async fn fetch_hosted_events(url: &str) -> Result<Vec<HostedEventOption>, String> {
        let client = TimedClient::new(std::time::Duration::from_millis(5000));

        let target_url = format!("{}/api/sync/events/", url.trim_end_matches('/'));
        let auth = Self::auth_headers()?;

        let resp = auth
            .apply(client.get(&target_url))
            .send()
            .await
            .map_err(|e| format!("Gagal memuat event dari web server: {}", e))?;

        if !resp.status().is_success() {
            return Err(Self::http_error(resp).await);
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Format JSON tidak valid: {}", e))?;

        if body.get("status").and_then(|s| s.as_str()) != Some("success") {
            let err = body
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Server web gagal memuat event");
            return Err(err.to_string());
        }

        Ok(Self::parse_hosted_events(&body))
    }

    /// The `events` of `api/sync/events/`. The web sends `tanggal_event` / `tempat_event`; the
    /// older names `tanggal_mulai` / `tempat` are still read. Empty values count as missing.
    fn parse_hosted_events(body: &serde_json::Value) -> Vec<HostedEventOption> {
        let text = |item: &serde_json::Value, keys: &[&str]| {
            keys.iter()
                .filter_map(|k| item.get(*k).and_then(|v| v.as_str()))
                .map(str::trim)
                .find(|v| !v.is_empty())
                .map(str::to_string)
        };
        body.get("events")
            .and_then(|e| e.as_array())
            .map(|arr| arr.iter().filter_map(|item| {
                Some(HostedEventOption {
                    id: item.get("id")?.as_i64()?,
                    nama_event: text(item, &["nama_event"]).unwrap_or_else(|| "Event Tanpa Nama".to_string()),
                    tanggal_mulai: text(item, &["tanggal_event", "tanggal_mulai"]),
                    tanggal_selesai: text(item, &["tanggal_selesai"]),
                    tempat: text(item, &["tempat_event", "tempat"]),
                    status: text(item, &["status"]),
                })
            }).collect())
            .unwrap_or_default()
    }

    /// Reads event mapping configuration from event_mapping.json
    pub fn get_event_mapping(
        db_path: Option<&PathBuf>,
        local_event_id: i64,
        local_event_name: Option<&str>,
        target_mode: &str,
    ) -> EventMapping {
        // Only this app's own mapping file, and only the key of this target mode: the old local
        // app's file and its mode-less `local_<id>` keys may point at another web event, and a
        // full push to the wrong event replaces its brackets.
        let mapping_file = Self::get_config_dir(db_path).join("event_mapping.json");
        let path_to_read = mapping_file.exists().then_some(mapping_file);

        let mut hosted_id = None;
        let mut hosted_name = None;

        if let Some(p) = path_to_read {
            if let Ok(content) = std::fs::read_to_string(&p) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    let scoped_key = if target_mode == "custom" {
                        let url = Self::get_sync_config(db_path).url;
                        Some(format!("local_{}_{}_{}", local_event_id, target_mode, custom_url_scope_key(&url)))
                    } else {
                        None
                    };
                    let fallback_key = format!("local_{}_{}", local_event_id, target_mode);
                    let entry = scoped_key
                        .as_deref()
                        .and_then(|k| val.get(k))
                        .or_else(|| val.get(&fallback_key));
                    if let Some(e) = entry {
                        hosted_id = e.get("hosted_event_id").and_then(|v| v.as_i64());
                        hosted_name = e
                            .get("hosted_event_name")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                    }
                }
            }
        }

        let is_mismatch = match (&hosted_name, local_event_name) {
            (Some(hn), Some(ln)) => {
                let h_clean = hn.trim().to_lowercase();
                let l_clean = ln.trim().to_lowercase();
                !h_clean.is_empty() && !l_clean.is_empty() && h_clean != l_clean
            }
            _ => false,
        };

        EventMapping {
            hosted_event_id: hosted_id,
            hosted_event_name: hosted_name,
            target_mode: target_mode.to_string(),
            is_mismatch,
        }
    }

    /// Drops every web-portal mapping of a local event (all target modes), e.g. after
    /// the event was deleted, so a stale mapping cannot be picked up again.
    pub fn remove_event_mapping(db_path: Option<&PathBuf>, local_event_id: i64) -> Result<(), String> {
        let mapping_file = Self::get_config_dir(db_path).join("event_mapping.json");
        let _lock = CONFIG_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        if !mapping_file.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&mapping_file).map_err(|e| e.to_string())?;
        let mut data: serde_json::Value = serde_json::from_str(&content).map_err(|e| e.to_string())?;
        let exact = format!("local_{}", local_event_id);
        let prefix = format!("local_{}_", local_event_id);
        let mut changed = false;
        if let Some(obj) = data.as_object_mut() {
            let before = obj.len();
            obj.retain(|k, _| k != &exact && !k.starts_with(&prefix));
            changed = obj.len() != before;
        }
        if changed {
            atomic_write_json(&mapping_file, &data)?;
        }
        Ok(())
    }

    /// Saves event mapping to event_mapping.json
    pub fn set_event_mapping(
        db_path: Option<&PathBuf>,
        local_event_id: i64,
        hosted_event_id: i64,
        hosted_event_name: &str,
        target_mode: &str,
    ) -> Result<(), String> {
        let dir = Self::get_config_dir(db_path);
        let _ = std::fs::create_dir_all(&dir);
        let mapping_file = dir.join("event_mapping.json");
        let key = if target_mode == "custom" {
            let url = Self::get_sync_config(db_path).url;
            format!("local_{}_{}_{}", local_event_id, target_mode, custom_url_scope_key(&url))
        } else {
            format!("local_{}_{}", local_event_id, target_mode)
        };

        {
            let _lock = CONFIG_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            let mut data = if mapping_file.exists() {
                let content = std::fs::read_to_string(&mapping_file).unwrap_or_default();
                serde_json::from_str::<serde_json::Value>(&content)
                    .unwrap_or_else(|_| serde_json::json!({}))
            } else {
                serde_json::json!({})
            };

            if let Some(obj) = data.as_object_mut() {
                obj.insert(
                    key,
                    serde_json::json!({
                        "hosted_event_id": hosted_event_id,
                        "hosted_event_name": hosted_event_name.trim(),
                        "target_mode": target_mode,
                    }),
                );
            }

            atomic_write_json(&mapping_file, &data)?;
        }
        Self::clear_auth_block();

        info!(
            "Event mapping saved: local #{} -> hosted #{} ({})",
            local_event_id, hosted_event_id, hosted_event_name
        );
        Ok(())
    }

    /// Pulls athletes, categories, clubs, and utusan idempotently from web server
    pub async fn pull_athletes_from_hosted(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
    ) -> Result<PullResult, String> {
        let _bulk_guard = try_acquire_bulk_sync(db_path)?;
        let sync_cfg = Self::get_sync_config(db_path);
        let mapping =
            Self::get_event_mapping(db_path, local_event_id, None, &sync_cfg.mode);

        let hosted_event_id = match mapping.hosted_event_id {
            Some(id) => id,
            None => {
                return Err(
                    "Event lokal belum dihubungkan ke Event di Web Public. Silakan hubungkan event terlebih dahulu.".to_string(),
                );
            }
        };

        let client = TimedClient::new(std::time::Duration::from_secs(30));

        let target_url = format!(
            "{}/api/sync/export-atlet/{}/",
            sync_cfg.url.trim_end_matches('/'),
            hosted_event_id
        );
        let auth = Self::auth_headers()?;

        let resp = auth
            .apply(client.get(&target_url))
            .send()
            .await
            .map_err(|e| format!("Gagal koneksi ke server web saat menarik atlet: {}", e))?;

        if !resp.status().is_success() {
            return Err(Self::http_error(resp).await);
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Format respon tidak valid: {}", e))?;

        if body.get("status").and_then(|s| s.as_str()) != Some("success") {
            let err = body
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Server web mengembalikan status gagal");
            return Err(err.to_string());
        }

        let mut created_count = 0;
        let mut updated_count = 0;
        let mut utusan_logo_tasks = Vec::new();

        // Steps 1-4 are one transaction: a failure part-way leaves nothing half pulled.
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(|e| format!("Gagal memulai transaksi: {}", e))?;

        // 1. Sync Perguruan
        if let Some(perguruans) = body.get("perguruans").and_then(|p| p.as_array()) {
            for p_val in perguruans {
                if let Some(p_name) = p_val.as_str() {
                    let clean = p_name.trim().to_uppercase();
                    if !clean.is_empty() {
                        let existing: Option<i64> = sqlx::query_scalar(
                            "SELECT id FROM backend_perguruan WHERE event_id = ? AND UPPER(nama_perguruan) = ?"
                        )
                        .bind(local_event_id)
                        .bind(&clean)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;

                        if existing.is_none() {
                            sqlx::query(
                                "INSERT INTO backend_perguruan (event_id, nama_perguruan) VALUES (?, ?)"
                            )
                            .bind(local_event_id)
                            .bind(&clean)
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
        }

        // 2. Sync Utusan (with logo tasks)
        if let Some(utusans_detail) = body.get("utusans_detail").and_then(|u| u.as_array()) {
            for u_item in utusans_detail {
                let name = u_item
                    .get("nama_utusan")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_uppercase();
                let logo_url = u_item
                    .get("logo_url")
                    .and_then(|l| l.as_str())
                    .map(|s| s.trim().to_string());

                if !name.is_empty() {
                    let existing_id: Option<i64> = sqlx::query_scalar(
                        "SELECT id FROM backend_utusan WHERE event_id = ? AND UPPER(nama_utusan) = ?"
                    )
                    .bind(local_event_id)
                    .bind(&name)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;

                    let u_id = match existing_id {
                        Some(id) => id,
                        None => {
                            let res = sqlx::query(
                                "INSERT INTO backend_utusan (event_id, nama_utusan, logo) VALUES (?, ?, NULL)"
                            )
                            .bind(local_event_id)
                            .bind(&name)
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                            res.last_insert_rowid()
                        }
                    };

                    if let Some(l_url) = logo_url {
                        if !l_url.is_empty() {
                            utusan_logo_tasks.push((u_id, name.clone(), l_url));
                        }
                    }
                }
            }
        } else if let Some(utusans) = body.get("utusans").and_then(|u| u.as_array()) {
            for u_val in utusans {
                if let Some(u_name) = u_val.as_str() {
                    let clean = u_name.trim().to_uppercase();
                    if !clean.is_empty() {
                        let existing: Option<i64> = sqlx::query_scalar(
                            "SELECT id FROM backend_utusan WHERE event_id = ? AND UPPER(nama_utusan) = ?"
                        )
                        .bind(local_event_id)
                        .bind(&clean)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;

                        if existing.is_none() {
                            sqlx::query(
                                "INSERT INTO backend_utusan (event_id, nama_utusan, logo) VALUES (?, ?, NULL)"
                            )
                            .bind(local_event_id)
                            .bind(&clean)
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
        }

        // 3. Sync Nomor Tanding
        if let Some(nomor_tandings) = body.get("nomor_tandings").and_then(|nt| nt.as_array()) {
            for nt_item in nomor_tandings {
                let name = nt_item
                    .get("nama_nomor_tanding")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .trim();
                let is_bob = nt_item
                    .get("is_bob")
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false);

                if !name.is_empty() {
                    let existing: Option<(i64, bool)> = sqlx::query_as(
                        // Same category whatever its case / spacing on the web; an exact name wins.
                        "SELECT id, is_bob FROM backend_nomortanding WHERE event_id = ?1 AND UPPER(TRIM(nama_nomor_tanding)) = UPPER(TRIM(?2))
                         ORDER BY (nama_nomor_tanding = ?2) DESC, id LIMIT 1"
                    )
                    .bind(local_event_id)
                    .bind(name)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;

                    match existing {
                        Some((id, cur_bob)) => {
                            if cur_bob != is_bob {
                                sqlx::query(
                                    "UPDATE backend_nomortanding SET is_bob = ? WHERE id = ?"
                                )
                                .bind(is_bob)
                                .bind(id)
                                .execute(&mut *tx)
                                .await
                                .map_err(|e| e.to_string())?;
                            }
                        }
                        None => {
                            sqlx::query(
                                "INSERT INTO backend_nomortanding (event_id, nama_nomor_tanding, is_bob, has_vr) VALUES (?, ?, ?, 0)"
                            )
                            .bind(local_event_id)
                            .bind(name)
                            .bind(is_bob)
                            .execute(&mut *tx)
                            .await
                            .map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
        }

        // 4. Sync Atlet (idempotent update or insert).
        // The web's `public_detail_id` is the key: a number for an individual entry, "B_<id>" for
        // a team entry; team members get "MEMBER_<team>_<id>" so drawing and rosters skip them
        // (same codes as the old local app). An empty `kode_atlet` / `nik` is "no code", never a
        // match: matching '' merged every athlete without a code into one row. A name only matches
        // a row of the same contingent that is not linked to a web entry yet, and no local row is
        // claimed twice in one pull.
        let mut claimed: std::collections::HashSet<i64> = std::collections::HashSet::new();
        if let Some(atlets_data) = body.get("atlets").and_then(|a| a.as_array()) {
            for a_item in atlets_data {
                let text = |key: &str| {
                    a_item.get(key).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
                };
                let kode_atlet = text("kode_atlet");
                let nik = text("nik");
                let perguruan_name = text("perguruan").map(|s| s.to_uppercase()).unwrap_or_default();
                let utusan_name = text("utusan").map(|s| s.to_uppercase()).unwrap_or_default();
                let nt_name = text("nomor_tanding").unwrap_or_default();
                let public_detail_id = match a_item.get("public_detail_id") {
                    Some(serde_json::Value::Number(n)) => Some(n.to_string()),
                    Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
                    _ => None,
                };
                let is_member = a_item.get("is_beregu_member").and_then(|b| b.as_bool()).unwrap_or(false);
                let beregu_id = a_item.get("beregu_id").and_then(|b| b.as_i64());
                let is_priority = a_item.get("is_priority").and_then(|ip| ip.as_bool()).unwrap_or(false);

                let mut nama = text("nama_atlet").unwrap_or_default();
                if nama.is_empty() {
                    nama = match &kode_atlet {
                        Some(k) => format!("ATLET {}", k),
                        None => "-".to_string(),
                    };
                }
                if nt_name.is_empty() {
                    continue;
                }

                // Member code = "MEMBER_" + the team entry's code ("B_<team>") + "_" + its id,
                // the format the old local app stored (e.g. MEMBER_B_4_1).
                let additional_code_val: Option<String> = if is_member {
                    public_detail_id.as_ref().map(|p| match beregu_id {
                        Some(b) => format!("MEMBER_B_{b}_{p}"),
                        None => format!("MEMBER_{p}"),
                    })
                } else {
                    public_detail_id.clone()
                };

                // Resolve Perguruan ID
                let perguruan_id: Option<i64> = if !perguruan_name.is_empty() {
                    sqlx::query_scalar(
                        "SELECT id FROM backend_perguruan WHERE event_id = ? AND UPPER(nama_perguruan) = ?"
                    )
                    .bind(local_event_id)
                    .bind(&perguruan_name)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?
                } else {
                    None
                };

                // Resolve Utusan ID
                let utusan_id: Option<i64> = if !utusan_name.is_empty() {
                    sqlx::query_scalar(
                        "SELECT id FROM backend_utusan WHERE event_id = ? AND UPPER(nama_utusan) = ?"
                    )
                    .bind(local_event_id)
                    .bind(&utusan_name)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?
                } else {
                    None
                };

                // Resolve Nomor Tanding ID
                let nt_id: Option<i64> = sqlx::query_scalar(
                    "SELECT id FROM backend_nomortanding WHERE event_id = ?1 AND UPPER(TRIM(nama_nomor_tanding)) = UPPER(TRIM(?2))
                     ORDER BY (nama_nomor_tanding = ?2) DESC, id LIMIT 1"
                )
                .bind(local_event_id)
                .bind(&nt_name)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;

                let Some(nomor_tanding_id) = nt_id else {
                    continue;
                };

                // Candidate rows of this category, first one not yet claimed in this pull.
                let mut existing_atlet_id: Option<i64> = None;
                let mut lookups: Vec<(&str, String)> = Vec::new();
                if let Some(code) = &additional_code_val {
                    lookups.push(("additional_code = ?", code.clone()));
                }
                if is_member {
                    // a member stored with its bare id by an earlier desktop pull: repair it
                    if let Some(p) = &public_detail_id {
                        lookups.push(("additional_code = ?", p.clone()));
                    }
                }
                if let Some(k) = &kode_atlet {
                    lookups.push(("kode_atlet = ?", k.clone()));
                }
                for (cond, val) in lookups {
                    let ids: Vec<i64> = sqlx::query_scalar(&format!(
                        "SELECT id FROM backend_atlet WHERE event_id = ? AND nomor_tanding_id = ? AND {cond} ORDER BY id"
                    ))
                    .bind(local_event_id)
                    .bind(nomor_tanding_id)
                    .bind(&val)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                    if let Some(id) = ids.into_iter().find(|id| !claimed.contains(id)) {
                        existing_atlet_id = Some(id);
                        break;
                    }
                }
                if existing_atlet_id.is_none() && nama != "-" && !nama.starts_with("ATLET ") {
                    // An athlete typed in locally: same name and contingent, not linked to the web.
                    // A team member may also be a row of the same team stored by the old local
                    // app with another member suffix.
                    let member_prefix = match (is_member, beregu_id) {
                        (true, Some(b)) => format!("MEMBER\\_B\\_{b}\\_%"),
                        _ => String::new(),
                    };
                    let ids: Vec<i64> = sqlx::query_scalar(
                        "SELECT id FROM backend_atlet
                          WHERE event_id = ? AND nomor_tanding_id = ? AND LOWER(nama_atlet) = LOWER(?)
                            AND utusan_id IS ?
                            AND (COALESCE(additional_code, '') = '' OR (? != '' AND additional_code LIKE ? ESCAPE '\\'))
                          ORDER BY id"
                    )
                    .bind(local_event_id)
                    .bind(nomor_tanding_id)
                    .bind(&nama)
                    .bind(utusan_id)
                    .bind(&member_prefix)
                    .bind(&member_prefix)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                    existing_atlet_id = ids.into_iter().find(|id| !claimed.contains(id));
                }

                match existing_atlet_id {
                    Some(a_id) => {
                        sqlx::query(
                            "UPDATE backend_atlet SET nama_atlet = ?, perguruan_id = ?, utusan_id = ?, nik = ?, kode_atlet = ?, additional_code = ?, is_priority = ? WHERE id = ?"
                        )
                        .bind(&nama)
                        .bind(perguruan_id)
                        .bind(utusan_id)
                        .bind(nik.as_deref())
                        .bind(kode_atlet.as_deref())
                        .bind(additional_code_val.as_deref())
                        .bind(is_priority)
                        .bind(a_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                        claimed.insert(a_id);
                        updated_count += 1;
                    }
                    None => {
                        let res = sqlx::query(
                            "INSERT INTO backend_atlet (event_id, nama_atlet, nik, kode_atlet, additional_code, is_priority, perguruan_id, utusan_id, nomor_tanding_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
                        )
                        .bind(local_event_id)
                        .bind(&nama)
                        .bind(nik.as_deref())
                        .bind(kode_atlet.as_deref())
                        .bind(additional_code_val.as_deref())
                        .bind(is_priority)
                        .bind(perguruan_id)
                        .bind(utusan_id)
                        .bind(nomor_tanding_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                        claimed.insert(res.last_insert_rowid());
                        created_count += 1;
                    }
                }
            }
        }

        tx.commit().await.map_err(|e| format!("Gagal menyimpan data tarikan: {}", e))?;
        // 5. Download Utusan Logos
        let mut logo_count = 0;
        let media_dir = Self::get_media_dir(db_path).join("logo_utusan");
        let _ = std::fs::create_dir_all(&media_dir);

        let img_client = TimedClient::new(std::time::Duration::from_secs(10));

        for (u_id, u_name, logo_url) in utusan_logo_tasks {
            let mut target_url = logo_url;
            if target_url.starts_with('/') {
                target_url = format!("{}{}", sync_cfg.url.trim_end_matches('/'), target_url);
            }

            let clean_slug = u_name
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect::<String>()
                .to_lowercase();
            let file_name = format!("{}_{}.{}", clean_slug, u_id, Self::logo_file_ext(&target_url));
            let local_dest = media_dir.join(&file_name);
            let rel_path = format!("logo_utusan/{}", file_name);

            // Downloaded on every pull: a kontingen that changed its logo on the web gets the new
            // one. The file is rewritten only when it changed; a failed download keeps the old one.
            let mut saved = false;
            if let Ok(resp) = img_client.get(&target_url).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        let same = std::fs::read(&local_dest).map(|old| old == bytes.as_ref()).unwrap_or(false);
                        saved = same || std::fs::write(&local_dest, &bytes).is_ok();
                        if saved && !same {
                            logo_count += 1;
                        }
                    }
                }
            }
            if saved || local_dest.exists() {
                let _ = sqlx::query("UPDATE backend_utusan SET logo = ? WHERE id = ?")
                    .bind(&rel_path)
                    .bind(u_id)
                    .execute(pool)
                    .await;
            }
        }

        let hosted_label = mapping
            .hosted_event_name
            .map(|n| format!("'{}' (ID {})", n, hosted_event_id))
            .unwrap_or_else(|| format!("ID #{}", hosted_event_id));

        let mut msg = format!(
            "Berhasil menarik data dari {}: {} atlet baru ditambahkan, {} diperbarui (Total: {} atlet)",
            hosted_label,
            created_count,
            updated_count,
            created_count + updated_count
        );
        if logo_count > 0 {
            msg.push_str(&format!(", {} logo kontingen diunduh", logo_count));
        }
        msg.push('.');

        info!("{}", msg);

        Ok(PullResult {
            success: true,
            message: msg,
            created_count,
            updated_count,
            logo_count,
        })
    }

    /// Pushes brackets & matches to web server
    /// File extension for a downloaded logo, from the URL path (S3 URLs carry a `?query`).
    fn logo_file_ext(url: &str) -> &'static str {
        let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
        match path.rsplit('.').next().unwrap_or("") {
            "png" => "png",
            "jpg" | "jpeg" => "jpg",
            "gif" => "gif",
            "svg" => "svg",
            _ => "webp",
        }
    }

    /// `DatabaseManager::podium_fields` on a pooled connection.
    async fn podium_of(
        pool: &Pool<Sqlite>,
        bagan_id: i64,
    ) -> Result<Option<serde_json::Map<String, serde_json::Value>>, String> {
        let mut conn = pool.acquire().await.map_err(|e| format!("Gagal membuka database: {}", e))?;
        Ok(crate::db::DatabaseManager::podium_fields(&mut conn, bagan_id).await)
    }

    /// Queue endpoints whose payload gets the web `event_id` when it is sent.
    fn needs_web_event_id(endpoint: &str) -> bool {
        ["tatami-status", "api/status/", "api/result/", "api/reopen/", "api/final-result/"]
            .iter()
            .any(|e| endpoint.contains(e))
    }

    pub async fn push_bagan_to_hosted(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
        bagan_ids: Option<Vec<i64>>,
    ) -> Result<String, String> {
        let _bulk_guard = try_acquire_bulk_sync(db_path)?;
        Self::push_bagans(pool, db_path, local_event_id, bagan_ids, false).await
    }

    /// The `api/sync/push-bagan/` payload for some (or all) bagans of an event. `replace_bouts`
    /// lists the kodes of the pushed bagans: the web drops their bouts that are no longer here
    /// (a regenerated referchange has new bouts). Older webs ignore it.
    pub async fn build_bagan_push_payload(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
        bagan_ids: Option<Vec<i64>>,
        mirror: bool,
    ) -> Result<serde_json::Value, String> {
        let sync_cfg = Self::get_sync_config(db_path);
        let mapping =
            Self::get_event_mapping(db_path, local_event_id, None, &sync_cfg.mode);

        let hosted_event_id = match mapping.hosted_event_id {
            Some(id) => id,
            None => {
                return Err(
                    "Event lokal belum dihubungkan ke Event di Web Public. Silakan pilih event di tombol Hubungkan ke Event Web terlebih dahulu.".to_string(),
                );
            }
        };

        let event_code: String = sqlx::query_scalar(
            "SELECT COALESCE(kode_event, 'EV' || id) FROM backend_event WHERE id = ?"
        )
        .bind(local_event_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Gagal memuat kode event: {}", e))?;

        // Query bagans
        let bagan_query = if let Some(ref ids) = bagan_ids {
            if ids.is_empty() {
                return Err("Tidak ada bagan yang dipilih untuk dikirim.".to_string());
            }
            let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            format!(
                "SELECT b.id, b.nama_bagan, b.tipe_tanding, b.pool, b.kode, b.is_bob, \
                 COALESCE(b.bagan_kind, '') AS bagan_kind, COALESCE(b.pool_index, 0) AS pool_index, \
                 nt.nama_nomor_tanding \
                 FROM backend_bagan b \
                 LEFT JOIN backend_nomortanding nt ON b.nomor_tanding_id = nt.id \
                 WHERE b.event_id = ? AND b.id IN ({}) ORDER BY b.id ASC",
                placeholders
            )
        } else {
            "SELECT b.id, b.nama_bagan, b.tipe_tanding, b.pool, b.kode, b.is_bob, \
             COALESCE(b.bagan_kind, '') AS bagan_kind, COALESCE(b.pool_index, 0) AS pool_index, \
             nt.nama_nomor_tanding \
             FROM backend_bagan b \
             LEFT JOIN backend_nomortanding nt ON b.nomor_tanding_id = nt.id \
             WHERE b.event_id = ? ORDER BY b.id ASC".to_string()
        };

        let mut b_query = sqlx::query(&bagan_query).bind(local_event_id);
        if let Some(ref ids) = bagan_ids {
            for id in ids {
                b_query = b_query.bind(id);
            }
        }

        let bagan_rows = b_query
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat data bagan: {}", e))?;

        if bagan_rows.is_empty() {
            return Err("Tidak ada bagan yang ditemukan untuk dikirim.".to_string());
        }

        let mut bagans_payload = Vec::new();

        for b_row in bagan_rows {
            let b_id: i64 = b_row.get("id");
            let b_nama: Option<String> = b_row.get("nama_bagan");
            let b_tipe: Option<String> = b_row.get("tipe_tanding");
            let b_pool: i32 = b_row.get("pool");
            let b_kode: Option<String> = b_row.get("kode");
            let b_is_bob: bool = b_row.get("is_bob");
            let b_kind: String = b_row.get("bagan_kind");
            let b_pool_index: i32 = b_row.get("pool_index");
            let nt_name: Option<String> = b_row.get("nama_nomor_tanding");

            // Fetch details for this bagan
            let detail_rows = sqlx::query(
                "SELECT d.id, d.round, d.urutan, d.score1, d.score2, d.scorekecil1, d.scorekecil2, \
                 d.vr1, d.vr2, d.kata1, d.kata2, d.pemenang, d.selesai, d.win_reason, \
                 a1.nama_atlet as a1_nama, a1.kode_atlet as a1_kode, a1.additional_code as a1_add, a1.is_priority as a1_prio, \
                 p1.nama_perguruan as a1_perg, u1.nama_utusan as a1_uts, \
                 a2.nama_atlet as a2_nama, a2.kode_atlet as a2_kode, a2.additional_code as a2_add, a2.is_priority as a2_prio, \
                 p2.nama_perguruan as a2_perg, u2.nama_utusan as a2_uts \
                 FROM backend_detailbagan d \
                 LEFT JOIN backend_atlet a1 ON d.atlet1_id = a1.id \
                 LEFT JOIN backend_perguruan p1 ON a1.perguruan_id = p1.id \
                 LEFT JOIN backend_utusan u1 ON a1.utusan_id = u1.id \
                 LEFT JOIN backend_atlet a2 ON d.atlet2_id = a2.id \
                 LEFT JOIN backend_perguruan p2 ON a2.perguruan_id = p2.id \
                 LEFT JOIN backend_utusan u2 ON a2.utusan_id = u2.id \
                 WHERE d.bagan_id = ? AND COALESCE(d.team, 0) = 0 ORDER BY d.round ASC, d.urutan ASC"
            )
            .bind(b_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat detail bagan #{}: {}", b_id, e))?;

            let mut dbs_payload = Vec::new();
            for d_row in detail_rows {
                let d_id: i64 = d_row.get("id");
                let round: Option<i32> = d_row.get("round");
                let urutan: Option<i32> = d_row.get("urutan");
                let score1: Option<String> = d_row.get("score1");
                let score2: Option<String> = d_row.get("score2");
                let scorekecil1: Option<String> = d_row.get("scorekecil1");
                let scorekecil2: Option<String> = d_row.get("scorekecil2");
                let vr1: bool = d_row.get("vr1");
                let vr2: bool = d_row.get("vr2");
                let kata1: Option<String> = d_row.get("kata1");
                let kata2: Option<String> = d_row.get("kata2");
                let pemenang: Option<String> = d_row.get("pemenang");
                let selesai: bool = d_row.get("selesai");
                let win_reason: Option<String> = d_row.get("win_reason");

                let a1_nama: Option<String> = d_row.get("a1_nama");
                let a1_kode: Option<String> = d_row.get("a1_kode");
                let a1_add: Option<String> = d_row.get("a1_add");
                let a1_prio: Option<bool> = d_row.get("a1_prio");
                let a1_perg: Option<String> = d_row.get("a1_perg");
                let a1_uts: Option<String> = d_row.get("a1_uts");

                let a2_nama: Option<String> = d_row.get("a2_nama");
                let a2_kode: Option<String> = d_row.get("a2_kode");
                let a2_add: Option<String> = d_row.get("a2_add");
                let a2_prio: Option<bool> = d_row.get("a2_prio");
                let a2_perg: Option<String> = d_row.get("a2_perg");
                let a2_uts: Option<String> = d_row.get("a2_uts");

                let kode_realtime = format!("{}-{}-{}", event_code, b_id, d_id);

                dbs_payload.push(serde_json::json!({
                    "round": round,
                    "urutan": urutan,
                    "atlet1_nama": a1_nama.unwrap_or_default(),
                    "atlet1_kode": a1_kode.unwrap_or_default(),
                    "atlet1_perguruan": a1_perg.unwrap_or_default(),
                    "atlet1_utusan": a1_uts.unwrap_or_default(),
                    "atlet1_public_detail_id": a1_add.unwrap_or_default(),
                    "atlet1_is_priority": a1_prio.unwrap_or(false),
                    "atlet2_nama": a2_nama.unwrap_or_default(),
                    "atlet2_kode": a2_kode.unwrap_or_default(),
                    "atlet2_perguruan": a2_perg.unwrap_or_default(),
                    "atlet2_utusan": a2_uts.unwrap_or_default(),
                    "atlet2_public_detail_id": a2_add.unwrap_or_default(),
                    "atlet2_is_priority": a2_prio.unwrap_or(false),
                    "kode_realtime": kode_realtime,
                    "score1": score1,
                    "score2": score2,
                    "scorekecil1": scorekecil1,
                    "scorekecil2": scorekecil2,
                    "vr1": vr1,
                    "vr2": vr2,
                    "kata1": kata1,
                    "kata2": kata2,
                    "selesai": selesai,
                    "pemenang": pemenang,
                    "win_reason": win_reason,
                }));
            }

            let mut bagan_payload = serde_json::json!({
                "kode": b_kode.unwrap_or_default(),
                "nama_bagan": b_nama,
                "nomor_tanding": nt_name.unwrap_or_default(),
                "is_bob": b_is_bob,
                "tipe_tanding": b_tipe,
                "pool": b_pool,
                "bagan_kind": b_kind,
                "pool_index": b_pool_index,
                "round_robin": b_kind == "round_robin",
                "detail_bagans": dbs_payload,
            });
            if let Some(podium) = Self::podium_of(pool, b_id).await? {
                bagan_payload.as_object_mut().expect("object").extend(podium);
            }
            bagans_payload.push(bagan_payload);
        }

        // Every kode this event still has: on a partial push the web removes the pushed categories'
        // brackets that are no longer here (re-drawn), and nothing else.
        let known_kodes: Vec<String> = sqlx::query_scalar(
            "SELECT kode FROM backend_bagan WHERE event_id = ? AND kode IS NOT NULL AND kode <> ''"
        )
        .bind(local_event_id)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Gagal memuat kode bagan: {}", e))?;

        let is_full_sync = bagan_ids.is_none();
        let payload = serde_json::json!({
            "event_pk": hosted_event_id,
            "bagans": bagans_payload,
            "is_full_sync": is_full_sync,
            "known_kodes": known_kodes,
            "mirror": mirror && is_full_sync,
        });
        Ok(payload)
    }

    /// Queues a push of these bagans (`api/sync/push-bagan/`) behind the event's live rows, so
    /// it reaches the web before any result of their bouts and is retried while offline. Used
    /// after a referchange is generated, regenerated or deleted. Returns false (nothing queued)
    /// when the event has live sync off or is not linked to a web event.
    pub async fn queue_bagan_push(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
        bagan_ids: Vec<i64>,
    ) -> Result<bool, String> {
        let live: bool = sqlx::query_scalar("SELECT COALESCE(is_live_sync_enabled, 0) FROM backend_event WHERE id = ?")
            .bind(local_event_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        let mode = Self::get_sync_config(db_path).mode;
        if !live || Self::get_event_mapping(db_path, local_event_id, None, &mode).hosted_event_id.is_none() {
            return Ok(false);
        }
        let mut payload = Self::build_bagan_push_payload(pool, db_path, local_event_id, Some(bagan_ids), false).await?;
        // Only referchange bagans are rebuilt with new bouts (regenerate); other bagans' web
        // bouts are left as they are.
        let kodes: Vec<serde_json::Value> = payload["bagans"]
            .as_array()
            .map(|bs| {
                bs.iter()
                    .filter(|b| {
                        let n = b.get("nama_bagan").and_then(|n| n.as_str()).unwrap_or("").to_uppercase();
                        n.contains("REFERCHANGE") || n.contains("REPECHAGE")
                    })
                    .filter_map(|b| b.get("kode").cloned())
                    .filter(|k| k.as_str().is_some_and(|s| !s.is_empty()))
                    .collect()
            })
            .unwrap_or_default();
        payload["replace_bouts"] = serde_json::Value::Array(kodes);
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        crate::db::DatabaseManager::enqueue_live_sync(&mut conn, Some(local_event_id), "api/sync/push-bagan/", payload).await;
        WORKER_KICK.store(true, Ordering::SeqCst);
        Ok(true)
    }

    /// (event id, nomor tanding id) of a bagan.
    pub async fn category_of(pool: &Pool<Sqlite>, bagan_id: i64) -> Option<(i64, i64)> {
        sqlx::query_as::<_, (Option<i64>, Option<i64>)>("SELECT event_id, nomor_tanding_id FROM backend_bagan WHERE id = ?")
            .bind(bagan_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .and_then(|(e, n)| Some((e?, n?)))
    }

    /// After a referchange was generated, regenerated or deleted: queue a push of every bagan of
    /// that category (pools, Final, referchange), so the web gets the new bracket and drops a
    /// deleted one. Returns the line to append to the operator's message.
    pub async fn queue_category_push(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>, category: Option<(i64, i64)>) -> String {
        let Some((event_id, nt_id)) = category else { return String::new() };
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM backend_bagan WHERE event_id = ? AND nomor_tanding_id = ? ORDER BY id")
            .bind(event_id)
            .bind(nt_id)
            .fetch_all(pool)
            .await
            .unwrap_or_default();
        if ids.is_empty() {
            return String::new();
        }
        let queued = Self::queue_bagan_push(pool, db_path, event_id, ids).await;
        Self::note_unsent_categories(pool, event_id, &[nt_id], matches!(queued, Ok(true))).await;
        match queued {
            Ok(true) => "Bagan dikirim ke web lewat antrean sinkronisasi.".to_string(),
            Ok(false) => "Live sync mati atau event belum terhubung: kirim bagan ke web secara manual.".to_string(),
            Err(e) => {
                warn!("Antrean kirim bagan gagal: {e}");
                format!("Bagan belum masuk antrean web: {e}")
            }
        }
    }

    /// A deletion may wait in the queue (offline, switch off) while brackets are drawn again and
    /// sent by hand. Before it goes out, its `known_kodes` also gets the brackets the desktop has
    /// now, so the web keeps them; except those a later row of the queue sends anyway: there an
    /// old web bracket with the same (reused) kode must still go first.
    async fn protect_newer_brackets(pool: &Pool<Sqlite>, event_id: i64, item_id: i64, payload: &mut serde_json::Value) -> Result<(), String> {
        let current: Vec<String> = sqlx::query_scalar("SELECT kode FROM backend_bagan WHERE event_id = ? AND kode IS NOT NULL AND kode <> ''")
            .bind(event_id)
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
        let later: Vec<String> = sqlx::query_scalar(
            "SELECT payload FROM backend_syncqueue WHERE event_id = ? AND id > ? AND endpoint LIKE '%push-bagan%' AND status IN ('pending', 'failed')",
        )
        .bind(event_id)
        .bind(item_id)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
        let mut skip: std::collections::HashSet<String> = std::collections::HashSet::new();
        for p in later {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&p) else { continue };
            skip.extend(v["bagans"].as_array().into_iter().flatten().filter_map(|b| b["kode"].as_str().map(str::to_string)));
        }
        if let Some(known) = payload["known_kodes"].as_array_mut() {
            skip.extend(known.iter().filter_map(|k| k.as_str().map(str::to_string)));
            known.extend(current.into_iter().filter(|k| !skip.contains(k)).map(serde_json::Value::String));
        }
        Ok(())
    }

    /// (bagan id, nomor tanding id) of every bracket of an event that belongs to a category.
    pub async fn bagan_categories(pool: &Pool<Sqlite>, event_id: i64) -> Result<Vec<(i64, i64)>, String> {
        sqlx::query_as("SELECT id, nomor_tanding_id FROM backend_bagan WHERE event_id = ? AND nomor_tanding_id IS NOT NULL")
            .bind(event_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat bagan: {e}"))
    }

    /// Queues a prune-only `push-bagan` after brackets of these categories were deleted (all of
    /// them or only some), when live sync is enabled: the web drops the categories' brackets that
    /// are not in `known_kodes`. The categories must be named: a push without bagans prunes
    /// nothing by itself, yet the web answers 200.
    pub async fn queue_prune_deleted_bagans(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>, local_event_id: i64, category_ids: &[i64]) {
        let Some(hosted_event_id) = Self::live_hosted_event(pool, db_path, local_event_id).await else {
            Self::note_unsent_categories(pool, local_event_id, category_ids, false).await;
            return;
        };
        // The ids are integers from the DB, safe to inline.
        let ids = category_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let categories: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT nama_nomor_tanding FROM backend_nomortanding WHERE id IN ({ids}) AND nama_nomor_tanding IS NOT NULL ORDER BY id"
        ))
        .fetch_all(pool)
        .await
        .unwrap_or_default();
        if categories.is_empty() {
            warn!("Hapus bagan tidak dikirim ke web: nomor tanding [{ids}] tidak ditemukan");
            return;
        }
        if Self::enqueue_prune(pool, local_event_id, hosted_event_id, &categories).await {
            Self::note_unsent_categories(pool, local_event_id, category_ids, true).await;
        }
    }

    /// The same for categories that were deleted together with their brackets: their names have to
    /// be read before the delete. With live sync off nothing is kept for later, because the
    /// categories to remember are gone; the web then keeps what it has.
    pub async fn queue_prune_deleted_categories(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>, local_event_id: i64, names: &[String]) {
        if names.is_empty() {
            return;
        }
        if let Some(hosted_event_id) = Self::live_hosted_event(pool, db_path, local_event_id).await {
            Self::enqueue_prune(pool, local_event_id, hosted_event_id, names).await;
        }
    }

    /// "Hapus event" with "hapus juga di web": the web first, then the event here. When the web
    /// cannot be reached or refuses, nothing is deleted here, so it can be tried again: once the
    /// event and its link are gone nothing could. Sent directly, not queued, because the queue
    /// goes with the event. Live sync may be off: this was asked for.
    pub async fn delete_event_and_web(db: &crate::db::DatabaseManager, event_id: i64) -> Result<crate::models::ResetTournamentSummary, String> {
        let pool = db.get_pool_cloned().ok_or("Database belum terbuka.")?;
        let db_path = db.get_db_path();
        // Held until the event is gone: a waiting live row must not put a bracket back on the web.
        let _bulk_guard = try_acquire_bulk_sync(db_path)?;
        let run = queue_run_for(db_path);
        let _queue_guard = run.lock.lock().await;
        db.check_delete_event(event_id).await.map_err(|e| format!("Event ini belum dihapus, di web juga belum. {e}"))?;
        let removed = Self::clear_web_event(&pool, db_path, event_id)
            .await
            .map_err(|e| format!("Penghapusan di web belum selesai, jadi event ini belum dihapus. {e}"))?;
        let mut summary = db
            .delete_event(event_id)
            .await
            .map_err(|e| format!("Data di web sudah dihapus, tetapi event ini gagal dihapus dari laptop. {e}"))?;
        summary.deleted_web_bagans = Some(removed);
        Ok(summary)
    }

    /// Takes the event's desktop brackets (with their results) and its jadwal off the web, and no
    /// tatami stays "live" there. The web event, its registrations and athletes, and brackets made
    /// on the web stay. Returns how many brackets the web removed.
    async fn clear_web_event(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>, event_id: i64) -> Result<u64, String> {
        let cfg = Self::get_sync_config(db_path);
        let hosted_of = |id: i64| Self::get_event_mapping(db_path, id, None, &cfg.mode).hosted_event_id;
        let Some(hosted) = hosted_of(event_id) else {
            return Err("Event ini tidak terhubung ke web.".to_string());
        };
        let others: Vec<(i64, Option<String>)> = sqlx::query_as("SELECT id, nama_event FROM backend_event WHERE id <> ?")
            .bind(event_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat event: {e}"))?;
        // The web cannot tell whose brackets they are.
        if let Some((_, name)) = others.into_iter().find(|(id, _)| hosted_of(*id) == Some(hosted)) {
            return Err(format!("{} juga terhubung ke event web yang sama.", name.unwrap_or_else(|| "Event lain".to_string())));
        }

        let base = cfg.url.trim_end_matches('/').to_string();
        let auth = Self::auth_headers()?;
        let client = TimedClient::new(std::time::Duration::from_secs(60));
        let answer = |resp: Result<reqwest::Response, reqwest::Error>| async move {
            let resp = resp.map_err(|e| {
                warn!("Hapus event di web: {e}");
                "Web tidak bisa dihubungi. Periksa internet, lalu coba lagi.".to_string()
            })?;
            if !resp.status().is_success() {
                return Err(Self::http_error(resp).await);
            }
            let body: serde_json::Value = resp.json().await.map_err(|e| format!("Jawaban web tidak dikenali: {e}"))?;
            if body["status"].as_str() != Some("success") {
                return Err(body["error"].as_str().unwrap_or("Web menolak permintaan ini.").to_string());
            }
            Ok(body)
        };

        // Brackets are removed per nomor tanding. The web's own list is asked as well: one that was
        // renamed or deleted here while live sync was off still has its bracket there.
        let known = answer(auth.apply(client.get(&format!("{base}/api/sync/export-atlet/{hosted}/"))).send().await).await?;
        let mut names: std::collections::BTreeSet<String> = sqlx::query_scalar::<_, String>(
            "SELECT nama_nomor_tanding FROM backend_nomortanding WHERE event_id = ? AND nama_nomor_tanding IS NOT NULL",
        )
        .bind(event_id)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Gagal memuat nomor tanding: {e}"))?
        .into_iter()
        .collect();
        names.extend(known["nomor_tandings"].as_array().into_iter().flatten().filter_map(|n| n["nama_nomor_tanding"].as_str().map(str::to_string)));

        // Only tatamis the web has heard of: naming one creates it there.
        let mut tatamis: std::collections::BTreeSet<i64> =
            sqlx::query_scalar("SELECT tatami_number FROM backend_tatami WHERE event_id = ? AND tatami_number > 0 AND detail_bagan_id IS NOT NULL")
                .bind(event_id)
                .fetch_all(pool)
                .await
                .map_err(|e| format!("Gagal memuat tatami: {e}"))?
                .into_iter()
                .collect();
        let told: Vec<String> = sqlx::query_scalar("SELECT payload FROM backend_syncqueue WHERE event_id = ? AND endpoint LIKE '%tatami-status%'")
            .bind(event_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat antrean web: {e}"))?;
        tatamis.extend(
            told.iter()
                .filter_map(|p| serde_json::from_str::<serde_json::Value>(p).ok()?["tatami_number"].as_i64())
                .filter(|n| *n > 0),
        );
        let tatamis: Vec<serde_json::Value> = tatamis
            .into_iter()
            .map(|n| {
                serde_json::json!({
                    "tatami_number": n,
                    "is_active": false,
                    "current_category": null,
                    "current_match_label": null,
                    "current_atlet_aka": null,
                    "current_atlet_ao": null,
                })
            })
            .collect();

        let pruned = answer(
            auth.apply(client.post(&format!("{base}/api/sync/push-bagan/")))
                .json(&serde_json::json!({
                    "event_pk": hosted,
                    "bagans": [],
                    "is_full_sync": false,
                    "prune_categories": names,
                    "known_kodes": [],
                    "mirror": false,
                }))
                .send()
                .await,
        )
        .await?;
        answer(
            auth.apply(client.post(&format!("{base}/api/sync/push-roster/")))
                .json(&serde_json::json!({ "event_id": hosted, "tatamis": tatamis, "days": [] }))
                .send()
                .await,
        )
        .await?;
        Ok(pruned["deleted_bagans"].as_u64().unwrap_or(0))
    }

    /// The linked web event, when live sync is on.
    async fn live_hosted_event(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>, local_event_id: i64) -> Option<i64> {
        let live: bool = sqlx::query_scalar("SELECT COALESCE(is_live_sync_enabled, 0) FROM backend_event WHERE id = ?")
            .bind(local_event_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(false);
        let mode = Self::get_sync_config(db_path).mode;
        Self::get_event_mapping(db_path, local_event_id, None, &mode).hosted_event_id.filter(|_| live)
    }

    /// Queues the prune-only push. False: the kodes still here could not be read, nothing is sent.
    async fn enqueue_prune(pool: &Pool<Sqlite>, local_event_id: i64, hosted_event_id: i64, categories: &[String]) -> bool {
        // Never send a list that failed to load: the web would drop the category's other brackets.
        let known_kodes: Vec<String> = match sqlx::query_scalar(
            "SELECT kode FROM backend_bagan WHERE event_id = ? AND kode IS NOT NULL AND kode <> ''"
        )
        .bind(local_event_id)
        .fetch_all(pool)
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Hapus bagan tidak dikirim ke web: {e}");
                return false;
            }
        };
        let payload = serde_json::json!({
            "event_pk": hosted_event_id,
            "bagans": [],
            "is_full_sync": false,
            "prune_categories": categories,
            "known_kodes": known_kodes,
            "mirror": false,
        });
        if let Ok(mut conn) = pool.acquire().await {
            crate::db::DatabaseManager::enqueue_live_sync(&mut conn, Some(local_event_id), "api/sync/push-bagan/", payload).await;
            WORKER_KICK.store(true, Ordering::SeqCst);
        }
        true
    }

    /// `mirror` (full push only): the web is made to match this event exactly. Besides what a
    /// full push does (every bracket, bout, athlete, score and champion; brackets no longer here
    /// are removed), bouts that are no longer in a bracket are removed and champions that are
    /// empty here are cleared there. Older webs ignore the flag and do a plain full push.
    async fn push_bagans(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
        bagan_ids: Option<Vec<i64>>,
        mirror: bool,
    ) -> Result<String, String> {
        // Read before the payload: what is marked during the push stays marked.
        let noted: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM ambrilindo_unsent WHERE event_id = ?")
            .bind(local_event_id)
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        let payload = Self::build_bagan_push_payload(pool, db_path, local_event_id, bagan_ids.clone(), mirror).await?;
        let sync_cfg = Self::get_sync_config(db_path);

        let client = TimedClient::new(std::time::Duration::from_secs(30));

        let target_url = format!("{}/api/sync/push-bagan/", sync_cfg.url.trim_end_matches('/'));
        let auth = Self::auth_headers()?;

        let mut again = mirror;
        let body = loop {
            let resp = auth
                .apply(client.post(&target_url))
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Gagal mengirim bagan ke server web: {}", e))?;

            if !resp.status().is_success() {
                return Err(Self::http_error(resp).await);
            }

            let body: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| format!("Respon server tidak valid: {}", e))?;

            if body.get("status").and_then(|s| s.as_str()) != Some("success") {
                let err = body
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("Server web gagal menyimpan bagan");
                return Err(err.to_string());
            }
            // The brackets of a category name each other's athletes (a final its bronzes from the
            // pools, a pool the runner-up of the other pool), so in no order does the web know
            // everybody the first time. Afterwards it does: once more is enough, never more.
            if again && body["unresolved_champions"].as_i64().unwrap_or(0) > 0 {
                again = false;
                continue;
            }
            break body;
        };

        let msg = body
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("Bagan berhasil dikirim ke server web public.")
            .to_string();
        Self::clear_unsent(pool, local_event_id, noted, bagan_ids.as_deref()).await;

        info!("{}", msg);
        Ok(msg)
    }

    /// Sends the Jadwal (days, rows, cells) and every tatami's live status to the web's
    /// "Roster & live tatami" (`api/sync/push-roster/`, same payload as the old local app).
    /// The web replaces its roster for the event and links cells to bagans by name.
    pub async fn push_roster_to_hosted(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
    ) -> Result<String, String> {
        let _bulk_guard = try_acquire_bulk_sync(db_path)?;
        let sync_cfg = Self::get_sync_config(db_path);
        let mapping = Self::get_event_mapping(db_path, local_event_id, None, &sync_cfg.mode);
        let Some(hosted_event_id) = mapping.hosted_event_id else {
            return Err("Event lokal belum dihubungkan ke Event di Web Public. Silakan pilih event di tombol Hubungkan ke Event Web terlebih dahulu.".to_string());
        };

        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;

        // 1. Tatamis with their live status
        let tatami_numbers: Vec<i64> = sqlx::query_scalar(
            "SELECT tatami_number FROM backend_tatami WHERE event_id = ? AND tatami_number IS NOT NULL ORDER BY tatami_number",
        )
        .bind(local_event_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| format!("Gagal memuat tatami: {}", e))?;
        let mut tatamis = Vec::new();
        for n in &tatami_numbers {
            let live = crate::db::DatabaseManager::tatami_live_payload(&mut conn, local_event_id, *n).await;
            tatamis.push(serde_json::json!({
                "tatami_number": n,
                "is_active": live["is_active"],
                "current_category": live["category_name"],
                "current_match_label": live["match_label"],
                "current_atlet_aka": live["atlet_aka"],
                "current_atlet_ao": live["atlet_ao"],
                "kode_realtime": live["kode_realtime"],
            }));
        }

        // Entries per category (teams count once: their members carry a MEMBER_ code)
        let counts: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT nomor_tanding_id, COUNT(*) FROM backend_atlet
              WHERE event_id = ? AND nomor_tanding_id IS NOT NULL
                AND (additional_code IS NULL OR additional_code NOT LIKE 'MEMBER_%')
              GROUP BY nomor_tanding_id",
        )
        .bind(local_event_id)
        .fetch_all(&mut *conn)
        .await
        .unwrap_or_default();
        let mut count_of: std::collections::HashMap<i64, i64> = counts.into_iter().collect();

        // Festival classes merged after they were scheduled play as one, in the place of the first
        // (like `followMerges` in roster_adapter.ts), also before Jadwal was saved again.
        let names: std::collections::HashMap<i64, Option<String>> =
            sqlx::query_as::<_, (i64, Option<String>)>("SELECT id, nama_nomor_tanding FROM backend_nomortanding WHERE event_id = ?")
                .bind(local_event_id)
                .fetch_all(&mut *conn)
                .await
                .map_err(|e| format!("Gagal memuat nomor tanding: {}", e))?
                .into_iter()
                .collect();
        let merged = crate::db::festival_merges(db_path.map(|p| p.as_path()), local_event_id, &names.keys().copied().collect());
        for (from, into) in &merged {
            let moved = count_of.remove(from).unwrap_or(0);
            *count_of.entry(*into).or_insert(0) += moved;
        }
        let mut placed: std::collections::HashSet<i64> = sqlx::query_scalar(
            "SELECT DISTINCT c.nomor_tanding_id FROM backend_timetablecell c
               JOIN backend_timetablerow r ON c.row_id = r.id JOIN backend_timetableday d ON r.day_id = d.id
              WHERE d.event_id = ? AND c.nomor_tanding_id IS NOT NULL",
        )
        .bind(local_event_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| format!("Gagal memuat jadwal: {}", e))?
        .into_iter()
        .collect();

        // 2. Days, rows, cells
        let days: Vec<(i64, i64, Option<String>)> = sqlx::query_as(
            "SELECT id, [order], tanggal FROM backend_timetableday WHERE event_id = ? ORDER BY [order], id",
        )
        .bind(local_event_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| format!("Gagal memuat jadwal: {}", e))?;
        let mut days_payload = Vec::new();
        let mut cell_total = 0usize;
        for (day_id, order, tanggal) in days {
            let rows: Vec<(i64, i64, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT id, [order], row_type, time_label, label_text FROM backend_timetablerow WHERE day_id = ? ORDER BY [order], id",
            )
            .bind(day_id)
            .fetch_all(&mut *conn)
            .await
            .unwrap_or_default();
            let mut rows_payload = Vec::new();
            for (row_id, row_order, row_type, time_label, label_text) in rows {
                let row_type = row_type.unwrap_or_else(|| "slot".into());
                let mut cells_payload = Vec::new();
                if row_type == "slot" {
                    let cells: Vec<(Option<i64>, Option<i64>, Option<String>, Option<String>)> = sqlx::query_as(
                        "SELECT t.tatami_number, c.nomor_tanding_id, nt.nama_nomor_tanding, c.custom_text
                           FROM backend_timetablecell c
                           JOIN backend_tatami t ON c.tatami_id = t.id
                           LEFT JOIN backend_nomortanding nt ON c.nomor_tanding_id = nt.id
                          WHERE c.row_id = ?
                          ORDER BY t.tatami_number",
                    )
                    .bind(row_id)
                    .fetch_all(&mut *conn)
                    .await
                    .unwrap_or_default();
                    for (t_num, mut nt_id, mut nt_name, custom_text) in cells {
                        let Some(t_num) = t_num else { continue };
                        if let Some(into) = nt_id.and_then(|id| merged.get(&id)) {
                            if !placed.insert(*into) {
                                continue;
                            }
                            nt_id = Some(*into);
                            nt_name = names.get(into).cloned().flatten();
                        }
                        let name = nt_name.clone().or_else(|| custom_text.clone()).unwrap_or_default();
                        let atlet = nt_id.and_then(|id| count_of.get(&id).copied()).unwrap_or(0);
                        let bouts = if atlet > 1 { atlet - 1 } else { atlet };
                        cells_payload.push(serde_json::json!({
                            "tatami_number": t_num,
                            "nomor_tanding_name": name,
                            "category_name": name,
                            "total_matches": bouts,
                            "total_atlets": atlet,
                            "estimated_time": custom_text.clone().unwrap_or_default(),
                            "custom_text": custom_text.unwrap_or_default(),
                        }));
                    }
                    cell_total += cells_payload.len();
                }
                rows_payload.push(serde_json::json!({
                    "order": row_order,
                    "row_type": row_type,
                    "time_label": time_label.unwrap_or_default(),
                    "label_text": label_text.unwrap_or_default(),
                    "cells": cells_payload,
                }));
            }
            let label = match &tanggal {
                Some(t) if !t.trim().is_empty() => format!("Hari {} ({})", order + 1, t),
                _ => format!("Hari {}", order + 1),
            };
            days_payload.push(serde_json::json!({
                "order": order,
                "tanggal": tanggal.filter(|t| !t.trim().is_empty()),
                "label": label,
                "rows": rows_payload,
            }));
        }
        drop(conn);

        if days_payload.is_empty() {
            return Err("Jadwal event ini masih kosong. Buat jadwal di channel Jadwal dulu.".to_string());
        }

        let payload = serde_json::json!({
            "event_id": hosted_event_id,
            "tatamis": tatamis,
            "days": days_payload,
        });
        let client = TimedClient::new(std::time::Duration::from_secs(30));
        let target_url = format!("{}/api/sync/push-roster/", sync_cfg.url.trim_end_matches('/'));
        let auth = Self::auth_headers()?;
        let resp = auth
            .apply(client.post(&target_url))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Gagal mengirim roster ke server web: {}", e))?;
        if !resp.status().is_success() {
            return Err(Self::http_error(resp).await);
        }
        let body: serde_json::Value = resp.json().await.map_err(|e| format!("Respon server tidak valid: {}", e))?;
        if body.get("status").and_then(|s| s.as_str()) != Some("success") {
            return Err(body.get("error").and_then(|e| e.as_str()).unwrap_or("Server web gagal menyimpan roster").to_string());
        }
        let msg = body
            .get("message")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Roster terkirim ({} sel jadwal).", cell_total));
        info!("{}", msg);
        Ok(msg)
    }

    /// Force synchronizes finished matches and champions snapshot to web server
    pub async fn force_sync_results_to_hosted(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
    ) -> Result<String, String> {
        let _bulk_guard = try_acquire_bulk_sync(db_path)?;
        let run = queue_run_for(db_path);
        let _queue_guard = run.lock.lock().await;
        // "Kirim ulang semua hasil" makes the web match this laptop exactly: every bracket,
        // bout, score, winner and champion, with stale bouts, brackets and champions removed.
        // A web without mirror support does a plain full push (brackets still pruned).
        //
        // The push carries everything the event's queued live rows would have sent, so once the
        // web accepted it those rows are marked 'superseded' instead of being resent (stale
        // "running" messages would otherwise replay on the web). Only rows queued before the push
        // started; the newest tatami-status per tatami is still sent (the web's live tatami view).
        let before: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM backend_syncqueue WHERE event_id = ?")
            .bind(local_event_id)
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        if let Some(msg) = Self::send_missed_delete_all(pool, db_path, local_event_id).await? {
            return Ok(msg);
        }
        let msg = Self::push_bagans(pool, db_path, local_event_id, None, true).await?;
        match Self::supersede_queued_rows(pool, local_event_id, before).await {
            Ok(0) => Ok(msg),
            Ok(n) => Ok(format!("{msg} {n} antrean lama ditandai sudah terkirim.")),
            Err(e) => {
                warn!("Force sync: gagal menandai antrean lama: {e}");
                Ok(msg)
            }
        }
    }

    /// Every bracket was deleted while live sync was off: there is nothing to push, so the
    /// deletion is queued instead (live sync on). `None`: a normal full push applies.
    async fn send_missed_delete_all(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>, event_id: i64) -> Result<Option<String>, String> {
        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backend_bagan WHERE event_id = ?")
            .bind(event_id)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Gagal memuat bagan: {e}"))?;
        if left > 0 {
            return Ok(None);
        }
        let deleted: Vec<i64> = sqlx::query_scalar("SELECT ref_id FROM ambrilindo_unsent WHERE event_id = ? AND kind = 'kategori'")
            .bind(event_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Gagal memuat catatan belum terkirim: {e}"))?;
        if deleted.is_empty() {
            return Ok(None);
        }
        Self::queue_prune_deleted_bagans(pool, db_path, event_id, &deleted).await;
        let waiting = Self::get_unsent_changes(pool, event_id).await?.categories;
        Ok((waiting == 0).then(|| "Penghapusan bagan masuk antrean web.".to_string()))
    }

    /// Marks the event's unsent live rows up to `max_id` as 'superseded' (sent through the full
    /// push), except the newest tatami-status of each tatami. Returns how many rows changed.
    pub async fn supersede_queued_rows(pool: &Pool<Sqlite>, local_event_id: i64, max_id: i64) -> Result<u64, String> {
        sqlx::query(
            "UPDATE backend_syncqueue SET status = 'superseded', updated_at = CURRENT_TIMESTAMP \
             WHERE event_id = ?1 AND id <= ?2 AND status IN ('pending', 'failed') \
               AND id NOT IN ( \
                 SELECT MAX(id) FROM backend_syncqueue \
                 WHERE event_id = ?1 AND id <= ?2 AND endpoint LIKE '%tatami-status%' \
                   AND status IN ('pending', 'failed') \
                 GROUP BY COALESCE(json_extract(payload, '$.tatami_number'), '')) ",
        )
        .bind(local_event_id)
        .bind(max_id)
        .execute(pool)
        .await
        .map(|r| r.rows_affected())
        .map_err(|e| format!("Gagal menandai antrean lama: {}", e))
    }

    /// Results-only resend (api/sync/force-results/): finished bouts and the champions that
    /// are set. No longer used by the button (kept for older webs, should one be needed).
    #[allow(dead_code)]
    pub async fn force_sync_results_only(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        local_event_id: i64,
    ) -> Result<String, String> {
        let sync_cfg = Self::get_sync_config(db_path);
        let mapping =
            Self::get_event_mapping(db_path, local_event_id, None, &sync_cfg.mode);

        let hosted_event_id = match mapping.hosted_event_id {
            Some(id) => id,
            None => {
                return Err(
                    "Event lokal belum dihubungkan ke Event di Web Public. Silakan pilih event di Hubungkan ke Event Web terlebih dahulu.".to_string(),
                );
            }
        };

        let event_code: String = sqlx::query_scalar(
            "SELECT COALESCE(kode_event, 'EV' || id) FROM backend_event WHERE id = ?"
        )
        .bind(local_event_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Gagal memuat kode event: {}", e))?;

        // 1. Gather all finished DetailBagan (bouts inside a team match are not on the web), in
        //    the order they were played: pools, then the Final bagan, then the referchange, round
        //    by round. The web moves each winner on with the athletes it has at that moment, so a
        //    semifinal sent before the pool finals reached the final without athletes.
        let finished_matches = sqlx::query(
            "SELECT d.id, d.bagan_id, d.round, d.urutan, d.score1, d.score2, d.scorekecil1, d.scorekecil2, \
             d.vr1, d.vr2, d.kata1, d.kata2, d.selesai, d.pemenang, d.win_reason, \
             COALESCE(b.pool, 1) AS b_pool, COALESCE(b.nama_bagan, '') AS b_nama, \
             COALESCE(b.round_robin, 0) AS b_rr, b.nomor_tanding_id AS b_nt \
             FROM backend_detailbagan d \
             JOIN backend_bagan b ON d.bagan_id = b.id \
             WHERE b.event_id = ? AND d.selesai = 1 AND COALESCE(d.team, 0) = 0 \
             ORDER BY \
               CASE WHEN UPPER(COALESCE(b.nama_bagan, '')) LIKE '%REFERCHANGE%' OR UPPER(COALESCE(b.nama_bagan, '')) LIKE '%REPECHAGE%' THEN 2 \
                    WHEN COALESCE(b.pool, 1) = 0 OR UPPER(COALESCE(b.nama_bagan, '')) LIKE '%FINAL' THEN 1 ELSE 0 END, \
               d.round ASC, d.bagan_id ASC, d.urutan ASC"
        )
        .bind(local_event_id)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Gagal memuat partai selesai: {}", e))?;

        if finished_matches.is_empty() {
            return Err("Belum ada pertandingan yang selesai untuk disinkronkan.".to_string());
        }

        let mut results_payload = Vec::new();

        for m_row in &finished_matches {
            let d_id: i64 = m_row.get("id");
            let b_id: i64 = m_row.get("bagan_id");
            let round: i32 = m_row.get("round");
            let urutan: i32 = m_row.get("urutan");
            let score1: Option<String> = m_row.get("score1");
            let score2: Option<String> = m_row.get("score2");
            let scorekecil1: Option<String> = m_row.get("scorekecil1");
            let scorekecil2: Option<String> = m_row.get("scorekecil2");
            let vr1: bool = m_row.get("vr1");
            let vr2: bool = m_row.get("vr2");
            let kata1: Option<String> = m_row.get("kata1");
            let kata2: Option<String> = m_row.get("kata2");
            let selesai: bool = m_row.get("selesai");
            let pemenang: Option<String> = m_row.get("pemenang");
            let win_reason: Option<String> = m_row.get("win_reason");

            let kode_realtime = format!("{}-{}-{}", event_code, b_id, d_id);

            // Where the winner went: the same rules as the live result (pool winner -> the
            // Final bagan, repechage cascade, round robin has none).
            let b_pool: i32 = m_row.get("b_pool");
            let b_nama: String = m_row.get::<String, _>("b_nama").to_uppercase();
            let b_rr: bool = m_row.get("b_rr");
            let b_nt: Option<i64> = m_row.get("b_nt");
            let is_repechage = b_nama.contains("REFERCHANGE") || b_nama.contains("REPECHAGE");
            let next = {
                let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
                crate::db::DatabaseManager::live_next_target(
                    &mut conn, b_id, round as i64, urutan as i64, b_rr, is_repechage,
                    crate::db::pool_slot_of(b_pool, &b_nama), b_nt,
                ).await
            };
            let next_kr = next.map(|(nb, nid, _, _)| format!("{}-{}-{}", event_code, nb, nid));
            let target_slot = next.map(|(_, _, slot, _)| slot).unwrap_or(if urutan % 2 == 1 { "atlet1" } else { "atlet2" });

            results_payload.push(serde_json::json!({
                "kode_realtime": kode_realtime,
                "score1": score1,
                "score2": score2,
                "scorekecil1": scorekecil1,
                "scorekecil2": scorekecil2,
                "vr1": vr1,
                "vr2": vr2,
                "kata1": kata1,
                "kata2": kata2,
                "selesai": selesai,
                "pemenang": pemenang,
                "win_reason": win_reason,
                "next_kode_realtime": next_kr,
                "target_slot": target_slot,
            }));
        }

        // 2. Champions snapshot
        let champion_rows = sqlx::query(
            "SELECT id, kode, nama_bagan FROM backend_bagan \
             WHERE event_id = ? AND (juara_1_id IS NOT NULL OR juara_2_id IS NOT NULL OR juara_3a_id IS NOT NULL OR juara_3b_id IS NOT NULL)"
        )
        .bind(local_event_id)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Gagal memuat juara bagan: {}", e))?;

        let mut champions_payload = Vec::new();
        for cr in champion_rows {
            let b_kode: Option<String> = cr.get("kode");
            let b_nama: Option<String> = cr.get("nama_bagan");
            let mut champ = serde_json::json!({
                "kode": b_kode.unwrap_or_default(),
                "nama_bagan": b_nama,
            });
            if let Some(podium) = Self::podium_of(pool, cr.get("id")).await? {
                champ.as_object_mut().expect("object").extend(podium);
            }
            champions_payload.push(champ);
        }

        let total_results = results_payload.len();
        let payload = serde_json::json!({
            "event_pk": hosted_event_id,
            "results": results_payload,
            "champions": champions_payload,
        });

        let client = TimedClient::new(std::time::Duration::from_secs(30));

        let target_url =
            format!("{}/api/sync/force-results/", sync_cfg.url.trim_end_matches('/'));
        let auth = Self::auth_headers()?;

        let resp = auth
            .apply(client.post(&target_url))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Gagal mengirim force sync results: {}", e))?;

        if !resp.status().is_success() {
            return Err(Self::http_error(resp).await);
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Respon server tidak valid: {}", e))?;

        if body.get("status").and_then(|s| s.as_str()) != Some("success") {
            let err = body
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Server web gagal memproses hasil pertandingan");
            return Err(err.to_string());
        }

        let msg = body
            .get("message")
            .and_then(|m| m.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                format!(
                    "Berhasil menyinkronkan ulang {} hasil pertandingan ke server web.",
                    total_results
                )
            });

        info!("{}", msg);
        Ok(msg)
    }

    /// App-only list of what happened while live sync was off (so nothing was queued): finished
    /// or reopened bouts (`partai`) and categories whose brackets were drawn or deleted
    /// (`kategori`). A row goes away once the web has it. `id` grows with every new mark, so a
    /// push only clears what was marked before it started.
    pub async fn ensure_unsent_table(pool: &Pool<Sqlite>) {
        let res = sqlx::query(
            "CREATE TABLE IF NOT EXISTS ambrilindo_unsent (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_id INTEGER NOT NULL,
                kind TEXT NOT NULL,
                ref_id INTEGER NOT NULL,
                UNIQUE (event_id, kind, ref_id)
            )",
        )
        .execute(pool)
        .await;
        if let Err(e) = res {
            warn!("Tabel ambrilindo_unsent gagal dibuat: {e}");
        }
    }

    /// `queued`: the change went into the queue, so an older mark is settled; else mark it.
    /// Never fails the save that calls it.
    pub(crate) async fn note_unsent(conn: &mut sqlx::SqliteConnection, event_id: i64, kind: &str, ref_id: i64, queued: bool) {
        let sql = if queued {
            "DELETE FROM ambrilindo_unsent WHERE event_id = ? AND kind = ? AND ref_id = ?"
        } else {
            "INSERT OR REPLACE INTO ambrilindo_unsent (event_id, kind, ref_id) VALUES (?, ?, ?)"
        };
        if let Err(e) = sqlx::query(sql).bind(event_id).bind(kind).bind(ref_id).execute(conn).await {
            warn!("Catatan belum terkirim ({kind} #{ref_id}) gagal disimpan: {e}");
        }
    }

    async fn note_unsent_categories(pool: &Pool<Sqlite>, event_id: i64, category_ids: &[i64], queued: bool) {
        match pool.acquire().await {
            Ok(mut conn) => {
                for id in category_ids {
                    Self::note_unsent(&mut conn, event_id, "kategori", *id, queued).await;
                }
            }
            Err(e) => warn!("Catatan bagan belum terkirim gagal disimpan: {e}"),
        }
    }

    /// How many results and categories the web missed while live sync was off.
    pub async fn get_unsent_changes(pool: &Pool<Sqlite>, event_id: i64) -> Result<UnsentChanges, String> {
        let (results, categories): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM ambrilindo_unsent u JOIN backend_detailbagan d ON d.id = u.ref_id
                       JOIN backend_bagan b ON b.id = d.bagan_id AND b.event_id = u.event_id
                      WHERE u.event_id = ?1 AND u.kind = 'partai'),
                    (SELECT COUNT(*) FROM ambrilindo_unsent u JOIN backend_nomortanding nt ON nt.id = u.ref_id
                      WHERE u.event_id = ?1 AND u.kind = 'kategori')",
        )
        .bind(event_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Gagal memuat catatan belum terkirim: {e}"))?;
        Ok(UnsentChanges { results, categories })
    }

    /// The web accepted a push: drop the marks it covered. `None` = the whole event; else only
    /// the bouts of these bagans, and the categories of which every bagan was pushed.
    async fn clear_unsent(pool: &Pool<Sqlite>, event_id: i64, up_to: i64, bagan_ids: Option<&[i64]>) {
        let scope = match bagan_ids {
            None => String::new(),
            Some(ids) => {
                // The ids are integers, safe to inline.
                let ids = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
                format!(
                    " AND ((kind = 'partai' AND ref_id IN (SELECT id FROM backend_detailbagan WHERE bagan_id IN ({ids})))
                       OR (kind = 'kategori' AND ref_id IN (SELECT nomor_tanding_id FROM backend_bagan WHERE id IN ({ids}))
                           AND NOT EXISTS (SELECT 1 FROM backend_bagan b WHERE b.nomor_tanding_id = ref_id AND b.id NOT IN ({ids}))))"
                )
            }
        };
        let sql = format!("DELETE FROM ambrilindo_unsent WHERE event_id = ? AND id <= ?{scope}");
        if let Err(e) = sqlx::query(&sql).bind(event_id).bind(up_to).execute(pool).await {
            warn!("Catatan belum terkirim gagal dibersihkan: {e}");
        }
    }

    /// Toggles is_live_sync_enabled flag for an event
    pub async fn toggle_live_sync(
        pool: &Pool<Sqlite>,
        local_event_id: i64,
        enabled: bool,
    ) -> Result<bool, String> {
        sqlx::query("UPDATE backend_event SET is_live_sync_enabled = ? WHERE id = ?")
            .bind(enabled)
            .bind(local_event_id)
            .execute(pool)
            .await
            .map_err(|e| format!("Gagal memperbarui status live sync: {}", e))?;

        info!(
            "Live sync untuk event #{} diubah ke: {}",
            local_event_id, enabled
        );
        Ok(enabled)
    }

    /// Ensures backend_syncqueue table exists in SQLite database
    pub async fn ensure_sync_queue_table(pool: &Pool<Sqlite>) -> Result<(), String> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS backend_syncqueue (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_id INTEGER REFERENCES backend_event(id) ON DELETE CASCADE,
                endpoint VARCHAR(100) NOT NULL,
                payload TEXT NOT NULL,
                status VARCHAR(20) NOT NULL DEFAULT 'pending',
                retry_count INTEGER NOT NULL DEFAULT 0,
                last_error TEXT,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )"
        )
        .execute(pool)
        .await
        .map_err(|e| format!("Gagal membuat tabel backend_syncqueue: {}", e))?;

        let _ = sqlx::query("CREATE INDEX IF NOT EXISTS idx_syncqueue_status ON backend_syncqueue(status)")
            .execute(pool)
            .await;
        let _ = sqlx::query("CREATE INDEX IF NOT EXISTS idx_syncqueue_event ON backend_syncqueue(event_id)")
            .execute(pool)
            .await;

        Ok(())
    }

    /// Fetches sync queue statistics
    pub async fn get_queue_stats(
        pool: &Pool<Sqlite>,
        event_id: Option<i64>,
    ) -> Result<SyncQueueStats, String> {
        let _ = Self::ensure_sync_queue_table(pool).await;

        let (total_count, failed_count, pending_count, synced_count): (i64, i64, i64, i64) = if let Some(eid) = event_id {
            let total = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE event_id = ?")
                .bind(eid)
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            let failed = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE event_id = ? AND status IN ('failed', 'abandoned')")
                .bind(eid)
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            let pending = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE event_id = ? AND (status = 'pending' OR status = 'processing')")
                .bind(eid)
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            let synced = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE event_id = ? AND status IN ('synced', 'superseded')")
                .bind(eid)
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            (total, failed, pending, synced)
        } else {
            let total = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue")
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            let failed = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE status IN ('failed', 'abandoned')")
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            let pending = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE status = 'pending' OR status = 'processing'")
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            let synced = sqlx::query_scalar("SELECT COUNT(*) FROM backend_syncqueue WHERE status IN ('synced', 'superseded')")
                .fetch_one(pool)
                .await
                .unwrap_or(0);
            (total, failed, pending, synced)
        };

        Ok(SyncQueueStats {
            total_count,
            failed_count,
            pending_count,
            synced_count,
        })
    }

    /// The held head of every event with live sync on: its oldest 'failed' row (the sender
    /// stops that event there). Events with nothing failed are not listed.
    pub async fn get_queue_heads(pool: &Pool<Sqlite>) -> Result<Vec<SyncQueueHead>, String> {
        let _ = Self::ensure_sync_queue_table(pool).await;
        let rows = sqlx::query(
            "SELECT h.event_id, COALESCE(ev.nama_event, '') AS event_name, sq.id, sq.endpoint, sq.last_error, sq.retry_count, \
               (SELECT COUNT(*) FROM backend_syncqueue w WHERE COALESCE(w.event_id, 0) = COALESCE(h.event_id, 0) \
                  AND w.status IN ('pending', 'processing', 'failed')) AS waiting \
             FROM (SELECT event_id, MIN(id) AS head_id FROM backend_syncqueue WHERE status = 'failed' GROUP BY event_id) h \
             JOIN backend_syncqueue sq ON sq.id = h.head_id \
             LEFT JOIN backend_event ev ON ev.id = h.event_id \
             WHERE h.event_id IS NULL OR ev.is_live_sync_enabled = 1 \
             ORDER BY sq.id",
        )
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Gagal memuat antrean sync: {}", e))?;
        let blocks = Self::active_event_blocks();
        Ok(rows
            .into_iter()
            .map(|r| {
                let event_id: Option<i64> = r.get("event_id");
                let key = event_id.unwrap_or(0);
                SyncQueueHead {
                    event_id,
                    event_name: r.get("event_name"),
                    item_id: r.get("id"),
                    endpoint: r.get("endpoint"),
                    last_error: r.get("last_error"),
                    retry_count: r.get("retry_count"),
                    waiting: r.get("waiting"),
                    paused_until: blocks.iter().find(|(e, _, _)| *e == key).map(|(_, until, _)| *until),
                }
            })
            .collect())
    }

    /// Fetches sync queue items with optional status filtering
    pub async fn get_queue_items(
        pool: &Pool<Sqlite>,
        event_id: Option<i64>,
        status_filter: Option<String>,
        limit: i64,
    ) -> Result<Vec<SyncQueueEntry>, String> {
        let _ = Self::ensure_sync_queue_table(pool).await;

        let status_clean = status_filter.unwrap_or_else(|| "all".to_string());

        let rows = if status_clean == "failed" {
            if let Some(eid) = event_id {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE event_id = ? AND status IN ('failed', 'abandoned') ORDER BY id ASC LIMIT ?")
                    .bind(eid).bind(limit).fetch_all(pool).await
            } else {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE status IN ('failed', 'abandoned') ORDER BY id ASC LIMIT ?")
                    .bind(limit).fetch_all(pool).await
            }
        } else if status_clean == "pending" {
            if let Some(eid) = event_id {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE event_id = ? AND (status = 'pending' OR status = 'processing') ORDER BY id ASC LIMIT ?")
                    .bind(eid).bind(limit).fetch_all(pool).await
            } else {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE (status = 'pending' OR status = 'processing') ORDER BY id ASC LIMIT ?")
                    .bind(limit).fetch_all(pool).await
            }
        } else if status_clean == "synced" {
            if let Some(eid) = event_id {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE event_id = ? AND status IN ('synced', 'superseded') ORDER BY id DESC LIMIT ?")
                    .bind(eid).bind(limit).fetch_all(pool).await
            } else {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE status IN ('synced', 'superseded') ORDER BY id DESC LIMIT ?")
                    .bind(limit).fetch_all(pool).await
            }
        } else {
            if let Some(eid) = event_id {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue WHERE event_id = ? ORDER BY id ASC LIMIT ?")
                    .bind(eid).bind(limit).fetch_all(pool).await
            } else {
                sqlx::query("SELECT id, event_id, endpoint, payload, status, retry_count, last_error, created_at, updated_at FROM backend_syncqueue ORDER BY id ASC LIMIT ?")
                    .bind(limit).fetch_all(pool).await
            }
        }.map_err(|e| format!("Gagal memuat antrean sync: {}", e))?;

        let mut list = Vec::new();
        for r in rows {
            let id: i64 = r.get("id");
            let eid: Option<i64> = r.get("event_id");
            let endpoint: String = r.get("endpoint");
            let payload: String = r.get("payload");
            let status: String = r.get("status");
            let retry_count: i32 = r.get("retry_count");
            let last_error: Option<String> = r.get("last_error");
            let created_at: Option<String> = r.get("created_at");
            let updated_at: Option<String> = r.get("updated_at");

            // Extract display helpers from payload JSON
            let mut kode_realtime = None;
            let mut ring = None;
            let mut round = None;
            let mut urutan = None;
            let mut score = None;
            let mut winner = None;

            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&payload) {
                kode_realtime = v.get("kode_realtime").and_then(|s| s.as_str()).map(|s| s.to_string());
                // Payloads carry the tatami as `ring_number` (a string); older rows used `ring`.
                ring = v.get("ring_number").or_else(|| v.get("ring")).and_then(|s| {
                    s.as_i64().or_else(|| s.as_str().and_then(|t| t.trim().parse::<i64>().ok()))
                }).map(|i| i as i32);
                round = v.get("round").and_then(|s| s.as_i64()).map(|i| i as i32);
                urutan = v.get("urutan").and_then(|s| s.as_i64()).map(|i| i as i32);
                
                let s1 = v.get("score1").and_then(|s| s.as_str());
                let s2 = v.get("score2").and_then(|s| s.as_str());
                if let (Some(sc1), Some(sc2)) = (s1, s2) {
                    score = Some(format!("{} - {}", sc1, sc2));
                }

                winner = v.get("pemenang").and_then(|p| p.as_str()).map(|w| {
                    match w {
                        "1" => "Aka (Merah)".to_string(),
                        "2" => "Ao (Biru)".to_string(),
                        "3" => "Draw".to_string(),
                        other => other.to_string(),
                    }
                });
            }

            list.push(SyncQueueEntry {
                id,
                event_id: eid,
                endpoint,
                payload,
                status,
                retry_count,
                last_error,
                created_at,
                updated_at,
                kode_realtime,
                ring,
                round,
                urutan,
                score,
                winner,
            });
        }

        Ok(list)
    }

    /// Marks a queue item as synced (skip)
    pub async fn mark_item_synced(pool: &Pool<Sqlite>, item_id: i64) -> Result<(), String> {
        sqlx::query("UPDATE backend_syncqueue SET status = 'synced', updated_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(item_id)
            .execute(pool)
            .await
            .map_err(|e| format!("Gagal memperbarui status: {}", e))?;
        Ok(())
    }

    /// Clears all synced items
    pub async fn clear_synced_items(pool: &Pool<Sqlite>, event_id: Option<i64>) -> Result<u64, String> {
        let res = if let Some(eid) = event_id {
            sqlx::query("DELETE FROM backend_syncqueue WHERE event_id = ? AND status IN ('synced', 'superseded')")
                .bind(eid)
                .execute(pool)
                .await
        } else {
            sqlx::query("DELETE FROM backend_syncqueue WHERE status IN ('synced', 'superseded')")
                .execute(pool)
                .await
        }.map_err(|e| format!("Gagal membersihkan data tersinkron: {}", e))?;

        Ok(res.rows_affected())
    }

    /// Processes the sync queue in strict FIFO order for active events where live sync is enabled.
    /// Returns (synced_count, failed_count).
    /// Sends the queue (strict FIFO) unless "Kirim otomatis" is off. Called by the background
    /// worker and right after saves.
    pub async fn process_sync_queue(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
    ) -> Result<(usize, usize), String> {
        if !Self::get_auto_send(db_path) {
            return Ok((0, 0));
        }
        Self::run_queue(pool, db_path, false).await
    }

    /// "Kirim sekarang": send the queue right away, in FIFO order, also when "Kirim otomatis" is
    /// off, without waiting out the 401/403 pause or the worker's back-off.
    pub async fn send_now(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>) -> Result<(usize, usize), String> {
        Self::clear_auth_block();
        WORKER_KICK.store(true, Ordering::SeqCst);
        // A run already in progress takes this over (see `run_queue`), so the flag is set first.
        queue_run_for(db_path).manual.store(true, Ordering::SeqCst);
        Self::run_queue(pool, db_path, true).await
    }

    async fn run_queue(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        manual: bool,
    ) -> Result<(usize, usize), String> {
        // One sender at a time: the 12 s worker and the task spawned after every save would
        // otherwise pick the same row and send it twice, or send row 2 before row 1 is done.
        // A caller that finds a run in progress asks it to look again before it stops.
        let run = queue_run_for(db_path);
        let Ok(_guard) = run.lock.try_lock() else {
            run.rerun.store(true, Ordering::SeqCst);
            return Ok((0, 0));
        };
        if manual {
            // Again: a pass that was just ending may have cleared it before the lock was free.
            run.manual.store(true, Ordering::SeqCst);
        }
        let mut total = (0usize, 0usize);
        loop {
            run.rerun.store(false, Ordering::SeqCst);
            let once = Self::process_sync_queue_once(pool, db_path, &run.manual).await;
            if once.is_err() {
                run.manual.store(false, Ordering::SeqCst);
            }
            let (s, f, halted) = once?;
            total.0 += s;
            total.1 += f;
            // Stop when nobody asked for another look, or the whole queue just paused/halted
            // (offline, license refused: a rerun right away would only repeat the same request).
            // One event held by the web does not stop it: a row saved meanwhile for another
            // event must still go now, not after the worker's back-off.
            if !run.rerun.load(Ordering::SeqCst) || halted {
                run.manual.store(false, Ordering::SeqCst);
                return Ok(total);
            }
        }
    }

    async fn process_sync_queue_once(
        pool: &Pool<Sqlite>,
        db_path: Option<&PathBuf>,
        manual: &std::sync::atomic::AtomicBool,
    ) -> Result<(usize, usize, bool), String> {
        let mut synced_count = 0;
        let mut failed_count = 0;
        // Set when the whole queue stopped (offline, license refused), not when one event is held.
        let mut halted = false;

        // An item left in 'processing' (app closed or crashed mid-request) would never be
        // picked up again: put it back in the queue after a minute.
        let _ = sqlx::query(
            "UPDATE backend_syncqueue SET status = 'failed', updated_at = CURRENT_TIMESTAMP
             WHERE status = 'processing' AND updated_at < datetime('now', '-60 seconds')"
        )
        .execute(pool)
        .await;

        if AUTH_BLOCKED_UNTIL.load(Ordering::Relaxed) > now_secs() {
            return Ok((0, 0, true));
        }
        let client = TimedClient::new(std::time::Duration::from_secs(6));
        let bagan_client = TimedClient::new(std::time::Duration::from_secs(30));

        // Strict FIFO per event: an event whose head the web refused (or that is paused after a
        // 403 `event_not_granted`) waits, the other events' rows go on. Key 0 = rows without an event.
        let mut held: Vec<i64> = Self::active_event_blocks().into_iter().map(|(e, _, _)| e).collect();
        {
            let now = now_secs();
            if let Ok(mut g) = EVENT_BACKOFF.lock() {
                g.retain(|(_, until, _)| *until > now);
                for (eid, _, _) in g.iter() {
                    if !held.contains(eid) {
                        held.push(*eid);
                    }
                }
            }
        }

        loop {
            // The switch, the credentials and the server are read again for every row: a pass over
            // a long backlog must not go on with what was set when it started. A result sent to
            // the previous server would be marked synced and never reach the new one.
            if !manual.load(Ordering::SeqCst) && !Self::get_auto_send(db_path) {
                break;
            }
            // No license and no legacy token: keep everything queued; the Sinkronisasi web channel says why.
            let Ok(auth) = Self::auth_headers() else {
                halted = true;
                break;
            };

            // Oldest pending or failed item of an event with is_live_sync_enabled = 1 (or no
            // event) that is not held. The ids are integers from the DB, safe to inline.
            let held_sql = if held.is_empty() {
                String::new()
            } else {
                format!(
                    " AND COALESCE(sq.event_id, 0) NOT IN ({})",
                    held.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
                )
            };
            let row = sqlx::query(&format!(
                r#"
                SELECT sq.id, sq.endpoint, sq.payload, sq.retry_count, sq.event_id
                FROM backend_syncqueue sq
                LEFT JOIN backend_event ev ON sq.event_id = ev.id
                WHERE sq.status IN ('pending', 'failed')
                  AND (sq.event_id IS NULL OR ev.is_live_sync_enabled = 1){held_sql}
                ORDER BY sq.id ASC
                LIMIT 1
                "#
            ))
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;

            let Some(r) = row else {
                break; // No more pending or failed items
            };

            let item_id: i64 = r.get("id");
            let endpoint: String = r.get("endpoint");
            let payload_str: String = r.get("payload");
            let retry_count: i32 = r.get("retry_count");
            let event_key: i64 = r.get::<Option<i64>, _>("event_id").unwrap_or(0);

            // Claim the row (a manual "Coba lagi" may have taken it in the meantime).
            let claimed = sqlx::query(
                "UPDATE backend_syncqueue SET status = 'processing', updated_at = CURRENT_TIMESTAMP
                 WHERE id = ? AND status IN ('pending', 'failed')"
            )
            .bind(item_id)
            .execute(pool)
            .await
            .map(|r| r.rows_affected() == 1)
            .unwrap_or(false);
            if !claimed {
                continue;
            }

            let target = Self::get_sync_config(db_path);
            let url = format!("{}/{}", target.url.trim_end_matches('/'), endpoint.trim_start_matches('/'));

            // Rows are queued with the local event: the web needs its own event id. Live bout
            // messages carry it too, because `kode_realtime` is only unique within one web event.
            let local_event: Option<i64> = r.get("event_id");
            let payload_str = if Self::needs_web_event_id(&endpoint) {
                match (serde_json::from_str::<serde_json::Value>(&payload_str), local_event) {
                    (Ok(mut v), Some(local)) if v.get("event_id").is_none() => {
                        if let Some(hosted) = Self::get_event_mapping(db_path, local, None, &target.mode).hosted_event_id {
                            v["event_id"] = serde_json::json!(hosted);
                        }
                        v.to_string()
                    }
                    _ => payload_str,
                }
            } else if endpoint.contains("push-bagan") {
                match (serde_json::from_str::<serde_json::Value>(&payload_str), local_event) {
                    (Ok(mut v), Some(local)) => {
                        if let Some(hosted) = Self::get_event_mapping(db_path, local, None, &target.mode).hosted_event_id {
                            v["event_pk"] = serde_json::json!(hosted);
                        }
                        if v.get("prune_categories").is_some() {
                            if let Err(e) = Self::protect_newer_brackets(pool, local, item_id, &mut v).await {
                                // Not sent half-checked: back to the head, the next pass tries again.
                                warn!("SyncQueue #{item_id}: {e}");
                                let _ = sqlx::query("UPDATE backend_syncqueue SET status = 'failed', last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
                                    .bind(&e)
                                    .bind(item_id)
                                    .execute(pool)
                                    .await;
                                failed_count += 1;
                                held.push(event_key);
                                continue;
                            }
                        }
                        v.to_string()
                    }
                    _ => payload_str,
                }
            } else {
                payload_str
            };

            let req_client = if endpoint.contains("push-bagan") { &bagan_client } else { &client };

            // The payload is stored as JSON already: send it as is (no parse + re-serialize).
            match auth
                .apply(req_client.post(&url))
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(payload_str)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    let _ = sqlx::query(
                        "UPDATE backend_syncqueue SET status = 'synced', last_error = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
                    )
                    .bind(item_id)
                    .execute(pool)
                    .await;
                    if let Ok(mut g) = EVENT_BACKOFF.lock() {
                        g.retain(|(eid, _, _)| *eid != event_key);
                    }
                    synced_count += 1;
                    info!("SyncQueue #{} to {} synced successfully", item_id, endpoint);
                    // Strict FIFO: continue immediately to next item
                    continue;
                }
                Ok(resp) => {
                    let status = resp.status();
                    let (err_msg, code) = Self::http_error_with_code(resp).await;
                    let new_retry = retry_count + 1;

                    // 403 event_not_granted: only this event is refused. Pause its rows, let the
                    // other events' rows go on.
                    if status.as_u16() == 403 && code.as_deref() == Some("event_not_granted") {
                        let _ = sqlx::query(
                            "UPDATE backend_syncqueue SET status = 'failed', last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
                        )
                        .bind(&err_msg)
                        .bind(item_id)
                        .execute(pool)
                        .await;
                        Self::set_event_block(event_key, &err_msg);
                        held.push(event_key);
                        failed_count += 1;
                        warn!("SyncQueue #{} to {} refused for event {}; that event paused: {}", item_id, endpoint, event_key, err_msg);
                        continue;
                    }

                    // Other 401/403: the web refused this license itself (not active, revoked,
                    // released). Every following item would be refused too: keep them all queued, pause.
                    if status.as_u16() == 401 || status.as_u16() == 403 {
                        let _ = sqlx::query(
                            "UPDATE backend_syncqueue SET status = 'failed', last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
                        )
                        .bind(&err_msg)
                        .bind(item_id)
                        .execute(pool)
                        .await;
                        Self::set_auth_block(&err_msg);
                        failed_count += 1;
                        warn!("SyncQueue #{} to {} refused ({}); queue paused: {}", item_id, endpoint, status, err_msg);
                        halted = true;
                        break;
                    }

                    // Anything else the web answered (5xx while it restarts, 408/429 under load,
                    // 400/404 "Ditolak web" e.g. a result sent before "Kirim bagan"): strict FIFO
                    // within the event. The row stays at the head as 'failed' and is retried (the
                    // worker backs off); nothing of this event behind it is sent first, other events
                    // go on. "Lewati" is the operator's way past a row the web will never accept.
                    let _ = sqlx::query(
                        "UPDATE backend_syncqueue SET status = 'failed', retry_count = ?, last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
                    )
                    .bind(new_retry)
                    .bind(&err_msg)
                    .bind(item_id)
                    .execute(pool)
                    .await;
                    failed_count += 1;
                    warn!("SyncQueue #{} to {} returned {}, event {} held: {}", item_id, endpoint, status, event_key, err_msg);
                    if let Ok(mut g) = EVENT_BACKOFF.lock() {
                        let prev = g.iter().find(|(eid, _, _)| *eid == event_key).map(|(_, _, c)| *c).unwrap_or(0);
                        let next_c = (prev + 1).min(6);
                        let until = now_secs() + Self::retry_delay_secs(next_c);
                        g.retain(|(eid, _, _)| *eid != event_key);
                        g.push((event_key, until, next_c));
                    }
                    held.push(event_key);
                    continue;
                }
                Err(e) => {
                    // No connection (venue internet down, web server unreachable) is never a
                    // reason to give up: the item stays queued and is sent when the link is back.
                    let err_msg = e.to_string();
                    let new_retry = retry_count + 1;
                    let final_status = "failed";

                    let _ = sqlx::query(
                        "UPDATE backend_syncqueue SET status = ?, retry_count = ?, last_error = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"
                    )
                    .bind(final_status)
                    .bind(new_retry)
                    .bind(&err_msg)
                    .bind(item_id)
                    .execute(pool)
                    .await;

                    failed_count += 1;
                    warn!("SyncQueue #{} to {} connection failed: {}", item_id, endpoint, err_msg);
                    // Offline: halt until next tick (strict FIFO)
                    halted = true;
                    break;
                }
            }
        }

        Ok((synced_count, failed_count, halted))
    }

    /// Spawns the background worker. Every 2 s it:
    /// - tells the UI when anything about the queue changed (`sync_queue_changed`), whoever wrote
    ///   it (a save here or on a LAN laptop, Lewati, clean-up, a pause), so the Sinkronisasi page
    ///   is live without polling;
    /// - with "Kirim otomatis" on, sends the queue in strict FIFO order. After a failed head it
    ///   waits 2, 4, 8 … up to 60 s before the next try (a save or "Kirim sekarang" still tries at once).
    ///
    /// It is a task on the app's async runtime (no own thread or runtime).
    pub fn spawn_sync_worker(
        db: Arc<RwLock<crate::db::DatabaseManager>>,
        app_handle: Option<tauri::AppHandle>,
    ) {
        tauri::async_runtime::spawn(async move {
            info!("Ambrilindo live sync worker running (2 s tick, FIFO with back-off)");
            let mut last_seen = String::new();
            let mut fails: u32 = 0;
            let mut next_try = 0i64;
            loop {
                tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

                let (pool_opt, db_path_opt) = {
                    let db_guard = db.read().await;
                    (db_guard.get_pool_cloned(), db_guard.get_active_db_path_cloned())
                };
                let Some(pool) = pool_opt else { continue };
                let path = db_path_opt.as_ref();

                if WORKER_KICK.swap(false, Ordering::SeqCst) {
                    fails = 0;
                    next_try = 0;
                    if let Ok(mut g) = EVENT_BACKOFF.lock() {
                        g.clear();
                    }
                }
                if Self::get_auto_send(path) && now_secs() >= next_try {
                    if let Ok((synced, failed)) = Self::process_sync_queue(&pool, path).await {
                        let global_halted = AUTH_BLOCKED_UNTIL.load(Ordering::Relaxed) > now_secs();
                        if failed > 0 && global_halted {
                            fails = (fails + 1).min(6);
                            next_try = now_secs() + Self::retry_delay_secs(fails);
                        } else if synced > 0 {
                            fails = 0;
                            next_try = 0;
                        }
                    }
                }

                let seen = Self::queue_fingerprint(&pool, path).await;
                if seen != last_seen {
                    last_seen = seen;
                    if let Some(app) = &app_handle {
                        let _ = app.emit("sync_queue_changed", serde_json::json!({ "retry_at": next_try }));
                    }
                }
            }
        });
    }

    /// Back-off after the n-th failed try of the queue head: 2, 4, 8, 16, 32, 60 s.
    fn retry_delay_secs(fails: u32) -> i64 {
        (1i64 << fails.min(6)).min(60)
    }

    /// Everything the Sinkronisasi page shows about the queue, cheaply: per-status counts, the
    /// newest row and change time, the 401/403 pause and the "Kirim otomatis" switch. When it
    /// changes, the page reloads.
    pub async fn queue_fingerprint(pool: &Pool<Sqlite>, db_path: Option<&PathBuf>) -> String {
        let rows: Vec<(Option<String>, i64, Option<i64>, Option<String>)> = sqlx::query_as(
            "SELECT status, COUNT(*), MAX(id), MAX(updated_at) FROM backend_syncqueue GROUP BY status ORDER BY status",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();
        let paused = AUTH_BLOCKED_UNTIL.load(Ordering::Relaxed) > now_secs();
        let event_paused: Vec<i64> = Self::active_event_blocks().into_iter().map(|(e, _, _)| e).collect();
        format!("{rows:?}|{paused}|{event_paused:?}|{}", Self::get_auto_send(db_path))
    }

    /// "Kirim otomatis" (stored in sync_target.json as `auto_send`, default on).
    pub fn get_auto_send(db_path: Option<&PathBuf>) -> bool {
        let file = Self::get_config_dir(db_path).join("sync_target.json");
        std::fs::read_to_string(file)
            .ok()
            .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
            .and_then(|v| v.get("auto_send").and_then(|b| b.as_bool()))
            .unwrap_or(true)
    }

    pub fn set_auto_send(db_path: Option<&PathBuf>, on: bool) -> Result<bool, String> {
        let dir = Self::get_config_dir(db_path);
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sync_target.json");
        {
            let _lock = CONFIG_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
            let mut val = std::fs::read_to_string(&file)
                .ok()
                .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
                .filter(|v| v.is_object())
                .unwrap_or_else(|| serde_json::json!({}));
            val["auto_send"] = serde_json::Value::Bool(on);
            atomic_write_json(&file, &val)?;
        }
        if on {
            WORKER_KICK.store(true, Ordering::SeqCst);
        }
        Ok(on)
    }

}



#[cfg(test)]
mod scope_tests {
    use super::SyncService;
    use serde_json::json;

    #[test]
    fn mapping_ignores_legacy_keys() {
        let dir = std::env::temp_dir().join(format!("ambr_map_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("db.sqlite3");
        std::fs::write(
            dir.join("event_mapping.json"),
            json!({ "local_5": { "hosted_event_id": 99, "hosted_event_name": "Lama" },
                    "local_6_custom": { "hosted_event_id": 7, "hosted_event_name": "Baru" } }).to_string(),
        )
        .unwrap();
        assert_eq!(SyncService::get_event_mapping(Some(&db), 5, None, "custom").hosted_event_id, None);
        assert_eq!(SyncService::get_event_mapping(Some(&db), 6, None, "custom").hosted_event_id, Some(7));
        assert_eq!(SyncService::get_event_mapping(Some(&db), 6, None, "production").hosted_event_id, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hosted_events_read_web_field_names() {
        let body = json!({ "status": "success", "events": [
            { "id": 3, "nama_event": "Kejurda", "tempat_event": "GOR Pontianak", "tanggal_event": "2026-12-01" },
            { "id": 4, "nama_event": "Lama", "tempat": "Aula", "tanggal_mulai": "2026-01-02" },
            { "id": 5, "nama_event": "", "tempat_event": "", "tanggal_event": "" },
            { "nama_event": "tanpa id" },
        ]});
        let ev = SyncService::parse_hosted_events(&body);
        assert_eq!(ev.len(), 3);
        assert_eq!((ev[0].tempat.as_deref(), ev[0].tanggal_mulai.as_deref()), (Some("GOR Pontianak"), Some("2026-12-01")));
        assert_eq!((ev[1].tempat.as_deref(), ev[1].tanggal_mulai.as_deref()), (Some("Aula"), Some("2026-01-02")));
        assert_eq!((ev[2].nama_event.as_str(), ev[2].tempat.as_deref()), ("Event Tanpa Nama", None));
    }

    #[test]
    fn logo_extension_ignores_query() {
        assert_eq!(SyncService::logo_file_ext("https://s3.example.com/logo/a.PNG?X-Amz-Signature=1.jpg"), "png");
        assert_eq!(SyncService::logo_file_ext("/media/logo/b.jpeg#x"), "jpg");
        assert_eq!(SyncService::logo_file_ext("https://cdn.example.com/logo"), "webp");
    }

    /// The page reloads only when the queue fingerprint changes.
    #[tokio::test]
    async fn queue_fingerprint_changes_only_with_the_queue() {
        let Some(t) = crate::test_support::real_db_copy().await else { return };
        let pool = t.db.get_pool_cloned().unwrap();
        let path = Some(&t.path);
        let a = SyncService::queue_fingerprint(&pool, path).await;
        assert_eq!(a, SyncService::queue_fingerprint(&pool, path).await, "no change, same fingerprint");
        sqlx::query("INSERT INTO backend_syncqueue (endpoint, payload, status, retry_count, created_at, updated_at) VALUES ('api/result/', '{}', 'pending', 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)")
            .execute(&pool).await.unwrap();
        let b = SyncService::queue_fingerprint(&pool, path).await;
        assert_ne!(a, b, "a new row changes it");
        SyncService::set_auto_send(path, false).unwrap();
        assert_ne!(b, SyncService::queue_fingerprint(&pool, path).await, "the switch changes it");
    }

    #[test]
    fn retry_backs_off_up_to_a_minute() {
        let delays: Vec<i64> = (1..=8).map(SyncService::retry_delay_secs).collect();
        assert_eq!(delays, vec![2, 4, 8, 16, 32, 60, 60, 60]);
    }

    #[test]
    fn live_messages_get_the_web_event_id() {
        for e in ["api/status/", "api/result/", "api/reopen/", "api/final-result/", "api/sync/tatami-status/"] {
            assert!(SyncService::needs_web_event_id(e), "{e}");
        }
        assert!(!SyncService::needs_web_event_id("api/sync/push-bagan/"));
    }

    #[test]
    fn custom_url_mapping_and_atomic_config_round_trip() {
        let dir = std::env::temp_dir().join(format!("ambr_cfg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("db.sqlite3");

        SyncService::set_sync_config(Some(&db), "custom", Some("https://a.example.com".into())).unwrap();
        SyncService::set_event_mapping(Some(&db), 1, 101, "Event A", "custom").unwrap();
        assert_eq!(SyncService::get_event_mapping(Some(&db), 1, None, "custom").hosted_event_id, Some(101));

        SyncService::set_sync_config(Some(&db), "custom", Some("https://b.example.com".into())).unwrap();
        assert_eq!(SyncService::get_event_mapping(Some(&db), 1, None, "custom").hosted_event_id, None);
        SyncService::set_event_mapping(Some(&db), 1, 202, "Event B", "custom").unwrap();
        assert_eq!(SyncService::get_event_mapping(Some(&db), 1, None, "custom").hosted_event_id, Some(202));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn push_bagan_payload_includes_a3_a4_fields() {
        let Some(t) = crate::test_support::real_db_copy().await else { return };
        let pool = t.db.get_pool_cloned().unwrap();
        let path = Some(&t.path);
        let event_id: i64 = sqlx::query_scalar("SELECT event_id FROM backend_bagan LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        SyncService::set_sync_config(path, "local", None).unwrap();
        SyncService::set_event_mapping(path, event_id, 999, "Test", "local").unwrap();

        let payload = SyncService::build_bagan_push_payload(&pool, path, event_id, None, false).await.unwrap();
        let first = payload["bagans"].as_array().unwrap().first().unwrap();
        assert!(first.get("bagan_kind").is_some());
        assert!(first.get("pool_index").is_some());
        assert!(first.get("round_robin").is_some());
    }
}
