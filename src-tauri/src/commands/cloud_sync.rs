// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AppState;
use crate::services::cloud_sync;

#[tauri::command]
pub fn cloud_sync_get_status(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    let status = cloud_sync::get_status(&state)?;
    Ok(serde_json::to_value(status).map_err(|e| e.to_string())?)
}

// Blocking network I/O — must not run on the main thread or the UI freezes.
#[tauri::command(async)]
pub fn cloud_sync_test_connection(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let settings = state.settings_repo.get_settings()?;
    if settings.webdav_url.is_empty() {
        return Err("请填写服务器地址".to_string());
    }
    let info = crate::services::webdav::WebDavInfo {
        url: settings.webdav_url.clone(),
        username: settings.webdav_username.clone(),
        password: settings.webdav_password.clone(),
    };
    crate::services::webdav::test_connection(&info)
}

// Runs a blocking WebDAV connection test before enabling — offload from main thread.
#[tauri::command(async)]
pub fn cloud_sync_enable(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    if crate::services::live_sync::enabled_flag(&state.settings_repo) {
        return Err("自建服务器实时同步已启用。坚果云备份可单独使用，无需开启增量同步。".into());
    }
    let settings = state.settings_repo.get_settings()?;
    if settings.webdav_url.is_empty() {
        return Err("请先配置 WebDAV 地址".to_string());
    }

    // Test connection first
    let info = crate::services::webdav::WebDavInfo {
        url: settings.webdav_url.clone(),
        username: settings.webdav_username.clone(),
        password: settings.webdav_password.clone(),
    };
    crate::services::webdav::test_connection(&info)?;

    // Save enabled state
    state.settings_repo.set_setting("cloud_sync_enabled", "true")?;

    // Start sync loop
    cloud_sync::start_sync_loop(app);

    Ok(())
}

#[tauri::command]
pub fn cloud_sync_disable(state: tauri::State<'_, AppState>) -> Result<(), String> {
    cloud_sync::stop_sync_loop();
    state.settings_repo.set_setting("cloud_sync_enabled", "false")?;
    Ok(())
}

#[tauri::command]
pub fn cloud_sync_trigger_now(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    if !cloud_sync::is_sync_running() {
        let settings = state.settings_repo.get_settings()?;
        if !settings.cloud_sync_enabled || settings.webdav_url.is_empty() {
            return Err("云同步未启用".to_string());
        }
        cloud_sync::start_sync_loop(app);
    }
    cloud_sync::request_sync();
    Ok(())
}
