//! Mirror the `autostart` setting into the operating system.
//!
//! The setting used to be stored, validated, synced and toggled in the UI while
//! nothing ever called the autostart plugin, so no Run-key entry was created and
//! the app never started with the session.

use log::{info, warn};
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// Make the OS agree with `enabled`.
///
/// Returns an error when the registration itself fails, so the caller can refuse
/// to persist a setting that would otherwise claim something untrue.
pub fn apply(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();

    let current = manager
        .is_enabled()
        .map_err(|e| format!("读取自启状态失败: {}", e))?;
    if current == enabled {
        info!("Autostart already {} at the OS level", state_word(enabled));
        return Ok(());
    }

    let result = if enabled {
        manager.enable().map_err(|e| format!("开启自启失败: {}", e))
    } else {
        manager.disable().map_err(|e| format!("关闭自启失败: {}", e))
    };

    match &result {
        Ok(()) => info!("Autostart {}", state_word(enabled)),
        Err(e) => warn!("{}", e),
    }
    result
}

/// Reconcile the stored setting with the OS at startup.
///
/// Existing installs have `autostart = true` in the database and no Run entry, so
/// this repairs them without forcing the user to toggle the switch twice.
pub fn reconcile(app: &AppHandle, enabled: bool) {
    if let Err(e) = apply(app, enabled) {
        warn!("Autostart reconcile failed: {}", e);
    }
}

fn state_word(enabled: bool) -> &'static str {
    if enabled {
        "enabled"
    } else {
        "disabled"
    }
}
