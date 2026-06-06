use tauri::Emitter;

use crate::AppState;
use crate::services::clipboard_listener;

/// Returns the current data directory path.
#[tauri::command]
pub fn get_data_path(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?;
    Ok(data_dir.to_string_lossy().to_string())
}

/// Opens the current data directory in the system file manager.
#[tauri::command]
pub fn open_data_folder(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?;
    let path = data_dir.to_string_lossy().to_string();
    crate::commands::system::open_folder(path)
}

/// Opens a folder picker dialog and returns the selected path.
#[tauri::command]
pub fn pick_data_folder() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let result = std::thread::spawn(move || {
            let output = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "Add-Type -AssemblyName System.Windows.Forms; $fb = New-Object System.Windows.Forms.FolderBrowserDialog; $fb.Description = '选择数据存储路径'; $fb.ShowNewFolderButton = $true; if ($fb.ShowDialog() -eq 'OK') { $fb.SelectedPath } else { '' }",
                ])
                .output()
                .map_err(|e| e.to_string())?;
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() {
                Ok(None)
            } else {
                Ok(Some(path))
            }
        });

        match result.join() {
            Ok(Ok(path)) => Ok(path),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("文件夹选择器失败".to_string()),
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(None)
    }
}

/// Migrates all data to a new directory with hot-swap (no restart required).
#[tauri::command]
pub async fn change_data_path(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    new_path: String,
) -> Result<String, String> {
    let new_dir = std::path::PathBuf::from(&new_path);
    if !new_dir.exists() {
        std::fs::create_dir_all(&new_dir).map_err(|e| format!("无法创建目录: {}", e))?;
    }

    // Validate the new directory is writable
    let test_file = new_dir.join(".clipnote_write_test");
    std::fs::write(&test_file, b"test").map_err(|e| format!("目录不可写: {}", e))?;
    std::fs::remove_file(&test_file).map_err(|e| e.to_string())?;

    let old_dir = {
        let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?;
        data_dir.clone()
    };

    // Don't migrate if same path
    if old_dir == new_dir {
        return Err("新路径与当前路径相同".to_string());
    }

    // 1. Pause clipboard listener
    clipboard_listener::set_listener_paused(true);

    let result = do_migration(&app, &state, &old_dir, &new_dir);

    // Always resume listener
    clipboard_listener::set_listener_paused(false);

    result
}

fn do_migration(
    app: &tauri::AppHandle,
    state: &AppState,
    old_dir: &std::path::Path,
    new_dir: &std::path::Path,
) -> Result<String, String> {
    let _ = app.emit("data-migration-progress", 0u32);

    // 2. Close both DB connections
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .map_err(|e| format!("Checkpoint failed: {}", e))?;
    }
    // Drop connections by replacing with temporary ones
    {
        let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
        *db_guard = rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?;
    }
    {
        let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;
        *read_guard = rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?;
    }

    let _ = app.emit("data-migration-progress", 10u32);

    // 3. Copy files to new location
    copy_data_files(old_dir, new_dir, app)?;

    let _ = app.emit("data-migration-progress", 80u32);

    // 4. Reopen DB from new location
    let db_path = new_dir.join("clipnote.db");
    let conn = rusqlite::Connection::open(&db_path).map_err(|e| format!("打开新数据库失败: {}", e))?;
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

    {
        let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
        *db_guard = conn;
    }
    {
        let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;
        *read_guard = read_conn;
    }

    let _ = app.emit("data-migration-progress", 90u32);

    // 5. Update datapath.txt in default location
    let default_dir = dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote");
    let redirect_file = default_dir.join("datapath.txt");
    std::fs::write(&redirect_file, new_dir.to_string_lossy().as_bytes())
        .map_err(|e| format!("写入datapath.txt失败: {}", e))?;

    // 6. Update the in-memory data_dir and global state
    {
        let mut data_dir = state.data_dir.lock().map_err(|e| e.to_string())?;
        *data_dir = new_dir.to_path_buf();
    }
    crate::global_state::set_current_data_dir(new_dir);

    let _ = app.emit("data-migration-progress", 100u32);

    Ok(new_dir.to_string_lossy().to_string())
}

fn copy_data_files(
    old_dir: &std::path::Path,
    new_dir: &std::path::Path,
    app: &tauri::AppHandle,
) -> Result<(), String> {
    // Copy database files
    let db_files = ["clipnote.db", "clipnote.db-wal", "clipnote.db-shm"];
    for (i, name) in db_files.iter().enumerate() {
        let src = old_dir.join(name);
        if !src.exists() {
            continue;
        }
        let dst = new_dir.join(name);
        if dst.exists() {
            let backup = new_dir.join(format!("{}.backup", name));
            let _ = std::fs::remove_file(&backup);
            let _ = std::fs::rename(&dst, &backup);
        }
        std::fs::copy(&src, &dst)
            .map_err(|e| format!("复制 {} 失败: {}", name, e))?;

        let progress = 10 + ((i as u32 + 1) * 20 / db_files.len() as u32);
        let _ = app.emit("data-migration-progress", progress.min(69));
    }

    // Copy attachments directory
    let old_attachments = old_dir.join("attachments");
    let new_attachments = new_dir.join("attachments");
    if old_attachments.exists() {
        copy_dir_recursive(&old_attachments, &new_attachments)
            .map_err(|e| format!("复制附件失败: {}", e))?;
    }
    let _ = app.emit("data-migration-progress", 75u32);

    // Copy icons directory
    let old_icons = old_dir.join("icons");
    let new_icons = new_dir.join("icons");
    if old_icons.exists() {
        copy_dir_recursive(&old_icons, &new_icons)
            .map_err(|e| format!("复制图标缓存失败: {}", e))?;
    }

    Ok(())
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    if !dst.exists() {
        std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    }
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
