use std::path::Path;

use tauri::Emitter;

use crate::AppState;
use crate::services::backup;
use crate::services::webdav;

#[tauri::command]
pub fn pick_backup_path() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let result = std::thread::spawn(move || {
            let output = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Add-Type -AssemblyName System.Windows.Forms; $sfd = New-Object System.Windows.Forms.SaveFileDialog; $sfd.Filter = '备份文件 (*.zip)|*.zip'; $sfd.FileName = 'clipnote_backup.zip'; $sfd.Title = '选择备份保存路径'; if ($sfd.ShowDialog() -eq 'OK') { $sfd.FileName } else { '' }",
                ])
                .output()
                .map_err(|e| e.to_string())?;
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() { Ok(None) } else { Ok(Some(path)) }
        });
        match result.join() {
            Ok(Ok(path)) => Ok(path),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("文件选择器失败".to_string()),
        }
    }
    #[cfg(not(target_os = "windows"))]
    { Ok(None) }
}

#[tauri::command]
pub fn pick_restore_file() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let result = std::thread::spawn(move || {
            let output = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Add-Type -AssemblyName System.Windows.Forms; $ofd = New-Object System.Windows.Forms.OpenFileDialog; $ofd.Filter = '备份文件 (*.zip)|*.zip'; $ofd.Title = '选择备份文件'; if ($ofd.ShowDialog() -eq 'OK') { $ofd.FileName } else { '' }",
                ])
                .output()
                .map_err(|e| e.to_string())?;
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() { Ok(None) } else { Ok(Some(path)) }
        });
        match result.join() {
            Ok(Ok(path)) => Ok(path),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("文件选择器失败".to_string()),
        }
    }
    #[cfg(not(target_os = "windows"))]
    { Ok(None) }
}

#[tauri::command]
pub fn create_backup(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    to_path: String,
) -> Result<(), String> {
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let _ = app.emit("backup-progress", 50u32);
    let result = backup::create_backup(&data_dir, &db, Path::new(&to_path));
    let _ = app.emit("backup-progress", 100u32);
    result
}

#[tauri::command]
pub fn restore_backup(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    from_path: String,
) -> Result<(), String> {
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();

    // Acquire both DB locks upfront to prevent race condition
    let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
    let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;

    let _ = app.emit("backup-progress", 10u32);

    // Close real connections by replacing with in-memory placeholders.
    // This triggers Drop on the old connections (WAL checkpoint + close)
    // before we overwrite the file on disk.
    *db_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧连接失败: {}", e))?;
    *read_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧读取连接失败: {}", e))?;

    // Now safe to overwrite the file — no connection references it
    backup::restore_backup(&data_dir, Path::new(&from_path))?;
    let _ = app.emit("backup-progress", 80u32);

    // Reopen DB from restored files
    let db_path = data_dir.join("clipnote.db");
    let conn = rusqlite::Connection::open(&db_path)
        .map_err(|e| format!("打开恢复的数据库失败: {}", e))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA auto_vacuum = INCREMENTAL;",
    ).map_err(|e| e.to_string())?;

    let read_conn = rusqlite::Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ).map_err(|e| format!("打开读取连接失败: {}", e))?;
    read_conn.execute_batch("PRAGMA journal_mode = WAL;").map_err(|e| e.to_string())?;

    // Swap in new connections (in-memory placeholders get dropped harmlessly)
    *db_guard = conn;
    *read_guard = read_conn;

    let _ = app.emit("backup-progress", 100u32);
    Ok(())
}

// ── WebDAV cloud backup ──────────────────────────────────

#[tauri::command]
pub fn webdav_test_connection(
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let settings = state.settings_repo.get_settings()?;
    if settings.webdav_url.is_empty() {
        return Err("请先配置 WebDAV 地址".to_string());
    }
    let info = webdav::WebDavInfo {
        url: settings.webdav_url,
        username: settings.webdav_username,
        password: settings.webdav_password,
    };
    webdav::test_connection(&info)
}

#[tauri::command]
pub fn webdav_upload_backup(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let settings = state.settings_repo.get_settings()?;
    if settings.webdav_url.is_empty() {
        return Err("请先配置 WebDAV 地址".to_string());
    }
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let info = webdav::WebDavInfo {
        url: settings.webdav_url,
        username: settings.webdav_username,
        password: settings.webdav_password,
    };
    let _ = app.emit("backup-progress", 20u32);
    let result = webdav::upload_backup(&data_dir, &db, &info);
    let _ = app.emit("backup-progress", 100u32);
    result
}

#[tauri::command]
pub fn webdav_download_restore(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let settings = state.settings_repo.get_settings()?;
    if settings.webdav_url.is_empty() {
        return Err("请先配置 WebDAV 地址".to_string());
    }
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let tmp_path = std::env::temp_dir().join("clipnote_cloud_restore.zip");

    let info = webdav::WebDavInfo {
        url: settings.webdav_url,
        username: settings.webdav_username,
        password: settings.webdav_password,
    };
    let _ = app.emit("backup-progress", 10u32);
    webdav::download_backup(&info, &tmp_path)?;
    let _ = app.emit("backup-progress", 50u32);

    // Acquire both DB locks before file restore to prevent race condition
    let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
    let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;

    // Close real connections by replacing with in-memory placeholders
    *db_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧连接失败: {}", e))?;
    *read_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧读取连接失败: {}", e))?;

    backup::restore_backup(&data_dir, &tmp_path)?;
    let _ = std::fs::remove_file(&tmp_path);
    let _ = app.emit("backup-progress", 80u32);

    let db_path = data_dir.join("clipnote.db");
    let conn = rusqlite::Connection::open(&db_path)
        .map_err(|e| format!("打开恢复的数据库失败: {}", e))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA auto_vacuum = INCREMENTAL;",
    ).map_err(|e| e.to_string())?;

    let read_conn = rusqlite::Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ).map_err(|e| format!("打开读取连接失败: {}", e))?;
    read_conn.execute_batch("PRAGMA journal_mode = WAL;").map_err(|e| e.to_string())?;

    *db_guard = conn;
    *read_guard = read_conn;

    let _ = app.emit("backup-progress", 100u32);
    Ok(())
}

#[tauri::command]
pub fn webdav_get_remote_info(
    state: tauri::State<'_, AppState>,
) -> Result<Option<serde_json::Value>, String> {
    let settings = state.settings_repo.get_settings()?;
    if settings.webdav_url.is_empty() {
        return Ok(None);
    }
    let info = webdav::WebDavInfo {
        url: settings.webdav_url,
        username: settings.webdav_username,
        password: settings.webdav_password,
    };
    match webdav::get_remote_info(&info)? {
        Some(r) => Ok(Some(serde_json::json!({
            "size": r.size,
            "last_modified": r.last_modified,
        }))),
        None => Ok(None),
    }
}
