use std::io::Read;
use std::path::Path;

use serde::Serialize;
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

use crate::AppState;
use crate::services::backup;
use crate::services::webdav;

#[derive(Serialize)]
pub struct SnapshotInfo {
    pub path: String,
    pub size: u64,
    pub modified_at: i64,
    pub entry_count: i64,
}

#[tauri::command]
pub async fn pick_backup_path(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = app
        .dialog()
        .file()
        .set_title("选择备份保存路径")
        .set_file_name("clipnote_backup.zip")
        .add_filter("备份文件", &["zip"])
        .blocking_save_file();

    Ok(path.and_then(|fp| fp.into_path().ok().map(|p| p.to_string_lossy().to_string())))
}

#[tauri::command]
pub async fn pick_restore_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = app
        .dialog()
        .file()
        .set_title("选择备份文件")
        .add_filter("备份文件", &["zip"])
        .blocking_pick_file();

    Ok(path.and_then(|fp| fp.into_path().ok().map(|p| p.to_string_lossy().to_string())))
}

#[tauri::command(async)]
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

#[tauri::command(async)]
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

    // Run the full init sequence: migrations (handles version upgrades from
    // older backups) + self-heal (recreates any missing schema object) +
    // seeders (ensure settings/snippets defaults exist) + FTS rebuild.
    crate::infrastructure::repository::migrations::initialize_db_after_open(&conn)
        .map_err(|e| format!("初始化恢复的数据库失败: {}", e))?;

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

#[tauri::command(async)]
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

#[tauri::command(async)]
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

#[tauri::command(async)]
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

    crate::infrastructure::repository::migrations::initialize_db_after_open(&conn)
        .map_err(|e| format!("初始化恢复的数据库失败: {}", e))?;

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

// ── Local snapshot list + restore ─────────────────────────

#[tauri::command(async)]
pub fn list_local_snapshots() -> Result<Vec<SnapshotInfo>, String> {
    let data_dir = crate::global_state::get_current_data_dir();
    let snapshots_dir = data_dir.join("snapshots");

    if !snapshots_dir.exists() {
        return Ok(vec![]);
    }

    let mut snapshots: Vec<SnapshotInfo> = Vec::new();

    let entries: Vec<_> = std::fs::read_dir(&snapshots_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("db"))
        .collect();

    for entry in &entries {
        let path = entry.path();
        let metadata = path.metadata().map_err(|e| e.to_string())?;
        let size = metadata.len();

        let modified_at = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        // Count entries by attaching the snapshot DB
        let entry_count = match rusqlite::Connection::open(&path) {
            Ok(conn) => {
                conn.query_row("SELECT COUNT(*) FROM clipboard_history", [], |r| r.get(0))
                    .unwrap_or(0)
            }
            Err(_) => 0,
        };

        snapshots.push(SnapshotInfo {
            path: path.to_string_lossy().to_string(),
            size,
            modified_at,
            entry_count,
        });
    }

    // Sort by modified_at descending (newest first)
    snapshots.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));

    Ok(snapshots)
}

#[tauri::command(async)]
pub fn restore_from_snapshot(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let snapshot_path = std::path::Path::new(&path);

    // Verify snapshot exists
    if !snapshot_path.exists() {
        return Err("快照文件不存在".into());
    }

    // Verify it looks like a SQLite DB (magic bytes) — stream the header
    // instead of slurping the whole file into memory.
    let mut f = std::fs::File::open(snapshot_path)
        .map_err(|e| format!("读取快照失败: {}", e))?;
    let mut header = [0u8; 16];
    f.read_exact(&mut header)
        .map_err(|e| format!("读取快照失败: {}", e))?;
    if &header != b"SQLite format 3\0" {
        return Err("文件不是有效的 SQLite 数据库".into());
    }

    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();

    // Acquire both DB locks upfront to prevent race condition
    let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
    let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;

    // Close real connections by replacing with in-memory placeholders.
    // This triggers Drop on the old connections (WAL checkpoint + close)
    // before we overwrite the file on disk — critical on Windows where the
    // open file handle would otherwise block the rename below.
    *db_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧连接失败: {}", e))?;
    *read_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧读取连接失败: {}", e))?;

    let current_db = data_dir.join("clipnote.db");
    let ts = crate::domain::models::now_timestamp();
    let backup = data_dir.join(format!("clipnote.db.before-restore-{}", ts));

    // Backup current DB before overwriting (file is now free — old conns dropped)
    std::fs::rename(&current_db, &backup)
        .map_err(|e| format!("备份当前数据库失败: {}", e))?;

    // Copy snapshot to current DB location. If this fails, attempt to roll
    // back the rename so the user is not left with no clipnote.db at all.
    if let Err(copy_err) = std::fs::copy(&snapshot_path, &current_db) {
        let original = format!("恢复快照失败: {}", copy_err);
        match std::fs::rename(&backup, &current_db) {
            Ok(()) => return Err(original),
            Err(rollback_err) => {
                return Err(format!(
                    "{}; 回滚也失败: {}。原数据库备份在: {}",
                    original,
                    rollback_err,
                    backup.to_string_lossy()
                ));
            }
        }
    }

    // Reopen DB from restored file
    let conn = rusqlite::Connection::open(&current_db)
        .map_err(|e| format!("打开恢复的数据库失败: {}", e))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA auto_vacuum = INCREMENTAL;",
    )
    .map_err(|e| e.to_string())?;

    crate::infrastructure::repository::migrations::initialize_db_after_open(&conn)
        .map_err(|e| format!("初始化恢复的数据库失败: {}", e))?;

    let read_conn = rusqlite::Connection::open_with_flags(
        &current_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开读取连接失败: {}", e))?;
    read_conn
        .execute_batch("PRAGMA journal_mode = WAL;")
        .map_err(|e| e.to_string())?;

    // Swap in new connections (in-memory placeholders get dropped harmlessly)
    *db_guard = conn;
    *read_guard = read_conn;

    Ok(())
}
