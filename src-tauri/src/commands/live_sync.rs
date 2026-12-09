//! Settings-screen commands for the live sync.
//!
//! The access key is never sent to the frontend: only whether one is stored.
//! `connect` is the only place that writes it, and it writes it through
//! `live_sync::store_secret` so it lands DPAPI-ciphered.

use log::{info, warn};
use serde::Serialize;

use crate::services::live_sync::{self, LiveSyncStatus};
use crate::AppState;

/// What the settings screen is allowed to know about the stored key.
#[derive(Debug, Clone, Serialize)]
pub struct LiveSyncConfig {
    pub url: String,
    /// The key itself is deliberately absent; this is all the UI needs.
    pub has_key: bool,
    pub enabled: bool,
}

#[tauri::command]
pub fn live_sync_get_config(state: tauri::State<'_, AppState>) -> Result<LiveSyncConfig, String> {
    Ok(LiveSyncConfig {
        url: live_sync::stored_url(&state.settings_repo),
        has_key: live_sync::stored_key(&state.settings_repo).is_some(),
        enabled: live_sync::enabled_flag(&state.settings_repo),
    })
}

#[tauri::command]
pub fn live_sync_get_status(state: tauri::State<'_, AppState>) -> Result<LiveSyncStatus, String> {
    Ok(live_sync::status(&state))
}

/// Store the address and key, check them, and only then start the loop.
///
/// Refusing to start on a failed test is deliberate: an app that silently never
/// syncs is worse than an app that says the key is wrong.
#[tauri::command(async)]
pub async fn live_sync_connect(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    url: String,
    key: Option<String>,
) -> Result<String, String> {
    let url = url.trim().to_string();
    if url.is_empty() {
        return Err("请填写同步服务器地址".into());
    }

    // An empty key means "keep the stored one", so the field can be left blank
    // when only the address changed.
    let key = match key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        Some(key) => key,
        None => live_sync::stored_key(&state.settings_repo)
            .ok_or_else(|| "请填写访问密钥".to_string())?,
    };

    let version = live_sync::test_connection(&url, &key).await?;

    state
        .settings_repo
        .set_internal(live_sync::KEY_URL, &url)?;
    live_sync::store_secret(&state.settings_repo, live_sync::KEY_SECRET, &key)?;
    state
        .settings_repo
        .set_internal(live_sync::KEY_ENABLED, "true")?;

    if crate::services::cloud_sync::is_sync_running() {
        // The two transports write the same rows, so running both would mean
        // every entry travels twice and the cursors disagree. Live sync wins
        // because it is the one the user just configured.
        warn!("[live-sync] stopping the WebDAV loop: the two transports cannot run together");
        crate::services::cloud_sync::stop_sync_loop();
    }

    live_sync::start(app);
    info!("[live-sync] enabled against {url} (server {version})");
    Ok(version)
}

#[tauri::command]
pub fn live_sync_disconnect(state: tauri::State<'_, AppState>) -> Result<(), String> {
    live_sync::stop();
    state
        .settings_repo
        .set_internal(live_sync::KEY_ENABLED, "false")?;
    Ok(())
}

/// Forget the address and the key entirely. The queued rows and the cursor stay:
/// reconnecting to the same server resumes where it left off.
#[tauri::command]
pub fn live_sync_forget(state: tauri::State<'_, AppState>) -> Result<(), String> {
    live_sync::stop();
    state
        .settings_repo
        .set_internal(live_sync::KEY_ENABLED, "false")?;
    state.settings_repo.set_internal(live_sync::KEY_URL, "")?;
    state.settings_repo.set_internal(live_sync::KEY_SECRET, "")?;
    Ok(())
}

/// Check an address and key without storing either.
///
/// A blank key means "use the stored one": the settings screen shows an empty
/// password field once a key is saved ("已保存，留空则继续使用"), and `connect`
/// already reads it that way. Requiring a retype here made the test button fail on
/// a connection that was demonstrably working.
#[tauri::command(async)]
pub async fn live_sync_test_connection(
    state: tauri::State<'_, AppState>,
    url: String,
    key: Option<String>,
) -> Result<String, String> {
    let url = match url.trim() {
        "" => live_sync::stored_url(&state.settings_repo),
        typed => typed.to_string(),
    };
    if url.trim().is_empty() {
        return Err("请填写同步服务器地址".into());
    }
    let key = match key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        Some(typed) => typed,
        None => live_sync::stored_key(&state.settings_repo)
            .ok_or_else(|| "请填写访问密钥".to_string())?,
    };
    live_sync::test_connection(url.trim(), &key).await
}
