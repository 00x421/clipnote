// SPDX-License-Identifier: GPL-3.0-or-later
use super::{remove_orphan_attachment, ClipboardRepo, Connection};
use rusqlite::params;

const WEEK: i64 = 7 * 86400;
const FIELDS: &str = "content,content_type,source_app,timestamp,preview,content_hash,tags,
    is_pinned,use_count,rich_content,html_content,link_title,favicon_url,created_at";

#[derive(serde::Serialize)]
pub struct TrashItem {
    id: i64,
    deleted_at: i64,
    content_type: String,
    preview: String,
    source_app: String,
    is_pinned: bool,
}

fn sensitive(tags: &str) -> bool {
    serde_json::from_str::<Vec<String>>(tags).map_or(true, |tags| {
        tags.iter()
            .any(|t| matches!(t.to_lowercase().as_str(), "sensitive" | "password" | "密码"))
    })
}

// Mirrors the pipeline classification: a rule enabled after the row was
// captured still decides whether its text may be stored or kept in the bin.
fn privacy_flags(content: &str, tags: &str) -> bool {
    sensitive(tags)
        || crate::services::sensitive_detector::detect_sensitive(
            content,
            &crate::global_state::get_privacy_categories(),
            &crate::global_state::get_custom_sensitive_patterns(),
        )
}

// Never unlink a user's original file. Keep shared attachments alive until the last reference.
pub(crate) fn cleanup_image(conn: &Connection, raw: &str) {
    let path = crate::infrastructure::encryption::maybe_decrypt(raw);
    let file = std::path::Path::new(&path);
    let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    // Encrypted rows must be decrypted to learn which file they point at; a
    // `dpapi:%` prefix check would treat every file as referenced.
    let Ok(mut stmt) = conn.prepare(
        "SELECT content FROM clipboard_history WHERE content_type='image'
         UNION ALL SELECT content FROM clipboard_trash WHERE content_type='image'",
    ) else {
        return;
    };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else {
        return;
    };
    for row in rows {
        let Ok(other) = row else { return }; // unknown reference: keep the file
        let plain = crate::infrastructure::encryption::maybe_decrypt(&other);
        if std::path::Path::new(&plain)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return;
        }
    }
    let target = if file.parent() == Some(std::path::Path::new("attachments")) {
        crate::global_state::get_current_data_dir().join(file)
    } else {
        file.to_owned()
    };
    remove_orphan_attachment(&target.to_string_lossy(), "");
}

impl ClipboardRepo {
    pub fn trash_entries(
        &self,
        ids: &[i64],
        confirmed: &[i64],
        pinned_ids: &[i64],
    ) -> Result<Vec<i64>, String> {
        let mut db = self.db.lock().map_err(|e| e.to_string())?;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        let mut archived = Vec::new();
        let mut files = Vec::new();
        let sql = format!(
            "INSERT INTO clipboard_trash(id,deleted_at,{FIELDS})
             SELECT id,unixepoch(),{FIELDS} FROM clipboard_history WHERE id=?"
        );
        for &id in ids {
            let (content, hash, kind, tags, secret, pinned): (String, i64, String, String, bool, bool) = tx.query_row(
                "SELECT content,content_hash,content_type,tags,is_sensitive,is_pinned FROM clipboard_history WHERE id=?",
                [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))
                .map_err(|_| "记录已变化，请刷新后重试")?;
            let private = secret || privacy_flags(&content, &tags);
            if (private && !confirmed.contains(&id)) || (pinned && !pinned_ids.contains(&id)) {
                return Err("请重新确认删除".into());
            }
            if private {
                if kind == "image" {
                    files.push(content);
                }
            } else {
                tx.execute(&sql, [id]).map_err(|e| e.to_string())?;
                archived.push(id);
            }
            tx.execute("DELETE FROM entry_tags WHERE entry_id=?", [id])
                .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM clipboard_history WHERE id=?", [id])
                .map_err(|e| e.to_string())?;
            if !private {
                crate::services::cloud_sync::record_tombstone(&tx, hash, &kind);
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        for path in files {
            cleanup_image(&db, &path);
        }
        Ok(archived)
    }

    pub fn trash_image(&self, id: i64) -> Option<String> {
        let db = self.read_db.lock().ok()?;
        db.query_row("SELECT content FROM clipboard_trash WHERE id=? AND content_type='image' AND deleted_at>unixepoch()-?",
          params![id,WEEK], |r| r.get::<_,String>(0)).ok()
          .map(|path| self.maybe_decrypt_text(&path))
    }

    pub fn list_trash(&self) -> Result<Vec<TrashItem>, String> {
        let db = self.read_db.lock().map_err(|e| e.to_string())?;
        let mut stmt = db
            .prepare(
                "SELECT id,deleted_at,content_type,substr(preview,1,160),
              coalesce(source_app,''),is_pinned FROM clipboard_trash
              WHERE deleted_at>unixepoch()-? ORDER BY deleted_at DESC,id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([WEEK], |r| {
                Ok(TrashItem {
                    id: r.get(0)?,
                    deleted_at: r.get(1)?,
                    content_type: r.get(2)?,
                    preview: crate::infrastructure::encryption::maybe_decrypt(
                        &r.get::<_, String>(3)?,
                    ),
                    source_app: r.get(4)?,
                    is_pinned: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    pub fn restore_trash(&self, ids: &[i64]) -> Result<usize, String> {
        let mut db = self.db.lock().map_err(|e| e.to_string())?;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        // Allocate a fresh history ID so WebDAV's upload cursor sees the restore.
        let sql = format!(
            "INSERT INTO clipboard_history({FIELDS})
            SELECT {FIELDS} FROM clipboard_trash t WHERE id=?1 AND deleted_at>unixepoch()-?2
            AND NOT EXISTS(SELECT 1 FROM clipboard_history h WHERE h.content_hash=t.content_hash
            AND h.content_type=t.content_type AND (t.content_hash<>0 OR h.content=t.content))"
        );
        let mut count = 0;
        for &id in ids {
            // A row whose text now matches an enabled rule must not come back
            // in the clear; it stays in the bin for the user to purge.
            let Ok((content, tags)): Result<(String, String), _> = tx.query_row(
                "SELECT content,tags FROM clipboard_trash WHERE id=? AND deleted_at>unixepoch()-?",
                params![id, WEEK], |r| Ok((r.get(0)?, r.get(1)?)),
            ) else {
                continue;
            };
            if privacy_flags(&content, &tags) {
                continue;
            }
            if tx
                .execute(&sql, params![id, WEEK])
                .map_err(|e| e.to_string())?
                == 0
            {
                continue;
            }
            let new_id = tx.last_insert_rowid();
            tx.execute("INSERT OR IGNORE INTO entry_tags(entry_id,tag)
                SELECT ?1,value FROM clipboard_history,json_each(tags) WHERE clipboard_history.id=?1",
                [new_id]).map_err(|e|e.to_string())?;
            tx.execute("DELETE FROM sync_tombstones WHERE content_hash=(SELECT content_hash FROM clipboard_trash WHERE id=?)",
                [id]).map_err(|e|e.to_string())?;
            tx.execute("DELETE FROM clipboard_trash WHERE id=?", [id])
                .map_err(|e| e.to_string())?;
            count += 1;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(count)
    }

    pub fn purge_trash(&self, ids: &[i64]) -> Result<(), String> {
        let mut db = self.db.lock().map_err(|e| e.to_string())?;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        {
            let mut stmt = tx
                .prepare(
                    "DELETE FROM clipboard_trash WHERE id=? RETURNING
                CASE WHEN content_type='image' THEN content END",
                )
                .map_err(|e| e.to_string())?;
            for &id in ids {
                use rusqlite::OptionalExtension;
                if let Some(path) = stmt
                    .query_row([id], |r| r.get::<_, Option<String>>(0))
                    .optional()
                    .map_err(|e| e.to_string())?
                    .flatten()
                {
                    files.push(path);
                }
            }
        }
        files.extend(
            tx.prepare(
                "SELECT content FROM clipboard_trash
                 WHERE deleted_at<=unixepoch()-? AND content_type='image'",
            )
            .and_then(|mut s| {
                s.query_map([WEEK], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .unwrap_or_default(),
        );
        tx.execute(
            "DELETE FROM clipboard_trash WHERE deleted_at<=unixepoch()-?",
            [WEEK],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        for path in files {
            cleanup_image(&db, &path);
        }
        Ok(())
    }
    /// Empty the whole bin at once, including rows past the seven-day window
    /// `list_trash` shows (those are already un-recoverable, they just linger
    /// until something purges them). Takes the same pre-cleanup snapshot as
    /// every other destructive cleanup; an empty bin returns early.
    pub fn clear_trash(&self) -> Result<u64, String> {
        // Same rule as `clear_history`: a restore must not slip between the
        // snapshot and the delete.
        let _job = crate::services::backup_center::lock_cleanup_job()?;
        let pending: i64 = {
            let conn = self.read_db.lock().map_err(|e| e.to_string())?;
            conn.query_row("SELECT COUNT(*) FROM clipboard_trash", [], |r| r.get(0))
                .map_err(|e| e.to_string())?
        };
        if pending == 0 {
            return Ok(0);
        }
        self.snapshot_before_cleanup()?;
        let db = self.db.lock().map_err(|e| e.to_string())?;
        let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
        let deleted = tx
            .execute("DELETE FROM clipboard_trash", [])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        // A file survives as long as some history row still points at it. The
        // shared sweep judges that for every attachment in one pass (instead of
        // one full scan per deleted image, which held the write lock for
        // O(images x rows)); it takes its own DB lock, so the guard goes first.
        drop(db);
        let _ = self.sweep_orphan_attachments();
        Ok(deleted as u64)
    }
}
