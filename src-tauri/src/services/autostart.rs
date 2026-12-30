// SPDX-License-Identifier: GPL-3.0-or-later
//! Keep the Windows login command local to this device.

use log::warn;
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// Make the OS agree with `enabled`.
///
/// Returns an error when the registration itself fails, so the caller can refuse
/// to persist a setting that would otherwise claim something untrue.
pub fn apply(app: &AppHandle, enabled: bool) -> Result<(), String> {
    // Debug builds depend on Vite. Never replace an installed login command.
    if cfg!(debug_assertions) {
        return Ok(());
    }
    #[cfg(windows)]
    return register_windows(app, enabled);

    #[cfg(not(windows))]
    {
        let manager = app.autolaunch();
        if manager.is_enabled().map_err(|e| e.to_string())? == enabled {
            return Ok(());
        }
        if enabled {
            manager.enable()
        } else {
            manager.disable()
        }
        .map_err(|e| e.to_string())
    }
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

#[cfg(any(windows, test))]
fn login_command(exe: &str) -> String {
    format!(r#""{exe}" --minimized"#)
}

#[cfg(windows)]
fn register_windows(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use std::io::ErrorKind;
    use winreg::{enums::*, RegKey};

    let name = &app.package_info().name;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_QUERY_VALUE | KEY_SET_VALUE,
        )
        .map_err(|e| format!("打开启动项失败: {e}"))?;
    let current = match key.get_value::<String, _>(name) {
        Ok(value) => Some(value),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(format!("读取启动项失败: {e}")),
    };
    if !enabled {
        if current.is_some() {
            key.delete_value(name)
                .map_err(|e| format!("移除启动项失败: {e}"))?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let expected = login_command(exe.to_str().ok_or("无法读取程序路径")?);
    // Existence alone misses moved installations and old unquoted paths.
    if current.as_ref() != Some(&expected) {
        key.set_value(name, &expected)
            .map_err(|e| format!("保存启动项失败: {e}"))?;
    }
    if !app.autolaunch().is_enabled().map_err(|e| e.to_string())? {
        if current.is_none() {
            key.delete_value(name).map_err(|e| e.to_string())?;
        }
        return Err("请在 Windows 设置 → 应用 → 启动中允许 ClipNote 自启".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn quotes_executable_separately_from_tray_argument() {
        assert_eq!(
            super::login_command(r"C:\Program Files\剪记\clipnote.exe"),
            r#""C:\Program Files\剪记\clipnote.exe" --minimized"#
        );
    }
}
