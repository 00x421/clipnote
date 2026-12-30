// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AppState;
use crate::infrastructure::repository::settings_repo::Settings;

#[tauri::command]
pub fn get_settings(app: tauri::AppHandle, state: tauri::State<AppState>) -> Result<Settings, String> {
    use tauri_plugin_autostart::ManagerExt;
    let mut settings = state.settings_repo.get_settings()?;
    if !cfg!(debug_assertions) {
        settings.autostart = app.autolaunch().is_enabled().unwrap_or_else(|err| {
            log::warn!("Cannot read OS autostart state: {err}");
            settings.autostart
        });
    }
    Ok(settings)
}

#[tauri::command]
pub fn set_setting(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    // Applied before the write, so the database never claims something the OS does
    // not have. A failure surfaces as a toast and the switch stays where it was.
    if key == "autostart" {
        crate::services::autostart::apply(&app, value == "true")?;
    }

    state.settings_repo.set_setting(&key, &value)?;
    if key == "clipboard_monitoring" {
        crate::services::clipboard_listener::set_listener_paused(value != "true");
    }
    if key == "custom_sensitive_patterns" {
        crate::global_state::set_custom_sensitive_patterns(&value);
    }
    if key == "privacy_categories" {
        crate::global_state::set_privacy_categories(&value);
    }
    if key == "excluded_apps" {
        crate::global_state::set_excluded_apps(&value);
    }
    Ok(())
}

/// Returns the list of valid privacy category IDs the backend can detect.
/// Frontend uses this to render the chip selector, so adding a new category
/// is a single-source-of-truth change in `sensitive_detector.rs`.
#[tauri::command]
pub fn get_privacy_category_ids() -> Vec<String> {
    crate::services::sensitive_detector::PRIVACY_CATEGORY_IDS
        .iter()
        .map(|s| s.to_string())
        .collect()
}
