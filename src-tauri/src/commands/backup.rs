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

    // Held from here until both connections are live again: background sweeps and
    // snapshots must not observe the in-memory placeholders below.
    let _restore_guard = crate::global_state::RestoreGuard::new();

    // Acquire both DB locks upfront to prevent race condition
    let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
    let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;

    let _ = app.emit("backup-progress", 10u32);

    swap_and_reopen(&data_dir, &mut db_guard, &mut read_guard, || {
        backup::restore_backup(&data_dir, Path::new(&from_path))
    })?;
    let _ = app.emit("backup-progress", 80u32);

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
    // Held from here until both connections are live again: background sweeps and
    // snapshots must not observe the in-memory placeholders below.
    let _restore_guard = crate::global_state::RestoreGuard::new();

    let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
    let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;

    swap_and_reopen(&data_dir, &mut db_guard, &mut read_guard, || {
        let result = backup::restore_backup(&data_dir, &tmp_path);
        let _ = std::fs::remove_file(&tmp_path);
        result
    })?;
    let _ = app.emit("backup-progress", 80u32);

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
    // Background sweeps and snapshots must stand down while the connections are
    // in-memory placeholders (see `global_state::RestoreGuard`).
    let _restore_guard = crate::global_state::RestoreGuard::new();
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

    swap_and_reopen(&data_dir, &mut db_guard, &mut read_guard, || {
        let current_db = data_dir.join("clipnote.db");
        let ts = crate::domain::models::now_timestamp();
        let backup = data_dir.join(format!("clipnote.db.before-restore-{}", ts));

        // Move the live database aside first: on Windows an open handle would
        // block the rename, and the old connections are dropped by now.
        // `services::backup::recover_missing_database` puts it back if the process
        // dies between the two steps.
        std::fs::rename(&current_db, &backup)
            .map_err(|e| format!("备份当前数据库失败: {}", e))?;

        // Copy the snapshot into place; on failure roll the rename back so the
        // user is never left without a clipnote.db at all.
        if let Err(copy_err) = std::fs::copy(&snapshot_path, &current_db) {
            let original = format!("恢复快照失败: {}", copy_err);
            return match std::fs::rename(&backup, &current_db) {
                Ok(()) => Err(original),
                Err(rollback_err) => Err(format!(
                    "{}; 回滚也失败: {}。原数据库备份在: {}",
                    original,
                    rollback_err,
                    backup.to_string_lossy()
                )),
            };
        }

        // A stale -wal/-shm from the replaced database must not be replayed into
        // the copy we just installed.
        backup::remove_wal_sidecars(&data_dir);
        Ok(())
    })?;

    Ok(())
}

/// Reopen both connections against `data_dir/clipnote.db` after a restore.
///
/// All three restore paths carried this block verbatim; keeping it in one place
/// means the pragmas, the migration run and the read-only connection can never
/// drift apart again.
fn reopen_connections(
    data_dir: &Path,
) -> Result<(rusqlite::Connection, rusqlite::Connection), String> {
    let db_path = data_dir.join("clipnote.db");
    let conn = rusqlite::Connection::open(&db_path)
        .map_err(|e| format!("打开恢复的数据库失败: {}", e))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA auto_vacuum = INCREMENTAL;",
    )
    .map_err(|e| e.to_string())?;

    // Full init sequence: migrations (handles version upgrades from older
    // backups) + self-heal (recreates any missing schema object) + seeders + FTS
    // rebuild.
    crate::infrastructure::repository::migrations::initialize_db_after_open(&conn)
        .map_err(|e| format!("初始化恢复的数据库失败: {}", e))?;

    let read_conn = rusqlite::Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开读取连接失败: {}", e))?;
    read_conn
        .execute_batch("PRAGMA journal_mode = WAL;")
        .map_err(|e| e.to_string())?;

    Ok((conn, read_conn))
}

/// Replace both live connections with in-memory placeholders, run `work` while the
/// database file is free, then reopen whatever is on disk.
///
/// The reopen happens even when `work` fails. That matters: leaving the app on an
/// empty placeholder makes every command fail *and* makes the attachment sweep
/// treat every file as an orphan, because the placeholder has no rows to compare
/// against.
fn swap_and_reopen(
    data_dir: &Path,
    db_guard: &mut rusqlite::Connection,
    read_guard: &mut rusqlite::Connection,
    work: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    // Dropping the old connections here triggers their WAL checkpoint + close,
    // which is what frees the file on Windows.
    *db_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧连接失败: {}", e))?;
    *read_guard = rusqlite::Connection::open_in_memory()
        .map_err(|e| format!("关闭旧读取连接失败: {}", e))?;

    let outcome = work();

    match reopen_connections(data_dir) {
        Ok((conn, read_conn)) => {
            *db_guard = conn;
            *read_guard = read_conn;
            outcome
        }
        Err(reopen_err) => Err(match outcome {
            Err(work_err) => format!("{}；重开数据库也失败: {}", work_err, reopen_err),
            Ok(()) => reopen_err,
        }),
    }
}
