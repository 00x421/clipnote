// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

use crate::services::webdav;
use crate::services::{backup, backup_center as center};
use crate::AppState;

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
    let _job = exclusive()?;
    let _lock = center::lock_dir(&center::root(&state)?)?;
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let _ = app.emit("backup-progress", 50u32);
    backup::create_backup(&data_dir, &db, Path::new(&to_path))?;
    let _ = app.emit("backup-progress", 100u32);
    Ok(())
}

#[tauri::command(async)]
pub fn restore_backup(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    from_path: String,
) -> Result<(), String> {
    let _job = exclusive()?;
    let _lock = center::lock_dir(&center::root(&state)?)?;
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();

    // The user may pick the oldest managed checkpoint directly in the file
    // dialog. Freeze it before creating (and rotating) the rollback backup.
    let source_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let selected = source_dir.path().join("selected.zip");
    std::fs::copy(&from_path, &selected).map_err(|e| e.to_string())?;
    backup::verify_archive(&selected)?;

    // Held from here until both connections are live again: background sweeps and
    // snapshots must not observe the in-memory placeholders below.
    let _restore_guard = crate::global_state::RestoreGuard::new();

    // Acquire both DB locks upfront to prevent race condition
    let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
    let mut read_guard = state.read_db.lock().map_err(|e| e.to_string())?;

    let _ = app.emit("backup-progress", 10u32);

    swap_and_reopen(&data_dir, &mut db_guard, &mut read_guard, || {
        backup::restore_backup(&data_dir, &selected)
    })?;
    let _ = app.emit("backup-progress", 80u32);

    let _ = app.emit("backup-progress", 100u32);
    Ok(())
}

// ── WebDAV cloud backup ──────────────────────────────────

#[tauri::command(async)]
pub fn webdav_test_connection(state: tauri::State<'_, AppState>) -> Result<(), String> {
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

fn exclusive() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    center::JOB
        .try_lock()
        .map_err(|_| "备份或恢复正在运行，请稍后重试".into())
}

#[tauri::command(async)]
pub fn backup_status(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    center::status(&center::root(&state)?)
}

#[tauri::command(async)]
pub fn backup_configure(
    state: tauri::State<'_, AppState>,
    local: bool,
    cloud: bool,
    password: Option<String>,
) -> Result<(), String> {
    let _job = exclusive()?;
    let _lock = center::lock_dir(&center::root(&state)?)?;
    center::configure(&state, local, cloud, password)
}

#[tauri::command(async)]
pub fn backup_now(
    state: tauri::State<'_, AppState>,
    kind: String,
    password: String,
) -> Result<(), String> {
    let _job = exclusive()?;
    let _lock = center::lock_dir(&center::root(&state)?)?;
    center::manual(&state, &kind, password)
}

#[tauri::command(async)]
pub fn backup_cloud_points(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<center::Point>, String> {
    center::cloud_points(&state)
}

#[tauri::command(async)]
pub fn backup_restore_point(
    state: tauri::State<'_, AppState>,
    name: String,
    cloud: bool,
    password: String,
) -> Result<(), String> {
    let _job = exclusive()?;
    let _lock = center::lock_dir(&center::root(&state)?)?;
    let dir = center::root(&state)?;
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let archive = if cloud {
        center::fetch(&state, temp.path(), &name, &password)?
    } else {
        let source = center::local_path(&dir, &name)?;
        // Pruning the oldest pre-restore checkpoint must not remove our input.
        let path = temp.path().join("selected.zip");
        std::fs::copy(source, &path).map_err(|e| e.to_string())?;
        path
    };
    backup::verify_archive(&archive)?;
    let _guard = crate::global_state::RestoreGuard::new();
    let mut db = state.db.lock().map_err(|e| e.to_string())?;
    let mut reader = state.read_db.lock().map_err(|e| e.to_string())?;
    swap_and_reopen(&dir, &mut db, &mut reader, || {
        backup::restore_backup(&dir, &archive)
    })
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
            Ok(conn) => conn
                .query_row("SELECT COUNT(*) FROM clipboard_history", [], |r| r.get(0))
                .unwrap_or(0),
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
    let _job = exclusive()?;
    let _lock = center::lock_dir(&center::root(&state)?)?;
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
    let mut f = std::fs::File::open(snapshot_path).map_err(|e| format!("读取快照失败: {}", e))?;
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
        backup::restore_snapshot(&data_dir, snapshot_path)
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
    let conn = rusqlite::Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )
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
    let read_conn =
        crate::infrastructure::repository::migrations::open_history_reader(&conn, &db_path)
            .map_err(|e| format!("初始化恢复的数据库失败: {}", e))?;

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
    if data_dir
        .join(".restore-pending")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        return Err("上次恢复尚未完成，请重启剪记".into());
    }
    center::checkpoint(data_dir, db_guard, "restore")
        .map_err(|e| format!("恢复前保护备份失败，未替换数据：{e}"))?;
    let write_placeholder = rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?;
    let read_placeholder = rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?;
    let busy: i32 = db_guard
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        .map_err(|e| format!("恢复前写回数据库失败: {}", e))?;
    if busy != 0 {
        return Err("数据库正忙，请稍后重试恢复".into());
    }
    *db_guard = write_placeholder;
    *read_guard = read_placeholder;

    let attempt = work().and_then(|()| {
        let pair = reopen_connections(data_dir)?;
        backup::finish_restore(data_dir).map_err(|e| format!("确认恢复失败: {}", e))?;
        Ok(pair)
    });
    match attempt {
        Ok((writer, reader)) => {
            *db_guard = writer;
            *read_guard = reader;
            Ok(())
        }
        Err(reason) => {
            backup::rollback_pending(data_dir)
                .map_err(|e| format!("{}；回滚未完成，请重启剪记: {}", reason, e))?;
            let (writer, reader) = reopen_connections(data_dir)
                .map_err(|e| format!("{}；重开原数据库失败: {}", reason, e))?;
            *db_guard = writer;
            *read_guard = reader;
            Err(reason)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn committed_snapshot_survives_restart_and_keeps_attachments() {
        let dir = std::env::temp_dir().join(format!("clipnote-snapshot-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("attachments")).unwrap();
        std::fs::write(dir.join("attachments/a"), b"image").unwrap();
        drop(Connection::open(dir.join("clipnote.db")).unwrap());
        let (mut writer, mut reader) = reopen_connections(&dir).unwrap();
        let snapshot = dir.join("snapshot.db");
        writer
            .execute_batch("CREATE TABLE marker(n INTEGER); INSERT INTO marker VALUES (1)")
            .unwrap();
        writer
            .execute("VACUUM INTO ?1", [snapshot.to_str().unwrap()])
            .unwrap();
        writer.execute("INSERT INTO marker VALUES (2)", []).unwrap();
        swap_and_reopen(&dir, &mut writer, &mut reader, || {
            backup::restore_snapshot(&dir, &snapshot)
        })
        .unwrap();
        drop((writer, reader));
        backup::recover_missing_database(&dir).unwrap();
        let (writer, reader) = reopen_connections(&dir).unwrap();
        let count: i64 = reader
            .query_row("SELECT count(*) FROM marker", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(std::fs::read(dir.join("attachments/a")).unwrap(), b"image");
        drop((writer, reader));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_migration_restores_the_original_connections_and_files() {
        let dir = std::env::temp_dir().join(format!("clipnote-reopen-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("attachments")).unwrap();
        std::fs::write(dir.join("attachments/old.png"), b"old image").unwrap();
        let initial = Connection::open(dir.join("clipnote.db")).unwrap();
        initial
            .execute_batch("CREATE TABLE marker(n INTEGER); INSERT INTO marker VALUES (1)")
            .unwrap();
        drop(initial);
        let (mut writer, mut reader) = reopen_connections(&dir).unwrap();

        // Structurally sound SQLite, but the migrations cannot read its version.
        let source = dir.join("source");
        std::fs::create_dir_all(source.join("attachments")).unwrap();
        std::fs::write(source.join("attachments/new.png"), b"new image").unwrap();
        let bad = Connection::open(source.join("clipnote.db")).unwrap();
        bad.execute_batch(
            "CREATE TABLE clipboard_history(id INTEGER);
                           CREATE TABLE schema_migrations(incompatible TEXT)",
        )
        .unwrap();
        let archive = dir.join("bad.zip");
        backup::create_backup(&source, &bad, &archive).unwrap();
        drop(bad);
        let err = swap_and_reopen(&dir, &mut writer, &mut reader, || {
            backup::restore_backup(&dir, &archive)
        })
        .unwrap_err();
        assert!(err.contains("初始化恢复的数据库失败"), "{}", err);
        writer.execute("INSERT INTO marker VALUES (2)", []).unwrap();
        let sum: i64 = reader
            .query_row("SELECT sum(n) FROM marker", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sum, 3);
        assert!(reader.execute("DELETE FROM marker", []).is_err());
        assert_eq!(
            std::fs::read(dir.join("attachments/old.png")).unwrap(),
            b"old image"
        );
        assert!(!dir.join("attachments/new.png").exists());
        drop((writer, reader));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
