// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipArchive;

const BACKUP_VERSION: u32 = 1;

pub fn create_backup(data_dir: &Path, db: &rusqlite::Connection, to_path: &Path) -> Result<(), String> {
    let db_path = data_dir.join("clipnote.db");
    if !db_path.is_file() {
        return Err("数据库文件不存在，无法备份".into());
    }
    let parent = to_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dir = parent.canonicalize().map_err(|e| e.to_string())?;
    let root = data_dir.canonicalize().map_err(|e| e.to_string())?;
    let attachments = root.join("attachments");
    if dir.starts_with(&attachments) || (dir == root && to_path.file_name().is_some_and(|n|
        n.to_string_lossy().to_ascii_lowercase().starts_with("clipnote.db"))) {
        return Err("备份位置不能覆盖数据库或位于附件目录内".into());
    }
    let busy: i32 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        .map_err(|e| format!("数据库检查点失败: {}", e))?;
    if busy != 0 {
        return Err("数据库正在使用中，请稍后重试备份".into());
    }
    let staged = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    let (file, temp) = staged.into_parts();
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let manifest = serde_json::json!({
        "version": BACKUP_VERSION,
        "app": "clipnote",
        "timestamp": chrono::Utc::now().to_rfc3339(),
    });
    zip.start_file("manifest.json", options)
        .map_err(|e| format!("写入清单失败: {}", e))?;
    zip.write_all(serde_json::to_string_pretty(&manifest).unwrap().as_bytes())
        .map_err(|e| format!("写入清单失败: {}", e))?;

    add_file_to_zip(&mut zip, "clipnote.db", &db_path, options)?;

    let attachments_dir = data_dir.join("attachments");
    if attachments_dir.try_exists().map_err(|e| e.to_string())? {
        add_dir_to_zip(&mut zip, &attachments_dir, "attachments", options)?;
    }

    let file = zip.finish().map_err(|e| format!("完成备份失败: {}", e))?;
    file.sync_all().map_err(|e| format!("刷新备份失败: {}", e))?;
    drop(file);
    temp.persist(to_path).map_err(|e| format!("保存备份失败: {}", e.error))?;
    Ok(())
}

/// Check the central directory, CRC of every entry and SQLite integrity
/// without installing anything or unpacking a second copy of all attachments.
pub fn verify_archive(path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let db = tmp.path().join("clipnote.db");
    let mut manifest = false;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
        match entry.name() {
            "manifest.json" if !manifest => {
                let value: serde_json::Value = serde_json::from_reader(entry.take(65536))
                    .map_err(|e| e.to_string())?;
                if value["app"] != "clipnote" || value["version"] != BACKUP_VERSION {
                    return Err("备份清单不兼容".into());
                }
                manifest = true;
            }
            "clipnote.db" => {
                let mut output = std::fs::File::create_new(&db).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
            }
            name if name.starts_with("attachments/") && !name.contains("..") && !name.contains([':', '\\']) => {
                std::io::copy(&mut entry, &mut std::io::sink()).map_err(|e| e.to_string())?;
            }
            _ => return Err("备份条目不受支持".into()),
        }
    }
    if !manifest || !db.is_file() { return Err("备份缺少清单或数据库".into()); }
    validate_staged(tmp.path())
}

/// Remove the WAL sidecar files.
///
/// Call this only after every connection to `clipnote.db` has been closed. A
/// restore swaps the database file underneath an app that just wrote to it, and
/// leaving a stale `-wal`/`-shm` pair next to the new file is how a "restored"
/// database ends up holding a mix of old and new pages.
fn remove_wal_sidecars(data_dir: &Path) -> std::io::Result<()> {
    for name in ["clipnote.db-wal", "clipnote.db-shm"] {
        let path = data_dir.join(name);
        if path.try_exists()? {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

pub fn restore_backup(data_dir: &Path, from_path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(from_path)
        .map_err(|e| format!("打开备份文件失败: {}", e))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("无效的备份文件: {}", e))?;

    // ── 1. Manifest + version gate, before anything on disk is touched ──
    let manifest_str = {
        let mut f = archive.by_name("manifest.json")
            .map_err(|_| "备份文件缺少清单".to_string())?;
        let mut s = String::new();
        f.read_to_string(&mut s)
            .map_err(|e| format!("读取清单失败: {}", e))?;
        s
    };
    let manifest: serde_json::Value = serde_json::from_str(&manifest_str)
        .map_err(|e| format!("清单格式错误: {}", e))?;
    let version = manifest["version"].as_u64().unwrap_or(0) as u32;
    if version > BACKUP_VERSION {
        return Err("备份版本不兼容，请更新应用".to_string());
    }

    // ── 2. Unpack into a staging directory first ──
    // The previous implementation deleted `attachments/` up front, so a truncated
    // archive left the user with no attachments and a half-written database.
    // Staging lives inside the data dir so the final step is a rename (same
    // volume), never a copy.
    let staging = data_dir.join(".restore-staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|e| format!("创建临时目录失败: {}", e))?;

    if let Err(e) = extract_into(&mut archive, &staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    drop(archive);

    // ── 3. Only a real database is worth installing ──
    let staged_db = staging.join("clipnote.db");
    if !staged_db.exists() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("备份文件缺少 clipnote.db".to_string());
    }
    validate_staged(&staging)?;
    install_staged(data_dir, true).map_err(|e| format!("安装备份失败: {}", e))
}

fn validate_staged(staging: &Path) -> Result<(), String> {
    let staged_db = staging.join("clipnote.db");
    // A truncated file can still have a valid SQLite header. Close the
    // validation connection before moving or cleaning files on Windows.
    let validation = (|| -> rusqlite::Result<bool> {
        let conn = rusqlite::Connection::open_with_flags(
            &staged_db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let check: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        let history: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='clipboard_history')",
            [], |r| r.get(0),
        )?;
        Ok(check == "ok" && history)
    })();
    if !matches!(validation, Ok(true)) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("备份数据库损坏或缺少剪记历史表，未替换当前数据".into());
    }

    Ok(())
}

pub fn restore_snapshot(dir: &Path, snapshot: &Path) -> Result<(), String> {
    let staging = dir.join(".restore-staging");
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    std::fs::copy(snapshot, staging.join("clipnote.db"))
        .map_err(|e| format!("复制快照失败: {}", e))?;
    validate_staged(&staging)?;
    install_staged(dir, false).map_err(|e| format!("安装快照失败: {}", e))
}

const PENDING: &str = ".restore-pending";

/// The marker outlives the file swap until migrations and both opens succeed.
/// A snapshot replaces only the database, never the attachment tree.
#[derive(serde::Serialize, serde::Deserialize)]
struct PendingRestore {
    stamp: i64,
    replace_files: bool,
    had_files: bool,
}

fn install_staged(dir: &Path, replace_files: bool) -> std::io::Result<()> {
    use std::fs;
    let staging = dir.join(".restore-staging");
    let stamp = crate::domain::models::now_timestamp();
    let db = dir.join("clipnote.db");
    let files = dir.join("attachments");
    let old_db = dir.join(format!("clipnote.db.before-restore-{}", stamp));
    let old_files = dir.join(format!("attachments.before-restore-{}", stamp));
    if old_db.try_exists()? || old_files.try_exists()? || dir.join(PENDING).try_exists()? {
        return Err(std::io::Error::other("恢复目录冲突，请重启后重试"));
    }
    let pending = PendingRestore { stamp, replace_files, had_files: files.try_exists()? };
    let tmp = dir.join(".restore-pending.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        serde_json::to_writer(&mut file, &pending)?;
        file.sync_all()?;
    }
    fs::rename(tmp, dir.join(PENDING))?;
    remove_wal_sidecars(dir)?;
    fs::rename(db, old_db)?;
    if replace_files && pending.had_files {
        fs::rename(&files, old_files)?;
    }
    fs::rename(staging.join("clipnote.db"), dir.join("clipnote.db"))?;
    if replace_files && staging.join("attachments").try_exists()? {
        fs::rename(staging.join("attachments"), files)?;
    }
    Ok(())
}

pub fn finish_restore(dir: &Path) -> std::io::Result<()> {
    let marker = dir.join(PENDING);
    let pending: PendingRestore = serde_json::from_slice(&std::fs::read(&marker)?)?;
    std::fs::remove_file(marker)?;
    let _ = std::fs::remove_dir_all(dir.join(".restore-staging"));
    if pending.replace_files {
        prune_before_restore(dir);
    }
    Ok(())
}

/// Reverse completed renames only. If interrupted again, a missing backup
/// means its original is already in place or was never moved.
pub fn rollback_pending(dir: &Path) -> std::io::Result<()> {
    use std::fs;
    let marker = dir.join(PENDING);
    if !marker.try_exists()? {
        return Ok(());
    }
    let pending: PendingRestore = serde_json::from_slice(&fs::read(&marker)?)?;
    let staging = dir.join(".restore-staging");
    fs::create_dir_all(&staging)?;
    let db = dir.join("clipnote.db");
    let files = dir.join("attachments");
    let old_db = dir.join(format!("clipnote.db.before-restore-{}", pending.stamp));
    let old_files = dir.join(format!("attachments.before-restore-{}", pending.stamp));
    if pending.replace_files && (old_files.try_exists()? || !pending.had_files) {
        if files.try_exists()? {
            fs::rename(&files, staging.join("attachments"))?;
        }
        if pending.had_files {
            fs::rename(old_files, &files)?;
        }
    }
    if old_db.try_exists()? {
        remove_wal_sidecars(dir)?;
        if db.try_exists()? {
            fs::rename(&db, staging.join("clipnote.db"))?;
        }
        fs::rename(old_db, &db)?;
    }
    fs::metadata(&db)?;
    fs::remove_file(marker)?;
    let _ = fs::remove_dir_all(staging);
    Ok(())
}

/// Keep only the newest `*.before-restore-*` pair.
fn prune_before_restore(data_dir: &Path) {
    for prefix in ["clipnote.db.before-restore-", "attachments.before-restore-"] {
        let mut stamps: Vec<String> = match std::fs::read_dir(data_dir) {
            Ok(entries) => entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    name.strip_prefix(prefix).map(|stamp| stamp.to_string())
                })
                .collect(),
            Err(_) => continue,
        };
        // The suffix is epoch milliseconds, so lexical order is chronological.
        stamps.sort();
        while stamps.len() > 1 {
            let oldest = stamps.remove(0);
            let path = data_dir.join(format!("{}{}", prefix, oldest));
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// Recover the newest `clipnote.db.before-restore-*` when the live database is
/// missing.
///
/// A restore renames the live database away before installing the new one, so a
/// crash in that window leaves no `clipnote.db` — and startup would otherwise
/// create an empty database, which looks exactly like the history vanishing.
pub fn recover_missing_database(data_dir: &Path) -> std::io::Result<()> {
    rollback_pending(data_dir)?;
    if data_dir.join("clipnote.db").try_exists()? {
        return Ok(());
    }

    let mut candidates: Vec<String> = std::fs::read_dir(data_dir)?
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    name.strip_prefix("clipnote.db.before-restore-")
                        .map(|stamp| stamp.to_string())
                })
                .collect();
    candidates.sort();

    if let Some(newest) = candidates.last() {
        let from = data_dir.join(format!("clipnote.db.before-restore-{}", newest));
        let files = data_dir.join("attachments");
        let previous = data_dir.join(format!("attachments.before-restore-{}", newest));
        if !files.try_exists()? && previous.try_exists()? {
            std::fs::rename(previous, files)?;
        }
        std::fs::rename(&from, data_dir.join("clipnote.db"))?;
        log::warn!("Recovered {}", from.display());
    }
    Ok(())
}

/// Unzip every entry (except the manifest) into `dest`, rejecting any path that
/// escapes it.
fn extract_into(archive: &mut ZipArchive<std::fs::File>, dest: &Path) -> Result<(), String> {
    let canonical_base = dest
        .canonicalize()
        .map_err(|e| format!("无法解析临时目录: {}", e))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)
            .map_err(|e| format!("读取备份条目失败: {}", e))?;
        let name = entry.name().to_string();
        if name == "manifest.json" {
            continue;
        }

        // Reject obvious path traversal patterns
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            return Err(format!("备份文件包含非法路径: {}", name));
        }
        #[cfg(windows)]
        if name.len() > 1 && name.as_bytes()[1] == b':' {
            return Err(format!("备份文件包含非法路径: {}", name));
        }

        let out_path = dest.join(&name);
        if name.ends_with('/') {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("创建目录失败: {}", e))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录失败: {}", e))?;
            }
            // Defense in depth: verify the parent stays within the staging dir
            let canonical_parent = out_path.parent()
                .and_then(|p| p.canonicalize().ok())
                .unwrap_or_else(|| dest.to_path_buf());
            if !canonical_parent.starts_with(&canonical_base) {
                return Err("备份文件包含非法路径".to_string());
            }

            let mut out_file = std::fs::File::create(&out_path)
                .map_err(|e| format!("写入文件失败: {}", e))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("解压失败: {}", e))?;
        }
    }
    Ok(())
}

fn add_file_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    name: &str,
    path: &Path,
    options: SimpleFileOptions,
) -> Result<(), String> {
    zip.start_file(name, options)
        .map_err(|e| format!("添加文件失败: {}", e))?;
    let mut f = std::fs::File::open(path)
        .map_err(|e| format!("打开文件失败: {}", e))?;
    std::io::copy(&mut f, zip).map_err(|e| format!("备份文件失败: {}", e))?;
    Ok(())
}

fn add_dir_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.is_symlink() {
        return Err("附件目录异常，已停止备份".into());
    }
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = format!("{}/{}", prefix, entry.file_name().to_string_lossy());
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            add_dir_to_zip(zip, &path, &name, options)?;
        } else if kind.is_file() {
            add_file_to_zip(zip, &name, &path, options)?;
        } else {
            return Err("附件目录存在链接或特殊文件，已停止备份".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("clipnote-backup-test-{}", name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn failed_backup_keeps_previous_archive_and_live_database() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let db = root.join("clipnote.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE clipboard_history(id INTEGER)").unwrap();
        let archive = root.join("backup.zip");
        create_backup(root, &conn, &archive).unwrap();
        let original = std::fs::read(&archive).unwrap();
        assert!(create_backup(root, &conn, &db).is_err());
        std::fs::write(root.join("attachments"), b"not a directory").unwrap();
        assert!(create_backup(root, &conn, &archive).is_err());
        assert_eq!(std::fs::read(&archive).unwrap(), original);
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 3);
        std::fs::remove_file(root.join("attachments")).unwrap();
        std::fs::create_dir(root.join("attachments")).unwrap();
        assert!(create_backup(root, &conn, &root.join("attachments/b.zip")).is_err());
        create_backup(root, &conn, &archive).unwrap();
    }

    #[test]
    fn busy_checkpoint_does_not_publish_an_incomplete_backup() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("clipnote.db");
        let writer = rusqlite::Connection::open(&db).unwrap();
        writer.busy_timeout(std::time::Duration::ZERO).unwrap();
        writer.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE clipboard_history(id INTEGER);").unwrap();
        let reader = rusqlite::Connection::open(&db).unwrap();
        reader.execute_batch("BEGIN; SELECT * FROM clipboard_history;").unwrap();
        writer.execute_batch("INSERT INTO clipboard_history VALUES(1)").unwrap();
        let file = dir.path().join("busy.zip");
        assert!(create_backup(dir.path(), &writer, &file).is_err());
        assert!(!file.exists());
        reader.execute_batch("ROLLBACK").unwrap();
        create_backup(dir.path(), &writer, &file).unwrap();
    }

    #[test]
    fn restore_replaces_database_and_attachments() {
        let src = temp_dir("src");
        std::fs::create_dir_all(src.join("attachments")).unwrap();
        let conn = rusqlite::Connection::open(src.join("clipnote.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE clipboard_history (id INTEGER PRIMARY KEY, content TEXT);
             INSERT INTO clipboard_history (content) VALUES ('from backup');",
        )
        .unwrap();
        std::fs::write(src.join("attachments/a.png"), b"png").unwrap();

        let archive = src.join("backup.zip");
        create_backup(&src, &conn, &archive).unwrap();
        drop(conn);

        // The target holds different data, which the restore must replace.
        let dst = temp_dir("dst");
        std::fs::create_dir_all(dst.join("attachments")).unwrap();
        let dst_conn = rusqlite::Connection::open(dst.join("clipnote.db")).unwrap();
        dst_conn
            .execute_batch(
                "CREATE TABLE clipboard_history (id INTEGER PRIMARY KEY, content TEXT);
                 INSERT INTO clipboard_history (content) VALUES ('old local');",
            )
            .unwrap();
        drop(dst_conn);
        std::fs::write(dst.join("attachments/old.png"), b"old").unwrap();
        // A stale WAL belonging to the replaced database must not survive.
        std::fs::write(dst.join("clipnote.db-wal"), b"stale").unwrap();

        restore_backup(&dst, &archive).unwrap();

        let restored = rusqlite::Connection::open(dst.join("clipnote.db")).unwrap();
        let content: String = restored
            .query_row("SELECT content FROM clipboard_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(content, "from backup");
        finish_restore(&dst).unwrap();
        drop(restored);

        assert!(dst.join("attachments/a.png").exists(), "backup attachments must be installed");
        assert!(!dst.join("attachments/old.png").exists(), "old attachments must be replaced");
        assert!(!dst.join("clipnote.db-wal").exists(), "stale WAL must be removed");

        // The previous database is kept on purpose as a manual-recovery net.
        let kept = std::fs::read_dir(&dst)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("clipnote.db.before-restore-")
            })
            .count();
        assert_eq!(kept, 1, "the replaced database should be kept once");

        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dst);
    }

    #[cfg(windows)]
    #[test]
    fn locked_live_db_blocks_swap_without_losing_files() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("locked");
        let db = dir.join("clipnote.db");
        std::fs::write(&db, b"original").unwrap();
        std::fs::create_dir(dir.join("attachments")).unwrap();
        std::fs::write(dir.join("attachments/image"), b"original image").unwrap();
        std::fs::create_dir(dir.join(".restore-staging")).unwrap();
        std::fs::write(dir.join(".restore-staging/clipnote.db"), b"replacement").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&db).unwrap();
        assert!(install_staged(&dir, true).is_err());
        rollback_pending(&dir).unwrap();
        drop(lock);
        assert_eq!(std::fs::read(db).unwrap(), b"original");
        assert_eq!(std::fs::read(dir.join("attachments/image")).unwrap(), b"original image");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restart_reverses_each_interrupted_swap_step() {
        for step in 0..=4 {
            let dir = temp_dir(&format!("interrupted-{}", step));
            let db = dir.join("clipnote.db");
            let files = dir.join("attachments");
            std::fs::write(&db, b"old").unwrap();
            std::fs::create_dir(&files).unwrap();
            std::fs::write(files.join("a"), b"old image").unwrap();
            let marker = PendingRestore { stamp: 123, replace_files: true, had_files: true };
            std::fs::write(dir.join(PENDING), serde_json::to_vec(&marker).unwrap()).unwrap();
            if step >= 1 {
                std::fs::rename(&db, dir.join("clipnote.db.before-restore-123")).unwrap();
            }
            if step >= 2 {
                std::fs::rename(&files, dir.join("attachments.before-restore-123")).unwrap();
            }
            if step >= 3 {
                std::fs::write(&db, b"new").unwrap();
            }
            if step >= 4 {
                std::fs::create_dir(&files).unwrap();
                std::fs::write(files.join("a"), b"new image").unwrap();
            }
            recover_missing_database(&dir).unwrap();
            recover_missing_database(&dir).unwrap();
            assert_eq!(std::fs::read(db).unwrap(), b"old");
            assert_eq!(std::fs::read(files.join("a")).unwrap(), b"old image");
            assert!(!dir.join(PENDING).exists());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn sqlite_header_alone_is_not_a_valid_backup() {
        let dir = temp_dir("truncated");
        let path = dir.join("backup.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("manifest.json", SimpleFileOptions::default()).unwrap();
        zip.write_all(br#"{"version":1}"#).unwrap();
        zip.start_file("clipnote.db", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"SQLite format 3\0").unwrap();
        zip.finish().unwrap();
        std::fs::write(dir.join("clipnote.db"), b"original").unwrap();
        std::fs::create_dir(dir.join("attachments")).unwrap();
        std::fs::write(dir.join("attachments/a"), b"keep").unwrap();
        assert!(restore_backup(&dir, &path).is_err());
        assert_eq!(std::fs::read(dir.join("clipnote.db")).unwrap(), b"original");
        assert_eq!(std::fs::read(dir.join("attachments/a")).unwrap(), b"keep");
        assert!(!dir.join(".restore-staging").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_backup_leaves_the_live_data_untouched() {
        let src = temp_dir("corrupt-src");
        {
            let file = std::fs::File::create(src.join("backup.zip")).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("manifest.json", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(br#"{"version":1}"#).unwrap();
            zip.finish().unwrap();
        }

        let dst = temp_dir("corrupt-dst");
        std::fs::create_dir_all(dst.join("attachments")).unwrap();
        let conn = rusqlite::Connection::open(dst.join("clipnote.db")).unwrap();
        conn.execute_batch("CREATE TABLE t (x INTEGER);").unwrap();
        drop(conn);
        std::fs::write(dst.join("attachments/keep.png"), b"keep").unwrap();

        let err = restore_backup(&dst, &src.join("backup.zip")).unwrap_err();
        assert!(err.contains("clipnote.db"), "unexpected error: {}", err);

        assert!(dst.join("clipnote.db").exists(), "live database must survive");
        assert!(
            dst.join("attachments/keep.png").exists(),
            "live attachments must survive"
        );
        assert!(
            !dst.join(".restore-staging").exists(),
            "staging directory must be cleaned up"
        );

        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dst);
    }
}
