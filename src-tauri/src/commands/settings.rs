use crate::AppState;
use crate::infrastructure::repository::settings_repo::Settings;

#[tauri::command]
pub fn get_settings(state: tauri::State<AppState>) -> Result<Settings, String> {
    state.settings_repo.get_settings()
}

#[tauri::command]
pub fn set_setting(state: tauri::State<AppState>, key: String, value: String) -> Result<(), String> {
    state.settings_repo.set_setting(&key, &value)?;
    if key == "clipboard_monitoring" {
        crate::services::clipboard_listener::set_listener_paused(value != "true");
    }
    Ok(())
}
