use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipArchive;

const BACKUP_VERSION: u32 = 1;

pub fn create_backup(data_dir: &Path, db: &rusqlite::Connection, to_path: &Path) -> Result<(), String> {
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .map_err(|e| format!("数据库检查点失败: {}", e))?;

    let file = std::fs::File::create(to_path)
        .map_err(|e| format!("创建备份文件失败: {}", e))?;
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

    let db_path = data_dir.join("clipnote.db");
    if db_path.exists() {
        add_file_to_zip(&mut zip, "clipnote.db", &db_path, options)?;
    }

    let attachments_dir = data_dir.join("attachments");
    if attachments_dir.exists() {
        add_dir_to_zip(&mut zip, &attachments_dir, "attachments", options)?;
    }

    zip.finish().map_err(|e| format!("完成备份失败: {}", e))?;
    Ok(())
}

/// Remove the WAL sidecar files.
///
/// Call this only after every connection to `clipnote.db` has been closed. A
/// restore swaps the database file underneath an app that just wrote to it, and
/// leaving a stale `-wal`/`-shm` pair next to the new file is how a "restored"
/// database ends up holding a mix of old and new pages.
pub fn remove_wal_sidecars(data_dir: &Path) {
    for name in ["clipnote.db-wal", "clipnote.db-shm"] {
        let path = data_dir.join(name);
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
    }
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
    {
        let mut header = [0u8; 16];
        let mut f = std::fs::File::open(&staged_db)
            .map_err(|e| format!("读取备份数据库失败: {}", e))?;
        f.read_exact(&mut header)
            .map_err(|e| format!("读取备份数据库失败: {}", e))?;
        if &header != b"SQLite format 3\0" {
            let _ = std::fs::remove_dir_all(&staging);
            return Err("备份中的数据库文件已损坏".to_string());
        }
    }

    // ── 4. Swap, holding on to the previous state until the new one is in place ──
    remove_wal_sidecars(data_dir);

    let db_path = data_dir.join("clipnote.db");
    let attachments_dir = data_dir.join("attachments");
    let stamp = crate::domain::models::now_timestamp();
    let db_backup = data_dir.join(format!("clipnote.db.before-restore-{}", stamp));
    let attachments_backup =
        data_dir.join(format!("attachments.before-restore-{}", stamp));

    if db_path.exists() {
        std::fs::rename(&db_path, &db_backup)
            .map_err(|e| format!("备份当前数据库失败: {}", e))?;
    }
    if attachments_dir.exists() {
        if let Err(e) = std::fs::rename(&attachments_dir, &attachments_backup) {
            let _ = std::fs::rename(&db_backup, &db_path);
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("备份当前附件目录失败: {}", e));
        }
    }

    let install = || -> Result<(), String> {
        std::fs::rename(&staged_db, &db_path)
            .map_err(|e| format!("写入恢复的数据库失败: {}", e))?;
        let staged_attachments = staging.join("attachments");
        if staged_attachments.exists() {
            std::fs::rename(&staged_attachments, &attachments_dir)
                .map_err(|e| format!("写入恢复的附件失败: {}", e))?;
        }
        Ok(())
    };

    if let Err(e) = install() {
        // Put the pre-restore state back so a failed restore is a no-op.
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&attachments_dir);
        if db_backup.exists() {
            let _ = std::fs::rename(&db_backup, &db_path);
        }
        if attachments_backup.exists() {
            let _ = std::fs::rename(&attachments_backup, &attachments_dir);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("{}（已回滚到恢复前的数据）", e));
    }

    let _ = std::fs::remove_dir_all(&staging);
    // Keep the pre-restore state as a recovery net: a database without its
    // attachments is useless for the image rows it references. Only the newest
    // pair is kept — otherwise each restore would leave a full extra copy of the
    // data dir behind.
    prune_before_restore(data_dir);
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
pub fn recover_missing_database(data_dir: &Path) {
    if data_dir.join("clipnote.db").exists() {
        return;
    }

    let mut candidates: Vec<String> = std::fs::read_dir(data_dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    name.strip_prefix("clipnote.db.before-restore-")
                        .map(|stamp| stamp.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    candidates.sort();

    if let Some(newest) = candidates.last() {
        let from = data_dir.join(format!("clipnote.db.before-restore-{}", newest));
        match std::fs::rename(&from, data_dir.join("clipnote.db")) {
            Ok(()) => log::warn!(
                "clipnote.db was missing (interrupted restore?); recovered {}",
                from.display()
            ),
            Err(e) => log::error!("Failed to recover {}: {}", from.display(), e),
        }
    }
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
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .map_err(|e| format!("读取文件失败: {}", e))?;
    zip.write_all(&buf)
        .map_err(|e| format!("写入文件失败: {}", e))?;
    Ok(())
}

fn add_dir_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = format!("{}/{}", prefix, entry.file_name().to_string_lossy());
        if path.is_dir() {
            add_dir_to_zip(zip, &path, &name, options)?;
        } else {
            add_file_to_zip(zip, &name, &path, options)?;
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
