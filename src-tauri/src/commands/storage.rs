// SPDX-License-Identifier: GPL-3.0-or-later
//! Storage breakdown and selective cleanup for the 数据管理 settings group.
//!
//! `get_storage_stats` is read-only: it measures every category the panel
//! shows (history, bin, attachments, snippets, file favourites, tags, managed
//! backups, pre-cleanup snapshots, caches, sync bookkeeping) so the user can
//! see what a cleanup would touch before pressing anything.
//!
//! Every destructive command here takes the same pre-cleanup database snapshot
//! the automatic retention pass takes, skips it when the selection is empty,
//! and returns the number of rows/files removed so the panel can report what
//! happened.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use tauri::Emitter;

use crate::services::backup_center;

use crate::AppState;

/// Name of the diagnostic log the snap module appends to. Recreated on demand,
/// so clearing it is safe at any time.
const DIAG_LOG: &str = "snap-diag.log";

#[derive(Serialize)]
pub struct StorageStats {
    pub data_dir: String,
    pub total_bytes: u64,
    pub db_bytes: u64,
    pub history: HistoryStats,
    pub trash: TrashStats,
    pub attachments: AttachmentStats,
    pub snippets: LibraryStats,
    pub files: LibraryStats,
    pub tags: TagStats,
    pub backups: BackupStats,
    pub cache: CacheStats,
    pub sync: SyncStats,
}

#[derive(Serialize)]
pub struct HistoryStats {
    pub total: u64,
    pub pinned: u64,
    pub unpinned: u64,
    pub sensitive: u64,
    /// Sensitive rows inside each cleanup option's scope, so the confirm
    /// dialog can say how many of *these* rows the sweep would delete.
    pub sensitive_unpinned: u64,
    pub sensitive_30d: u64,
    pub sensitive_90d: u64,
    /// Unpinned entries older than the cutoff — what each cleanup option would delete.
    pub older_30d: u64,
    pub older_90d: u64,
}

#[derive(Serialize)]
pub struct TrashStats {
    pub total: u64,
}

#[derive(Serialize)]
pub struct AttachmentStats {
    pub files: u64,
    pub bytes: u64,
    pub orphan_files: u64,
    pub orphan_bytes: u64,
}

#[derive(Serialize)]
pub struct LibraryStats {
    pub total: u64,
    pub groups: u64,
}

#[derive(Serialize)]
pub struct TagStats {
    pub total: u64,
    pub unused: u64,
}

#[derive(Serialize)]
pub struct BackupStats {
    pub files: u64,
    pub bytes: u64,
    pub oldest_ms: i64,
    pub keep3_files: u64,
    pub keep3_bytes: u64,
    pub days7_files: u64,
    pub days7_bytes: u64,
    pub snapshots: u64,
    pub snapshot_bytes: u64,
}

#[derive(Serialize)]
pub struct CacheStats {
    pub icon_files: u64,
    pub icon_bytes: u64,
    /// Icon files no history row names, i.e. what `cleanup_cache` deletes.
    pub icon_unused: u64,
    pub icon_unused_bytes: u64,
    pub log_bytes: u64,
}

/// Sync bookkeeping, shown read-only: pruning the outbox or the applied-op
/// cursor would make cloud and live sync re-reconcile from scratch.
#[derive(Serialize)]
pub struct SyncStats {
    pub outbox: u64,
    pub applied: u64,
    pub tombstones: u64,
}

#[derive(Serialize)]
pub struct CleanupOutcome {
    pub removed: u64,
    pub freed_bytes: u64,
}

#[derive(Serialize)]
pub struct CompactOutcome {
    pub before_bytes: u64,
    pub after_bytes: u64,
}

fn scalar(conn: &rusqlite::Connection, sql: &str, param: Option<i64>) -> Result<u64, String> {
    let value: i64 = match param {
        Some(p) => conn.query_row(sql, [p], |r| r.get(0)),
        None => conn.query_row(sql, [], |r| r.get(0)),
    }
    .map_err(|e| e.to_string())?;
    Ok(value.max(0) as u64)
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// (file count, total bytes) of every regular file below `dir`, recursively.
fn dir_usage(dir: &Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            let (f, b) = dir_usage(&entry.path());
            files += f;
            bytes += b;
        } else if meta.is_file() {
            files += 1;
            bytes += meta.len();
        }
    }
    (files, bytes)
}

/// The live database plus its WAL and shared-memory files.
fn db_usage(data_dir: &Path) -> u64 {
    ["clipnote.db", "clipnote.db-wal", "clipnote.db-shm"]
        .iter()
        .map(|name| file_len(&data_dir.join(name)))
        .sum()
}

/// Count and size of the pre-cleanup snapshots (`snapshots/*.db`).
fn snapshot_usage(data_dir: &Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let Ok(entries) = std::fs::read_dir(data_dir.join("snapshots")) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("db") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        files += 1;
        bytes += meta.len();
    }
    (files, bytes)
}

/// Icon cache files: (files, bytes, unused files, unused bytes). `icons/*` is
/// named `<source_app>.png`; a file whose stem no history row names is unused
/// (excluded-app previews re-request their icon by exe path anyway, so those
/// re-extract on demand).
fn icon_usage(icons_dir: &Path, used: &HashSet<String>) -> (u64, u64, u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut unused_files = 0u64;
    let mut unused_bytes = 0u64;
    let Ok(entries) = std::fs::read_dir(icons_dir) else {
        return (0, 0, 0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        files += 1;
        bytes += meta.len();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if !used.contains(&stem.to_lowercase()) {
            unused_files += 1;
            unused_bytes += meta.len();
        }
    }
    (files, bytes, unused_files, unused_bytes)
}

/// Lowercased `source_app` names the history still mentions. Their icons stay:
/// the icon lookup is by app name only, so a deleted icon could not be
/// re-extracted for an existing row and it would fall back to a letter badge.
fn used_source_apps(conn: &rusqlite::Connection) -> Result<HashSet<String>, String> {
    // Trash rows are restorable for seven days and keep their source_app, so
    // their icons must survive a cache cleanup too.
    let mut stmt = conn
        .prepare(
            "SELECT source_app FROM clipboard_history WHERE source_app <> ''
             UNION SELECT source_app FROM clipboard_trash WHERE source_app <> ''",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut apps = HashSet::new();
    for row in rows {
        apps.insert(row.map_err(|e| e.to_string())?.to_lowercase());
    }
    Ok(apps)
}

#[tauri::command(async)]
pub fn get_storage_stats(state: tauri::State<'_, AppState>) -> Result<StorageStats, String> {
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let now = crate::domain::models::now_timestamp();

    let (history, trash, snippets, files, sync) = {
        let conn = state.read_db.lock().map_err(|e| e.to_string())?;
        let total = scalar(&conn, "SELECT COUNT(*) FROM clipboard_history", None)?;
        let pinned = scalar(
            &conn,
            "SELECT COUNT(*) FROM clipboard_history WHERE is_pinned = 1",
            None,
        )?;
        let sensitive = scalar(
            &conn,
            "SELECT COUNT(*) FROM clipboard_history WHERE is_sensitive = 1",
            None,
        )?;
        let sensitive_unpinned = scalar(
            &conn,
            "SELECT COUNT(*) FROM clipboard_history WHERE is_sensitive = 1 AND is_pinned = 0",
            None,
        )?;
        let older = |days: i64| {
            scalar(
                &conn,
                "SELECT COUNT(*) FROM clipboard_history
                 WHERE is_pinned = 0 AND timestamp < ?1",
                Some(now - days * 86_400_000),
            )
        };
        let sensitive_older = |days: i64| {
            scalar(
                &conn,
                "SELECT COUNT(*) FROM clipboard_history
                 WHERE is_sensitive = 1 AND is_pinned = 0 AND timestamp < ?1",
                Some(now - days * 86_400_000),
            )
        };
        let library = |items_table: &str, groups_table: &str| -> Result<LibraryStats, String> {
            Ok(LibraryStats {
                total: scalar(&conn, &format!("SELECT COUNT(*) FROM {items_table}"), None)?,
                groups: scalar(&conn, &format!("SELECT COUNT(*) FROM {groups_table}"), None)?,
            })
        };
        (
            HistoryStats {
                total,
                pinned,
                unpinned: total.saturating_sub(pinned),
                sensitive,
                sensitive_unpinned,
                sensitive_30d: sensitive_older(30)?,
                sensitive_90d: sensitive_older(90)?,
                older_30d: older(30)?,
                older_90d: older(90)?,
            },
            TrashStats {
                total: scalar(&conn, "SELECT COUNT(*) FROM clipboard_trash", None)?,
            },
            library("snippets", "snippet_groups")?,
            library("file_favorites", "file_groups")?,
            SyncStats {
                outbox: scalar(&conn, "SELECT COUNT(*) FROM sync_outbox", None)?,
                applied: scalar(&conn, "SELECT COUNT(*) FROM sync_applied_ops", None)?,
                tombstones: scalar(&conn, "SELECT COUNT(*) FROM sync_tombstones", None)?,
            },
        )
    };

    let attachments = state.clipboard_repo.attachment_usage()?;
    let (tags_total, tags_unused) = state.tag_repo.usage()?;
    let backup_usage = backup_center::local_usage(&data_dir)?;
    let (snapshots, snapshot_bytes) = snapshot_usage(&data_dir);
    let (icon_files, icon_bytes, icon_unused, icon_unused_bytes) = {
        let conn = state.read_db.lock().map_err(|e| e.to_string())?;
        icon_usage(&data_dir.join("icons"), &used_source_apps(&conn)?)
    };

    Ok(StorageStats {
        data_dir: data_dir.to_string_lossy().to_string(),
        total_bytes: dir_usage(&data_dir).1,
        db_bytes: db_usage(&data_dir),
        history,
        trash,
        attachments: AttachmentStats {
            files: attachments.files,
            bytes: attachments.bytes,
            orphan_files: attachments.orphan_files,
            orphan_bytes: attachments.orphan_bytes,
        },
        snippets,
        files,
        tags: TagStats {
            total: tags_total,
            unused: tags_unused,
        },
        backups: BackupStats {
            files: backup_usage.files,
            bytes: backup_usage.bytes,
            oldest_ms: backup_usage.oldest_ms,
            keep3_files: backup_usage.keep3_files,
            keep3_bytes: backup_usage.keep3_bytes,
            days7_files: backup_usage.days7_files,
            days7_bytes: backup_usage.days7_bytes,
            snapshots,
            snapshot_bytes,
        },
        cache: CacheStats {
            icon_files,
            icon_bytes,
            icon_unused,
            icon_unused_bytes,
            log_bytes: file_len(&data_dir.join(DIAG_LOG)),
        },
        sync,
    })
}

// ── Library cleanups (snippets / file favourites) ────────────

fn snippet_row_count(conn: &rusqlite::Connection) -> Result<u64, String> {
    Ok(scalar(conn, "SELECT COUNT(*) FROM snippets", None)?
        + scalar(conn, "SELECT COUNT(*) FROM snippet_groups", None)?)
}

/// Empty both snippet tables and record that the user cleared them on purpose.
///
/// `seed_default_snippets` reseeds a database whose `snippet_groups` is empty
/// on every open (startup, restore, data-path migration), so without the flag
/// the 19 default snippets would come back after a restart.
fn clear_snippet_tables(conn: &rusqlite::Connection) -> Result<u64, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let removed_items = tx
        .execute("DELETE FROM snippets", [])
        .map_err(|e| e.to_string())? as u64;
    // Groups left behind by the delete above are clutter the same action clears.
    let removed_groups = tx
        .execute("DELETE FROM snippet_groups", [])
        .map_err(|e| e.to_string())? as u64;
    tx.execute(
        "INSERT INTO settings(key, value) VALUES ('db.snippets_cleared', 'true')
         ON CONFLICT(key) DO UPDATE SET value = 'true'",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(removed_items + removed_groups)
}

fn file_favorite_row_count(conn: &rusqlite::Connection) -> Result<u64, String> {
    Ok(scalar(conn, "SELECT COUNT(*) FROM file_favorites", None)?
        + scalar(conn, "SELECT COUNT(*) FROM file_groups", None)?)
}

/// Only the records go: the files on disk are the user's own and untouched.
fn clear_file_favorite_tables(conn: &rusqlite::Connection) -> Result<u64, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let removed_items = tx
        .execute("DELETE FROM file_favorites", [])
        .map_err(|e| e.to_string())? as u64;
    let removed_groups = tx
        .execute("DELETE FROM file_groups", [])
        .map_err(|e| e.to_string())? as u64;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(removed_items + removed_groups)
}

/// Delete unpinned history entries older than `days` days. `days: null` means
/// every unpinned entry; pinned entries are never touched by this sweep.
/// The repository method takes the backup/restore job slot itself.
#[tauri::command(async)]
pub fn clear_history(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    days: Option<i64>,
) -> Result<u64, String> {
    let days = match days {
        Some(d) if d < 0 => return Err("天数不能为负".into()),
        Some(d) => d,
        None => 0,
    };
    let removed = state.clipboard_repo.clear_history(days)?;
    if removed > 0 {
        // The pre-cleanup snapshot joined the snapshots BackupCenter lists.
        let _ = app.emit("backup-center-changed", ());
    }
    Ok(removed)
}

/// The repository method takes the backup/restore job slot itself.
#[tauri::command(async)]
pub fn clear_trash(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<u64, String> {
    let removed = state.clipboard_repo.clear_trash()?;
    if removed > 0 {
        let _ = app.emit("backup-center-changed", ());
    }
    Ok(removed)
}

/// Unlink attachments no row references any more. Returns files removed;
/// files younger than the 60-second grace are kept by both the stats and this.
/// Takes the job slot: a backup zips the same directory and a midway file
/// removal would abort the whole archive.
#[tauri::command(async)]
pub fn cleanup_orphan_attachments(state: tauri::State<'_, AppState>) -> Result<u64, String> {
    let _job = backup_center::lock_cleanup_job()?;
    state.clipboard_repo.sweep_orphan_attachments().map(|n| n as u64)
}

#[tauri::command(async)]
pub fn clear_all_snippets(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<u64, String> {
    let _job = backup_center::lock_cleanup_job()?;
    let pending = {
        let conn = state.read_db.lock().map_err(|e| e.to_string())?;
        snippet_row_count(&conn)?
    };
    if pending == 0 {
        return Ok(0);
    }
    state.clipboard_repo.snapshot_before_cleanup()?;
    let removed = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        clear_snippet_tables(&conn)?
    };
    if removed > 0 {
        let _ = app.emit("backup-center-changed", ());
    }
    Ok(removed)
}

#[tauri::command(async)]
pub fn clear_all_file_favorites(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<u64, String> {
    let _job = backup_center::lock_cleanup_job()?;
    let pending = {
        let conn = state.read_db.lock().map_err(|e| e.to_string())?;
        file_favorite_row_count(&conn)?
    };
    if pending == 0 {
        return Ok(0);
    }
    state.clipboard_repo.snapshot_before_cleanup()?;
    let removed = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        clear_file_favorite_tables(&conn)?
    };
    if removed > 0 {
        let _ = app.emit("backup-center-changed", ());
    }
    Ok(removed)
}

/// Delete user-made tags that no entry uses. The seeded system tags stay.
#[tauri::command(async)]
pub fn cleanup_unused_tags(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<u64, String> {
    let _job = backup_center::lock_cleanup_job()?;
    let (_, unused) = state.tag_repo.usage()?;
    if unused == 0 {
        return Ok(0);
    }
    state.clipboard_repo.snapshot_before_cleanup()?;
    let removed = state.tag_repo.delete_unused()?;
    if removed > 0 {
        let _ = app.emit("backup-center-changed", ());
    }
    Ok(removed)
}

/// Remove managed backup archives (`keep3` = keep newest three, `days7` =
/// delete older than seven days). Manual exports are never selected. Takes the
/// job slot and directory lock a backup takes so rotation cannot race it.
#[tauri::command(async)]
pub fn cleanup_old_backups(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    mode: String,
) -> Result<CleanupOutcome, String> {
    let mode = backup_center::BackupCleanup::parse(&mode)?;
    let _job = backup_center::lock_cleanup_job()?;
    let dir = backup_center::root(&state)?;
    let _lock = backup_center::lock_dir(&dir)?;
    let (removed, freed_bytes) = backup_center::prune_local(&dir, mode)?;
    if removed > 0 {
        let _ = app.emit("backup-center-changed", ());
    }
    Ok(CleanupOutcome {
        removed,
        freed_bytes,
    })
}

/// Delete the diagnostic log and the icon cache files no history or bin row
/// names. Icons for apps those rows still name are kept: the icon lookup is by
/// app name only, so a removed one could not be re-extracted for them.
#[tauri::command(async)]
pub fn cleanup_cache(state: tauri::State<'_, AppState>) -> Result<CleanupOutcome, String> {
    let _job = backup_center::lock_cleanup_job()?;
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let used = {
        let conn = state.read_db.lock().map_err(|e| e.to_string())?;
        used_source_apps(&conn)?
    };
    let mut removed = 0u64;
    let mut freed_bytes = 0u64;

    if let Ok(entries) = std::fs::read_dir(data_dir.join("icons")) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if used.contains(&stem.to_lowercase()) {
                continue;
            }
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
                freed_bytes += meta.len();
            }
        }
    }
    let log = data_dir.join(DIAG_LOG);
    if let Ok(meta) = std::fs::metadata(&log) {
        if std::fs::remove_file(&log).is_ok() {
            removed += 1;
            freed_bytes += meta.len();
        }
    }
    Ok(CleanupOutcome {
        removed,
        freed_bytes,
    })
}

/// Rebuild the database file: merge the FTS index segments, VACUUM, and fold
/// the WAL back into the main file. No rows are deleted.
#[tauri::command(async)]
pub fn compact_database(state: tauri::State<'_, AppState>) -> Result<CompactOutcome, String> {
    // The job slot keeps VACUUM off a backup's connection wait, a restore's
    // in-memory placeholder and a migration's swapped connections.
    let _job = backup_center::lock_cleanup_job()?;
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let before_bytes = db_usage(&data_dir);
    let db = state.db.lock().map_err(|e| e.to_string())?;
    // Merging the FTS segments first frees the pages VACUUM is meant to give back.
    let _ = db.execute("INSERT INTO clip_fts(clip_fts) VALUES('optimize')", []);
    db.execute_batch("VACUUM")
        .map_err(|e| format!("压缩数据库失败: {}", e))?;
    let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
    drop(db);
    Ok(CompactOutcome {
        before_bytes,
        after_bytes: db_usage(&data_dir),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_usage_walks_subdirectories_and_ignores_missing_dirs() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.db"), [0u8; 10]).unwrap();
        std::fs::create_dir_all(dir.path().join("attachments")).unwrap();
        std::fs::write(dir.path().join("attachments").join("b.png"), [0u8; 25]).unwrap();
        std::fs::create_dir_all(dir.path().join("empty")).unwrap();
        assert_eq!(dir_usage(dir.path()), (2, 35));
        assert_eq!(dir_usage(&dir.path().join("nope")), (0, 0));
    }

    #[test]
    fn snapshot_usage_counts_only_database_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let snaps = dir.path().join("snapshots");
        std::fs::create_dir_all(&snaps).unwrap();
        std::fs::write(snaps.join("clipnote-pre-cleanup-1.db"), [0u8; 40]).unwrap();
        std::fs::write(snaps.join("notes.txt"), [0u8; 5]).unwrap();
        assert_eq!(snapshot_usage(dir.path()), (1, 40));
    }

    #[test]
    fn db_usage_sums_the_database_wal_and_shared_memory_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("clipnote.db"), [0u8; 100]).unwrap();
        std::fs::write(dir.path().join("clipnote.db-wal"), [0u8; 30]).unwrap();
        std::fs::write(dir.path().join("clipnote.db-shm"), [0u8; 4]).unwrap();
        std::fs::write(dir.path().join("unrelated.bin"), [0u8; 999]).unwrap();
        assert_eq!(db_usage(dir.path()), 134);
    }

    #[test]
    fn icon_usage_treats_icons_the_history_still_names_as_used() {
        let dir = tempfile::tempdir().unwrap();
        let icons = dir.path().join("icons");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("chrome.png"), [0u8; 10]).unwrap();
        std::fs::write(icons.join("oldapp.png"), [0u8; 20]).unwrap();
        let used: HashSet<String> = ["chrome".to_string()].into_iter().collect();
        assert_eq!(icon_usage(&icons, &used), (2, 30, 1, 20));
        assert_eq!(icon_usage(&dir.path().join("missing"), &used), (0, 0, 0, 0));
    }

    fn memory_db() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::infrastructure::repository::migrations::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn clearing_snippets_counts_groups_and_blocks_reseeding() {
        let conn = memory_db();
        crate::infrastructure::repository::migrations::seed_default_snippets(&conn).unwrap();
        let seeded = snippet_row_count(&conn).unwrap();
        assert!(seeded > 2, "seeded defaults exist");
        assert_eq!(clear_snippet_tables(&conn).unwrap(), seeded);
        assert_eq!(snippet_row_count(&conn).unwrap(), 0);
        // The recorded clear keeps the next open (startup/restore/migration)
        // from bringing the default snippets back.
        crate::infrastructure::repository::migrations::seed_default_snippets(&conn).unwrap();
        assert_eq!(snippet_row_count(&conn).unwrap(), 0);
        // A groups-only state is counted and cleared too.
        conn.execute(
            "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES ('only group', 0, 1)",
            [],
        )
        .unwrap();
        assert_eq!(snippet_row_count(&conn).unwrap(), 1);
        assert_eq!(clear_snippet_tables(&conn).unwrap(), 1);
    }

    #[test]
    fn clearing_file_favorites_counts_records_and_groups() {
        let conn = memory_db();
        conn.execute(
            "INSERT INTO file_groups (name, sort_order, created_at) VALUES ('g', 0, 1)",
            [],
        )
        .unwrap();
        let gid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO file_favorites (group_id, path, name, is_folder, sort_order, created_at)
             VALUES (?1, 'C:/a.txt', 'a.txt', 0, 0, 1)",
            [gid],
        )
        .unwrap();
        assert_eq!(file_favorite_row_count(&conn).unwrap(), 2);
        assert_eq!(clear_file_favorite_tables(&conn).unwrap(), 2);
        assert_eq!(file_favorite_row_count(&conn).unwrap(), 0);
        assert_eq!(clear_file_favorite_tables(&conn).unwrap(), 0);
    }

    #[test]
    fn used_source_apps_spans_history_and_the_bin() {
        let conn = memory_db();
        conn.execute(
            "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview,
                content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
             VALUES ('h', 'text', 'Chrome', 1, 'h', 1, '[]', 0, 1, '', 0, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO clipboard_trash (id, deleted_at, content, content_type, source_app,
                timestamp, preview, content_hash, tags, is_pinned, use_count)
             VALUES (1, 1, 't', 'text', 'Firefox', 1, 't', 2, '[]', 0, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview,
                content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
             VALUES ('s', 'text', '', 1, 's', 3, '[]', 0, 1, '', 0, 1)",
            [],
        )
        .unwrap();
        let apps = used_source_apps(&conn).unwrap();
        assert!(apps.contains("chrome"));
        assert!(apps.contains("firefox"), "bin rows are restorable and keep their icon");
        assert_eq!(apps.len(), 2, "empty app names are ignored");
    }
}
