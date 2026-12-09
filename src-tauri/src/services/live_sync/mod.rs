//! Client side of the live sync.
//!
//! See `docs/live-sync.md`. Three pieces:
//!
//! * `outbox` — reads what the local triggers queued, turns it into commands,
//!   and removes exactly the rows it sent.
//! * `apply` — writes a batch of remote changes into the local database inside
//!   one transaction, with the outbox triggers muted so remote data is never
//!   echoed back.
//! * `session` — the socket loop: hello, resume, push, apply, reconnect.
//!
//! This file owns the lifecycle and the settings-facing helpers.

pub mod apply;
pub mod outbox;
pub mod session;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use clipnote_sync_protocol::{ClientMessage, DeviceInfo, PROTOCOL_VERSION, WS_PATH};
use log::{info, warn};
use serde::{Deserialize, Serialize};

use crate::infrastructure::repository::settings_repo::SettingsRepo;
use crate::AppState;

/// Server URL. Not secret, but kept out of the synced settings for the same
/// reason the key is: "where this device syncs" is a property of this device.
pub const KEY_URL: &str = "db.live_sync_url";
/// The access key, DPAPI-ciphered. It never travels through the frontend, never
/// syncs, and is unreadable if a backup is restored on another machine.
pub const KEY_SECRET: &str = "db.live_sync_key";
/// Mirrors the enabled flag so the database triggers know whether to queue
/// local changes at all. Read by `sync_outbox_*` in `migrations.rs`.
pub const KEY_ENABLED: &str = "db.live_sync_enabled";

static RUNNING: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LiveSyncStatus {
    /// The loop is up (whether or not it is currently connected).
    pub enabled: bool,
    /// A URL and a key are stored.
    pub configured: bool,
    pub url: String,
    /// `unconfigured`, `connecting`, `connected`, `retrying`, `idle`.
    pub state: String,
    pub last_sync_ts: i64,
    /// Changes waiting to be sent.
    pub pending: i64,
    pub server_id: String,
    /// Last `seq` applied locally.
    pub cursor: Option<u64>,
    pub other_devices: Vec<OtherDevice>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtherDevice {
    pub name: String,
    pub online: bool,
    pub last_seen_at: i64,
}

/// Everything the loop needs, snapshotted from settings when it starts.
#[derive(Clone)]
pub struct LiveConfig {
    pub url: String,
    pub key: String,
    pub device: DeviceInfo,
}

impl LiveConfig {
    /// The WebSocket endpoint. Accepts the URL with or without a scheme and
    /// with or without the path, so `sync.example.com`, `https://sync.example.com`
    /// and `wss://sync.example.com/v1/sync` all mean the same thing.
    pub fn ws_url(&self) -> Result<String, String> {
        let raw = self.url.trim().trim_end_matches('/');
        if raw.is_empty() {
            return Err("同步服务器地址为空".into());
        }
        let with_scheme = if raw.contains("://") {
            raw.to_string()
        } else {
            format!("https://{raw}")
        };
        let mut url = url::Url::parse(&with_scheme).map_err(|e| format!("地址无效: {e}"))?;
        let is_secure = match url.scheme() {
            "https" | "wss" => true,
            "http" | "ws" => false,
            other => return Err(format!("不支持的协议: {other}")),
        };
        if url.set_scheme(if is_secure { "wss" } else { "ws" }).is_err() {
            return Err("地址无法转换为 WebSocket".into());
        }
        let base_path = url.path().trim_end_matches('/').to_string();
        url.set_path(&format!("{base_path}{WS_PATH}"));
        Ok(url.to_string())
    }

    /// HTTP origin for blob transfer.
    pub fn http_base(&self) -> Result<String, String> {
        let url = url::Url::parse(&self.ws_url()?).map_err(|e| e.to_string())?;
        let host = url.host_str().ok_or("地址缺少主机名")?;
        let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
        let scheme = if url.scheme() == "wss" { "https" } else { "http" };
        Ok(format!("{scheme}://{host}{port}"))
    }
}

// ── Settings ────────────────────────────────────────────────────────────────

/// Read a stored secret, decrypting it if DPAPI produced it.
fn stored_secret(repo: &SettingsRepo, key: &str) -> Option<String> {
    let raw = repo.get(key).ok().flatten()?;
    let plain = crate::infrastructure::encryption::maybe_decrypt(&raw);
    if plain.is_empty() {
        None
    } else {
        Some(plain)
    }
}

/// Store the access key, ciphered. Same trade-off as every other sensitive
/// field: plaintext only if DPAPI itself fails.
pub fn store_secret(repo: &SettingsRepo, key: &str, value: &str) -> Result<(), String> {
    let stored = crate::infrastructure::encryption::encrypt_value(value)
        .unwrap_or_else(|| value.to_string());
    repo.set_internal(key, &stored)
}

pub fn stored_key(repo: &SettingsRepo) -> Option<String> {
    stored_secret(repo, KEY_SECRET)
}

pub fn stored_url(repo: &SettingsRepo) -> String {
    repo.get(KEY_URL).ok().flatten().unwrap_or_default()
}

pub fn enabled_flag(repo: &SettingsRepo) -> bool {
    repo.get(KEY_ENABLED)
        .ok()
        .flatten()
        .map(|v| v == "true")
        .unwrap_or(false)
}

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".into())
}

/// The device id from `sync_device`, generating one on first use. The WebDAV
/// sync uses the same row, so switching modes keeps the identity.
fn device_identity(state: &AppState) -> Result<String, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let existing: String = conn
        .query_row("SELECT device_id FROM sync_device WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap_or_default();
    if !existing.is_empty() {
        return Ok(existing);
    }
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "UPDATE sync_device SET device_id = ?, device_name = ?, created_at = ? WHERE id = 1",
        rusqlite::params![id, hostname(), chrono::Utc::now().timestamp_millis()],
    )
    .map_err(|e| e.to_string())?;
    Ok(id)
}

/// The configuration for a connection, or an explanation of what is missing.
pub fn live_config(state: &AppState) -> Result<LiveConfig, String> {
    let url = stored_url(&state.settings_repo);
    if url.trim().is_empty() {
        return Err("尚未设置同步服务器地址".into());
    }
    let key = stored_key(&state.settings_repo).ok_or("尚未设置访问密钥")?;
    let settings = state.settings_repo.get_settings()?;
    let device_name = if settings.cloud_sync_device_name.is_empty() {
        hostname()
    } else {
        settings.cloud_sync_device_name.clone()
    };
    Ok(LiveConfig {
        url,
        key,
        device: DeviceInfo {
            id: device_identity(state)?,
            name: device_name,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        },
    })
}

// ── Lifecycle ───────────────────────────────────────────────────────────────

/// Start (or restart) the loop. Every call retires the previous generation, so
/// clicking "connect" twice cannot leave two connections fighting.
pub fn start(app: tauri::AppHandle) {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if RUNNING.swap(true, Ordering::SeqCst) {
        info!("[live-sync] restarting, generation {generation}");
    }
    std::thread::Builder::new()
        .name("clipnote-live-sync".into())
        .spawn(move || {
            runtime().block_on(async move {
                match session::run_until_stopped(generation, app).await {
                    Ok(()) => info!("[live-sync] loop stopped"),
                    Err(e) => warn!("[live-sync] loop ended: {e}"),
                }
            })
        })
        .ok();
}

/// Retire the loop. The task notices the generation change and exits.
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    RUNNING.store(false, Ordering::SeqCst);
}

pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

pub(crate) fn still_current(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == generation
}

pub(crate) fn protocol_version() -> u32 {
    PROTOCOL_VERSION
}

/// Write one client message as a JSON text frame.
pub(crate) async fn send_message<S>(sink: &mut S, message: &ClientMessage) -> Result<(), String>
where
    S: futures_util::Sink<tokio_tungstenite::tungstenite::Message> + Unpin,
    S::Error: std::fmt::Display,
{
    use futures_util::SinkExt;
    let text = clipnote_sync_protocol::to_json(message).map_err(|e| e.to_string())?;
    sink.send(tokio_tungstenite::tungstenite::Message::Text(text.into()))
        .await
        .map_err(|e| format!("发送失败: {e}"))
}

/// The dedicated runtime the loop and the settings-screen round trips run on.
/// Keeping it off Tauri's runtime means a reconnect backoff can never delay a
/// command handler.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("clipnote-live-sync-rt")
            .build()
            .expect("live sync runtime")
    })
}

pub(crate) fn build_request(
    url: &str,
    key: &str,
) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, String> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = url
        .into_client_request()
        .map_err(|e| format!("连接地址无效: {e}"))?;
    request.headers_mut().insert(
        "authorization",
        format!("Bearer {key}")
            .parse()
            .map_err(|_| "访问密钥无法编码".to_string())?,
    );
    Ok(request)
}

pub(crate) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())
}

pub(crate) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ── Status ──────────────────────────────────────────────────────────────────

/// Most recent failure, so the settings screen can explain a silent stop.
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn record_error(message: impl Into<String>) {
    let message = message.into();
    if let Ok(mut slot) = LAST_ERROR.lock() {
        *slot = Some(message);
    }
}

/// Forget the last failure, called once a handshake succeeds.
pub(crate) fn clear_error() {
    if let Ok(mut slot) = LAST_ERROR.lock() {
        *slot = None;
    }
}

/// Read the current state for the settings screen. Does no network I/O.
pub fn status(state: &AppState) -> LiveSyncStatus {
    let url = stored_url(&state.settings_repo);
    let configured = !url.trim().is_empty() && stored_key(&state.settings_repo).is_some();
    let (pending, last_sync, server_id, cursor) = session::read_progress(state);
    let error = LAST_ERROR.lock().ok().and_then(|slot| slot.clone());
    LiveSyncStatus {
        enabled: is_running(),
        configured,
        url,
        state: if !configured {
            "unconfigured".into()
        } else if is_running() {
            session::current_state()
        } else {
            "idle".into()
        },
        last_sync_ts: last_sync,
        pending,
        server_id,
        cursor,
        other_devices: session::known_devices(),
        error,
    }
}

/// One-shot handshake used by the settings screen. A wrong key or address is
/// reported here instead of silently leaving the app running but never syncing.
pub async fn test_connection(url: &str, key: &str) -> Result<String, String> {
    use futures_util::{SinkExt, StreamExt};
    let config = LiveConfig {
        url: url.to_string(),
        key: key.to_string(),
        device: DeviceInfo {
            id: "connection-test".into(),
            name: "connection-test".into(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
        },
    };
    let request = build_request(&config.ws_url()?, key)?;
    let (mut socket, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|e| format!("连接失败: {e}"))?;
    let hello = clipnote_sync_protocol::ClientMessage::Hello {
        v: protocol_version(),
        device: config.device.clone(),
        cursor: None,
        // This connection only proves the address and the key. Without the flag the
        // server records it as a device (it would appear in every device list for
        // good) and registers it with the hub, superseding the real connection this
        // machine already has.
        probe: true,
    };
    let text = clipnote_sync_protocol::to_json(&hello).map_err(|e| e.to_string())?;
    socket
        .send(tokio_tungstenite::tungstenite::Message::Text(text.into()))
        .await
        .map_err(|e| format!("发送握手失败: {e}"))?;
    let reply = tokio::time::timeout(Duration::from_secs(15), socket.next())
        .await
        .map_err(|_| "服务器没有回应".to_string())?
        .ok_or("服务器关闭了连接")?
        .map_err(|e| format!("读取回应失败: {e}"))?;
    let text = reply.into_text().map_err(|e| e.to_string())?;
    let _ = socket.close(None).await;
    match clipnote_sync_protocol::from_json::<clipnote_sync_protocol::ServerMessage>(&text)
        .map_err(|e| format!("回应无法解析: {e}"))?
    {
        clipnote_sync_protocol::ServerMessage::Welcome {
            server_version, ..
        } => Ok(server_version),
        clipnote_sync_protocol::ServerMessage::Error { code, message, .. } => {
            Err(format!("服务器拒绝: {code:?} {message}"))
        }
        other => Err(format!("意外的回应: {other:?}")),
    }
}
