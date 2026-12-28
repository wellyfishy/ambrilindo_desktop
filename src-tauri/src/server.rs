use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Path, State,
    },
    response::{IntoResponse, Json},
    routing::{get, post},
    Router,
};
use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Emitter;
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing::{error, info, warn};

use axum::http::StatusCode;
use tokio::sync::{Mutex, RwLock};

use crate::models::*;

pub const DEFAULT_PORT: u16 = 8000;

static VENUE_PIN: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

pub fn get_venue_pin() -> Option<String> {
    VENUE_PIN.read().ok().and_then(|g| g.clone())
}

pub fn set_venue_pin(enabled: bool, custom_pin: Option<String>) -> Option<String> {
    let next = if !enabled {
        None
    } else if let Some(p) = custom_pin.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(p)
    } else {
        use rand::Rng;
        let code: u32 = rand::thread_rng().gen_range(100_000..=999_999);
        Some(code.to_string())
    };
    if let Ok(mut g) = VENUE_PIN.write() {
        *g = next.clone();
    }
    next
}

pub fn is_allowed_lan_origin(origin: &str) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    if o.is_empty() {
        return false;
    }
    if o == "tauri://localhost" || o == "http://tauri.localhost" || o == "https://tauri.localhost" {
        return true;
    }
    let after_scheme = o
        .strip_prefix("http://")
        .or_else(|| o.strip_prefix("https://"));
    let Some(rest) = after_scheme else {
        return false;
    };
    let host = if rest.starts_with('[') {
        rest.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        rest.split(':').next().unwrap_or("")
    };
    if host == "localhost" || host == "127.0.0.1" || host == "::1" || host.ends_with(".local") {
        return true;
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        let oct = ip.octets();
        return oct[0] == 10
            || (oct[0] == 192 && oct[1] == 168)
            || (oct[0] == 172 && (16..=31).contains(&oct[1]))
            || oct[0] == 127;
    }
    false
}

async fn ensure_match_discipline_license(db: &crate::db::DatabaseManager, match_id: i64) -> Result<(), String> {
    if match_id <= 0 {
        return crate::license::ensure_discipline(None);
    }
    let discipline = match db.get_pool() {
        Ok(pool) => sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT CAST(b.tipe_tanding AS TEXT), b.nama_bagan
             FROM backend_detailbagan d
             JOIN backend_bagan b ON b.id = d.bagan_id
             WHERE d.id = ?",
        )
        .bind(match_id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .and_then(|(tt, name)| crate::license::discipline_of(tt.as_deref(), name.as_deref())),
        Err(_) => None,
    };
    crate::license::ensure_discipline(discipline)
}

#[derive(Clone)]
pub struct AppState {
    pub broadcast_tx: broadcast::Sender<ArenaMessage>,
    pub db: Arc<RwLock<crate::db::DatabaseManager>>,
    pub app_handle: Option<tauri::AppHandle>,
    pub live_tatami_cache: Arc<tokio::sync::Mutex<std::collections::HashMap<i64, serde_json::Value>>>,
}

impl AppState {
    /// Clones the lightweight `DatabaseManager` handle (Arc-backed SqlitePool + paths) and drops
    /// the read lock immediately, so concurrent LAN requests never serialize behind one another.
    pub async fn db_snapshot(&self) -> crate::db::DatabaseManager {
        self.db.read().await.clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArenaMessage {
    pub tatami_pk: i64,
    pub channel: String, // "scoring-board", "jury-panel", "admin-control"
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub ip: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpAvailabilityInfo {
    pub ip: String,
    pub name: String,
    pub status: String, // "available", "occupied", "active_event", "current_host"
    pub event_name: Option<String>,
    pub is_default: bool,
    pub is_current_host: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInfo {
    pub port: u16,
    pub local_ip: String,
    pub server_url: String,
    pub qr_svg: String,
    pub available_ips: Vec<NetworkInterfaceInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthStatus {
    pub status: String,
    pub app: String,
    pub version: String,
    pub port: u16,
    pub local_ip: String,
    // Added for "Gabung ke laptop lain". Optional: hosts on an older version do not send them.
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub event_id: Option<i64>,
    #[serde(default)]
    pub event_name: Option<String>,
    #[serde(default)]
    pub pin_required: bool,
}

/// The event open on this host's screen, reported by `/api/health` so a joining laptop
/// opens the same one. Kept in memory: health is polled often and must not touch the DB.
static HOST_EVENT: std::sync::RwLock<Option<(i64, String)>> = std::sync::RwLock::new(None);

pub fn set_host_event(event: Option<(i64, String)>) {
    if let Ok(mut guard) = HOST_EVENT.write() {
        *guard = event;
    }
}

/// Another laptop on the network that is running Ambrilindo as the main laptop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundHost {
    pub ip: String,
    pub url: String,
    pub device_name: Option<String>,
    pub event_id: Option<i64>,
    pub event_name: Option<String>,
    pub pin_required: bool,
}

/// Every address worth asking: `hints` (hosts joined before) first, then the /24 around
/// each of this laptop's own addresses. Own, loopback and link-local addresses are skipped.
fn host_candidates(own: &[Ipv4Addr], hints: &[Ipv4Addr]) -> Vec<Ipv4Addr> {
    let mut seen = std::collections::HashSet::new();
    let mut list = Vec::new();
    let around = own
        .iter()
        .filter(|ip| !ip.is_loopback() && !ip.is_link_local())
        .flat_map(|ip| {
            let [a, b, c, _] = ip.octets();
            (1..=254u8).map(move |d| Ipv4Addr::new(a, b, c, d))
        });
    for ip in hints.iter().copied().chain(around) {
        if !own.contains(&ip) && !ip.is_loopback() && !ip.is_unspecified() && seen.insert(ip) {
            list.push(ip);
        }
    }
    list
}

/// Asks each candidate for `/api/health`, many at a time, and returns the ones that are
/// Ambrilindo hosts, in candidate order. Silent addresses cost one connect timeout.
async fn probe_hosts(candidates: Vec<Ipv4Addr>, port: u16) -> Vec<FoundHost> {
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_millis(2000))
        .build()
    else {
        return Vec::new();
    };
    let slots = Arc::new(tokio::sync::Semaphore::new(256));
    let mut tasks = tokio::task::JoinSet::new();
    for (order, ip) in candidates.into_iter().enumerate() {
        let (client, slots) = (client.clone(), slots.clone());
        tasks.spawn(async move {
            let _slot = slots.acquire_owned().await.ok()?;
            let connect = tokio::net::TcpStream::connect((ip, port));
            tokio::time::timeout(std::time::Duration::from_millis(900), connect).await.ok()?.ok()?;
            let url = format!("http://{ip}:{port}");
            let resp = client.get(format!("{url}/api/health")).send().await.ok()?;
            let health = resp.json::<HealthStatus>().await.ok()?;
            if health.status != "ok" || !health.app.starts_with("Ambrilindo") {
                return None;
            }
            Some((order, FoundHost {
                ip: ip.to_string(),
                url,
                device_name: health.device_name,
                event_id: health.event_id,
                event_name: health.event_name,
                pin_required: health.pin_required,
            }))
        });
    }
    let mut found = Vec::new();
    while let Some(done) = tasks.join_next().await {
        if let Ok(Some(host)) = done {
            found.push(host);
        }
    }
    found.sort_by_key(|(order, _)| *order);
    found.into_iter().map(|(_, host)| host).collect()
}

/// Looks for main laptops on the networks this laptop is connected to. Venue Wi-Fi larger
/// than a /24, or one that isolates its clients, can hide a host: the typed address stays.
pub async fn find_hosts(hints: Vec<String>) -> Vec<FoundHost> {
    let own: Vec<Ipv4Addr> = get_available_ips().iter().filter_map(|i| i.ip.parse().ok()).collect();
    let hints: Vec<Ipv4Addr> = hints.iter().filter_map(|h| h.trim().parse().ok()).collect();
    probe_hosts(host_candidates(&own, &hints), DEFAULT_PORT).await
}

pub fn get_local_ip() -> String {
    match local_ip_address::local_ip() {
        Ok(ip) => ip.to_string(),
        Err(_) => "127.0.0.1".to_string(),
    }
}

pub fn get_available_ips() -> Vec<NetworkInterfaceInfo> {
    let default_ip = get_local_ip();
    let mut result = Vec::new();

    if let Ok(netifas) = local_ip_address::list_afinet_netifas() {
        for (name, ip) in netifas {
            if let IpAddr::V4(ipv4) = ip {
                if !ipv4.is_loopback() && !ipv4.is_unspecified() {
                    let ip_str = ipv4.to_string();
                    if !result.iter().any(|item: &NetworkInterfaceInfo| item.ip == ip_str) {
                        result.push(NetworkInterfaceInfo {
                            name,
                            ip: ip_str.clone(),
                            is_default: ip_str == default_ip,
                        });
                    }
                }
            }
        }
    }

    if result.is_empty() {
        result.push(NetworkInterfaceInfo {
            name: "Localhost".into(),
            ip: "127.0.0.1".into(),
            is_default: true,
        });
    }

    result
}

pub fn generate_qr_svg(url: &str) -> String {
    match QrCode::new(url.as_bytes()) {
        Ok(code) => code
            .render()
            .min_dimensions(200, 200)
            .dark_color(svg::Color("#020617"))
            .light_color(svg::Color("#ffffff"))
            .build(),
        Err(_) => String::new(),
    }
}

pub fn get_network_info_with_ip(custom_ip: Option<&str>) -> NetworkInfo {
    let available_ips = get_available_ips();
    let default_ip = get_local_ip();

    let selected_ip = if let Some(ip) = custom_ip {
        // "0.0.0.0" means every network, not an address another device can open
        if !ip.trim().is_empty() && ip.trim() != "0.0.0.0" {
            ip.trim().to_string()
        } else {
            default_ip
        }
    } else {
        default_ip
    };

    let url = format!("http://{}:{}", selected_ip, DEFAULT_PORT);
    let qr_svg = generate_qr_svg(&url);

    NetworkInfo {
        port: DEFAULT_PORT,
        local_ip: selected_ip,
        server_url: url,
        qr_svg,
        available_ips,
    }
}

pub fn get_network_info() -> NetworkInfo {
    get_network_info_with_ip(None)
}

/// The one running Axum server, if any. This is the single source of truth for
/// "is the LAN server running" — IPC commands and the LAN dispatcher both read it,
/// so the state can no longer drift between them.
struct RunningServer {
    shutdown_tx: tokio::sync::oneshot::Sender<()>,
    handle: tokio::task::JoinHandle<()>,
}

static RUNNING_SERVER: Mutex<Option<RunningServer>> = Mutex::const_new(None);

/// Bumped on every stop so open WebSocket loops exit instead of keeping the
/// old server (and port 8000) alive.
static WS_STOP: std::sync::OnceLock<tokio::sync::watch::Sender<u64>> = std::sync::OnceLock::new();

fn ws_stop() -> &'static tokio::sync::watch::Sender<u64> {
    WS_STOP.get_or_init(|| tokio::sync::watch::channel(0u64).0)
}

/// Capacity of the arena broadcast channel. Live state is sent ~7x/second per active
/// tatami, so this leaves several seconds of headroom for a slow device before it
/// starts skipping messages.
pub const BROADCAST_CAPACITY: usize = 1024;

pub async fn is_server_running() -> bool {
    RUNNING_SERVER
        .lock()
        .await
        .as_ref()
        .map(|r| !r.handle.is_finished())
        .unwrap_or(false)
}

/// Stops the LAN server and waits until port 8000 is actually released, so an
/// immediate restart does not hit "port in use".
pub async fn stop_server() -> Result<(), String> {
    let running = RUNNING_SERVER.lock().await.take();
    let Some(running) = running else {
        return Ok(());
    };

    let _ = running.shutdown_tx.send(());
    ws_stop().send_modify(|v| *v = v.wrapping_add(1));
    info!("Arena server shutdown signal sent; closing WebSocket clients");

    let mut handle = running.handle;
    match tokio::time::timeout(std::time::Duration::from_secs(3), &mut handle).await {
        Ok(_) => info!("Arena server stopped cleanly"),
        Err(_) => {
            warn!("Arena server did not stop within 3s; aborting it");
            handle.abort();
            let _ = handle.await;
        }
    }
    Ok(())
}

pub async fn check_ip_availability(is_our_server_running: bool) -> Vec<IpAvailabilityInfo> {
    let mut results = Vec::new();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(350))
        .build()
        .unwrap_or_default();

    // Query active event name from local server if our server is running or reachable
    let mut local_active_event: Option<String> = None;
    let local_probe = format!("http://127.0.0.1:{}/api/events", DEFAULT_PORT);
    if let Ok(ev_resp) = client.get(&local_probe).send().await {
        if let Ok(ev_json) = ev_resp.json::<serde_json::Value>().await {
            if let Some(arr) = ev_json.get("data").and_then(|d| d.as_array()) {
                if let Some(first_ev) = arr.first() {
                    if let Some(name) = first_ev.get("nama_event").and_then(|n| n.as_str()) {
                        local_active_event = Some(name.to_string());
                    }
                }
            }
        }
    }

    // 1. Check 0.0.0.0 (All Interfaces)
    let (zero_status, zero_is_curr) = if is_our_server_running {
        ("current_host".to_string(), true)
    } else {
        match tokio::net::TcpListener::bind(format!("0.0.0.0:{}", DEFAULT_PORT)).await {
            Ok(_) => ("available".to_string(), false),
            Err(_) => {
                if local_active_event.is_some() {
                    ("active_event".to_string(), false)
                } else {
                    ("occupied".to_string(), false)
                }
            }
        }
    };

    results.push(IpAvailabilityInfo {
        ip: "0.0.0.0".to_string(),
        name: "Semua Interface Jaringan (Default)".to_string(),
        status: zero_status,
        event_name: local_active_event.clone(),
        is_default: true,
        is_current_host: zero_is_curr,
    });

    // 2. Check each local IP
    let available_ips = get_available_ips();
    for iface in available_ips {
        if iface.ip == "127.0.0.1" || iface.ip == "0.0.0.0" {
            continue;
        }

        let mut status = "available".to_string();
        let mut event_name = None;
        let mut is_curr = false;

        if is_our_server_running {
            // Server this app is running binds 0.0.0.0:8000, so it answers on this interface
            status = "current_host".to_string();
            event_name = local_active_event.clone();
            is_curr = true;
        } else {
            // Try HTTP probe first to see if another Ambrilindo server is already active on this IP
            let probe_url = format!("http://{}:{}/api/health", iface.ip, DEFAULT_PORT);
            if let Ok(resp) = client.get(&probe_url).send().await {
                if resp.status().is_success() {
                    if let Ok(health) = resp.json::<HealthStatus>().await {
                        if health.status == "ok" {
                            status = "active_event".to_string();
                            // Query active event name
                            let events_url = format!("http://{}:{}/api/events", iface.ip, DEFAULT_PORT);
                            if let Ok(ev_resp) = client.get(&events_url).send().await {
                                if let Ok(ev_json) = ev_resp.json::<serde_json::Value>().await {
                                    if let Some(arr) = ev_json.get("data").and_then(|d| d.as_array()) {
                                        if let Some(first_ev) = arr.first() {
                                            if let Some(name) = first_ev.get("nama_event").and_then(|n| n.as_str()) {
                                                event_name = Some(name.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // If not responding via HTTP, test socket bind
            if status != "active_event" {
                let addr = format!("{}:{}", iface.ip, DEFAULT_PORT);
                match tokio::net::TcpListener::bind(&addr).await {
                    Ok(_) => {
                        status = "available".to_string();
                    }
                    Err(_) => {
                        status = "occupied".to_string();
                    }
                }
            }
        }

        results.push(IpAvailabilityInfo {
            ip: iface.ip.clone(),
            name: iface.name.clone(),
            status,
            event_name,
            is_default: iface.is_default,
            is_current_host: is_curr,
        });
    }

    results
}

async fn ip_availability_api() -> impl IntoResponse {
    let list = check_ip_availability(true).await;
    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": list })))
}

async fn health_check() -> Json<HealthStatus> {
    let event = HOST_EVENT.read().ok().and_then(|guard| guard.clone());
    Json(HealthStatus {
        status: "ok".into(),
        app: "Ambrilindo Desktop".into(),
        version: "3.0.0".into(),
        port: DEFAULT_PORT,
        local_ip: get_local_ip(),
        device_name: Some(crate::license::device_name()),
        event_id: event.as_ref().map(|(id, _)| *id),
        event_name: event.map(|(_, name)| name),
        pin_required: get_venue_pin().is_some(),
    })
}

async fn network_info_handler() -> Json<NetworkInfo> {
    Json(get_network_info())
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Path((channel, tatami_pk)): Path<(String, i64)>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, channel, tatami_pk, state))
}

async fn send_ws_text_timeout(socket: &mut WebSocket, text: String) -> bool {
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        socket.send(Message::Text(text.into())),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

fn strip_internal_origin(payload: &serde_json::Value) -> serde_json::Value {
    if let Some(obj) = payload.as_object() {
        if obj.contains_key(ORIGIN_KEY) {
            let mut cloned = obj.clone();
            cloned.remove(ORIGIN_KEY);
            return serde_json::Value::Object(cloned);
        }
    }
    payload.clone()
}

async fn handle_socket(
    mut socket: WebSocket,
    channel: String,
    tatami_pk: i64,
    state: Arc<AppState>,
) {
    let mut rx = state.broadcast_tx.subscribe();
    let mut stop_rx = ws_stop().subscribe();
    let socket_id = NEXT_SOCKET_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    info!("WebSocket client connected for channel '{}' on Tatami #{}", channel, tatami_pk);

    // Send immediately cached live state to newly connected client if available
    if tatami_pk > 0 {
        let cached = {
            let cache = state.live_tatami_cache.lock().await;
            cache.get(&tatami_pk).cloned()
        };
        let state_to_send = match cached {
            Some(c) => Some(c),
            None => {
                let db = state.db_snapshot().await;
                if let Ok(Some((m, is_team, bout_round, total_bouts))) = db.get_tatami_live_bout(tatami_pk as i32, None).await {
                    let live = build_live_state_from_bout(tatami_pk, &m, is_team, bout_round, total_bouts);
                    drop(db);
                    let mut cache = state.live_tatami_cache.lock().await;
                    cache.insert(tatami_pk, live.clone());
                    Some(live)
                } else {
                    None
                }
            }
        };
        if let Some(cached_state) = state_to_send {
            let resp = serde_json::json!({
                "type": "tatami_live_state",
                "payload": cached_state
            });
            let text = serde_json::to_string(&resp).unwrap_or_default();
            if !send_ws_text_timeout(&mut socket, text).await {
                return;
            }
        }
    }

    loop {
        tokio::select! {
            // Server is stopping: close this client so the old server can shut down.
            _ = stop_rx.changed() => {
                let _ = tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    socket.send(Message::Close(None)),
                ).await;
                break;
            }
            // Receive inbound message from client
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(&text) {
                            let (target_tatami, from_host_ui) = route_inbound(&parsed, tatami_pk);
                            if let Some(obj) = parsed.as_object_mut() {
                                // Tag with the sender so it is not echoed back to itself.
                                obj.insert(ORIGIN_KEY.into(), serde_json::json!(socket_id));
                            }
                            let msg_type = parsed.get("type").and_then(|t| t.as_str()).map(|s| s.to_string());
                            if msg_type.as_deref() == Some("request_tatami_state") {
                                let req_tatami = parsed.get("tatami").and_then(|v| v.as_i64()).unwrap_or(tatami_pk);
                                let cache_arc = state.live_tatami_cache.clone();
                                let cached = {
                                    let cache = cache_arc.lock().await;
                                    cache.get(&req_tatami).cloned()
                                };
                                let state_to_send = match cached {
                                    Some(c) => Some(c),
                                    None => {
                                        let db = state.db_snapshot().await;
                                        if let Ok(Some((m, is_team, bout_round, total_bouts))) = db.get_tatami_live_bout(req_tatami as i32, None).await {
                                            let live = build_live_state_from_bout(req_tatami, &m, is_team, bout_round, total_bouts);
                                            drop(db);
                                            let mut cache = cache_arc.lock().await;
                                            cache.insert(req_tatami, live.clone());
                                            Some(live)
                                        } else {
                                            None
                                        }
                                    }
                                };
                                // Always answer: tablets treat silence as a dead link and reconnect,
                                // so an idle tatami (no match yet) still gets a reply.
                                let resp = match state_to_send {
                                    Some(cached_state) => serde_json::json!({
                                        "type": "tatami_live_state",
                                        "payload": cached_state
                                    }),
                                    None => serde_json::json!({
                                        "type": "tatami_state_none",
                                        "tatami": req_tatami
                                    }),
                                };
                                let text = serde_json::to_string(&resp).unwrap_or_default();
                                if !send_ws_text_timeout(&mut socket, text).await {
                                    break;
                                }
                                // Also ask the active control panel (host or LAN operator) to push its
                                // authoritative state (open VR challenges, live card status, stick monitor).
                                if req_tatami > 0 {
                                    let fwd = ArenaMessage {
                                        tatami_pk: req_tatami,
                                        channel: channel.clone(),
                                        payload: parsed.clone(),
                                    };
                                    let _ = state.broadcast_tx.send(fwd.clone());
                                    if !from_host_ui {
                                        if let Some(app) = &state.app_handle {
                                            let _ = app.emit("tatami_remote_input", &fwd);
                                        }
                                    }
                                }
                                continue;
                            }

                            // Cache live state sequentially (so rapid updates cannot reorder).
                            // Never cache close-only stubs (which lack vrEnabled / aka / ao).
                            if msg_type.as_deref() == Some("tatami_live_state") {
                                let data_payload = parsed.get("payload").unwrap_or(&parsed);
                                if let Some(t_num) = data_payload.get("tatami").and_then(|v| v.as_i64()) {
                                    let reset_cache = data_payload.get("resetCache").and_then(|v| v.as_bool()).unwrap_or(false);
                                    let is_closed = data_payload.get("isClosed").and_then(|v| v.as_bool()).unwrap_or(false);
                                    let mut cache = state.live_tatami_cache.lock().await;
                                    if reset_cache || is_closed {
                                        cache.remove(&t_num);
                                    } else {
                                        cache.insert(t_num, data_payload.clone());
                                    }
                                }
                            }

                            let arena_msg = ArenaMessage {
                                tatami_pk: target_tatami,
                                channel: channel.clone(),
                                payload: parsed.clone(),
                            };
                            let _ = state.broadcast_tx.send(arena_msg.clone());
                            // The host's own windows already got this via Tauri IPC, so
                            // only forward messages coming from other devices.
                            if !from_host_ui {
                                if let Some(app) = &state.app_handle {
                                    let _ = app.emit("tatami_remote_input", &arena_msg);
                                    if msg_type.as_deref() == Some("tatami_live_state") {
                                        let mut data_payload = parsed.get("payload").unwrap_or(&parsed).clone();
                                        if let Some(obj) = data_payload.as_object_mut() {
                                            obj.insert("_from_ws".into(), serde_json::json!(true));
                                        }
                                        let _ = app.emit("tatami_live_state", &data_payload);
                                    } else if msg_type.as_deref() == Some("bracket_updated") {
                                        let _ = app.emit("bracket_updated", &parsed);
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        info!("WebSocket client disconnected: {} (Tatami #{})", channel, tatami_pk);
                        break;
                    }
                    _ => {}
                }
            }
            // Broadcast outbound message to client
            broadcast_result = rx.recv() => {
                match broadcast_result {
                    Ok(msg) => {
                        if !should_deliver(&msg, tatami_pk, socket_id) {
                            continue;
                        }
                        let clean = strip_internal_origin(&msg.payload);
                        let text = serde_json::to_string(&clean).unwrap_or_default();
                        if !send_ws_text_timeout(&mut socket, text).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        warn!(
                            "WebSocket client '{}' (Tatami #{}) is too slow; skipped {} messages",
                            channel, tatami_pk, skipped
                        );
                        let resync = serde_json::json!({
                            "type": "resync_required",
                            "skipped": skipped
                        });
                        let text = serde_json::to_string(&resync).unwrap_or_default();
                        if !send_ws_text_timeout(&mut socket, text).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

static NEXT_SOCKET_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Key added to relayed payloads naming the socket that sent them.
const ORIGIN_KEY: &str = "_origin";

/// Decides which tatami an inbound WebSocket message belongs to, and whether it came
/// from the host's own UI (which must not be re-emitted to the host's windows).
///
/// Live state is sent by every control panel on the shared `/ws/bracket/0` socket.
/// Re-targeting it to its own tatami means tablets on `/ws/<role>/<n>` only receive
/// their own tatami's traffic instead of every tatami's.
fn route_inbound(parsed: &serde_json::Value, socket_tatami: i64) -> (i64, bool) {
    let from_host_ui = parsed.get("origin").and_then(|o| o.as_str()) == Some("host");
    if socket_tatami != 0 {
        return (socket_tatami, from_host_ui);
    }
    let is_live_state = parsed.get("type").and_then(|t| t.as_str()) == Some("tatami_live_state");
    if is_live_state {
        let inner = parsed.get("payload").unwrap_or(parsed);
        if let Some(t) = inner.get("tatami").and_then(|t| t.as_i64()) {
            if t > 0 {
                return (t, from_host_ui);
            }
        }
    }
    (0, from_host_ui)
}

/// Overview sockets (tatami 0: bracket view, marshalling, master data) receive
/// everything; a tatami socket receives its own tatami plus global (0) messages.
/// Nobody receives its own message back.
fn should_deliver(msg: &ArenaMessage, socket_tatami: i64, socket_id: u64) -> bool {
    if msg.payload.get(ORIGIN_KEY).and_then(|o| o.as_u64()) == Some(socket_id) {
        return false;
    }
    socket_tatami == 0 || msg.tatami_pk == 0 || msg.tatami_pk == socket_tatami
}

#[cfg(test)]
mod ws_routing_tests {
    use super::*;

    fn msg(tatami_pk: i64, payload: serde_json::Value) -> ArenaMessage {
        ArenaMessage { tatami_pk, channel: "test".into(), payload }
    }

    #[test]
    fn live_state_on_overview_socket_is_retargeted() {
        let p = serde_json::json!({ "type": "tatami_live_state", "payload": { "tatami": 3 } });
        assert_eq!(route_inbound(&p, 0), (3, false));
        let host = serde_json::json!({ "type": "tatami_live_state", "origin": "host", "payload": { "tatami": 2 } });
        assert_eq!(route_inbound(&host, 0), (2, true));
        // Other messages on the overview socket stay global.
        let other = serde_json::json!({ "type": "bracket_updated", "tatami": 4 });
        assert_eq!(route_inbound(&other, 0), (0, false));
        // Messages on a tatami socket keep that socket's tatami.
        let jury = serde_json::json!({ "type": "judge_score", "tatami": 9 });
        assert_eq!(route_inbound(&jury, 1), (1, false));
    }

    #[test]
    fn delivery_rules() {
        let t2 = msg(2, serde_json::json!({ "type": "x" }));
        assert!(should_deliver(&t2, 2, 10));
        assert!(!should_deliver(&t2, 1, 10));
        assert!(should_deliver(&t2, 0, 10));
        let global = msg(0, serde_json::json!({ "type": "x" }));
        assert!(should_deliver(&global, 5, 10));
        let own = msg(2, serde_json::json!({ "type": "x", "_origin": 10 }));
        assert!(!should_deliver(&own, 2, 10));
        assert!(should_deliver(&own, 2, 11));
        assert!(strip_internal_origin(&own.payload).get("_origin").is_none());
    }

    #[tokio::test]
    async fn immutable_cache_skips_html_fallback() {
        let app = Router::new()
            .route(
                "/_app/immutable/missing.js",
                get(|| async {
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
                        "<html></html>",
                    )
                }),
            )
            .route(
                "/_app/immutable/chunk.js",
                get(|| async {
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/javascript")],
                        "console.log(1);",
                    )
                }),
            )
            .layer(axum::middleware::from_fn(static_cache_headers));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let html_res = client
            .get(format!("http://{}/_app/immutable/missing.js", addr))
            .send()
            .await
            .unwrap();
        assert_eq!(
            html_res.headers().get(reqwest::header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );

        let js_res = client
            .get(format!("http://{}/_app/immutable/chunk.js", addr))
            .send()
            .await
            .unwrap();
        assert_eq!(
            js_res.headers().get(reqwest::header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("public, max-age=31536000, immutable")
        );

        handle.abort();
    }

    #[test]
    fn host_candidates_cover_each_network_once_without_own_addresses() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        let own = [ip("192.168.1.7"), ip("192.168.1.9"), ip("10.0.0.4"), ip("169.254.3.3"), ip("127.0.0.1")];
        let list = host_candidates(&own, &[ip("172.16.0.5"), ip("192.168.1.20"), ip("192.168.1.7")]);
        assert_eq!(&list[..2], &[ip("172.16.0.5"), ip("192.168.1.20")], "known hosts are asked first");
        assert_eq!(list.len(), 1 + 252 + 253);
        assert!(own.iter().all(|o| !list.contains(o)));
        assert!(!list.iter().any(|c| c.is_link_local()));
    }

    #[tokio::test]
    async fn probe_finds_hosts_and_ignores_other_servers() {
        async fn serve(ip: &str, port: u16, body: serde_json::Value) -> (u16, tokio::task::JoinHandle<()>) {
            let app = Router::new().route("/api/health", get(move || async move { Json(body) }));
            let listener = tokio::net::TcpListener::bind((ip, port)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            (port, tokio::spawn(async move { let _ = axum::serve(listener, app).await; }))
        }
        // An older version: none of the newer fields
        let old = serde_json::json!({ "status": "ok", "app": "Ambrilindo Desktop", "version": "3.0.0", "port": 8000, "local_ip": "x" });
        let mut new = old.clone();
        new["device_name"] = "PANITIA-1".into();
        new["event_id"] = 17.into();
        new["event_name"] = "Porprov".into();
        let mut other = old.clone();
        other["app"] = "Something else".into();

        let (port, a) = serve("127.0.0.1", 0, new).await;
        let (_, b) = serve("127.0.0.2", port, old).await;
        let (_, c) = serve("127.0.0.3", port, other).await;
        let list = ["127.0.0.4", "127.0.0.3", "127.0.0.2", "127.0.0.1"].map(|s| s.parse().unwrap()).to_vec();
        let found = probe_hosts(list, port).await;
        for t in [a, b, c] { t.abort(); }

        assert_eq!(found.iter().map(|h| h.ip.as_str()).collect::<Vec<_>>(), ["127.0.0.2", "127.0.0.1"]);
        assert_eq!(found[0].event_name, None);
        assert_eq!((found[1].event_id, found[1].event_name.as_deref()), (Some(17), Some("Porprov")));
        assert_eq!(found[1].device_name.as_deref(), Some("PANITIA-1"));
    }

    #[test]
    fn all_networks_choice_never_ends_up_in_the_qr_address() {
        assert!(!get_network_info_with_ip(Some("0.0.0.0")).server_url.contains("0.0.0.0"));
        assert_eq!(get_network_info_with_ip(Some("192.168.1.7")).server_url, "http://192.168.1.7:8000");
    }

    #[test]
    fn cors_allows_only_lan_and_localhost() {
        assert!(is_allowed_lan_origin("http://localhost:1420"));
        assert!(is_allowed_lan_origin("http://127.0.0.1:8000"));
        assert!(is_allowed_lan_origin("http://192.168.1.42:8000"));
        assert!(is_allowed_lan_origin("http://10.0.0.5:8000"));
        assert!(is_allowed_lan_origin("http://172.16.5.2:8000"));
        assert!(is_allowed_lan_origin("tauri://localhost"));
        assert!(!is_allowed_lan_origin("https://evil.example.com"));
        assert!(!is_allowed_lan_origin("http://172.32.0.1:8000"));
        assert!(!is_allowed_lan_origin(""));
    }

    #[tokio::test]
    async fn venue_pin_middleware_enforces_when_enabled() {
        set_venue_pin(true, Some("654321".into()));
        let app = Router::new()
            .route("/api/health", get(|| async { StatusCode::OK }))
            .route("/api/events", get(|| async { StatusCode::OK }))
            .layer(axum::middleware::from_fn(venue_pin_middleware));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        // Health is exempt
        let health = client.get(format!("http://{}/api/health", addr)).send().await.unwrap();
        assert_eq!(health.status(), StatusCode::OK);

        // Protected route without PIN -> 401
        let unauth = client.get(format!("http://{}/api/events", addr)).send().await.unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // Protected route with header PIN -> 200
        let auth_hdr = client
            .get(format!("http://{}/api/events", addr))
            .header("X-Venue-Pin", "654321")
            .send()
            .await
            .unwrap();
        assert_eq!(auth_hdr.status(), StatusCode::OK);

        // Protected route with query PIN -> 200
        let auth_q = client
            .get(format!("http://{}/api/events?pin=654321", addr))
            .send()
            .await
            .unwrap();
        assert_eq!(auth_q.status(), StatusCode::OK);

        set_venue_pin(false, None);
        handle.abort();
    }

    #[tokio::test]
    async fn host_only_destructive_commands_return_403() {
        let (tx, _rx) = broadcast::channel(16);
        let state = Arc::new(AppState {
            broadcast_tx: tx,
            db: Arc::new(RwLock::new(crate::db::DatabaseManager::new())),
            app_handle: None,
            live_tatami_cache: Arc::new(Mutex::new(std::collections::HashMap::new())),
        });
        let app = create_router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for cmd in ["delete_all_bagans", "delete_all_athletes", "reset_total_tournament", "set_venue_pin"] {
            let res = client
                .post(format!("http://{}/api/command/{}", addr, cmd))
                .json(&serde_json::json!({ "eventId": 1 }))
                .send()
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::FORBIDDEN, "expected 403 for {cmd}");
        }
        handle.abort();
    }
}

/// The events as phones and other laptops get them: the one open on this laptop is marked, so a
/// device that has to choose by itself takes the event being played, not the newest.
async fn events_for_devices(db: &crate::db::DatabaseManager) -> Result<Vec<crate::models::Event>, String> {
    let mut events = db.get_events().await?;
    if let Some((id, name)) = HOST_EVENT.read().ok().and_then(|guard| guard.clone()) {
        for e in &mut events {
            // the name too: ids repeat across databases
            e.is_open = e.id == id && e.nama_event.as_deref().unwrap_or_default() == name;
        }
    }
    Ok(events)
}

async fn list_events_api(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match events_for_devices(&db).await {
        Ok(events) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": events }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_tatamis_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_tatamis(event_id).await {
        Ok(tatamis) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": tatamis }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_bagans_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_bagans(event_id).await {
        Ok(bagans) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": bagans }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn detail_bagan_api(Path(bagan_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_detail_bagan(bagan_id).await {
        Ok(details) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": details }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn category_kata_history_api(Path(nomor_tanding_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_category_kata_history(nomor_tanding_id).await {
        Ok(rows) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": rows }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_athletes_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_athletes(event_id).await {
        Ok(athletes) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": athletes }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_contingents_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_contingents(event_id).await {
        Ok(contingents) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": contingents }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct TatamiMatchQuery {
    pub event: Option<i64>,
}

async fn tatami_current_match_api(
    Path(tatami_num): Path<i32>,
    axum::extract::Query(q): axum::extract::Query<TatamiMatchQuery>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_tatami_current_match(tatami_num, q.event).await {
        Ok(m) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": m }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn tatami_matches_api(
    Path(tatami_num): Path<i32>,
    axum::extract::Query(q): axum::extract::Query<TatamiMatchQuery>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_tatami_matches(tatami_num, q.event).await {
        Ok(matches) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": matches }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct SaveKataInput {
    pub match_id: i64,
    pub tatami: Option<i64>,
    pub kata1: Option<String>,
    pub kata2: Option<String>,
}

async fn save_match_kata_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveKataInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    if let Err(e) = db.save_match_kata(payload.match_id, payload.kata1.clone(), payload.kata2.clone()).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response();
    }

    let tatami_pk = payload.tatami.unwrap_or(1);
    let arena_msg = ArenaMessage {
        tatami_pk,
        channel: "lo-kata".into(),
        payload: serde_json::json!({
            "type": "lo_kata_broadcast",
            "tatami": tatami_pk,
            "match_id": payload.match_id,
            "kata_aka": payload.kata1,
            "kata_ao": payload.kata2,
        }),
    };

    let _ = state.broadcast_tx.send(arena_msg.clone());
    if let Some(app) = &state.app_handle {
        let _ = app.emit("tatami_remote_input", &arena_msg);
    }

    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
}

#[derive(Debug, Deserialize)]
pub struct VrChallengeInput {
    pub tatami: i64,
    pub side: String, // "aka" | "ao"
    #[serde(default)]
    pub reason: String,
    /// Point value the coach asks for (1 YUKO, 2 WAZA-ARI, 3 IPPON)
    #[serde(default)]
    pub points: Option<i64>,
    #[serde(default, alias = "matchId")]
    pub match_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct VrResolveInput {
    pub tatami: i64,
    pub side: String, // "aka" | "ao"
    pub decision: String, // "accepted" | "rejected" | "minai" | "cancelled"
    /// Points awarded when accepted
    #[serde(default)]
    pub points: Option<i64>,
    #[serde(default, alias = "matchId")]
    pub match_id: Option<i64>,
}

async fn submit_vr_challenge_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<VrChallengeInput>,
) -> impl IntoResponse {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let arena_msg = ArenaMessage {
        tatami_pk: payload.tatami,
        channel: "vr".into(),
        payload: serde_json::json!({
            "type": "vr_challenge_started",
            "tatami": payload.tatami,
            "side": payload.side,
            "reason": payload.reason,
            "points": payload.points,
            "match_id": payload.match_id,
            "timestamp": now,
        }),
    };

    let _ = state.broadcast_tx.send(arena_msg.clone());
    if let Some(app) = &state.app_handle {
        let _ = app.emit("tatami_remote_input", &arena_msg);
    }

    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
}

async fn resolve_vr_challenge_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<VrResolveInput>,
) -> impl IntoResponse {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let arena_msg = ArenaMessage {
        tatami_pk: payload.tatami,
        channel: "vr".into(),
        payload: serde_json::json!({
            "type": "vr_challenge_resolved",
            "tatami": payload.tatami,
            "side": payload.side,
            "decision": payload.decision,
            "points": payload.points,
            "match_id": payload.match_id,
            "timestamp": now,
        }),
    };

    let _ = state.broadcast_tx.send(arena_msg.clone());
    if let Some(app) = &state.app_handle {
        let _ = app.emit("tatami_remote_input", &arena_msg);
    }

    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
}

#[derive(Debug, Deserialize)]
pub struct SubmitJudgeScoreInput {
    pub tatami: i64,
    pub juri: i32,
    pub score_aka: Option<String>,
    pub score_ao: Option<String>,
    pub flag: Option<String>,
    #[serde(default, alias = "matchId")]
    pub match_id: Option<i64>,
}

async fn submit_judge_score_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SubmitJudgeScoreInput>,
) -> impl IntoResponse {
    let arena_msg = ArenaMessage {
        tatami_pk: payload.tatami,
        channel: "jury-panel".into(),
        payload: serde_json::json!({
            "type": "judge_score",
            "tatami": payload.tatami,
            "juri": payload.juri,
            "score_aka": payload.score_aka,
            "score_ao": payload.score_ao,
            "flag": payload.flag,
            "match_id": payload.match_id,
        }),
    };

    let _ = state.broadcast_tx.send(arena_msg.clone());
    if let Some(app) = &state.app_handle {
        let _ = app.emit("tatami_remote_input", &arena_msg);
    }

    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
}

/// A required database id of the payload (first of `keys` present), or a 400 response naming
/// `keys[0]`. Missing ids used to mean row 1, so a LAN laptop with no event (or day / tatami)
/// selected read or changed another event's data.
fn required_id(payload: &serde_json::Value, keys: &[&str]) -> Result<i64, axum::response::Response> {
    match get_i64_val(payload, keys) {
        Some(id) if id > 0 => Ok(id),
        _ => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "status": "error", "message": format!("{} wajib diisi", keys[0]) })),
        )
            .into_response()),
    }
}

fn required_event_id(payload: &serde_json::Value) -> Result<i64, axum::response::Response> {
    required_id(payload, &["eventId", "event_id"])
}

fn get_i64_val(payload: &serde_json::Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(v) = payload.get(*k) {
            if let Some(n) = v.as_i64() { return Some(n); }
            if let Some(s) = v.as_str() { if let Ok(n) = s.parse::<i64>() { return Some(n); } }
        }
    }
    None
}

fn get_i32_val(payload: &serde_json::Value, keys: &[&str]) -> Option<i32> {
    for k in keys {
        if let Some(v) = payload.get(*k) {
            if let Some(n) = v.as_i64() { return Some(n as i32); }
            if let Some(s) = v.as_str() { if let Ok(n) = s.parse::<i32>() { return Some(n); } }
        }
    }
    None
}

fn get_str_val(payload: &serde_json::Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = payload.get(*k) {
            if let Some(s) = v.as_str() { return Some(s.to_string()); }
        }
    }
    None
}

fn get_bool_val(payload: &serde_json::Value, keys: &[&str]) -> Option<bool> {
    for k in keys {
        if let Some(v) = payload.get(*k) {
            if let Some(b) = v.as_bool() { return Some(b); }
            if let Some(s) = v.as_str() {
                if s == "true" || s == "1" { return Some(true); }
                if s == "false" || s == "0" { return Some(false); }
            }
        }
    }
    None
}

#[derive(Debug, Deserialize)]
pub struct CreateEventHttpInput {
    pub nama_event: String,
    pub kode_event: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDemoEventHttpInput {
    #[serde(default)]
    pub nama_event: Option<String>,
    #[serde(default)]
    pub kode_event: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTatamiHttpInput {
    pub event_id: i64,
    pub tatami_number: i32,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTatamiNumberHttpInput {
    pub tatami_id: i64,
    pub new_number: i32,
}

#[derive(Debug, Deserialize)]
pub struct IdHttpInput {
    pub id: i64,
}

#[derive(Debug, Deserialize)]
pub struct TatamiIdHttpInput {
    pub tatami_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAthleteHttpInput {
    pub id: i64,
    pub input: AthleteMutationInput,
}

#[derive(Debug, Deserialize)]
pub struct BatchIdsHttpInput {
    pub ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
pub struct TogglePriorityHttpInput {
    pub id: i64,
    pub is_priority: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBaganDetailsHttpInput {
    pub bagan_id: i64,
    pub nama_bagan: Option<String>,
    pub matchups: Vec<UpdateMatchAthletesInput>,
}

#[derive(Debug, Deserialize)]
pub struct ExecuteDrawingHttpInput {
    pub event_id: i64,
    pub category_ids: Vec<i64>,
    pub shuffle_type: Option<String>,
    pub vr_category_ids: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteCategoryBagansHttpInput {
    pub event_id: i64,
    pub category_id: i64,
    #[serde(default)]
    force: bool,
}

#[derive(Debug, Deserialize)]
pub struct ToggleCategoryVrHttpInput {
    pub category_id: i64,
    pub has_vr: bool,
}

#[derive(Debug, Deserialize)]
pub struct SaveTimetableHttpInput {
    pub event_id: i64,
    pub payload: SaveTimetablePayload,
}

#[derive(Debug, Deserialize)]
pub struct EventIdHttpInput {
    pub event_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct DayIdHttpInput {
    pub day_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct SaveFestivalHttpInput {
    pub event_id: i64,
    pub state: FestivalRosterState,
}

#[derive(Debug, Deserialize)]
pub struct AutoPairFestivalHttpInput {
    pub event_id: i64,
    pub nomor_tanding_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct MixCategoriesHttpInput {
    pub event_id: i64,
    pub source_ids: Vec<i64>,
    pub target_id: Option<i64>,
    pub new_name: String,
    pub delete_sources: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateContingentHttpInput {
    pub event_id: i64,
    pub nama_utusan: String,
    pub logo: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateContingentHttpInput {
    pub id: i64,
    pub nama_utusan: String,
    pub logo: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePerguruanHttpInput {
    pub event_id: i64,
    pub nama_perguruan: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePerguruanHttpInput {
    pub id: i64,
    pub nama_perguruan: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveLogoHttpInput {
    pub file_name: String,
    pub base64_data: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveKopSuratHttpInput {
    pub event_id: i64,
    pub nama_organisasi: String,
    pub alamat: String,
    pub kontak: String,
    pub logo: Option<String>,
}

async fn invalidate_cache_for_match(state: &AppState, pool_opt: Option<&sqlx::Pool<sqlx::Sqlite>>, match_id: i64) {
    if match_id <= 0 {
        return;
    }
    let Some(pool) = pool_opt else { return };
    if let Ok(Some((tatami_num, is_team_child))) = sqlx::query_as::<_, (i64, bool)>(
        "SELECT COALESCE(t.tatami_number, d.assigned_tatami_id, 0), COALESCE(d.team, 0)
         FROM backend_detailbagan d
         LEFT JOIN backend_tatami t ON t.id = d.assigned_tatami_id
         WHERE d.id = ?"
    )
    .bind(match_id)
    .fetch_optional(pool)
    .await
    {
        // Team child bouts keep the Control Panel open and transition straight to the next bout;
        // clearing the cache mid-transition would leave Coach VR / Wasit VR on a cold DB fallback.
        if tatami_num > 0 && !is_team_child {
            state.live_tatami_cache.lock().await.remove(&tatami_num);
        }
    }
}

/// Brackets, or the days and tatami they are scheduled on, changed: every window reads them again.
fn tell_brackets_changed(state: &AppState) {
    if let Some(app) = &state.app_handle {
        let _ = app.emit("bracket_updated", ());
    }
    let _ = state.broadcast_tx.send(ArenaMessage {
        tatami_pk: 0,
        channel: "bracket".into(),
        payload: serde_json::json!({ "type": "bracket_updated" }),
    });
}

async fn perform_match_save_effects(
    state: &AppState,
    pool_opt: Option<sqlx::Pool<sqlx::Sqlite>>,
    db_path_opt: Option<std::path::PathBuf>,
) {
    if let Some(pool) = pool_opt {
        let app_handle = state.app_handle.clone();
        tokio::spawn(async move {
            if let Ok((synced, failed)) = crate::sync::SyncService::process_sync_queue(&pool, db_path_opt.as_ref()).await {
                if synced > 0 || failed > 0 {
                    if let Some(app) = app_handle {
                        let _ = app.emit("sync_queue_changed", serde_json::json!({
                            "synced": synced,
                            "failed": failed
                        }));
                    }
                }
            }
        });
    }

    tell_brackets_changed(state);
}

async fn list_enriched_athletes_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_enriched_athletes(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_categories_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_categories(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_enriched_categories_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_enriched_categories(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_category_athletes_api(Path(category_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_category_athletes(category_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn drawing_eligible_categories_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_drawing_eligible_categories(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn drawing_eligible_festival_categories_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_drawing_eligible_festival_categories(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_perguruans_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_perguruans(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_bagan_api(Path(bagan_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_bagan_by_id(bagan_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_bagan_podium_api(Path(bagan_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_bagan_podium(bagan_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_repechage_info_api(Path(bagan_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_repechage_info(bagan_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn generate_repechage_api(State(state): State<Arc<AppState>>, Json(payload): Json<serde_json::Value>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let main_bagan_id = get_i64_val(&payload, &["mainBaganId", "main_bagan_id", "baganId", "bagan_id", "id"]).unwrap_or(0);
    match db.generate_repechage_and_queue(main_bagan_id).await {
        Ok(v) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("bracket_updated", ());
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_round_robin_data_api(Path(bagan_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_round_robin_data(bagan_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_round_robin_bagan_api(State(state): State<Arc<AppState>>, Json(payload): Json<serde_json::Value>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let event_id = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
    let nomor_tanding_id = get_i64_val(&payload, &["nomorTandingId", "nomor_tanding_id", "categoryId", "category_id"]).unwrap_or(0);
    match db.create_round_robin_bagan(event_id, nomor_tanding_id).await {
        Ok(v) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("bracket_updated", ());
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn athletes_for_bagan_api(Path(bagan_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_athletes_for_bagan(bagan_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn summary_juara_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_summary_juara(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn summary_bagan_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_summary_bagan(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_timetable_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_timetable_editor_data(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_festival_roster_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_festival_roster_data(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_festival_booklet_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_festival_booklet_data(event_id, None).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn tatami_booklet_api(
    Path((event_id, day_id, tatami_id)): Path<(i64, i64, i64)>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_tatami_booklet_data(event_id, day_id, tatami_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_kop_surat_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_kop_surat(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_event_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateEventHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_event(&payload.nama_event, payload.kode_event).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_demo_event_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateDemoEventHttpInput>,
) -> impl IntoResponse {
    let preset = match crate::demo_event::DemoEventPreset::parse(payload.preset.as_deref().unwrap_or("ready")) {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    };
    let db = state.db_snapshot().await;
    match db.create_demo_event(payload.nama_event, payload.kode_event, preset).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_tatami_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateTatamiHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_tatami(payload.event_id, payload.tatami_number).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn update_tatami_number_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateTatamiNumberHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.update_tatami_number(payload.tatami_id, payload.new_number).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_tatami_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<TatamiIdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_tatami(payload.tatami_id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_athlete_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AthleteMutationInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_athlete(payload).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn update_athlete_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateAthleteHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.update_athlete(payload.id, payload.input).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_athlete_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<IdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_athlete(payload.id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_athletes_batch_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<BatchIdsHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_athletes_batch(payload.ids).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn toggle_athlete_priority_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<TogglePriorityHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.toggle_athlete_priority(payload.id, payload.is_priority).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn save_match_result_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveMatchInput>,
) -> impl IntoResponse {
    let match_id = payload.match_id;
    let db = state.db_snapshot().await;
    if let Err(e) = ensure_match_discipline_license(&db, match_id).await {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "status": "error", "message": e }))).into_response();
    }
    let res = db.save_match_result(payload).await;
    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
    drop(db);

    match res {
        Ok(()) => {
            invalidate_cache_for_match(&state, pool_opt.as_ref(), match_id).await;
            perform_match_save_effects(&state, pool_opt, db_path_opt).await;
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn update_bagan_details_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateBaganDetailsHttpInput>,
) -> impl IntoResponse {
    let bagan_id = payload.bagan_id;
    let db = state.db_snapshot().await;
    let res = db.update_bagan_details(bagan_id, payload.nama_bagan, payload.matchups).await;
    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
    drop(db);
    match res {
        Ok(()) => {
            if let Some(ref pool) = pool_opt {
                let cat = crate::sync::SyncService::category_of(pool, bagan_id).await;
                let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), cat).await;
            }
            perform_match_save_effects(&state, pool_opt, db_path_opt).await;
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn execute_drawing_bagan_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ExecuteDrawingHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let shuffle = payload.shuffle_type.unwrap_or_else(|| "random".into());
    let vr_cats = payload.vr_category_ids.unwrap_or_default();
    let ev_id = payload.event_id;
    let cat_ids = payload.category_ids.clone();
    let res = db.execute_drawing_bagan(ev_id, payload.category_ids, &shuffle, vr_cats).await;
    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
    drop(db);
    match res {
        Ok(v) => {
            if let Some(ref pool) = pool_opt {
                for cat_id in &cat_ids {
                    let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), Some((ev_id, *cat_id))).await;
                }
            }
            perform_match_save_effects(&state, pool_opt, db_path_opt).await;
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn execute_drawing_festival_bagan_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ExecuteDrawingHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let shuffle = payload.shuffle_type.unwrap_or_else(|| "random".into());
    let ev_id = payload.event_id;
    let cat_ids = payload.category_ids.clone();
    let res = db.execute_drawing_festival_bagan(ev_id, payload.category_ids, &shuffle).await;
    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
    drop(db);
    match res {
        Ok(v) => {
            if let Some(ref pool) = pool_opt {
                for cat_id in &cat_ids {
                    let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), Some((ev_id, *cat_id))).await;
                }
            }
            perform_match_save_effects(&state, pool_opt, db_path_opt).await;
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_category_bagans_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<DeleteCategoryBagansHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let ev_id = payload.event_id;
    let cat_id = payload.category_id;
    let res = db.delete_category_bagans(ev_id, cat_id, payload.force).await;
    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
    drop(db);
    match res {
        Ok(()) => {
            if let Some(ref pool) = pool_opt {
                crate::sync::SyncService::queue_prune_deleted_bagans(pool, db_path_opt.as_ref(), ev_id, &[cat_id]).await;
            }
            perform_match_save_effects(&state, pool_opt, db_path_opt).await;
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_all_bagans_api(
    State(_state): State<Arc<AppState>>,
    Json(_payload): Json<EventIdHttpInput>,
) -> impl IntoResponse {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "status": "error",
            "message": "Perintah destruktif massal hanya bisa dijalankan langsung dari laptop Host / Solo."
        })),
    )
        .into_response()
}

async fn delete_all_festival_bagans_api(
    State(_state): State<Arc<AppState>>,
    Json(_payload): Json<EventIdHttpInput>,
) -> impl IntoResponse {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "status": "error",
            "message": "Perintah destruktif massal hanya bisa dijalankan langsung dari laptop Host / Solo."
        })),
    )
        .into_response()
}

async fn delete_all_athletes_api(
    State(_state): State<Arc<AppState>>,
    Json(_payload): Json<EventIdHttpInput>,
) -> impl IntoResponse {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "status": "error",
            "message": "Perintah destruktif massal hanya bisa dijalankan langsung dari laptop Host / Solo."
        })),
    )
        .into_response()
}

async fn create_category_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CategoryMutationInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_category(payload).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn update_category_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CategoryMutationInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.update_category(payload).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn toggle_category_vr_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ToggleCategoryVrHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.toggle_category_vr(payload.category_id, payload.has_vr).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_category_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<IdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_category(payload.id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn save_timetable_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveTimetableHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.save_timetable_data(payload.event_id, payload.payload).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn add_timetable_day_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<EventIdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.add_timetable_day(payload.event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_timetable_day_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<DayIdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_timetable_day(payload.day_id).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn reset_timetable_api(
    State(_state): State<Arc<AppState>>,
    Json(_payload): Json<EventIdHttpInput>,
) -> impl IntoResponse {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "status": "error",
            "message": "Perintah destruktif massal hanya bisa dijalankan langsung dari laptop Host / Solo."
        })),
    )
        .into_response()
}

async fn save_festival_roster_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveFestivalHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.save_festival_roster_state(payload.event_id, payload.state).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn auto_pair_festival_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AutoPairFestivalHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.auto_pair_festival_category(payload.event_id, payload.nomor_tanding_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn mix_festival_categories_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<MixCategoriesHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let del_sources = payload.delete_sources.unwrap_or(false);
    match db.mix_festival_categories(payload.event_id, payload.source_ids, payload.target_id, payload.new_name, del_sources).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn save_kop_surat_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveKopSuratHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.save_kop_surat(payload.event_id, payload.nama_organisasi, payload.alamat, payload.kontak, payload.logo).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}


async fn list_enriched_contingents_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_enriched_contingents(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_contingent_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateContingentHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_contingent(payload.event_id, payload.nama_utusan, payload.logo).await {
        Ok(v) => {
            let _ = state.broadcast_tx.send(ArenaMessage {
                tatami_pk: 0,
                channel: "master-data".into(),
                payload: serde_json::json!({ "type": "contingent_updated", "event_id": payload.event_id }),
            });
            if let Some(app) = &state.app_handle {
                let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "contingent_updated", "event_id": payload.event_id }));
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn update_contingent_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateContingentHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.update_contingent(payload.id, payload.nama_utusan, payload.logo).await {
        Ok(v) => {
            let _ = state.broadcast_tx.send(ArenaMessage {
                tatami_pk: 0,
                channel: "master-data".into(),
                payload: serde_json::json!({ "type": "contingent_updated" }),
            });
            if let Some(app) = &state.app_handle {
                let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "contingent_updated" }));
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_contingent_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<IdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_contingent(payload.id).await {
        Ok(()) => {
            let _ = state.broadcast_tx.send(ArenaMessage {
                tatami_pk: 0,
                channel: "master-data".into(),
                payload: serde_json::json!({ "type": "contingent_updated" }),
            });
            if let Some(app) = &state.app_handle {
                let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "contingent_updated" }));
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn list_enriched_perguruans_api(Path(event_id): Path<i64>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_enriched_perguruans(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_perguruan_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreatePerguruanHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_perguruan(payload.event_id, payload.nama_perguruan).await {
        Ok(v) => {
            let _ = state.broadcast_tx.send(ArenaMessage {
                tatami_pk: 0,
                channel: "master-data".into(),
                payload: serde_json::json!({ "type": "perguruan_updated", "event_id": payload.event_id }),
            });
            if let Some(app) = &state.app_handle {
                let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "perguruan_updated", "event_id": payload.event_id }));
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn update_perguruan_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdatePerguruanHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.update_perguruan(payload.id, payload.nama_perguruan).await {
        Ok(v) => {
            let _ = state.broadcast_tx.send(ArenaMessage {
                tatami_pk: 0,
                channel: "master-data".into(),
                payload: serde_json::json!({ "type": "perguruan_updated" }),
            });
            if let Some(app) = &state.app_handle {
                let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "perguruan_updated" }));
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn delete_perguruan_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<IdHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_perguruan(payload.id).await {
        Ok(()) => {
            let _ = state.broadcast_tx.send(ArenaMessage {
                tatami_pk: 0,
                channel: "master-data".into(),
                payload: serde_json::json!({ "type": "perguruan_updated" }),
            });
            if let Some(app) = &state.app_handle {
                let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "perguruan_updated" }));
            }
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn save_contingent_logo_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveLogoHttpInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.save_contingent_logo(&payload.file_name, &payload.base64_data).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn dispatch_command_api(
    Path(cmd): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    // Commands that never touch the database answer without taking the DB lock: every LAN
    // request waits for that lock, so the network probe (hundreds of ms, seconds with several
    // adapters) used to hold up every tablet and operator laptop while it ran.
    match cmd.as_str() {
        "check_ip_availability" => {
            let list = check_ip_availability(true).await;
            return (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": list }))).into_response();
        },
        "get_network_info" => {
            return (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": get_network_info() }))).into_response();
        },
        "get_available_ips" => {
            return (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": get_available_ips() }))).into_response();
        },
        "generate_qr_svg" => {
            let Some(url) = get_str_val(&payload, &["url"]).filter(|u| !u.trim().is_empty()) else {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "url wajib diisi" }))).into_response();
            };
            return (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": generate_qr_svg(&url) }))).into_response();
        },
        // Only the host laptop itself may stop its server (via Tauri IPC). A LAN
        // device stopping it would cut off every other operator and tablet.
        "stop_arena_server" | "start_arena_server" => return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "status": "error", "message": "Server hanya bisa dinyalakan/dihentikan dari laptop host." })),
        ).into_response(),
        // Operator laptops follow the host's license: they may read it, never change it.
        "get_license_status" => return (
            StatusCode::OK,
            Json(serde_json::json!({ "status": "success", "data": crate::license::current() })),
        ).into_response(),
        "activate_license" | "refresh_license" | "deactivate_license" => return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "status": "error", "message": "Lisensi hanya bisa diatur dari laptop host / solo." })),
        ).into_response(),
        "get_venue_pin" | "set_venue_pin" => return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "status": "error", "message": "PIN Venue hanya bisa diatur dari laptop host / solo." })),
        ).into_response(),
        "delete_all_bagans"
        | "delete_all_festival_bagans"
        | "delete_all_athletes"
        | "reset_total_tournament"
        | "delete_event"
        | "delete_all_categories"
        | "delete_all_contingents"
        | "delete_all_perguruans"
        | "reset_timetable" => return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "status": "error",
                "message": "Perintah destruktif massal hanya bisa dijalankan langsung dari laptop Host / Solo."
            })),
        ).into_response(),
        "claim_tatami" => {
            let tatami = get_i64_val(&payload, &["tatami", "tatamiNumber", "tatami_number"]).unwrap_or(0);
            let owner_id = get_str_val(&payload, &["ownerId", "owner_id"]).unwrap_or_default();
            let owner_label = get_str_val(&payload, &["ownerLabel", "owner_label"]).unwrap_or_default();
            let force = get_bool_val(&payload, &["force"]).unwrap_or(false);
            if tatami <= 0 || owner_id.is_empty() {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "tatami dan ownerId wajib diisi" }))).into_response();
            }
            let res = crate::tatami_claim::claim(tatami, &owner_id, &owner_label, force);
            if res.granted {
                if let Some(prev) = res.displaced_owner_id.as_deref() {
                    announce_tatami_displaced(
                        state.app_handle.as_ref(),
                        &state.broadcast_tx,
                        tatami,
                        prev,
                        &owner_id,
                        &owner_label,
                    );
                }
            }
            return (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": res }))).into_response();
        },
        _ => {}
    }

    let db = state.db_snapshot().await;
    match cmd.as_str() {
        // Stop from the Tatami channel (no matchId), or a control panel closing without a
        // finished save (matchId: cleared only while that match is still the running one).
        "clear_tatami_running" => {
            let tatami = get_i32_val(&payload, &["tatami", "tatamiNumber", "tatami_number"]).unwrap_or(0);
            let event_id = get_i64_val(&payload, &["eventId", "event_id"]);
            let only_match = get_i64_val(&payload, &["matchId", "match_id"]).filter(|m| *m > 0);
            if tatami <= 0 {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "tatami wajib diisi" }))).into_response();
            }
            let res = db.clear_tatami_running(event_id, tatami, only_match).await;
            drop(db);
            match res {
                Ok(cleared) => {
                    let stopped = only_match.is_none();
                    if stopped || cleared.is_some() {
                        announce_tatami_cleared(state.app_handle.as_ref(), &state.broadcast_tx, &state.live_tatami_cache, tatami as i64, cleared, stopped).await;
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": cleared }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "release_tatami" => {
            let tatami = get_i64_val(&payload, &["tatami", "tatamiNumber", "tatami_number"]).unwrap_or(0);
            let owner_id = get_str_val(&payload, &["ownerId", "owner_id"]).unwrap_or_default();
            let released = crate::tatami_claim::release(tatami, &owner_id);
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": released }))).into_response()
        },
        // Sent by an operator-tambahan laptop when it opens a match locally, so the
        // host's DB records which match is running on which tatami.
        "notify_match_running" => {
            let match_id = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let tatami = get_i32_val(&payload, &["tatami", "tatamiNumber", "tatami_number"]).unwrap_or(1);
            if match_id <= 0 {
                (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": null }))).into_response()
            } else {
                if let Err(e) = ensure_match_discipline_license(&db, match_id).await {
                    return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "status": "error", "message": e }))).into_response();
                }
                let res = db.notify_match_running(match_id, tatami).await;
                let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                drop(db);
                match res {
                    Ok(_) => {
                        // Only drop cache if it holds a different bout (never wipe a full live state
                        // that the operator's Control Panel already pushed for this same matchId).
                        {
                            let mut cache = state.live_tatami_cache.lock().await;
                            let same_match = cache
                                .get(&(tatami as i64))
                                .and_then(|v| v.get("matchId"))
                                .and_then(|v| v.as_i64())
                                == Some(match_id);
                            if !same_match {
                                cache.remove(&(tatami as i64));
                            }
                        }
                        // Send the "match running" status now, not on the next 12 s worker tick.
                        perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                        (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": null }))).into_response()
                    }
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                }
            }
        },
        // Remote devices poll this to show whether the host is reachable: answering at all means yes.
        "get_server_status" => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": true }))).into_response(),
        "get_events" => match events_for_devices(&db).await {
            Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
        },
        "create_event" => {
            let nama = get_str_val(&payload, &["namaEvent", "nama_event", "nama"]).unwrap_or_default();
            let kode = get_str_val(&payload, &["kodeEvent", "kode_event", "kode"]);
            match db.create_event(&nama, kode).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_demo_event" => {
            let nama = get_str_val(&payload, &["namaEvent", "nama_event", "nama"]);
            let kode = get_str_val(&payload, &["kodeEvent", "kode_event", "kode"]);
            let preset_str = get_str_val(&payload, &["preset"]).unwrap_or_else(|| "ready".to_string());
            let preset = match crate::demo_event::DemoEventPreset::parse(&preset_str) {
                Ok(p) => p,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            };
            match db.create_demo_event(nama, kode, preset).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_tatamis" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_tatamis(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_tatami" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let t_num = get_i32_val(&payload, &["tatamiNumber", "tatami_number", "number"]).unwrap_or(1);
            match db.create_tatami(ev_id, t_num).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_tatami" => {
            let t_id = get_i64_val(&payload, &["tatamiId", "tatami_id", "id"]).unwrap_or(0);
            match db.delete_tatami(t_id).await {
                Ok(()) => {
                    tell_brackets_changed(&state);
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "update_tatami_number" => {
            let t_id = get_i64_val(&payload, &["tatamiId", "tatami_id", "id"]).unwrap_or(0);
            let num = get_i32_val(&payload, &["newNumber", "new_number"]).unwrap_or(1);
            match db.update_tatami_number(t_id, num).await {
                Ok(()) => {
                    tell_brackets_changed(&state);
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_categories" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_categories(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_enriched_categories" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_enriched_categories(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_category" => {
            match serde_json::from_value::<CategoryMutationInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(inp) => match db.create_category(inp).await {
                    Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "update_category" => {
            match serde_json::from_value::<CategoryMutationInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(inp) => match db.update_category(inp).await {
                    Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "toggle_category_vr" => {
            let cat_id = get_i64_val(&payload, &["categoryId", "category_id", "id"]).unwrap_or(0);
            let has_vr = get_bool_val(&payload, &["hasVr", "has_vr"]).unwrap_or(false);
            match db.toggle_category_vr(cat_id, has_vr).await {
                Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_category" => {
            let cat_id = get_i64_val(&payload, &["categoryId", "category_id", "id"]).unwrap_or(0);
            match db.delete_category_and_queue(cat_id).await {
                Ok(()) => {
                    tell_brackets_changed(&state);
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_category_athletes" => {
            let cat_id = get_i64_val(&payload, &["categoryId", "category_id", "id"]).unwrap_or(0);
            match db.get_category_athletes(cat_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_drawing_eligible_categories" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_drawing_eligible_categories(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_drawing_eligible_festival_categories" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_drawing_eligible_festival_categories(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_manual_drawing_athletes" => {
            let Some(cat_id) = get_i64_val(&payload, &["categoryId", "category_id"]) else {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "categoryId wajib diisi" }))).into_response();
            };
            match db.get_manual_drawing_athletes(cat_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "preview_manual_drawing_bagan" => {
            let Some(cat_id) = get_i64_val(&payload, &["categoryId", "category_id"]) else {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "categoryId wajib diisi" }))).into_response();
            };
            let slots = match serde_json::from_value::<Vec<crate::models::ManualSlotInput>>(
                payload.get("slots").cloned().unwrap_or(serde_json::Value::Array(vec![])),
            ) {
                Ok(s) => s,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Format slot tidak valid: {}", e) }))).into_response(),
            };
            let pool_count = get_i64_val(&payload, &["poolCount", "pool_count"]).unwrap_or(1).clamp(0, 255) as u8;
            match db.preview_manual_drawing_bagan(cat_id, slots, pool_count).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "execute_manual_drawing_bagan" => {
            let (Some(ev_id), Some(cat_id)) = (
                get_i64_val(&payload, &["eventId", "event_id"]),
                get_i64_val(&payload, &["categoryId", "category_id"]),
            ) else {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "eventId dan categoryId wajib diisi" }))).into_response();
            };
            let slots = match serde_json::from_value::<Vec<crate::models::ManualSlotInput>>(
                payload.get("slots").cloned().unwrap_or(serde_json::Value::Array(vec![])),
            ) {
                Ok(s) => s,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Format slot tidak valid: {}", e) }))).into_response(),
            };
            let has_vr = get_bool_val(&payload, &["hasVr", "has_vr"]).unwrap_or(false);
            let pool_count = get_i64_val(&payload, &["poolCount", "pool_count"]).unwrap_or(1).clamp(0, 255) as u8;
            match db.execute_manual_drawing_bagan(ev_id, cat_id, slots, has_vr, pool_count).await {
                Ok(v) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let Some(ref pool) = pool_opt {
                        let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), Some((ev_id, cat_id))).await;
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "execute_drawing_bagan" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let cat_ids = serde_json::from_value::<Vec<i64>>(payload.get("categoryIds").or(payload.get("category_ids")).cloned().unwrap_or(serde_json::Value::Array(vec![]))).unwrap_or_default();
            let shuffle_type = get_str_val(&payload, &["shuffleType", "shuffle_type"]).unwrap_or_else(|| "random".into());
            let vr_cat_ids = serde_json::from_value::<Vec<i64>>(payload.get("vrCategoryIds").or(payload.get("vr_category_ids")).cloned().unwrap_or(serde_json::Value::Array(vec![]))).unwrap_or_default();
            match db.execute_drawing_bagan(ev_id, cat_ids.clone(), &shuffle_type, vr_cat_ids).await {
                Ok(v) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let Some(ref pool) = pool_opt {
                        for cat_id in &cat_ids {
                            let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), Some((ev_id, *cat_id))).await;
                        }
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "execute_drawing_festival_bagan" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let cat_ids = serde_json::from_value::<Vec<i64>>(payload.get("categoryIds").or(payload.get("category_ids")).cloned().unwrap_or(serde_json::Value::Array(vec![]))).unwrap_or_default();
            let shuffle_type = get_str_val(&payload, &["shuffleType", "shuffle_type"]).unwrap_or_else(|| "random".into());
            match db.execute_drawing_festival_bagan(ev_id, cat_ids.clone(), &shuffle_type).await {
                Ok(v) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let Some(ref pool) = pool_opt {
                        for cat_id in &cat_ids {
                            let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), Some((ev_id, *cat_id))).await;
                        }
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_all_bagans" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.delete_all_bagans(ev_id).await {
                Ok(()) => {
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("bracket_updated", ());
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_all_festival_bagans" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.delete_all_festival_bagans(ev_id).await {
                Ok(count) => {
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("bracket_updated", ());
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": count }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_repechage_bagan" => {
            let bagan_id = match required_id(&payload, &["baganId", "bagan_id"]) { Ok(v) => v, Err(r) => return r };
            let force = payload.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            match db.delete_repechage_and_queue(bagan_id, force).await {
                Ok(()) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_category_bagans" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let cat_id = match required_id(&payload, &["categoryId", "category_id"]) { Ok(v) => v, Err(r) => return r };
            let force = payload.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            match db.delete_category_bagans(ev_id, cat_id, force).await {
                Ok(()) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let Some(ref pool) = pool_opt {
                        crate::sync::SyncService::queue_prune_deleted_bagans(pool, db_path_opt.as_ref(), ev_id, &[cat_id]).await;
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_single_bagan" => {
            let bagan_id = match required_id(&payload, &["baganId", "bagan_id"]) { Ok(v) => v, Err(r) => return r };
            let force = payload.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let category = match db.get_pool_cloned() {
                Some(pool) => crate::sync::SyncService::category_of(&pool, bagan_id).await,
                None => None,
            };
            match db.delete_single_bagan(bagan_id, force).await {
                Ok(_) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let (Some(pool), Some((ev_id, cat_id))) = (&pool_opt, category) {
                        crate::sync::SyncService::queue_prune_deleted_bagans(pool, db_path_opt.as_ref(), ev_id, &[cat_id]).await;
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_all_athletes" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.delete_all_athletes(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bagans" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_bagans(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bagan_by_id" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_bagan_by_id(b_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "update_bagan_layout_type" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            let lt = payload.get("layoutType").or(payload.get("layout_type")).and_then(|v| v.as_str()).unwrap_or("quadrant").to_string();
            match db.update_bagan_layout_type(b_id, lt).await {
                Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bagan_podium" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_bagan_podium(b_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_repechage_info" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_repechage_info(b_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "generate_repechage_bracket" => {
            let main_bagan_id = match required_id(&payload, &["mainBaganId", "main_bagan_id", "baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.generate_repechage_and_queue(main_bagan_id).await {
                Ok(v) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_round_robin_data" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_round_robin_data(b_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "set_round_robin_tiebreak" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            let athlete_ids: Vec<i64> = payload
                .get("athleteIds")
                .or_else(|| payload.get("athlete_ids"))
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            match db.set_round_robin_tiebreak(b_id, athlete_ids).await {
                Ok(v) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_round_robin_bagan" => {
            let event_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let nomor_tanding_id = match required_id(&payload, &["nomorTandingId", "nomor_tanding_id", "categoryId", "category_id"]) { Ok(v) => v, Err(r) => return r };
            match db.create_round_robin_bagan(event_id, nomor_tanding_id).await {
                Ok(v) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let Some(ref pool) = pool_opt {
                        let _ = crate::sync::SyncService::queue_category_push(
                            pool,
                            db_path_opt.as_ref(),
                            Some((event_id, nomor_tanding_id)),
                        )
                        .await;
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_detail_bagan" => {
            let b_id = match required_id(&payload, &["baganId", "bagan_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_detail_bagan(b_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_detail_bagan_by_id" => {
            let m_id = match required_id(&payload, &["matchId", "match_id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_detail_bagan_by_id(m_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_athletes_for_bagan" => {
            let b_id = get_i64_val(&payload, &["baganId", "bagan_id", "id"]).unwrap_or(0);
            match db.get_athletes_for_bagan(b_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "update_bagan_details" => {
            let b_id = get_i64_val(&payload, &["baganId", "bagan_id"]).unwrap_or(0);
            let nama = get_str_val(&payload, &["namaBagan", "nama_bagan"]);
            // A malformed list must fail loudly: answering "success" without saving would let
            // the operator believe a bracket correction went through.
            let matchups = match serde_json::from_value::<Vec<UpdateMatchAthletesInput>>(payload.get("matchups").cloned().unwrap_or(serde_json::Value::Array(vec![]))) {
                Ok(m) => m,
                Err(e) => {
                    return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Data susunan bagan tidak valid: {}", e) }))).into_response();
                }
            };
            match db.update_bagan_details(b_id, nama, matchups).await {
                Ok(()) => {
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    if let Some(ref pool) = pool_opt {
                        let cat = crate::sync::SyncService::category_of(pool, b_id).await;
                        let _ = crate::sync::SyncService::queue_category_push(pool, db_path_opt.as_ref(), cat).await;
                    }
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_summary_juara" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_summary_juara(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_summary_bagan" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_summary_bagan(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_match_result" => {
            match serde_json::from_value::<SaveMatchInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(inp) => {
                    let (finished_id, finished) = (inp.match_id, inp.selesai);
                    if let Err(e) = ensure_match_discipline_license(&db, finished_id).await {
                        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "status": "error", "message": e }))).into_response();
                    }
                    let res = db.save_match_result(inp).await;
                    // history: who officiated a finished bout (its tatami team, unless set per bout)
                    if res.is_ok() && finished {
                        db.snapshot_bout_panel(finished_id).await;
                    }
                    let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
                    drop(db);
                    match res {
                        Ok(()) => {
                            invalidate_cache_for_match(&state, pool_opt.as_ref(), finished_id).await;
                            perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                        },
                        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                    }
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "get_athletes" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_athletes(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_enriched_athletes" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_enriched_athletes(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_athlete" => {
            match serde_json::from_value::<AthleteMutationInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(inp) => match db.create_athlete(inp).await {
                    Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "update_athlete" => {
            let a_id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            match serde_json::from_value::<AthleteMutationInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(inp) => match db.update_athlete(a_id, inp).await {
                    Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "delete_athlete" => {
            let a_id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            match db.delete_athlete(a_id).await {
                Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_athletes_batch" => {
            let ids = serde_json::from_value::<Vec<i64>>(payload.get("ids").cloned().unwrap_or(serde_json::Value::Array(vec![]))).unwrap_or_default();
            match db.delete_athletes_batch(ids).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "toggle_athlete_priority" => {
            let a_id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            let is_p = get_bool_val(&payload, &["isPriority", "is_priority"]).unwrap_or(false);
            match db.toggle_athlete_priority(a_id, is_p).await {
                Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        
        "get_enriched_contingents" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_enriched_contingents(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_contingent" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let nama = get_str_val(&payload, &["namaUtusan", "nama_utusan", "nama"]).unwrap_or_default();
            let logo = get_str_val(&payload, &["logo"]);
            match db.create_contingent(ev_id, nama, logo).await {
                Ok(v) => {
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "master-data".into(),
                        payload: serde_json::json!({ "type": "contingent_updated", "event_id": ev_id }),
                    });
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "contingent_updated", "event_id": ev_id }));
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "update_contingent" => {
            let id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            let nama = get_str_val(&payload, &["namaUtusan", "nama_utusan", "nama"]).unwrap_or_default();
            let logo = get_str_val(&payload, &["logo"]);
            match db.update_contingent(id, nama, logo).await {
                Ok(v) => {
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "master-data".into(),
                        payload: serde_json::json!({ "type": "contingent_updated" }),
                    });
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "contingent_updated" }));
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_contingent" => {
            let id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            match db.delete_contingent(id).await {
                Ok(()) => {
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "master-data".into(),
                        payload: serde_json::json!({ "type": "contingent_updated" }),
                    });
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "contingent_updated" }));
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_enriched_perguruans" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_enriched_perguruans(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_perguruan" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let nama = get_str_val(&payload, &["namaPerguruan", "nama_perguruan", "nama"]).unwrap_or_default();
            match db.create_perguruan(ev_id, nama).await {
                Ok(v) => {
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "master-data".into(),
                        payload: serde_json::json!({ "type": "perguruan_updated", "event_id": ev_id }),
                    });
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "perguruan_updated", "event_id": ev_id }));
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "update_perguruan" => {
            let id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            let nama = get_str_val(&payload, &["namaPerguruan", "nama_perguruan", "nama"]).unwrap_or_default();
            match db.update_perguruan(id, nama).await {
                Ok(v) => {
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "master-data".into(),
                        payload: serde_json::json!({ "type": "perguruan_updated" }),
                    });
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "perguruan_updated" }));
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_perguruan" => {
            let id = get_i64_val(&payload, &["id"]).unwrap_or(0);
            match db.delete_perguruan(id).await {
                Ok(()) => {
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "master-data".into(),
                        payload: serde_json::json!({ "type": "perguruan_updated" }),
                    });
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("master_data_updated", &serde_json::json!({ "type": "perguruan_updated" }));
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_contingent_logo" => {
            let file_name = get_str_val(&payload, &["fileName", "file_name"]).unwrap_or_else(|| "logo.png".into());
            let base64_data = get_str_val(&payload, &["base64Data", "base64_data"]).unwrap_or_default();
            match db.save_contingent_logo(&file_name, &base64_data).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_perguruans" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_perguruans(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_contingents" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_contingents(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_timetable_editor_data" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_timetable_editor_data(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_timetable_data" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match serde_json::from_value::<SaveTimetablePayload>(payload.get("payload").unwrap_or(&payload).clone()) {
                Ok(p) => match db.save_timetable_data(ev_id, p).await {
                    Ok(()) => {
                        tell_brackets_changed(&state);
                        (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                    }
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "add_timetable_day" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.add_timetable_day(ev_id).await {
                Ok(v) => {
                    tell_brackets_changed(&state);
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_timetable_day" => {
            let d_id = get_i64_val(&payload, &["dayId", "day_id"]).unwrap_or(0);
            match db.delete_timetable_day(d_id).await {
                Ok(()) => {
                    tell_brackets_changed(&state);
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "reset_timetable" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.reset_timetable_data(ev_id).await {
                Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_festival_roster_data" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_festival_roster_data(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_festival_booklet_data" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let tatami_id = get_i64_val(&payload, &["tatamiId", "tatami_id"]);
            match db.get_festival_booklet_data(ev_id, tatami_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_festival_format" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_festival_format(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "set_festival_format" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let format = get_str_val(&payload, &["format"]).unwrap_or_default();
            let delete_bagans = get_bool_val(&payload, &["deleteBagans", "delete_bagans"]).unwrap_or(false);
            match db.set_festival_format(ev_id, format, delete_bagans).await {
                Ok(v) => {
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("bracket_updated", ());
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_festival_roster_state" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            // The app sends { eventId, rosterState }; older callers send "state" or the bare state.
            let state_val = payload
                .get("rosterState")
                .or(payload.get("roster_state"))
                .or(payload.get("state"))
                .unwrap_or(&payload)
                .clone();
            match serde_json::from_value::<FestivalRosterState>(state_val) {
                Ok(s) => match db.save_festival_roster_state(ev_id, s).await {
                    Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "auto_pair_festival_category" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let nt_id = get_i64_val(&payload, &["nomorTandingId", "nomor_tanding_id"]);
            match db.auto_pair_festival_category(ev_id, nt_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_festival_mix_groups" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_festival_mix_groups(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_festival_mix_groups" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let groups_val = payload.get("mixGroups").or(payload.get("mix_groups")).cloned().unwrap_or(serde_json::Value::Array(vec![]));
            match serde_json::from_value::<Vec<crate::models::FestivalMixGroup>>(groups_val) {
                Ok(groups) => match db.save_festival_mix_groups(ev_id, groups).await {
                    Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "mix_festival_categories" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let source_ids = serde_json::from_value::<Vec<i64>>(payload.get("sourceIds").or(payload.get("source_ids")).cloned().unwrap_or(serde_json::Value::Array(vec![]))).unwrap_or_default();
            let target_id = get_i64_val(&payload, &["targetId", "target_id"]);
            let name = get_str_val(&payload, &["newName", "new_name"]).unwrap_or_default();
            let del_sources = get_bool_val(&payload, &["deleteSources", "delete_sources"]).unwrap_or(false);
            match db.mix_festival_categories(ev_id, source_ids, target_id, name, del_sources).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_kop_surat" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_kop_surat(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_kop_surat" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let org = get_str_val(&payload, &["namaOrganisasi", "nama_organisasi"]).unwrap_or_default();
            let almt = get_str_val(&payload, &["alamat"]).unwrap_or_default();
            let kontak = get_str_val(&payload, &["kontak"]).unwrap_or_default();
            let logo = get_str_val(&payload, &["logo"]);
            match db.save_kop_surat(ev_id, org, almt, kontak, logo).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_print_design" | "save_print_design" | "save_print_picture" | "get_print_templates" | "save_print_template" | "delete_print_template" => {
            let ev_id = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            let doc = get_str_val(&payload, &["doc"]).unwrap_or_default();
            let design = payload.get("design").cloned().unwrap_or_default();
            let text = |key: &str| get_str_val(&payload, &[key]).unwrap_or_default();
            let done: Result<serde_json::Value, String> = match cmd.as_str() {
                "get_print_design" => db.get_print_design(ev_id, &doc).await,
                "save_print_design" => {
                    let rev = get_i64_val(&payload, &["rev"]).unwrap_or(0);
                    db.save_print_design(ev_id, &doc, design, rev).await.map(Into::into)
                }
                "save_print_picture" => db.save_print_picture(&text("data")).await.map(Into::into),
                "get_print_templates" => db.get_print_templates(&doc).await.map(Into::into),
                "save_print_template" => db.save_print_template(&doc, &text("name"), design).await,
                _ => db.delete_print_template(&text("id")).await.map(|_| serde_json::Value::Null),
            };
            match done {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bracket_groups" => {
            let ev_id = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            match db.get_bracket_groups(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bagan_days" => {
            let ev_id = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            match db.get_bagan_days(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_tatami_booklet_data" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let d_id = match required_id(&payload, &["dayId", "day_id"]) { Ok(v) => v, Err(r) => return r };
            let t_id = match required_id(&payload, &["tatamiId", "tatami_id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_tatami_booklet_data(ev_id, d_id, t_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_match_juri_scores" => {
            let m_id = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            match db.get_match_juri_scores(m_id).await {
                Ok((s1, s2)) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": { "juri_scores1": s1, "juri_scores2": s2 } }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_team_match_info" => {
            let m_id = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            match db.get_team_match_info(m_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "assign_bout_athletes" => {
            // The control panel sends { input: { bout_id, ... } } (as for the Tauri command);
            // older callers sent the fields at the top level.
            let src = payload.get("input").filter(|v| v.is_object()).unwrap_or(&payload);
            let bout_id = get_i64_val(src, &["boutId", "bout_id"]).unwrap_or(0);
            let aka_id = get_i64_val(src, &["akaAtletId", "aka_atlet_id"]);
            let ao_id = get_i64_val(src, &["aoAtletId", "ao_atlet_id"]);
            let aka_custom = get_str_val(src, &["akaCustomName", "aka_custom_name"]);
            let ao_custom = get_str_val(src, &["aoCustomName", "ao_custom_name"]);
            if bout_id <= 0 {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "Partai beregu tidak dikenali (bout_id kosong)" }))).into_response();
            }
            let input = AssignBoutAthletesInput {
                bout_id,
                aka_atlet_id: aka_id,
                ao_atlet_id: ao_id,
                aka_custom_name: aka_custom,
                ao_custom_name: ao_custom,
            };
            match db.assign_bout_athletes(input).await {
                Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "add_team_bout" => {
            let p_id = get_i64_val(&payload, &["parentMatchId", "parent_match_id"]).unwrap_or(0);
            match db.add_team_bout(p_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "delete_team_bout" => {
            let b_id = get_i64_val(&payload, &["boutId", "bout_id"]).unwrap_or(0);
            match db.delete_team_bout(b_id).await {
                Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "finish_team_match" => {
            let p_id = get_i64_val(&payload, &["parentMatchId", "parent_match_id"]).unwrap_or(0);
            if p_id <= 0 {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": "parentMatchId wajib diisi" }))).into_response();
            }
            let winner = get_str_val(&payload, &["winnerOverride", "winner_override"]);
            let allow_unplayed = payload.get("allowUnplayed").or_else(|| payload.get("allow_unplayed")).and_then(|v| v.as_bool()).unwrap_or(false);
            let res = db.finish_team_match(p_id, winner, allow_unplayed).await;
            let (pool_opt, db_path_opt) = (db.get_pool_cloned(), db.get_active_db_path_cloned());
            drop(db);
            match res {
                Ok(_) => {
                    invalidate_cache_for_match(&state, pool_opt.as_ref(), p_id).await;
                    perform_match_save_effects(&state, pool_opt, db_path_opt).await;
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "reset_team_match" => {
            let p_id = get_i64_val(&payload, &["parentMatchId", "parent_match_id"]).unwrap_or(0);
            match db.reset_team_match(p_id).await {
                Ok(_) => {
                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("bracket_updated", ());
                    }
                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: 0,
                        channel: "bracket".into(),
                        payload: serde_json::json!({ "type": "bracket_updated" }),
                    });
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "record_stick_event" => {
            let src = payload.get("input").filter(|v| v.is_object()).unwrap_or(&payload);
            match serde_json::from_value::<StickLogInput>(src.clone()) {
                Ok(input) => match db.record_stick_event(input).await {
                    Ok(id) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": id }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Data stick log tidak valid: {}", e) }))).into_response(),
            }
        },
        "get_stick_logs" => {
            let m_id = get_i64_val(&payload, &["matchId", "match_id"]);
            let t_num = get_i32_val(&payload, &["tatamiNumber", "tatami_number", "tatami"]);
            let limit = get_i64_val(&payload, &["limit"]);
            match db.get_stick_logs(m_id, t_num, limit).await {
                Ok(rows) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": rows }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "preview_wasit_import" => {
            let src = payload.get("input").filter(|v| v.is_object()).unwrap_or(&payload);
            let ev = get_i64_val(src, &["eventId", "event_id"]).unwrap_or(0);
            let name = get_str_val(src, &["fileName", "file_name"]).unwrap_or_default();
            let data = get_str_val(src, &["base64Data", "base64_data"]).unwrap_or_default();
            match db.preview_wasit_import(ev, &name, &data).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "import_wasits" => {
            let ev = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            let rows = match serde_json::from_value::<Vec<WasitImportRow>>(payload.get("rows").cloned().unwrap_or(serde_json::Value::Array(vec![]))) {
                Ok(r) => r,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Data impor tidak valid: {}", e) }))).into_response(),
            };
            match db.import_wasits(ev, rows).await {
                Ok(v) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response() },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_wasit_photo" => {
            let id = get_i64_val(&payload, &["wasitId", "wasit_id"]).unwrap_or(0);
            let data = get_str_val(&payload, &["base64Data", "base64_data"]).unwrap_or_default();
            match db.save_wasit_photo(id, &data).await {
                Ok(v) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response() },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bout_panel" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let t = get_i32_val(&payload, &["tatamiNumber", "tatami_number", "tatami"]).unwrap_or(1);
            match db.get_bout_panel(m, t).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_bout_panel" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let seats = match serde_json::from_value::<Vec<BoutSeatInput>>(payload.get("seats").cloned().unwrap_or(serde_json::Value::Array(vec![]))) {
                Ok(r) => r,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Data panel tidak valid: {}", e) }))).into_response(),
            };
            let judges = get_i64_val(&payload, &["judges"]);
            let tatami = get_i32_val(&payload, &["tatamiNumber", "tatami_number"]);
            let rev = get_i64_val(&payload, &["expectedRev", "expected_rev"]);
            match db.save_bout_panel(m, seats, judges, tatami, rev).await {
                Ok(v) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response() },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "submit_bout_panel" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let t = get_i32_val(&payload, &["tatamiNumber", "tatami_number"]).unwrap_or(1);
            let judges = get_i64_val(&payload, &["judges"]);
            let seats = match serde_json::from_value::<Vec<BoutSeatInput>>(payload.get("seats").cloned().unwrap_or(serde_json::Value::Array(vec![]))) {
                Ok(r) => r,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Data panel tidak valid: {}", e) }))).into_response(),
            };
            let rev = get_i64_val(&payload, &["expectedRev", "expected_rev"]);
            match db.submit_bout_panel(m, t, seats, judges, rev).await {
                Ok(()) => {
                    let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
                    let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "bout_status", "match_id": m, "status": "submitted", "action": "submit" }) });
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "request_bout_approval" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let t = get_i32_val(&payload, &["tatamiNumber", "tatami_number"]).unwrap_or(1);
            match db.request_bout_approval(m, t).await {
                Ok(v) => {
                    if v.required && v.status == "pending" {
                        let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "bout_status", "match_id": m, "status": "pending", "action": "request" }) });
                    }
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "decide_bout_approval" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let approve = payload.get("approve").and_then(|v| v.as_bool()).unwrap_or(false);
            let note = get_str_val(&payload, &["note"]);
            match db.decide_bout_approval(m, approve, note.clone()).await {
                Ok(tatami) => {
                    let (status, action) = if approve { ("approved", "approve") } else { ("draft", "reject") };
                    let shown = note.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(if approve { "" } else { "Ditolak Chief Referee" }).to_string();
                    let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "bout_status", "match_id": m, "status": status, "action": action, "note": shown, "tatami": tatami }) });
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "revise_bout_panel" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            let seats = match serde_json::from_value::<Vec<BoutSeatInput>>(payload.get("seats").cloned().unwrap_or(serde_json::Value::Array(vec![]))) {
                Ok(r) => r,
                Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Data panel tidak valid: {}", e) }))).into_response(),
            };
            let judges = get_i64_val(&payload, &["judges"]);
            let note = get_str_val(&payload, &["note"]);
            let rev = get_i64_val(&payload, &["expectedRev", "expected_rev"]);
            match db.revise_bout_panel(m, seats, judges, note.clone(), rev).await {
                Ok(tatami) => {
                    let shown = note.as_deref().map(str::trim).unwrap_or("").to_string();
                    let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
                    let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "bout_status", "match_id": m, "status": "approved", "action": "revise", "note": shown, "tatami": tatami }) });
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "ack_bout_revision" => {
            let m = get_i64_val(&payload, &["matchId", "match_id"]).unwrap_or(0);
            match db.ack_bout_revision(m).await {
                Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_unseen_revisions" => {
            let t = get_i64_val(&payload, &["tatamiNumber", "tatami_number"]).unwrap_or(1) as i32;
            let ev = get_i64_val(&payload, &["eventId", "event_id"]);
            match db.get_unseen_revisions(t, ev).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_referee_busy" => {
            let ev = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            match db.get_referee_busy(ev).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_bagan_bout_statuses" => {
            let b = get_i64_val(&payload, &["baganId", "bagan_id"]).unwrap_or(0);
            match db.get_bagan_bout_statuses(b).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_approval_queue" => {
            let ev = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            match db.get_approval_queue(ev).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_event_referee_settings" => {
            let ev = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            match db.get_event_referee_settings(ev).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "set_event_referee_settings" => {
            let ev = get_i64_val(&payload, &["eventId", "event_id"]).unwrap_or(0);
            let on = payload.get("requireChiefApproval").or(payload.get("require_chief_approval")).and_then(|v| v.as_bool()).unwrap_or(false);
            match db.set_event_referee_settings(ev, on).await {
                Ok(()) => {
                    let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                }
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "set_bout_judges" => {
            let m = match required_id(&payload, &["matchId", "match_id"]) { Ok(v) => v, Err(r) => return r };
            let t = get_i32_val(&payload, &["tatamiNumber", "tatami_number"]).unwrap_or(1);
            let j = get_i64_val(&payload, &["judges"]).unwrap_or(0);
            let kata = payload.get("kata").and_then(|v| v.as_bool()).unwrap_or(false);
            let rev = get_i64_val(&payload, &["expectedRev", "expected_rev"]);
            match db.set_bout_judges(m, t, j, kata, rev).await {
                Ok(v) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response() },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "reset_bout_panel" => {
            let m = match required_id(&payload, &["matchId", "match_id"]) { Ok(v) => v, Err(r) => return r };
            match db.reset_bout_panel(m).await {
                Ok(()) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response() },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_wasits" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_wasits(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_wasit" => {
            match serde_json::from_value::<SaveWasitInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(input) => match db.save_wasit(input).await {
                    Ok(id) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": id }))).into_response() },
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "delete_wasit" => {
            let wasit_id = match required_id(&payload, &["wasitId", "wasit_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.delete_wasit(wasit_id).await {
                Ok(()) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response() },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_tatami_panel_overview" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            let tatami_id = match required_id(&payload, &["tatamiId", "tatami_id"]) { Ok(v) => v, Err(r) => return r };
            match db.get_tatami_panel_overview(ev_id, tatami_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "assign_wasit_tatami" => {
            match serde_json::from_value::<AssignWasitTatamiInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(input) => match db.assign_wasit_tatami(input).await {
                    Ok(id) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": id }))).into_response() },
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "remove_wasit_tatami" => {
            let assign_id = match required_id(&payload, &["assignmentId", "assignment_id", "id"]) { Ok(v) => v, Err(r) => return r };
            match db.remove_wasit_tatami(assign_id).await {
                Ok(()) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response() },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "clear_tatami_panel" => {
            let tatami_id = match required_id(&payload, &["tatamiId", "tatami_id"]) { Ok(v) => v, Err(r) => return r };
            match db.clear_tatami_panel(tatami_id).await {
                Ok(()) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response() },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "auto_assign_tatami_panel" => {
            match serde_json::from_value::<AutoAssignPanelInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(input) => match db.auto_assign_tatami_panel(input).await {
                    Ok(()) => { let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) }); (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response() },
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "export_tournament_excel" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_tournament_excel_data(ev_id).await {
                Ok(data) => {
                    let clean_name: String = data.event_name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
                    let generated = tokio::task::spawn_blocking(move || -> Result<(String, usize), String> {
                        let bytes = crate::excel_exporter::generate_tournament_workbook(&data)
                            .map_err(|e| e.to_string())?;
                        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
                        Ok((b64, bytes.len()))
                    })
                    .await
                    .map_err(|e| format!("Task excel gagal: {}", e))
                    .and_then(|r| r);
                    match generated {
                        Ok((b64, size)) => {
                            (StatusCode::OK, Json(serde_json::json!({
                                "status": "success",
                                "data": {
                                    "base64": b64,
                                    "filename": format!("Rekap_Kejuaraan_{}.xlsx", clean_name),
                                    "size": size,
                                }
                            }))).into_response()
                        },
                        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": format!("Gagal generate excel: {}", e) }))).into_response(),
                    }
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_marshalling_overview" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_marshalling_overview(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_results_booklet_data" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_results_booklet_data(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "get_berita_acara_config" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_berita_acara_config(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "save_berita_acara_config" => {
            match serde_json::from_value::<BeritaAcaraConfig>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(input) => match db.save_berita_acara_config(input).await {
                    Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        "get_bob_candidates" => {
            let ev_id = match required_event_id(&payload) { Ok(v) => v, Err(r) => return r };
            match db.get_bob_candidates(ev_id).await {
                Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
            }
        },
        "create_bob_bagan" => {
            let input_val = payload.get("input").unwrap_or(&payload);
            match serde_json::from_value::<CreateBobBaganInput>(input_val.clone()) {
                Ok(input) => match db.create_bob_bagan(input).await {
                    Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Payload tidak valid: {}", e) }))).into_response(),
            }
        },
        "broadcast_urgent_call" => {
            match serde_json::from_value::<SubmitUrgentCallInput>(payload.get("input").unwrap_or(&payload).clone()) {
                Ok(input) => {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs()
                        .to_string();

                    let call_payload = serde_json::json!({
                        "type": "urgent_call",
                        "tatami_number": input.tatami_number,
                        "athlete_name": input.athlete_name,
                        "contingent": input.contingent.clone().unwrap_or_else(|| "-".to_string()),
                        "message": input.message,
                        "timestamp": ts,
                    });

                    let _ = state.broadcast_tx.send(ArenaMessage {
                        tatami_pk: input.tatami_number as i64,
                        channel: "marshalling".to_string(),
                        payload: call_payload.clone(),
                    });

                    if let Some(app) = &state.app_handle {
                        let _ = app.emit("marshalling_urgent_call", &call_payload);
                    }

                    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
                },
                Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "status": "error", "message": format!("Invalid payload: {}", e) }))).into_response(),
            }
        },
        unknown => (StatusCode::NOT_FOUND, Json(serde_json::json!({ "status": "error", "message": format!("Unknown command: {}", unknown) }))).into_response(),
    }
}

pub fn find_frontend_build_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("build"),
        PathBuf::from("../build"),
        PathBuf::from("../../build"),
    ];
    for c in &candidates {
        if c.exists() && c.join("index.html").exists() {
            return c.canonicalize().ok().or_else(|| Some(c.clone()));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let exe_candidates = [
                parent.join("build"),
                parent.join("../build"),
                parent.join("../../build"),
            ];
            for c in &exe_candidates {
                if c.exists() && c.join("index.html").exists() {
                    return c.canonicalize().ok().or_else(|| Some(c.clone()));
                }
            }
        }
    }
    None
}

async fn media_file_api(
    Path(file_path): Path<String>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    if let Some(media_dir) = db.get_media_dir() {
        let clean_path = file_path.trim_start_matches('/').trim_start_matches('\\');
        // only files inside the media folder (no "..", no drive or absolute paths)
        if clean_path.split(['/', '\\']).any(|part| part == ".." || part.contains(':')) {
            return (StatusCode::FORBIDDEN, "Forbidden").into_response();
        }
        let full_path = media_dir.join(clean_path);
        let (Ok(canon_media), Ok(canon_full)) = (media_dir.canonicalize(), full_path.canonicalize()) else {
            return (StatusCode::NOT_FOUND, "Media not found").into_response();
        };
        if !canon_full.starts_with(&canon_media) {
            return (StatusCode::FORBIDDEN, "Forbidden").into_response();
        }
        if canon_full.is_file() {
            if let Ok(bytes) = tokio::fs::read(&canon_full).await {
                let lower = clean_path.to_ascii_lowercase();
                let mime = if lower.ends_with(".png") {
                    "image/png"
                } else if lower.ends_with(".webp") {
                    "image/webp"
                } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                    "image/jpeg"
                } else if lower.ends_with(".svg") {
                    "image/svg+xml"
                } else {
                    "application/octet-stream"
                };
                return (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, mime)],
                    bytes,
                ).into_response();
            }
        }
    }
    (StatusCode::NOT_FOUND, "Media not found").into_response()
}

async fn list_wasits_api(
    State(state): State<Arc<AppState>>,
    Path(event_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_wasits(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn save_wasit_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SaveWasitInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.save_wasit(payload).await {
        Ok(id) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("referee_updated", ());
            }
            let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": id }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

#[derive(Deserialize)]
struct WasitIdPayload {
    id: i64,
}

async fn delete_wasit_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<WasitIdPayload>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.delete_wasit(payload.id).await {
        Ok(()) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("referee_updated", ());
            }
            let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn tatami_panel_overview_api(
    State(state): State<Arc<AppState>>,
    Path(tatami_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    let event_id = match db.get_pool() {
        Ok(pool) => sqlx::query_scalar::<_, i64>("SELECT event_id FROM backend_tatami WHERE id = ?")
            .bind(tatami_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(0),
        Err(_) => 0,
    };
    match db.get_tatami_panel_overview(event_id, tatami_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn assign_wasit_tatami_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AssignWasitTatamiInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.assign_wasit_tatami(payload).await {
        Ok(id) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("referee_updated", ());
            }
            let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
            (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": id }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn remove_wasit_tatami_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<WasitIdPayload>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.remove_wasit_tatami(payload.id).await {
        Ok(()) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("referee_updated", ());
            }
            let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

#[derive(Deserialize)]
struct ClearPanelPayload {
    tatami_id: i64,
}

async fn clear_tatami_panel_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ClearPanelPayload>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.clear_tatami_panel(payload.tatami_id).await {
        Ok(()) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("referee_updated", ());
            }
            let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn auto_assign_tatami_panel_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<AutoAssignPanelInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.auto_assign_tatami_panel(payload).await {
        Ok(()) => {
            if let Some(app) = &state.app_handle {
                let _ = app.emit("referee_updated", ());
            }
            let _ = state.broadcast_tx.send(ArenaMessage { tatami_pk: 0, channel: "bracket".into(), payload: serde_json::json!({ "type": "referee_updated" }) });
            (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}


#[derive(serde::Deserialize)]
pub struct ExportHtmlPdfInput {
    pub html_content: String,
    pub filename: Option<String>,
    /// images sent once each (name -> data URL), referred to as `assets/<name>` in the HTML
    #[serde(default)]
    pub assets: std::collections::HashMap<String, String>,
}

fn sanitize_pdf_filename(raw: Option<&str>) -> String {
    let base = raw.unwrap_or("Buku_Hasil_Turnamen.pdf").trim();
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    let mut name = if cleaned.is_empty() {
        "Buku_Hasil_Turnamen.pdf".to_string()
    } else {
        cleaned
    };
    if !name.to_ascii_lowercase().ends_with(".pdf") {
        name.push_str(".pdf");
    }
    name
}

async fn export_html_to_pdf_api(
    axum::Json(payload): axum::Json<ExportHtmlPdfInput>,
) -> impl IntoResponse {
    if payload.html_content.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "html_content wajib diisi").into_response();
    }
    if payload.assets.len() > 2000 {
        return (StatusCode::BAD_REQUEST, "Terlalu banyak aset gambar (maksimal 2000)").into_response();
    }
    let pdf_path = crate::pdf_export::temp_pdf_path();
    match crate::pdf_export::render_html_to_pdf(&payload.html_content, &payload.assets, &pdf_path).await {
        Ok(()) => {
            let pdf_bytes = std::fs::read(&pdf_path).unwrap_or_default();
            let _ = std::fs::remove_file(&pdf_path);
            let fname = sanitize_pdf_filename(payload.filename.as_deref());
            (
                StatusCode::OK,
                [
                    (axum::http::header::CONTENT_TYPE, "application/pdf"),
                    (axum::http::header::CONTENT_DISPOSITION, &format!("attachment; filename=\"{}\"", fname)),
                ],
                pdf_bytes,
            ).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn export_tournament_excel_api(
    State(state): State<Arc<AppState>>,
    Path(event_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_tournament_excel_data(event_id).await {
        Ok(data) => {
            let clean_name: String = data
                .event_name
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect();
            let generated = tokio::task::spawn_blocking(move || {
                crate::excel_exporter::generate_tournament_workbook(&data).map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| format!("Task excel gagal: {}", e))
            .and_then(|r| r);
            match generated {
                Ok(bytes) => {
                    let filename = format!("Rekap_Kejuaraan_{}.xlsx", clean_name);
                    (
                        StatusCode::OK,
                        [
                            (axum::http::header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
                            (axum::http::header::CONTENT_DISPOSITION, &format!("attachment; filename=\"{}\"", filename)),
                        ],
                        bytes,
                    ).into_response()
                },
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to generate excel: {}", e)).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to load tournament data: {}", e)).into_response(),
    }
}

async fn get_marshalling_overview_api(
    State(state): State<Arc<AppState>>,
    Path(event_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_marshalling_overview(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_results_booklet_data_api(
    State(state): State<Arc<AppState>>,
    Path(event_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_results_booklet_data(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn get_bob_candidates_api(
    State(state): State<Arc<AppState>>,
    Path(event_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.get_bob_candidates(event_id).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn create_bob_bagan_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateBobBaganInput>,
) -> impl IntoResponse {
    let db = state.db_snapshot().await;
    match db.create_bob_bagan(payload).await {
        Ok(v) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": v }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

async fn submit_urgent_call_api(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SubmitUrgentCallInput>,
) -> impl IntoResponse {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string();

    let call_payload = serde_json::json!({
        "type": "urgent_call",
        "tatami_number": payload.tatami_number,
        "athlete_name": payload.athlete_name,
        "contingent": payload.contingent.clone().unwrap_or_else(|| "-".to_string()),
        "message": payload.message,
        "timestamp": ts,
    });

    let _ = state.broadcast_tx.send(ArenaMessage {
        tatami_pk: payload.tatami_number as i64,
        channel: "marshalling".to_string(),
        payload: call_payload.clone(),
    });

    if let Some(app) = &state.app_handle {
        let _ = app.emit("marshalling_urgent_call", &call_payload);
    }

    (StatusCode::OK, Json(serde_json::json!({ "status": "success" }))).into_response()
}

/// Same rule as `isKataCategory` in src/lib/refereeSeats.ts: the word KATA in the name.
pub fn is_kata_name(name: Option<&str>) -> bool {
    name.unwrap_or("")
        .to_uppercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == "KATA")
}

pub fn announce_tatami_displaced(
    app: Option<&tauri::AppHandle>,
    bcast: &broadcast::Sender<ArenaMessage>,
    tatami: i64,
    previous_owner_id: &str,
    new_owner_id: &str,
    new_owner_label: &str,
) {
    let payload = serde_json::json!({
        "type": "tatami_displaced",
        "tatami": tatami,
        "previousOwnerId": previous_owner_id,
        "newOwnerId": new_owner_id,
        "newOwnerLabel": new_owner_label,
    });
    if let Some(app) = app {
        let _ = app.emit("tatami_displaced", &payload);
    }
    let _ = bcast.send(ArenaMessage {
        tatami_pk: tatami,
        channel: "admin-control".into(),
        payload,
    });
}

/// A tatami no longer runs a match: every window and LAN device drops its LIVE badge, the
/// cached live state is replaced, and (when stopped from the Tatami channel) the control
/// panel still holding that tatami is told to close.
pub async fn announce_tatami_cleared(
    app: Option<&tauri::AppHandle>,
    bcast: &broadcast::Sender<ArenaMessage>,
    cache: &Arc<tokio::sync::Mutex<std::collections::HashMap<i64, serde_json::Value>>>,
    tatami: i64,
    match_id: Option<i64>,
    stopped: bool,
) {
    let close_payload = serde_json::json!({
        "tatami": tatami,
        "matchId": match_id.unwrap_or(0),
        "isFinished": true,
        "isClosed": true,
        "isTimerRunning": false
    });
    cache.lock().await.insert(tatami, close_payload.clone());
    if stopped {
        crate::tatami_claim::clear(tatami);
    }
    if let Some(app) = app {
        let mut ipc_payload = close_payload.clone();
        if let Some(obj) = ipc_payload.as_object_mut() {
            obj.insert("_from_ws".into(), serde_json::json!(true));
        }
        let _ = app.emit("tatami_live_state", &ipc_payload);
        let _ = app.emit("bracket_updated", serde_json::json!({ "type": "bracket_updated" }));
        if stopped {
            let _ = app.emit("tatami_stopped", serde_json::json!({ "tatami": tatami }));
        }
    }
    let _ = bcast.send(ArenaMessage {
        tatami_pk: 0,
        channel: "bracket".into(),
        payload: serde_json::json!({ "type": "tatami_live_state", "payload": close_payload }),
    });
    let _ = bcast.send(ArenaMessage {
        tatami_pk: 0,
        channel: "bracket".into(),
        payload: serde_json::json!({ "type": "bracket_updated" }),
    });
    if stopped {
        let _ = bcast.send(ArenaMessage {
            tatami_pk: tatami,
            channel: "admin-control".into(),
            payload: serde_json::json!({ "type": "tatami_stopped", "tatami": tatami }),
        });
    }
}

/// The host switched to another SQLite tournament database: drop cached live state and
/// tatami ownership claims from the old database, close any stale control panels/scoreboards,
/// and tell LAN clients to reload brackets, referees, and sync status.
pub async fn announce_database_switched(
    app: Option<&tauri::AppHandle>,
    bcast: &broadcast::Sender<ArenaMessage>,
    cache: &Arc<tokio::sync::Mutex<std::collections::HashMap<i64, serde_json::Value>>>,
) {
    let mut active_tatamis = std::collections::BTreeSet::new();
    {
        let mut guard = cache.lock().await;
        for (tatami, _) in guard.drain() {
            if tatami > 0 {
                active_tatamis.insert(tatami);
            }
        }
    }
    for tatami in crate::tatami_claim::clear_all() {
        if tatami > 0 {
            active_tatamis.insert(tatami);
        }
    }

    for tatami in active_tatamis {
        let close_payload = serde_json::json!({
            "tatami": tatami,
            "matchId": 0,
            "isFinished": true,
            "isClosed": true,
            "isTimerRunning": false,
            "resetCache": true
        });
        if let Some(app) = app {
            let mut ipc_payload = close_payload.clone();
            if let Some(obj) = ipc_payload.as_object_mut() {
                obj.insert("_from_ws".into(), serde_json::json!(true));
            }
            let _ = app.emit("tatami_live_state", &ipc_payload);
            let _ = app.emit("tatami_stopped", serde_json::json!({ "tatami": tatami }));
        }
        let _ = bcast.send(ArenaMessage {
            tatami_pk: 0,
            channel: "bracket".into(),
            payload: serde_json::json!({ "type": "tatami_live_state", "payload": close_payload }),
        });
        let _ = bcast.send(ArenaMessage {
            tatami_pk: tatami,
            channel: "admin-control".into(),
            payload: serde_json::json!({ "type": "tatami_stopped", "tatami": tatami }),
        });
    }

    if let Some(app) = app {
        let _ = app.emit("database_switched", serde_json::json!({ "type": "database_switched" }));
        let _ = app.emit("bracket_updated", serde_json::json!({ "type": "bracket_updated" }));
        let _ = app.emit("sync_queue_changed", ());
    }
    let _ = bcast.send(ArenaMessage {
        tatami_pk: 0,
        channel: "bracket".into(),
        payload: serde_json::json!({ "type": "database_switched" }),
    });
    let _ = bcast.send(ArenaMessage {
        tatami_pk: 0,
        channel: "bracket".into(),
        payload: serde_json::json!({ "type": "bracket_updated" }),
    });
    let _ = bcast.send(ArenaMessage {
        tatami_pk: 0,
        channel: "bracket".into(),
        payload: serde_json::json!({ "type": "referee_updated" }),
    });
}

pub fn build_live_state_from_match(tatami_num: i64, m: &crate::models::EnrichedDetailBagan) -> serde_json::Value {
    build_live_state_from_bout(tatami_num, m, false, 1, 0)
}

fn is_round_robin_name(name: Option<&str>) -> bool {
    name.unwrap_or_default().to_uppercase().replace(['-', '_'], " ").contains("ROUND ROBIN")
}

pub fn build_live_state_from_bout(
    tatami_num: i64,
    m: &crate::models::EnrichedDetailBagan,
    is_team_match: bool,
    active_bout_round: i32,
    total_bouts: usize,
) -> serde_json::Value {
    let is_kata = m.tipe_tanding.as_deref().map(str::trim) == Some("1")
        || m.kata1.is_some()
        || m.kata2.is_some()
        || is_kata_name(m.nama_bagan.as_deref());
    let vr_enabled = m.has_vr && !is_kata;
    let aka_score = m.score1.as_deref().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
    let ao_score = m.score2.as_deref().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
    serde_json::json!({
        "tatami": tatami_num,
        "matchId": m.id,
        "baganId": m.bagan_id,
        "category": m.nama_bagan.as_deref().unwrap_or(""),
        "round": m.round.map(|r| match r {
            // Every round of a round robin is equal: no semifinal or final (same text as getRoundTitle)
            _ if is_round_robin_name(m.nama_bagan.as_deref()) => format!("ROUND ROBIN · BABAK {r}"),
            4 => "PARTAI FINAL".to_string(),
            3 => "SEMIFINAL".to_string(),
            _ => format!("BABAK {r}"),
        }).unwrap_or_default(),
        "matchNumber": m.urutan.unwrap_or(1),
        // Kata by its category, like the frontend's isKataCategory: a kata bout whose kata is
        // not chosen yet is still kata (tablets otherwise show "Partai Ini Adalah Kumite").
        "isKata": is_kata,
        "vrEnabled": vr_enabled,
        "aka": {
            "name": m.atlet1_nama.as_deref().unwrap_or("Sudut Merah"),
            "contingent": m.atlet1_kontingen.as_deref().unwrap_or("-"),
            "kataName": m.kata1.as_deref().unwrap_or(""),
            "totalPoints": aka_score,
            "judgeScores": ["", "", "", "", ""],
            "score": aka_score,
            "senshu": m.senshu.as_deref() == Some("1"),
            "penalties": { "c1": false, "c2": false, "c3": false, "hc": false, "h": false },
            // In live state, vr = true means card used (hangus); DB vr1 = true means card held.
            "vr": vr_enabled && !m.vr1,
            "logo": m.atlet1_logo
        },
        "ao": {
            "name": m.atlet2_nama.as_deref().unwrap_or("Sudut Biru"),
            "contingent": m.atlet2_kontingen.as_deref().unwrap_or("-"),
            "kataName": m.kata2.as_deref().unwrap_or(""),
            "totalPoints": ao_score,
            "judgeScores": ["", "", "", "", ""],
            "score": ao_score,
            "senshu": m.senshu.as_deref() == Some("2"),
            "penalties": { "c1": false, "c2": false, "c3": false, "hc": false, "h": false },
            "vr": vr_enabled && !m.vr2,
            "logo": m.atlet2_logo
        },
        "vrChallenges": { "aka": null, "ao": null },
        "isTeamMatch": is_team_match,
        "activeBoutRound": active_bout_round,
        "totalBouts": total_bouts,
        "winner": m.pemenang.as_deref().unwrap_or(""),
        "isFinished": m.selesai,
        "isClosed": false,
        "isTimerRunning": false
    })
}

async fn tatami_live_state_api(
    Path(tatami_num): Path<i64>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let cached = {
        let cache = state.live_tatami_cache.lock().await;
        cache.get(&tatami_num).cloned()
    };
    if let Some(live) = cached {
        return (StatusCode::OK, Json(serde_json::json!({
            "status": "success",
            "source": "cache",
            "data": live
        }))).into_response();
    }

    // Fallback: Query active match (or active child bout for team kumite) from database
    let db = state.db_snapshot().await;
    match db.get_tatami_live_bout(tatami_num as i32, None).await {
        Ok(Some((m, is_team, bout_round, total_bouts))) => {
            let live = build_live_state_from_bout(tatami_num, &m, is_team, bout_round, total_bouts);
            drop(db);
            let mut cache = state.live_tatami_cache.lock().await;
            cache.insert(tatami_num, live.clone());
            (StatusCode::OK, Json(serde_json::json!({
                "status": "success",
                "source": "database",
                "data": live
            }))).into_response()
        },
        Ok(None) => (StatusCode::OK, Json(serde_json::json!({ "status": "success", "data": null }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "status": "error", "message": e }))).into_response(),
    }
}

/// Tablets must not keep an old copy of the app: pages are always revalidated (a cheap
/// 304 when unchanged), while the hashed `/_app/immutable/` files never change and can
/// be cached for good. API, WebSocket and media responses are left as they are.
async fn static_cache_headers(req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    let path = req.uri().path().to_string();
    let mut res = next.run(req).await;
    if path.starts_with("/api/") || path.starts_with("/ws/") || path.starts_with("/media/") {
        return res;
    }
    let is_html = res
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.to_ascii_lowercase().starts_with("text/html"))
        .unwrap_or(false);
    let value = if path.starts_with("/_app/immutable/") && res.status().is_success() && !is_html {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    res.headers_mut()
        .entry(axum::http::header::CACHE_CONTROL)
        .or_insert(axum::http::HeaderValue::from_static(value));
    res
}

fn extract_pin_query(query: Option<&str>) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "pin" {
                return Some(v.to_string());
            }
        }
    }
    None
}

async fn venue_pin_middleware(req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    let Some(expected) = get_venue_pin() else {
        return next.run(req).await;
    };
    let path = req.uri().path();
    let is_protected = (path.starts_with("/api/") || path.starts_with("/ws/"))
        && path != "/api/health"
        && path != "/api/network-info";
    if !is_protected {
        return next.run(req).await;
    }
    let header_pin = req
        .headers()
        .get("x-venue-pin")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let query_pin = extract_pin_query(req.uri().query());
    let provided = header_pin.or(query_pin).unwrap_or_default();
    let matches = provided.len() == expected.len()
        && provided
            .as_bytes()
            .iter()
            .zip(expected.as_bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0;
    if !matches {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "status": "error",
                "code": "venue_pin_required",
                "message": "PIN Venue diperlukan atau tidak sesuai."
            })),
        )
            .into_response();
    }
    next.run(req).await
}

pub fn create_router(state: Arc<AppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            is_allowed_lan_origin(origin.to_str().unwrap_or(""))
        }))
        .allow_methods(Any)
        .allow_headers(Any);

    let mut router = Router::new()
        .route("/api/health", get(health_check))
        .route("/api/network-info", get(network_info_handler))
        .route("/api/network/ip-availability", get(ip_availability_api))
        // Event routes
        .route("/api/events", get(list_events_api))
        .route("/api/events/create", post(create_event_api))
        .route("/api/events/create-demo", post(create_demo_event_api))
        // Tatami routes
        .route("/api/tatamis/:event_id", get(list_tatamis_api))
        .route("/api/tatami/:tatami_number/current-match", get(tatami_current_match_api))
        .route("/api/tatami/:tatami_number/live-state", get(tatami_live_state_api))
        .route("/api/tatami/:tatami_number/matches", get(tatami_matches_api))
        .route("/api/tatami/create", post(create_tatami_api))
        .route("/api/tatami/update-number", post(update_tatami_number_api))
        .route("/api/tatami/delete", post(delete_tatami_api))
        // Bagan routes
        .route("/api/bagans/:event_id", get(list_bagans_api))
        .route("/api/bagan/:bagan_id", get(get_bagan_api))
        .route("/api/bagan-podium/:bagan_id", get(get_bagan_podium_api))
        .route("/api/bagan/repechage-info/:bagan_id", get(get_repechage_info_api))
        .route("/api/bagan/generate-repechage", post(generate_repechage_api))
        .route("/api/bagan/round-robin/:bagan_id", get(get_round_robin_data_api))
        .route("/api/bagan/create-round-robin", post(create_round_robin_bagan_api))
        .route("/api/detail-bagan/:bagan_id", get(detail_bagan_api))
        .route("/api/bagan/update-details", post(update_bagan_details_api))
        .route("/api/bagan/execute-drawing", post(execute_drawing_bagan_api))
        .route("/api/bagan/delete-category", post(delete_category_bagans_api))
        .route("/api/bagan/delete-all", post(delete_all_bagans_api))
        .route("/api/bagan/delete-all-festival", post(delete_all_festival_bagans_api))
        // Athlete routes
        .route("/api/athletes/:event_id", get(list_athletes_api))
        .route("/api/enriched-athletes/:event_id", get(list_enriched_athletes_api))
        .route("/api/athletes/create", post(create_athlete_api))
        .route("/api/athletes/update", post(update_athlete_api))
        .route("/api/athletes/delete", post(delete_athlete_api))
        .route("/api/athletes/delete-batch", post(delete_athletes_batch_api))
        .route("/api/athletes/toggle-priority", post(toggle_athlete_priority_api))
        .route("/api/athletes/delete-all", post(delete_all_athletes_api))
        // Category routes
        .route("/api/categories/:event_id", get(list_categories_api))
        .route("/api/enriched-categories/:event_id", get(list_enriched_categories_api))
        .route("/api/category-athletes/:category_id", get(list_category_athletes_api))
        .route("/api/category/:nomor_tanding_id/kata-history", get(category_kata_history_api))
        .route("/api/drawing-eligible-categories/:event_id", get(drawing_eligible_categories_api))
        .route("/api/festival/drawing-eligible-categories/:event_id", get(drawing_eligible_festival_categories_api))
        .route("/api/festival/execute-drawing", post(execute_drawing_festival_bagan_api))
        .route("/api/categories/create", post(create_category_api))
        .route("/api/categories/update", post(update_category_api))
        .route("/api/categories/toggle-vr", post(toggle_category_vr_api))
        .route("/api/categories/delete", post(delete_category_api))
        // Contingent & Perguruan routes
        .route("/api/contingents/:event_id", get(list_contingents_api))
        .route("/api/enriched-contingents/:event_id", get(list_enriched_contingents_api))
        .route("/api/contingents/create", post(create_contingent_api))
        .route("/api/contingents/update", post(update_contingent_api))
        .route("/api/contingents/delete", post(delete_contingent_api))
        .route("/api/contingents/upload-logo", post(save_contingent_logo_api))
        .route("/api/enriched-perguruans/:event_id", get(list_enriched_perguruans_api))
        .route("/api/perguruans/create", post(create_perguruan_api))
        .route("/api/perguruans/update", post(update_perguruan_api))
        .route("/api/perguruans/delete", post(delete_perguruan_api))

        .route("/api/perguruans/:event_id", get(list_perguruans_api))
        .route("/api/athletes-for-bagan/:bagan_id", get(athletes_for_bagan_api))
        // Match results
        .route("/api/match/save-result", post(save_match_result_api))
        .route("/api/match/save-kata", post(save_match_kata_api))
        .route("/api/tatami/submit-judge-score", post(submit_judge_score_api))
        // Standings & Reports
        .route("/api/summary-juara/:event_id", get(summary_juara_api))
        .route("/api/summary-bagan/:event_id", get(summary_bagan_api))
        .route("/api/tatami-booklet/:event_id/:day_id/:tatami_id", get(tatami_booklet_api))
        .route("/api/kop-surat/:event_id", get(get_kop_surat_api))
        .route("/api/kop-surat/save", post(save_kop_surat_api))
        // Timetable routes
        .route("/api/timetable/:event_id", get(get_timetable_api))
        .route("/api/timetable/save", post(save_timetable_api))
        .route("/api/timetable/add-day", post(add_timetable_day_api))
        .route("/api/timetable/delete-day", post(delete_timetable_day_api))
        .route("/api/timetable/reset", post(reset_timetable_api))
        // Festival routes
        .route("/api/festival/:event_id", get(get_festival_roster_api))
        .route("/api/festival-booklet/:event_id", get(get_festival_booklet_api))
        .route("/api/festival/save-state", post(save_festival_roster_api))
        .route("/api/festival/auto-pair", post(auto_pair_festival_api))
        .route("/api/festival/mix-categories", post(mix_festival_categories_api))
        // Video Review (VR) routes
        .route("/api/vr/challenge", post(submit_vr_challenge_api))
        .route("/api/vr/resolve", post(resolve_vr_challenge_api))
        // Wasit / Referee & Panel routes
        .route("/api/wasits/:event_id", get(list_wasits_api))
        .route("/api/wasit/save", post(save_wasit_api))
        .route("/api/wasit/delete", post(delete_wasit_api))
        .route("/api/tatami-panel/:tatami_id", get(tatami_panel_overview_api))
        .route("/api/tatami-panel/assign", post(assign_wasit_tatami_api))
        .route("/api/tatami-panel/remove", post(remove_wasit_tatami_api))
        .route("/api/tatami-panel/clear", post(clear_tatami_panel_api))
        .route("/api/tatami-panel/auto-assign", post(auto_assign_tatami_panel_api))
        // Official Multi-Sheet Excel Exporter
        .route("/api/export-excel/:event_id", get(export_tournament_excel_api))
        // A full results booklet with its cover and embedded fonts/logos is several MB;
        // the default 2 MB body limit made export from LAN devices fail.
        .route(
            "/api/export/html-to-pdf",
            post(export_html_to_pdf_api).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        // Athlete Marshalling & Call Room
        .route("/api/marshalling/:event_id", get(get_marshalling_overview_api))
        .route("/api/marshalling/urgent-call", post(submit_urgent_call_api))
        // Official Results Booklet & Minutes of Meeting (Berita Acara)
        .route("/api/results-booklet/:event_id", get(get_results_booklet_data_api))
        // Best of Best (BOB) Division Generator
        .route("/api/bob/candidates/:event_id", get(get_bob_candidates_api))
        .route("/api/bob/create", post(create_bob_bagan_api))
        // Universal RPC Dispatcher
        .route(
            "/api/command/:cmd",
            post(dispatch_command_api).layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        // Static and WebSocket
        .route("/media/*file_path", get(media_file_api))
        .route("/ws/:channel/:tatami_pk", get(ws_handler));

    if let Some(build_dir) = find_frontend_build_dir() {
        let index_file = build_dir.join("index.html");
        info!("Serving venue mobile web frontend from {:?}", build_dir);
        let serve_dir = ServeDir::new(&build_dir).fallback(ServeFile::new(index_file));
        router = router.fallback_service(serve_dir);
    } else if let Some(app) = state.app_handle.clone() {
        // No `build` folder next to the exe (portable copy): serve the frontend Tauri
        // embedded at build time (`frontendDist`), so phones and tablets still get the
        // web app. The resolver falls back to index.html for client-side routes.
        info!("Frontend build directory not found, serving the embedded frontend");
        router = router.fallback(move |uri: axum::http::Uri| {
            let app = app.clone();
            async move {
                match app.asset_resolver().get(uri.path().to_string()) {
                    Some(asset) => (
                        [(axum::http::header::CONTENT_TYPE, asset.mime_type)],
                        asset.bytes,
                    )
                        .into_response(),
                    None => (StatusCode::NOT_FOUND, "Not found").into_response(),
                }
            }
        });
    } else {
        info!("Frontend build directory not found, serving API only");
    }

    router
        .layer(axum::middleware::from_fn(venue_pin_middleware))
        .layer(axum::middleware::from_fn(static_cache_headers))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Starts the embedded Axum server strictly on port 8000.
/// If port 8000 is occupied, halts and returns Err describing the port conflict.
pub async fn start_server(state: Arc<AppState>) -> Result<SocketAddr, String> {
    // Hold the lock for the whole start so two concurrent starts cannot both bind.
    let mut running = RUNNING_SERVER.lock().await;
    if let Some(existing) = running.as_ref() {
        if !existing.handle.is_finished() {
            return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)), DEFAULT_PORT));
        }
    }

    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)), DEFAULT_PORT);

    let listener = match TcpListener::bind(bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            let err_msg = format!(
                "Room tidak dapat dimulai — Port {} sedang digunakan oleh aplikasi lain ({})",
                DEFAULT_PORT, e
            );
            error!("{}", err_msg);
            return Err(err_msg);
        }
    };

    let local_addr = listener
        .local_addr()
        .unwrap_or(SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), DEFAULT_PORT));

    info!(
        "Ambrilindo Karate System server bound successfully on http://0.0.0.0:{}",
        DEFAULT_PORT
    );

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();

    let app = create_router(state);
    let handle = tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = rx.await;
            info!("Arena Axum server received graceful shutdown signal");
        });
        if let Err(e) = server.await {
            error!("Server error: {}", e);
        }
    });

    *running = Some(RunningServer { shutdown_tx: tx, handle });
    Ok(local_addr)
}
