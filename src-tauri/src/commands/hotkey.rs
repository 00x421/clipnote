// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

static WINDOW_SHORTCUT: Mutex<Option<Shortcut>> = Mutex::new(None);

fn normalize_hotkey(s: &str) -> String {
    s.replace("Win", "Super")
        .replace("win", "Super")
}

pub fn init_hotkey(app_handle: &AppHandle) {
    if let Some(state) = app_handle.try_state::<crate::AppState>() {
        if let Ok(settings) = state.settings_repo.get_settings() {
            let hotkey = settings.hotkey.trim().to_string();
            if !hotkey.is_empty() {
                if let Err(e) = do_register(app_handle, &hotkey) {
                    log::warn!("Failed to register saved hotkey '{}': {}", hotkey, e);
                }
            }
        }
    }
}

fn do_register(app_handle: &AppHandle, hotkey: &str) -> Result<(), String> {
    let normalized = normalize_hotkey(hotkey);
    let shortcut: Shortcut = normalized.parse().map_err(|e| format!("快捷键格式无效: {}", e))?;

    // Unregister previous
    {
        let mut guard = WINDOW_SHORTCUT.lock().map_err(|e| e.to_string())?;
        if let Some(ref prev) = *guard {
            let _ = app_handle.global_shortcut().unregister(prev.clone());
        }
        *guard = Some(shortcut.clone());
    }

    app_handle
        .global_shortcut()
        .register(shortcut)
        .map_err(|e| format!("注册失败: {:?}", e))?;

    log::info!("Registered window hotkey: {}", hotkey);
    Ok(())
}

pub fn check_window_shortcut(shortcut: &Shortcut, app: &AppHandle) -> bool {
    let guard = WINDOW_SHORTCUT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref ws) = *guard {
        if shortcut == ws {
            // Toggle main window
            if let Some(window) = app.get_webview_window("main") {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.close();
                } else {
                    // Same entry point as the tray. Showing the collapsed panel
                    // would leave an invisible, always-on-top strip that still
                    // hit-tests, so clicks aimed at the desktop underneath went
                    // nowhere until the hotkey was pressed again.
                    crate::commands::snap::reveal_main_window(app);
                }
            }
            return true;
        }
    }
    false
}

#[tauri::command]
pub fn register_hotkey(app_handle: AppHandle, hotkey: String) -> Result<(), String> {
    if hotkey.trim().is_empty() {
        // Clear hotkey
        let mut guard = WINDOW_SHORTCUT.lock().map_err(|e| e.to_string())?;
        if let Some(ref prev) = *guard {
            let _ = app_handle.global_shortcut().unregister(prev.clone());
        }
        *guard = None;
        return Ok(());
    }
    do_register(&app_handle, &hotkey)
}

#[tauri::command]
pub fn test_hotkey_available(app_handle: AppHandle, hotkey: String) -> Result<bool, String> {
    if hotkey.trim().is_empty() {
        return Ok(true);
    }

    // Check internal conflict with snap hotkey (ctrl+backquote)
    let normalized = normalize_hotkey(&hotkey);
    let lower = normalized.to_lowercase();
    if lower.contains("ctrl") && (lower.contains("backquote") || lower.contains("`")) {
        return Err("与靠贴模式快捷键 Ctrl+` 冲突".to_string());
    }

    let shortcut: Shortcut = normalized
        .parse()
        .map_err(|_| "快捷键格式无效".to_string())?;

    // Check if it's the same as currently registered (always available for re-register)
    {
        let guard = WINDOW_SHORTCUT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref current) = *guard {
            if &shortcut == current {
                return Ok(true);
            }
        }
    }

    match app_handle.global_shortcut().register(shortcut.clone()) {
        Ok(_) => {
            let _ = app_handle.global_shortcut().unregister(shortcut);
            Ok(true)
        }
        Err(e) => {
            let err_str = format!("{:?}", e);
            if err_str.contains("AlreadyRegistered") {
                Err("该快捷键已被其他程序占用".to_string())
            } else {
                Err("快捷键不可用".to_string())
            }
        }
    }
}
