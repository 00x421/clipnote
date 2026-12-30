// SPDX-License-Identifier: GPL-3.0-or-later
use crate::domain::models::*;
use crate::infrastructure::encryption;
use crate::infrastructure::repository::tag_repo::TagRepo;
use rusqlite::{params, Connection};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

struct RowData {
    id: i64,
    content_raw: String,
    content_type: String,
    source_app: String,
    timestamp: i64,
    preview_raw: String,
    content_hash: i64,
    tags: Vec<String>,
    is_pinned: bool,
    use_count: i32,
    rich_content: String,
    is_sensitive: bool,
    html_content: Option<String>,
    link_title: String,
    favicon_url: String,
    created_at: i64,
}

const ENCRYPT_PREFIX: &str = crate::infrastructure::encryption::ENCRYPT_PREFIX;

// Both capacity and age limits are per-device. Gate the outbox triggers
// inside the same transaction as the deletes so rollback also restores the gate.
fn local_cleanup<T>(
    conn: &Connection,
    run: impl FnOnce(&Connection) -> Result<T, String>,
) -> Result<T, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute("UPDATE sync_live_state SET apply_depth = apply_depth + 1 WHERE id = 1", [])
        .map_err(|e| e.to_string())?;
    let result = run(&tx)?;
    tx.execute("UPDATE sync_live_state SET apply_depth = apply_depth - 1 WHERE id = 1", [])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(result)
}

/// Attachment files on disk, and the part of them no row references any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AttachmentUsage {
    pub files: u64,
    pub bytes: u64,
    pub orphan_files: u64,
    pub orphan_bytes: u64,
}

struct OrphanFile {
    path: std::path::PathBuf,
    size: u64,
}

struct AttachmentScan {
    files: u64,
    bytes: u64,
    orphans: Vec<OrphanFile>,
}

/// (files, bytes) directly inside the attachments folder, no DB needed.
fn attachment_dir_files(dir: &std::path::Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_file() {
                files += 1;
                bytes += meta.len();
            }
        }
    }
    (files, bytes)
}

pub struct ClipboardRepo {
    db: Arc<Mutex<Connection>>,
    read_db: Arc<Mutex<Connection>>,
    tag_repo: TagRepo,
}

pub mod trash;

impl ClipboardRepo {
    pub fn new(db: Arc<Mutex<Connection>>, read_db: Arc<Mutex<Connection>>, tag_repo: TagRepo) -> Self {
        Self { db, read_db, tag_repo }
    }

    fn maybe_decrypt_text(&self, value: &str) -> String {
        encryption::maybe_decrypt(value)
    }

    fn parse_row(&self, row: &rusqlite::Row) -> rusqlite::Result<RowData> {
        let content_raw: String = row.get(1)?;
        let content_type: String = row.get(2)?;
        let tags_str: String = row.get(7)?;
        let mut tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let rich_raw: String = row.get(10).unwrap_or_default();
        let is_sensitive: i32 = row.get(11).unwrap_or(0);
        let html_raw: Option<String> = row.get(12).unwrap_or(None);

        if is_sensitive == 1 && !tags.iter().any(|t| t.eq_ignore_ascii_case("sensitive")) {
            tags.push("sensitive".to_string());
        }

        let html_content = html_raw.map(|h| self.maybe_decrypt_text(&h));
        let rich_content = if rich_raw.is_empty() { String::new() } else { self.maybe_decrypt_text(&rich_raw) };
        let preview_raw: String = row.get(5)?;
        let preview_decrypted = self.maybe_decrypt_text(&preview_raw);

        Ok(RowData {
            id: row.get(0)?,
            content_raw,
            content_type,
            source_app: row.get(3)?,
            timestamp: row.get(4)?,
            preview_raw: preview_decrypted,
            content_hash: row.get(6)?,
            tags,
            is_pinned: row.get::<_, i32>(8)? == 1,
            use_count: row.get(9)?,
            rich_content,
            is_sensitive: is_sensitive == 1,
            html_content,
            link_title: row.get(13).unwrap_or_default(),
            favicon_url: row.get(14).unwrap_or_default(),
            created_at: row.get(15).unwrap_or_else(|_| row.get::<_, i64>(4).unwrap_or(0)),
        })
    }

    fn row_to_entry(&self, row: &rusqlite::Row, truncate: bool) -> rusqlite::Result<ClipboardEntry> {
        let d = self.parse_row(row)?;
        let content = self.maybe_decrypt_text(&d.content_raw);
        Ok(ClipboardEntry {
            id: d.id,
            content: if truncate { truncate_content(&content, &d.content_type) } else { content },
            content_type: d.content_type,
            source_app: d.source_app,
            timestamp: d.timestamp,
            preview: d.preview_raw,
            content_hash: d.content_hash,
            tags: d.tags,
            is_pinned: d.is_pinned,
            use_count: d.use_count,
            is_external: is_image_content(&d.content_raw),
            rich_content: d.rich_content,
            is_sensitive: d.is_sensitive,
            html_content: d.html_content,
            link_title: d.link_title,
            favicon_url: d.favicon_url,
            created_at: d.created_at,
        })
    }

    // Count the entire library without reading the (potentially encrypted) payloads.
    pub fn history_counts(&self) -> Result<Vec<(String, String, i64, i64)>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT content_type, COALESCE(NULLIF(source_app, ''), '未知'), COUNT(*), SUM(is_pinned)
             FROM clipboard_history GROUP BY 1, 2"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_history(
        &self,
        limit: i32,
        offset: i32,
        content_type: Option<&str>,
        source_app: Option<&str>,
        pinned_only: bool,
    ) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;

        let mut conditions = Vec::new();
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        let mut idx = 1;

        if let Some(ct) = content_type {
            conditions.push(if ct == "text" {
                format!("content_type IN (?{}, 'rich_text')", idx)
            } else {
                format!("content_type = ?{}", idx)
            });
            param_values.push(Box::new(ct.to_string()));
            idx += 1;
        }
        if let Some(app) = source_app {
            conditions.push(if app == "未知" {
                format!("COALESCE(NULLIF(source_app, ''), '未知') = ?{}", idx)
            } else {
                format!("source_app = ?{}", idx)
            });
            param_values.push(Box::new(app.to_string()));
            idx += 1;
        }
        if pinned_only {
            conditions.push("is_pinned = 1".to_string());
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        let query = format!(
            "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, html_content, link_title, favicon_url, created_at
             FROM clipboard_history
             {} ORDER BY is_pinned DESC, timestamp DESC, id DESC
             LIMIT ?{} OFFSET ?{}",
            where_clause, idx, idx + 1
        );

        param_values.push(Box::new(limit));
        param_values.push(Box::new(offset));

        let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        let entries: Vec<ClipboardEntry> = stmt
            .query_map(param_refs.as_slice(), |row| self.row_to_entry(row, true))
            .map_err(|e| e.to_string())?
            .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse history row: {:?}", r); } r.ok() })
            .collect();

        Ok(super::filter_missing_images(entries, &self.db))
    }

    pub fn add_clipboard(&self, request: &AddClipboardRequest) -> Result<i64, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;

        // Determine if encryption is needed
        let should_encrypt = request.is_sensitive.unwrap_or(false);

        let mut final_content = request.content.clone();
        let mut final_preview = request.preview.clone();
        let mut final_html = request.html_content.clone();
        let mut final_rich = request.rich_content.clone();

        if should_encrypt {
            final_content = encryption::protect(&final_content)?;
            final_preview = encryption::protect(&final_preview)?;
            final_html = final_html.map(|h| encryption::protect(&h)).transpose()?;
            final_rich = final_rich.map(|r| encryption::protect(&r)).transpose()?;
        }

        // Prefer the hash the pipeline already computed — for image entries it
        // comes from the in-memory RGBA buffer, so recomputing here would mean
        // reading and fully decoding the PNG again for the same value. The
        // local computation stays as a fallback for callers that omit it.
        let hash = match request.content_hash {
            Some(h) => h,
            None if request.content_type == "image" => {
                crate::services::clipboard_listener::calc_visual_hash_from_path(&request.content) as i64
            }
            None => calc_hash(&request.content),
        };

        // Deduplication
        let existing: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, content FROM clipboard_history WHERE content_hash = ?1",
                params![hash],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();

        if let Some((id, kept_content)) = existing {
            // A new privacy rule can classify an existing plain entry as sensitive.
            if should_encrypt {
                self.encrypt_entry_with_conn(&conn, id)?;
            }
            conn.execute(
                "UPDATE clipboard_history SET timestamp = ?1, source_app = ?2, use_count = use_count + 1 WHERE id = ?3",
                params![now_timestamp(), request.source_app, id],
            )
            .map_err(|e| e.to_string())?;

            // The pipeline writes every clipboard image to disk before the hash
            // can be compared, so a dedup hit leaves that fresh file with no
            // row pointing at it. Drop it instead of leaking one per copy.
            if request.content_type == "image" {
                drop(conn);
                remove_orphan_attachment(&request.content, &kept_content);
            }
            return Ok(id);
        }

        let rich = final_rich.as_deref().unwrap_or("");
        let sensitive = if request.is_sensitive.unwrap_or(false) { 1 } else { 0 };

        conn.execute(
            "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, html_content, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 1, ?8, ?9, ?10, ?4)",
            params![
                final_content,
                request.content_type,
                request.source_app,
                now_timestamp(),
                final_preview,
                hash,
                if sensitive == 1 { r#"["sensitive"]"# } else { "[]" },
                rich,
                sensitive,
                final_html,
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(conn.last_insert_rowid())
    }

    pub fn toggle_pin(&self, id: i64, pinned: bool) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET is_pinned = ?1 WHERE id = ?2",
            params![if pinned { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn search_history(
        &self,
        query: &str,
        limit: i32,
        content_type: Option<&str>,
        source_app: Option<&str>,
    ) -> Result<Vec<ClipboardEntry>, String> {
        let use_fts = search_terms(query).iter().any(|t| t.chars().count() >= 3);

        let entries = if use_fts {
            match self.search_with_fts(query, limit, content_type, source_app) {
                Ok(Some(rows)) => rows,
                _ => self.search_with_like(query, limit, content_type, source_app)?,
            }
        } else {
            self.search_with_like(query, limit, content_type, source_app)?
        };

        Ok(super::filter_missing_images(entries, &self.db))
    }

    fn search_with_fts(
        &self,
        query: &str,
        limit: i32,
        content_type: Option<&str>,
        source_app: Option<&str>,
    ) -> Result<Option<Vec<ClipboardEntry>>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;

        let entries = self.search_terms_sql(&conn, query, limit, content_type, source_app, true)?;
        // Fall back for unverified indexes.
        if entries.is_empty() && (!conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_temp_master WHERE name='clip_trigram_ready')",
            [], |r| r.get::<_, bool>(0),
        ).unwrap_or(false)) {
            return Ok(None);
        }
        Ok(Some(entries))
    }

    fn search_with_like(
        &self,
        query: &str,
        limit: i32,
        content_type: Option<&str>,
        source_app: Option<&str>,
    ) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        self.search_terms_sql(&conn, query, limit, content_type, source_app, false)
    }

    fn search_terms_sql(
        &self,
        conn: &rusqlite::Connection,
        query: &str,
        limit: i32,
        content_type: Option<&str>,
        source_app: Option<&str>,
        indexed: bool,
    ) -> Result<Vec<ClipboardEntry>, String> {
        let terms = search_terms(query);
        let mut conditions = Vec::new();
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        let mut indexed_terms = Vec::new();
        for term in &terms {
            if indexed && term.chars().count() >= 3 {
                indexed_terms.push(format!("\"{}\"", term.replace('"', "\"\"")));
            } else {
                let literal = term.replace('!', "!!").replace('%', "!%").replace('_', "!_");
                param_values.push(Box::new(format!("%{literal}%")));
                let i = param_values.len();
                conditions.push(format!(
                    "(cl.content LIKE ?{i} ESCAPE '!' OR cl.preview LIKE ?{i} ESCAPE '!' OR cl.tags LIKE ?{i} ESCAPE '!' OR cl.rich_content LIKE ?{i} ESCAPE '!')"
                ));
            }
        }
        if !indexed_terms.is_empty() {
            param_values.push(Box::new(indexed_terms.join(" AND ")));
            conditions.push(format!(
                "cl.id IN (SELECT rowid FROM clip_fts WHERE clip_fts MATCH ?{})", param_values.len()
            ));
        }
        let mut idx = param_values.len() + 1;
        let patterns: Vec<_> = terms.iter().filter_map(|term| {
            regex::RegexBuilder::new(&regex::escape(term))
                .case_insensitive(true).build().ok()
        }).collect();

        if let Some(ct) = content_type {
            conditions.push(if ct == "text" {
                format!("cl.content_type IN (?{}, 'rich_text')", idx)
            } else {
                format!("cl.content_type = ?{}", idx)
            });
            param_values.push(Box::new(ct.to_string()));
            idx += 1;
        }
        if let Some(app) = source_app {
            conditions.push(if app == "未知" {
                format!("COALESCE(NULLIF(cl.source_app, ''), '未知') = ?{}", idx)
            } else {
                format!("cl.source_app = ?{}", idx)
            });
            param_values.push(Box::new(app.to_string()));
            idx += 1;
        }

        let sql = format!(
            "SELECT cl.id, cl.content, cl.content_type, cl.source_app, cl.timestamp, cl.preview, cl.content_hash, cl.tags, cl.is_pinned, cl.use_count, cl.rich_content, cl.is_sensitive, cl.html_content, cl.link_title, cl.favicon_url
             FROM clipboard_history cl
             WHERE {} ORDER BY cl.is_pinned DESC, cl.timestamp DESC, cl.id DESC LIMIT ?{}",
            conditions.join(" AND "),
            idx
        );

        param_values.push(Box::new(limit));
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let entries = stmt
            .query_map(param_refs.as_slice(), |row| {
                let mut entry = self.row_to_entry(row, false)?;
                if !entry.is_sensitive {
                    if let Some(excerpt) = search_excerpt(&entry, &patterns) {
                        entry.preview = excerpt;
                    }
                }
                entry.content = truncate_content(&entry.content, &entry.content_type);
                Ok(entry)
            }).map_err(|e| e.to_string())?
            .collect::<Result<_, _>>().map_err(|e| e.to_string())?;

        Ok(entries)
    }

    pub fn update_tags(&self, id: i64, tags: Vec<String>) -> Result<(), String> {
        self.tag_repo.update_entry_tags(id, tags)
    }

    pub fn increment_use_count(&self, id: i64) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET use_count = use_count + 1, timestamp = ?1 WHERE id = ?2",
            params![now_timestamp(), id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_clipboard_detail(&self, id: i64) -> Result<ClipboardEntry, String> {
        let detail = self.read_db.lock().map_err(|e| e.to_string())?
            .query_row(
                "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, html_content, link_title, favicon_url, created_at
                 FROM clipboard_history WHERE id = ?1",
                params![id],
                |row| self.row_to_entry(row, false),
            )
            .map_err(|e| e.to_string())?;
        if detail.content_type == "image"
            && !detail.content.starts_with("data:")
            && !detail.content.starts_with("dpapi:")
        {
            let path = std::path::Path::new(&detail.content);
            if path.is_absolute() && !path.exists() {
                log::warn!("Removing stale image entry id={}: file not found", id);
                if let Ok(conn) = self.db.lock() {
                    let _ = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
                    let _ = conn.execute("DELETE FROM clipboard_history WHERE id = ?", params![id]);
                }
                return Err(format!("Image file not found for entry {}", id));
            }
        }
        Ok(detail)
    }

    pub fn get_entry_content(&self, id: i64) -> Result<Option<String>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        let result = conn.query_row(
            "SELECT content FROM clipboard_history WHERE id = ?",
            params![id],
            |row| row.get::<_, String>(0),
        );
        match result {
            Ok(content) => Ok(Some(self.maybe_decrypt_text(&content))),
            Err(_) => Ok(None),
        }
    }

    pub fn get_entry_content_and_type(&self, id: i64) -> Result<Option<(String, String)>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        let result = conn.query_row(
            "SELECT content, content_type FROM clipboard_history WHERE id = ?",
            params![id],
            |row| {
                let content: String = row.get(0)?;
                let content_type: String = row.get(1)?;
                Ok((content, content_type))
            },
        );
        match result {
            Ok((content, content_type)) => {
                Ok(Some((self.maybe_decrypt_text(&content), content_type)))
            }
            Err(_) => Ok(None),
        }
    }

    pub fn update_link_metadata(&self, id: i64, title: &str, favicon: &str) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET link_title = ?1, favicon_url = ?2 WHERE id = ?3",
            params![title, favicon, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Persist derived text (OCR output, etc.) into `rich_content`, honoring the
    /// sensitive-entry encryption invariant. Writing this field straight from a
    /// command layer would store plaintext on a flagged entry and then leak it
    /// to the UI, because every read path decrypts `rich_content`.
    pub fn set_rich_content(&self, id: i64, text: &str) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let is_sensitive: i32 = conn
            .query_row(
                "SELECT is_sensitive FROM clipboard_history WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .map_err(|e| format!("entry {} not found: {}", id, e))?;
        let stored = if is_sensitive == 1 {
            encryption::protect(text)?
        } else {
            text.to_string()
        };
        conn.execute(
            "UPDATE clipboard_history SET rich_content = ?1 WHERE id = ?2",
            params![stored, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn snapshot_before_cleanup(&self) -> Result<(), String> {
        let data_dir = crate::global_state::get_current_data_dir();
        // A restore swaps the database for an in-memory placeholder; a snapshot
        // taken now would be empty yet look restorable. Refuse instead of
        // returning Ok: the caller would go on to delete rows from whatever
        // database the connection holds once the restore releases it, with no
        // snapshot of that state.
        if crate::global_state::is_restore_in_progress() {
            return Err("正在恢复备份，请稍后再试".into());
        }

        let snapshots_dir = data_dir.join("snapshots");
        std::fs::create_dir_all(&snapshots_dir).map_err(|e| e.to_string())?;

        let snapshot_path = loop {
            let ts = now_timestamp();
            let candidate = snapshots_dir.join(format!("clipnote-pre-cleanup-{}.db", ts));
            if !candidate.exists() {
                break candidate;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        };

        let conn = self.db.lock().map_err(|e| e.to_string())?;
        // VACUUM INTO takes an SQL string literal; a data directory containing
        // a single quote must be escaped or every cleanup fails to snapshot.
        let target = snapshot_path.to_string_lossy().replace('\'', "''");
        conn.execute(&format!("VACUUM INTO '{}'", target), [])
            .map_err(|e| format!("VACUUM INTO failed: {}", e))?;
        drop(conn);

        // Rolling retention: keep last 5 snapshots
        let mut snaps: Vec<_> = std::fs::read_dir(&snapshots_dir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("db"))
            .collect();
        snaps.sort_by_key(|e| e.path().metadata().ok().and_then(|m| m.modified().ok()));
        while snaps.len() > 5 {
            if let Some(oldest) = snaps.first() {
                let _ = std::fs::remove_file(&oldest.path());
                snaps.remove(0);
            } else {
                break;
            }
        }
        Ok(())
    }

    pub fn cleanup_expired(&self, retention_days: i64) -> Result<u64, String> {
        if retention_days <= 0 {
            return Ok(0);
        }
        // A backup or restore is using the slot: skip this pass instead of
        // waiting for the restore to release the connection and then deleting
        // from the restored database without the snapshot below.
        let Some(_job) = crate::services::backup_center::try_job() else {
            return Ok(0);
        };

        self.snapshot_before_cleanup()?;

        let cutoff = now_timestamp() - (retention_days * 86400000);
        let conn = self.db.lock().map_err(|e| e.to_string())?;

        // Only the attachment sweep may unlink files after a successful commit.
        let total_deleted = local_cleanup(&conn, |tx| {
            tx.execute(
                "DELETE FROM entry_tags WHERE entry_id IN (
                    SELECT id FROM clipboard_history
                    WHERE is_pinned = 0 AND tags = '[]' AND timestamp < ?1
                )",
                [cutoff],
            ).map_err(|e| e.to_string())?;
            let mut total = 0;
            loop {
                let deleted = tx.execute(
                    "DELETE FROM clipboard_history WHERE id IN (
                        SELECT id FROM clipboard_history
                        WHERE is_pinned = 0 AND tags = '[]' AND timestamp < ?1 LIMIT 100
                    )",
                    [cutoff],
                ).map_err(|e| e.to_string())?;
                if deleted == 0 { break; }
                total += deleted as u64;
            }
            Ok(total)
        })?;

        // Sweep orphaned attachment files. The sweep takes its own DB lock, so
        // the write guard has to be released first (std Mutex is not reentrant).
        // It also handles synced rows, whose content is a relative path.
        drop(conn);
        let _ = self.sweep_orphan_attachments();

        Ok(total_deleted)
    }

    /// Permanently delete unpinned entries older than `days` days; `days <= 0`
    /// means every unpinned entry. Pinned entries always survive a date-based
    /// sweep — a bulk age rule has no business unpinning the user's bookmarks.
    ///
    /// Same local-only semantics as `cleanup_expired`: the deletes run inside
    /// `local_cleanup`, so live sync does not echo them as removals, and the
    /// orphan sweep after the commit unlinks the images only those rows owned.
    /// A pre-cleanup database snapshot is taken first; an empty selection
    /// returns early without paying for one.
    pub fn clear_history(&self, days: i64) -> Result<u64, String> {
        // Own the backup/restore slot for the whole sweep: without it a restore
        // can swap the connections between the snapshot and the deletes.
        let _job = crate::services::backup_center::lock_cleanup_job()?;
        let cutoff = (days > 0).then(|| now_timestamp() - days * 86_400_000);
        {
            let conn = self.read_db.lock().map_err(|e| e.to_string())?;
            let pending: i64 = match cutoff {
                Some(cutoff) => conn.query_row(
                    "SELECT COUNT(*) FROM clipboard_history WHERE is_pinned = 0 AND timestamp < ?1",
                    [cutoff],
                    |r| r.get(0),
                ),
                None => conn.query_row(
                    "SELECT COUNT(*) FROM clipboard_history WHERE is_pinned = 0",
                    [],
                    |r| r.get(0),
                ),
            }
            .map_err(|e| e.to_string())?;
            if pending == 0 {
                return Ok(0);
            }
        }
        self.snapshot_before_cleanup()?;

        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let total_deleted = local_cleanup(&conn, |tx| {
            // `entry_tags` first, while the rows that own them are still there
            // to select by: the batches below drain those rows.
            if let Some(cutoff) = cutoff {
                tx.execute(
                    "DELETE FROM entry_tags WHERE entry_id IN (
                        SELECT id FROM clipboard_history
                        WHERE is_pinned = 0 AND timestamp < ?1
                    )",
                    [cutoff],
                ).map_err(|e| e.to_string())?;
            } else {
                tx.execute(
                    "DELETE FROM entry_tags WHERE entry_id IN (
                        SELECT id FROM clipboard_history WHERE is_pinned = 0
                    )",
                    [],
                ).map_err(|e| e.to_string())?;
            }
            let mut total = 0u64;
            loop {
                let deleted = match cutoff {
                    Some(cutoff) => tx.execute(
                        "DELETE FROM clipboard_history WHERE id IN (
                            SELECT id FROM clipboard_history
                            WHERE is_pinned = 0 AND timestamp < ?1 LIMIT 100
                        )",
                        [cutoff],
                    ),
                    None => tx.execute(
                        "DELETE FROM clipboard_history WHERE id IN (
                            SELECT id FROM clipboard_history WHERE is_pinned = 0 LIMIT 100
                        )",
                        [],
                    ),
                }.map_err(|e| e.to_string())?;
                if deleted == 0 { break; }
                total += deleted as u64;
            }
            Ok(total)
        })?;
        // The sweep takes its own DB lock, so the write guard has to be dropped.
        drop(conn);
        let _ = self.sweep_orphan_attachments();
        Ok(total_deleted)
    }

    /// Enforce the `max_history` cap, evicting the oldest unpinned, untagged
    /// entries — at most `limit` per call, so a backlog never stalls the
    /// clipboard worker (the retention thread drains the rest).
    ///
    /// Eviction is deliberately **local-only**: it writes no sync tombstone,
    /// because a tombstone would delete the same rows on every peer, i.e. one
    /// device's capacity setting would wipe another device's history. This
    /// matches `cleanup_expired`, which never tombstones either.
    pub fn trim_to_max(&self, max_history: usize, limit: usize) -> Result<usize, String> {
        if max_history == 0 || limit == 0 {
            return Ok(0);
        }
        // Skip while a backup/restore owns the slot: retention's snapshot sits
        // outside this call, so trimming after a restore finished would evict
        // from the restored database with no snapshot of it.
        let Some(_job) = crate::services::backup_center::try_job() else {
            return Ok(0);
        };

        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let overflow = local_cleanup(&conn, |tx| {
            let mut stmt = tx.prepare(
                "SELECT id, CASE WHEN content_type = 'image' THEN content END
                 FROM clipboard_history WHERE is_pinned = 0 AND tags = '[]'
                 ORDER BY timestamp DESC, id DESC LIMIT ?1 OFFSET ?2",
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map(params![limit, max_history], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
            }).map_err(|e| e.to_string())?;
            let overflow = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
            for (id, _) in &overflow {
                tx.execute("DELETE FROM entry_tags WHERE entry_id = ?", [id])
                    .map_err(|e| e.to_string())?;
                tx.execute("DELETE FROM clipboard_history WHERE id = ?", [id])
                    .map_err(|e| e.to_string())?;
            }
            Ok(overflow)
        })?;
        for (_, path) in &overflow {
            if let Some(raw) = path {
                trash::cleanup_image(&conn, raw);
            }
        }
        Ok(overflow.len())
    }

    /// Total row count, so a caller can tell whether a trim pass is due.
    pub fn count_entries(&self) -> Result<i64, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        conn.query_row("SELECT COUNT(*) FROM clipboard_history", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    /// Count rows past the retention window without deleting anything, so a
    /// background caller can skip the snapshot that `cleanup_expired` takes.
    pub fn count_expired(&self, retention_days: i64) -> Result<i64, String> {
        if retention_days <= 0 {
            return Ok(0);
        }
        let cutoff = now_timestamp() - (retention_days * 86400000);
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT COUNT(*) FROM clipboard_history
             WHERE is_pinned = 0 AND tags = '[]' AND timestamp < ?1",
            params![cutoff],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())
    }

    /// Attachment files on disk and how much of them nothing references any more.
    ///
    /// Uses the same reference test and 60-second grace as the orphan sweep, so
    /// the reported orphans are what `sweep_orphan_attachments` will unlink; a
    /// row being written right now has its file spared from both counts.
    ///
    /// A row whose encrypted path cannot be decrypted (a database restored
    /// under another Windows account) makes the orphan comparison impossible.
    /// The sweep must refuse then, but these stats must not: the directory
    /// totals stay true, and orphans report zero so the cleanup stays off until
    /// someone can judge them.
    pub fn attachment_usage(&self) -> Result<AttachmentUsage, String> {
        match self.scan_attachments() {
            Ok(scan) => {
                let (orphan_files, orphan_bytes) = scan
                    .orphans
                    .iter()
                    .fold((0u64, 0u64), |(n, b), o| (n + 1, b + o.size));
                Ok(AttachmentUsage {
                    files: scan.files,
                    bytes: scan.bytes,
                    orphan_files,
                    orphan_bytes,
                })
            }
            Err(e) => {
                log::warn!("attachment usage: {}", e);
                let (files, bytes) = attachment_dir_files(
                    &crate::global_state::get_current_data_dir().join("attachments"),
                );
                Ok(AttachmentUsage {
                    files,
                    bytes,
                    orphan_files: 0,
                    orphan_bytes: 0,
                })
            }
        }
    }

    /// Delete attachment files that no row points at.
    ///
    /// Older builds could leave orphans behind (a dedup hit used to keep both
    /// files) so this runs at startup, after every cleanup and from the storage
    /// panel. Two details keep it safe: the comparison uses the *file name*,
    /// because synced rows store `attachments/sync_<hash>.png` relative paths
    /// while local rows store absolute ones; and files younger than 60s are
    /// spared, since `transform` writes the PNG before the row exists and a
    /// sweep racing it would delete live data.
    pub fn sweep_orphan_attachments(&self) -> Result<usize, String> {
        let attachments = crate::global_state::get_current_data_dir().join("attachments");
        let scan = self.scan_attachments()?;
        let mut removed = 0;
        for orphan in scan.orphans {
            // Re-checked per file: a restore can start (or the data dir move)
            // between sampling the rows and unlinking the last file.
            if crate::global_state::is_restore_in_progress()
                || crate::global_state::get_current_data_dir().join("attachments") != attachments
            {
                break;
            }
            if std::fs::remove_file(&orphan.path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// List the attachments directory and decide which files nothing references.
    ///
    /// Shared by the sweep and the usage stats so the two can never disagree
    /// about what an orphan is.
    fn scan_attachments(&self) -> Result<AttachmentScan, String> {
        let mut scan = AttachmentScan { files: 0, bytes: 0, orphans: Vec::new() };
        // During a restore the connections are in-memory placeholders with no
        // rows, so every attachment would look unreferenced.
        if crate::global_state::is_restore_in_progress() {
            return Ok(scan);
        }
        let attachments = crate::global_state::get_current_data_dir().join("attachments");
        if !attachments.exists() {
            return Ok(scan);
        }

        let referenced: HashSet<String> = {
            let conn = self.read_db.lock().map_err(|e| e.to_string())?;

            // Never judge orphans against a database that isn't the real one.
            // During a restore the connection is an in-memory placeholder, and a
            // half-created file has no tables yet: in both cases every row is
            // "missing" and every attachment would look unreferenced.
            let has_table: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master
                     WHERE type = 'table' AND name = 'clipboard_history'",
                    [],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if has_table == 0 {
                return Ok(scan);
            }

            let mut stmt = conn
                .prepare("SELECT content FROM clipboard_history WHERE content_type = 'image'
                          UNION ALL SELECT content FROM clipboard_trash WHERE content_type = 'image'")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            let mut names = HashSet::new();
            for row in rows {
                let raw = row.map_err(|e| e.to_string())?;
                let path = if raw.starts_with(encryption::ENCRYPT_PREFIX) {
                    encryption::decrypt_value(&raw)
                        .filter(|s| s != &raw && !s.is_empty())
                        .ok_or("图片路径无法解密，已停止附件清理")?
                } else {
                    raw
                };
                if let Some(name) = std::path::Path::new(&path).file_name() {
                    names.insert(name.to_string_lossy().to_lowercase());
                }
            }
            names
        };

        for entry in std::fs::read_dir(&attachments)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            scan.files += 1;
            scan.bytes += meta.len();
            let too_fresh = meta
                .modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .map_or(true, |age| age.as_secs() < 60);
            if too_fresh {
                continue;
            }
            if referenced.contains(&entry.file_name().to_string_lossy().to_lowercase()) {
                continue;
            }
            scan.orphans.push(OrphanFile { path, size: meta.len() });
        }
        Ok(scan)
    }

    // ── Encryption alignment helpers ──────────────────────

    pub fn encrypt_entry_with_conn(
        &self,
        conn: &Connection,
        id: i64,
    ) -> Result<(), String> {
        self.transform_entry_encryption(conn, id, true)
    }

    pub fn decrypt_entry_with_conn(
        &self,
        conn: &Connection,
        id: i64,
    ) -> Result<(), String> {
        self.transform_entry_encryption(conn, id, false)
    }

    fn transform_entry_encryption(
        &self,
        conn: &Connection,
        id: i64,
        encrypt: bool,
    ) -> Result<(), String> {
        let (content_raw, preview_raw, html_raw, rich_raw, content_type, content_hash): (
            String,
            String,
            Option<String>,
            String,
            String,
            i64,
        ) = conn
            .query_row(
                "SELECT content, preview, html_content, rich_content, content_type, content_hash FROM clipboard_history WHERE id = ?",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2).ok(), row.get(3).unwrap_or_default(), row.get(4)?, row.get(5)?)),
            )
            .map_err(|e| e.to_string())?;

        if encrypt {
            let already_encrypted = content_raw.starts_with(ENCRYPT_PREFIX)
                && preview_raw.starts_with(ENCRYPT_PREFIX)
                && html_raw.as_ref().map(|h| h.starts_with(ENCRYPT_PREFIX)).unwrap_or(true)
                && (rich_raw.is_empty() || rich_raw.starts_with(ENCRYPT_PREFIX));
            if already_encrypted {
                conn.execute("UPDATE clipboard_history SET is_sensitive = 1 WHERE id = ? AND is_sensitive = 0", [id])
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
        } else {
            let any_encrypted = content_raw.starts_with(ENCRYPT_PREFIX)
                || preview_raw.starts_with(ENCRYPT_PREFIX)
                || html_raw.as_ref().map(|h| h.starts_with(ENCRYPT_PREFIX)).unwrap_or(false)
                || rich_raw.starts_with(ENCRYPT_PREFIX);
            if !any_encrypted { return Ok(()); }
        }

        let content_plain = self.maybe_decrypt_text(&content_raw);
        let preview_plain = self.maybe_decrypt_text(&preview_raw);
        let html_plain = html_raw.map(|h| self.maybe_decrypt_text(&h));
        let rich_plain = if rich_raw.is_empty() { String::new() } else { self.maybe_decrypt_text(&rich_raw) };

        let (content_out, preview_out, html_out, rich_out) = if encrypt {
            (
                encryption::protect(&content_plain)?,
                encryption::protect(&preview_plain)?,
                html_plain.as_ref().map(|h| encryption::protect(h)).transpose()?,
                if rich_plain.is_empty() { String::new() } else { encryption::protect(&rich_plain)? },
            )
        } else {
            (content_plain, preview_plain, html_plain, rich_plain)
        };

        let new_hash = if content_type != "image" {
            calc_hash(&self.maybe_decrypt_text(&content_raw))
        } else {
            content_hash
        };

        conn.execute(
            "UPDATE clipboard_history SET content = ?, preview = ?, html_content = ?, rich_content = ?, content_hash = ?, is_sensitive = ? WHERE id = ?",
            params![content_out, preview_out, html_out, rich_out, new_hash, encrypt, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Delete the image file the pipeline wrote for a duplicate entry.
///
/// `transform` saves every clipboard image before its hash can be compared, so
/// when `add_clipboard` hits an existing row the file just written is left
/// unreferenced. Only paths inside `attachments/` are touched: cloud-synced
/// rows carry relative paths and `data:`/`dpapi:` payloads are not files.
fn remove_orphan_attachment(candidate: &str, kept: &str) {
    if candidate.is_empty()
        || candidate == kept
        || candidate.starts_with("data:")
        || candidate.starts_with("dpapi:")
    {
        return;
    }

    let path = std::path::Path::new(candidate);
    if !path.is_absolute() || !path.exists() {
        return;
    }

    let attachments = crate::global_state::get_current_data_dir().join("attachments");
    let (Ok(target), Ok(base)) = (path.canonicalize(), attachments.canonicalize()) else {
        return;
    };
    if !target.starts_with(&base) {
        return;
    }

    match std::fs::remove_file(&target) {
        Ok(_) => log::info!("Removed orphan duplicate image: {:?}", target),
        Err(e) => log::warn!("Failed to remove orphan duplicate image {:?}: {}", target, e),
    }
}

// Prefer windows covering several terms. Never display raw HTML.
fn search_excerpt(entry: &ClipboardEntry, patterns: &[regex::Regex]) -> Option<String> {
    let text = if entry.content_type == "image" { &entry.rich_content } else { &entry.content };
    let mut windows = Vec::new();
    for pattern in patterns {
        if let Some(hit) = pattern.find(text) {
            let start = text[..hit.start()].char_indices().rev().nth(12).map_or(0, |(i, _)| i);
            let end = text[hit.end()..].char_indices().nth(40)
                .map_or(text.len(), |(i, _)| hit.end() + i);
            let score = patterns.iter().filter(|p| p.is_match(&text[start..end])).count();
            windows.push((std::cmp::Reverse(score), start, end));
        }
    }
    windows.sort_unstable();
    let mut parts: Vec<String> = Vec::new();
    for (_, start, end) in windows {
        let fragment = &text[start..end];
        if patterns.iter().any(|p| p.is_match(fragment) && !parts.iter().any(|s| p.is_match(s))) {
            parts.push(format!("{}{}{}", if start > 0 { "…" } else { "" },
                fragment, if end < text.len() { "…" } else { "" }));
            if parts.len() == 2 { break; }
        }
    }
    for tag in &entry.tags {
        if patterns.iter().any(|p| p.is_match(tag) && !parts.iter().any(|s| p.is_match(s))) {
            parts.push(format!("标签 · {tag}"));
            break;
        }
    }
    (!parts.is_empty()).then(|| parts.join("  "))
}

// Bound SQL complexity for pasted paragraphs.
fn search_terms(query: &str) -> Vec<&str> {
    let query = query.trim();
    if let Some(phrase) = query.strip_prefix('"').and_then(|q| q.strip_suffix('"')) {
        if !phrase.is_empty() {
            return vec![phrase];
        }
    }
    let terms: Vec<_> = query.split_whitespace().take(17).collect();
    if terms.is_empty() || terms.len() > 16 { vec![query] } else { terms }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repository::settings_repo::SettingsRepo;
    use std::sync::{Arc, Mutex};

    fn setup() -> (ClipboardRepo, SettingsRepo, Arc<Mutex<Connection>>) {
        let conn = Connection::open_in_memory().unwrap();
        super::super::migrations::run_migrations(&conn).unwrap();
        super::super::migrations::seed_default_settings(&conn).unwrap();

        super::super::migrations::mark_trigram_ready(&conn).unwrap();

        // In-memory SQLite: share one connection for both read and write
        let db = Arc::new(Mutex::new(conn));

        let tag_repo = TagRepo::new(db.clone(), db.clone());
        let clipboard_repo = ClipboardRepo::new(db.clone(), db.clone(), tag_repo);
        let settings_repo = SettingsRepo::new(db.clone(), db.clone());

        (clipboard_repo, settings_repo, db)
    }

    include!("history_benchmark.rs");

    fn assert_no_synced_deletes(conn: &Connection) {
        let deleted: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_outbox WHERE kind='delete'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(deleted, 0);
        let depth: i64 = conn.query_row(
            "SELECT apply_depth FROM sync_live_state WHERE id=1", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(depth, 0);
    }

    #[test]
    fn failed_local_cleanup_restores_gate_and_user_deletes_still_sync() {
        let (repo, _, db) = setup();
        let id = repo.add_clipboard(&make_request("local", "text")).unwrap();
        let conn = db.lock().unwrap();
        conn.execute("INSERT OR REPLACE INTO settings(key,value) VALUES ('db.live_sync_enabled','true')", []).unwrap();
        let result: Result<(), String> = local_cleanup(&conn, |tx| {
            tx.execute("DELETE FROM clipboard_history WHERE id=?", [id]).unwrap();
            Err("rollback".into())
        });
        assert!(result.is_err());
        assert_no_synced_deletes(&conn);
        assert_eq!(conn.execute("DELETE FROM clipboard_history WHERE id=?", [id]).unwrap(), 1);
        let deleted: i64 = conn.query_row("SELECT COUNT(*) FROM sync_outbox WHERE kind='delete'", [], |r| r.get(0)).unwrap();
        assert_eq!(deleted, 1);
    }

    #[test]
    fn sidebar_and_filters_include_rows_beyond_the_first_page() {
        let (repo, _, db) = setup();
        db.lock().unwrap().execute_batch(
            "WITH RECURSIVE nums(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM nums WHERE n<123)
             INSERT INTO clipboard_history(content, content_type, source_app, timestamp, content_hash,
                preview, is_pinned, created_at)
             SELECT 'sample ' || n, CASE WHEN n<=60 THEN 'rich_text' ELSE 'image' END,
                CASE WHEN n<=60 THEN '' ELSE 'camera' END, n, n, 'sample', n>120, n FROM nums;"
        ).unwrap();
        let groups = repo.history_counts().unwrap();
        assert_eq!(groups.iter().map(|r| r.2).sum::<i64>(), 123);
        assert_eq!(groups.iter().map(|r| r.3).sum::<i64>(), 3);
        assert!(groups.contains(&("rich_text".into(), "未知".into(), 60, 0)));
        assert_eq!(repo.get_history(50, 0, None, None, false).unwrap().len(), 50);
        assert_eq!(repo.get_history(50, 100, None, None, false).unwrap().len(), 23);
        assert_eq!(repo.get_history(50, 50, Some("text"), Some("未知"), false).unwrap().len(), 10);
        assert_eq!(repo.get_history(50, 0, None, None, true).unwrap().len(), 3);
    }

    fn make_request(content: &str, content_type: &str) -> AddClipboardRequest {
        AddClipboardRequest {
            content: content.to_string(),
            content_type: content_type.to_string(),
            source_app: "test".to_string(),
            preview: content.chars().take(100).collect(),
            rich_content: None,
            is_sensitive: Some(false),
            html_content: None,
            content_hash: None,
        }
    }

    #[test]
    fn protection_failure_never_inserts_partial_data_or_overwrites_rich_text() {
        let (repo, _, db) = setup();
        let mut req = make_request("dpapi:literal-secret", "text");
        req.is_sensitive = Some(true);
        req.preview = "preview-secret".into();
        req.html_content = Some("html-secret".into());
        req.rich_content = Some("rich-secret".into());
        for field in ["dpapi:literal-secret", "preview-secret", "html-secret", "rich-secret"] {
            encryption::FAIL_VALUE.set(Some(field));
            assert_eq!(repo.add_clipboard(&req).unwrap_err(), encryption::PROTECTION_ERROR);
        }
        encryption::FAIL_VALUE.set(None);
        assert_eq!(db.lock().unwrap().query_row("SELECT count(*) FROM clipboard_history", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        let id = repo.add_clipboard(&req).unwrap();
        encryption::FAIL_VALUE.set(Some("ocr-secret"));
        assert!(repo.set_rich_content(id, "ocr-secret").is_err());
        encryption::FAIL_VALUE.set(None);
        let conn = db.lock().unwrap();
        let raw: String = conn.query_row("SELECT rich_content FROM clipboard_history", [], |r| r.get(0)).unwrap();
        assert_eq!(encryption::maybe_decrypt(&raw), "rich-secret");
        #[cfg(windows)]
        assert_eq!(conn.query_row("SELECT count(*) FROM clip_fts WHERE clip_fts MATCH 'secret'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn repeat_copy_upgrades_plain_row_and_index() {
        let (repo, _, db) = setup();
        let mut req = make_request("privateword", "text");
        let id = repo.add_clipboard(&req).unwrap();
        req.is_sensitive = Some(true);
        assert_eq!(repo.add_clipboard(&req).unwrap(), id);
        let conn = db.lock().unwrap();
        assert!(conn.query_row("SELECT is_sensitive FROM clipboard_history", [], |r| r.get::<_, bool>(0)).unwrap());
        assert_eq!(conn.query_row("SELECT count(*) FROM clip_fts WHERE clip_fts MATCH 'privateword'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn set_rich_content_keeps_sensitive_entries_ciphered() {
        let (repo, _settings, db) = setup();

        // Plain entry: derived text is stored verbatim.
        let plain_id = repo
            .add_clipboard(&make_request("plain note", "text"))
            .unwrap();
        repo.set_rich_content(plain_id, "ocr plain text").unwrap();

        // Flagged entry: derived text must never land in the column as plaintext,
        // because the UI reads rich_content through the decrypt path.
        let mut req = make_request("secret-token-abcdef", "text");
        req.is_sensitive = Some(true);
        let sensitive_id = repo.add_clipboard(&req).unwrap();
        repo.set_rich_content(sensitive_id, "ocr secret text").unwrap();

        {
            let conn = db.lock().unwrap();
            let plain_raw: String = conn
                .query_row(
                    "SELECT rich_content FROM clipboard_history WHERE id = ?1",
                    params![plain_id],
                    |r| r.get(0),
                )
                .unwrap();
            let sensitive_raw: String = conn
                .query_row(
                    "SELECT rich_content FROM clipboard_history WHERE id = ?1",
                    params![sensitive_id],
                    |r| r.get(0),
                )
                .unwrap();

            assert_eq!(plain_raw, "ocr plain text");
            assert!(
                sensitive_raw.starts_with(ENCRYPT_PREFIX),
                "sensitive rich_content must be ciphered, got {}",
                sensitive_raw
            );
            assert!(!sensitive_raw.contains("ocr secret text"));
        }

        // Both come back as plaintext through the normal read path.
        assert_eq!(
            repo.get_clipboard_detail(plain_id).unwrap().rich_content,
            "ocr plain text"
        );
        assert_eq!(
            repo.get_clipboard_detail(sensitive_id).unwrap().rich_content,
            "ocr secret text"
        );
    }

    #[test]
    fn add_and_get_history() {
        let (repo, _settings, _db) = setup();
        let id = repo.add_clipboard(&make_request("hello world", "text")).unwrap();
        assert!(id > 0);

        let history = repo.get_history(10, 0, None, None, false).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].content, "hello world"); // short enough, not truncated
    }

    #[test]
    fn add_deduplicates_by_hash() {
        let (repo, _settings, _db) = setup();
        let id1 = repo.add_clipboard(&make_request("same content", "text")).unwrap();
        let id2 = repo.add_clipboard(&make_request("same content", "text")).unwrap();
        assert_eq!(id1, id2); // same hash → same id, use_count bumped

        let history = repo.get_history(10, 0, None, None, false).unwrap();
        assert_eq!(history.len(), 1);
    }

    #[test]
    fn get_clipboard_detail_full_content() {
        let (repo, _settings, _db) = setup();
        let long = "a".repeat(200);
        let id = repo.add_clipboard(&make_request(&long, "text")).unwrap();

        let detail = repo.get_clipboard_detail(id).unwrap();
        assert_eq!(detail.content.len(), 200); // not truncated
    }

    #[test]
    fn delete_clipboard() {
        let (repo, _settings, _db) = setup();
        repo.add_clipboard(&make_request("to delete", "text")).unwrap();
        let history = repo.get_history(10, 0, None, None, false).unwrap();
        assert_eq!(history.len(), 1);

        repo.trash_entries(&[history[0].id], &[], &[]).unwrap();
        let history2 = repo.get_history(10, 0, None, None, false).unwrap();
        assert!(history2.is_empty());
    }

    #[test]
    fn trash_restores_metadata_tags_and_upload_cursor() {
        let (repo, _, db) = setup();
        let id = repo.add_clipboard(&make_request("restore test", "text")).unwrap();
        repo.update_tags(id, vec!["会议".into()]).unwrap();
        repo.toggle_pin(id, true).unwrap();
        let original = repo.get_clipboard_detail(id).unwrap();
        assert!(repo.trash_entries(&[id], &[], &[]).is_err());
        assert_eq!(repo.trash_entries(&[id], &[], &[id]).unwrap(), vec![id]);
        assert_eq!(repo.list_trash().unwrap().len(), 1);
        assert_eq!(repo.count_entries().unwrap(), 0);
        assert_eq!(repo.restore_trash(&[id]).unwrap(), 1);
        assert_eq!(repo.restore_trash(&[id]).unwrap(), 0);
        let row = repo.get_history(10, 0, None, None, false).unwrap().remove(0);
        assert!(row.id > id && row.is_pinned);
        assert_eq!(row.timestamp, original.timestamp);
        assert_eq!(row.tags, original.tags);
        let db = db.lock().unwrap();
        assert_eq!(db.query_row("SELECT tag FROM entry_tags WHERE entry_id=?", [row.id], |r| r.get::<_,String>(0)).unwrap(), "会议");
        assert_eq!(db.query_row("SELECT count(*) FROM sync_tombstones", [], |r| r.get::<_,i64>(0)).unwrap(), 0);
    }

    #[test]
    fn trash_batch_is_atomic_and_skips_sensitive_rows() {
        let (repo, _, db) = setup();
        let a = repo.add_clipboard(&make_request("public", "text")).unwrap();
        let b = repo.add_clipboard(&make_request("private", "text")).unwrap();
        repo.update_tags(b, vec!["Password".into()]).unwrap();
        assert!(repo.trash_entries(&[a,b], &[], &[]).is_err());
        assert_eq!(repo.count_entries().unwrap(),2);
        assert_eq!(repo.trash_entries(&[a,b], &[b], &[]).unwrap(),vec![a]);
        assert_eq!(repo.list_trash().unwrap().len(),1);
        db.lock().unwrap().execute("UPDATE clipboard_trash SET deleted_at=unixepoch()-604800",[]).unwrap();
        assert_eq!(repo.restore_trash(&[a]).unwrap(),0);
        repo.purge_trash(&[]).unwrap();
        assert_eq!(db.lock().unwrap().query_row("SELECT count(*) FROM clipboard_trash",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }

    #[test]
    fn trash_recopy_does_not_overwrite_new_record() {
        let (repo, _, _) = setup();
        let req = make_request("copied twice", "text");
        let id = repo.add_clipboard(&req).unwrap();
        repo.trash_entries(&[id],&[], &[]).unwrap();
        repo.add_clipboard(&req).unwrap();
        assert_eq!(repo.restore_trash(&[id]).unwrap(),0);
        assert_eq!(repo.list_trash().unwrap().len(),1);
        repo.purge_trash(&[id]).unwrap();
        assert!(repo.list_trash().unwrap().is_empty());
        assert_eq!(repo.count_entries().unwrap(),1);
    }

    #[test]
    fn toggle_pin() {
        let (repo, _settings, _db) = setup();
        let id = repo.add_clipboard(&make_request("pin me", "text")).unwrap();
        assert!(!repo.get_clipboard_detail(id).unwrap().is_pinned);

        repo.toggle_pin(id, true).unwrap();
        assert!(repo.get_clipboard_detail(id).unwrap().is_pinned);

        repo.toggle_pin(id, false).unwrap();
        assert!(!repo.get_clipboard_detail(id).unwrap().is_pinned);
    }

    #[test]
    fn increment_use_count() {
        let (repo, _settings, _db) = setup();
        let id = repo.add_clipboard(&make_request("use me", "text")).unwrap();
        assert_eq!(repo.get_clipboard_detail(id).unwrap().use_count, 1);

        repo.increment_use_count(id).unwrap();
        assert_eq!(repo.get_clipboard_detail(id).unwrap().use_count, 2);
    }

    #[test]
    fn search_with_like() {
        let (repo, _settings, _db) = setup();
        repo.add_clipboard(&make_request("rust programming", "text")).unwrap();
        repo.add_clipboard(&make_request("typescript guide", "text")).unwrap();

        let results = repo.search_history("rust", 10, None, None).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].content, "rust programming"); // short enough
    }

    #[test]
    fn mixed_search_finds_late_matches_without_changing_original() {
        let (repo, _, _) = setup();
        let body = format!("{}项目 讨论 ClipNote", "📝".repeat(500));
        let id = repo.add_clipboard(&make_request(&body, "text")).unwrap();
        repo.add_clipboard(&make_request("ClipNote only", "text")).unwrap();
        for query in ["clipnote 项目", "讨论 项目", "讨论 ClipNote 项目"] {
            let hits = repo.search_history(query, 10, Some("text"), None).unwrap();
            assert_eq!(hits.len(), 1);
            assert!(hits[0].preview.contains("项目 讨论 ClipNote"));
        }
        assert!(repo.search_history(r#""项目 ClipNote""#, 10, None, None).unwrap().is_empty());
        assert_eq!(repo.get_clipboard_detail(id).unwrap().content, body);
    }

    #[test]
    fn search_with_fts_trigram() {
        let (repo, _settings, _db) = setup();
        repo.add_clipboard(&make_request("剪贴板管理工具", "text")).unwrap();
        repo.add_clipboard(&make_request("普通文本内容", "text")).unwrap();

        let results = repo.search_history("剪贴板", 10, None, None).unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn literal_symbols_and_unverified_index_fallback() {
        let (repo, _, db) = setup();
        repo.add_clipboard(&make_request("prefix 甲乙丙 suffix", "text")).unwrap();
        assert!(repo.search_with_fts("无此记录", 10, None, None).unwrap().unwrap().is_empty());
        let queries = ["甲_丙", "甲%丙", "%", "_", "!%", "甲 _"];
        for query in queries {
            assert!(repo.search_history(query, 10, None, None).unwrap().is_empty());
        }
        repo.add_clipboard(&make_request("甲_丙 甲%丙 !%", "text")).unwrap();
        for query in queries {
            assert_eq!(repo.search_history(query, 10, None, None).unwrap().len(), 1);
        }
        db.lock().unwrap().execute_batch(
            "DROP TABLE temp.clip_trigram_ready;
             INSERT INTO clip_fts(clip_fts) VALUES('delete-all');"
        ).unwrap();
        assert_eq!(repo.search_history("甲乙丙", 10, None, None).unwrap().len(), 1);
        db.lock().unwrap().execute_batch("DROP TABLE clip_fts").unwrap();
        assert_eq!(repo.search_history("甲乙丙", 10, None, None).unwrap().len(), 1);
    }

    #[test]
    fn distant_terms_and_tags_are_visible() {
        let (repo, _, _) = setup();
        let body = format!("项目{}预算", "📌".repeat(300));
        let id = repo.add_clipboard(&make_request(&body, "text")).unwrap();
        repo.update_tags(id, vec!["会议".into()]).unwrap();
        let rows = repo.search_history("项目 预算 会议", 10, None, None).unwrap();
        let preview = &rows[0].preview;
        assert!(preview.contains("项目") && preview.contains("预算") && preview.contains("标签 · 会议"));
        assert!(preview.chars().count() < 120);
    }

    #[test]
    fn search_no_results() {
        let (repo, _settings, _db) = setup();
        repo.add_clipboard(&make_request("hello", "text")).unwrap();
        let results = repo.search_history("nonexistent", 10, None, None).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn filter_by_content_type() {
        let (repo, _settings, _db) = setup();
        repo.add_clipboard(&make_request("https://example.com", "url")).unwrap();
        repo.add_clipboard(&make_request("plain text", "text")).unwrap();

        let urls = repo.get_history(10, 0, Some("url"), None, false).unwrap();
        assert_eq!(urls.len(), 1);
        assert_eq!(urls[0].content_type, "url");

        let texts = repo.get_history(10, 0, Some("text"), None, false).unwrap();
        assert_eq!(texts.len(), 1);
    }

    #[test]
    fn cleanup_expired() {
        // This test mutates the global data dir and now reaches the attachment
        // sweep, so it takes the same lock as the other data-dir tests — and it
        // must not point the global at the repository working directory.
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, _db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-expired");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let old_ts = now_timestamp() - 10 * 86400000; // 10 days ago
        let db = _db.lock().unwrap();
        db.execute(
            "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
             VALUES ('old entry', 'text', 'test', ?1, 'old entry', 99999, '[]', 0, 1, '', 0, ?1)",
            params![old_ts],
        ).unwrap();
        db.execute(
            "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
             VALUES ('recent entry', 'text', 'test', ?1, 'recent entry', 99998, '[]', 0, 1, '', 0, ?1)",
            params![now_timestamp()],
        ).unwrap();
        drop(db);

        _db.lock().unwrap().execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES ('db.live_sync_enabled','true')", []
        ).unwrap();
        let deleted = repo.cleanup_expired(3).unwrap();
        assert_no_synced_deletes(&_db.lock().unwrap());
        assert_eq!(deleted, 1);

        let remaining = repo.get_history(10, 0, None, None, false).unwrap();
        assert_eq!(remaining.len(), 1);

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    // Mutex to serialize tests that mutate the global set_current_data_dir
    static DATA_DIR_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn snapshot_before_cleanup_creates_db_file() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, _db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-snap-create");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        repo.add_clipboard(&make_request("test snapshot content", "text")).unwrap();

        let result = repo.snapshot_before_cleanup();
        assert!(result.is_ok(), "snapshot should succeed: {:?}", result.err());

        let snaps_dir = data_dir.join("snapshots");
        let entries: Vec<_> = std::fs::read_dir(&snaps_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("db"))
            .collect();
        assert_eq!(entries.len(), 1, "should have exactly 1 snapshot");

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn snapshot_rolling_retention_keeps_last_5() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, _db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-snap-rolling");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        for _ in 0..7 {
            repo.snapshot_before_cleanup().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let snaps_dir = data_dir.join("snapshots");
        let count = std::fs::read_dir(&snaps_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("db"))
            .count();
        assert_eq!(count, 5, "should keep only last 5 snapshots, got {}", count);

        let _ = std::fs::remove_dir_all(&data_dir);
    }
    /// A duplicate image write must not leave the freshly saved PNG behind:
    /// `transform` writes it before the hash comparison happens.
    #[test]
    fn duplicate_image_does_not_leak_the_stray_file() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, _db) = setup();

        let data_dir = std::env::temp_dir().join("clipnote-test-dedup-image");
        let _ = std::fs::remove_dir_all(&data_dir);
        let attachments = data_dir.join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let kept = attachments.join("kept.png");
        std::fs::write(&kept, b"pixels").unwrap();
        let stray = attachments.join("stray.png");
        std::fs::write(&stray, b"pixels").unwrap();

        let mut first = make_request(kept.to_str().unwrap(), "image");
        first.content_hash = Some(4242);
        let kept_id = repo.add_clipboard(&first).unwrap();

        // Same visual hash: dedup hit, so the second copy must be cleaned up.
        let mut second = make_request(stray.to_str().unwrap(), "image");
        second.content_hash = Some(4242);
        let stray_id = repo.add_clipboard(&second).unwrap();

        assert_eq!(kept_id, stray_id, "duplicate must reuse the existing row");
        assert!(kept.exists(), "the surviving row still needs its file");
        assert!(!stray.exists(), "the duplicate copy must not leak a file");

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    /// Image files outside `attachments/` are never deleted, even on a dedup hit.
    #[test]
    fn duplicate_image_outside_attachments_is_left_alone() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, _db) = setup();

        let data_dir = std::env::temp_dir().join("clipnote-test-dedup-outside");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(data_dir.join("attachments")).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let outside_dir = std::env::temp_dir().join("clipnote-test-dedup-user-file");
        let _ = std::fs::remove_dir_all(&outside_dir);
        std::fs::create_dir_all(&outside_dir).unwrap();

        let inside = data_dir.join("attachments").join("a.png");
        std::fs::write(&inside, b"a").unwrap();
        let user_file = outside_dir.join("user.png");
        std::fs::write(&user_file, b"b").unwrap();

        let mut first = make_request(inside.to_str().unwrap(), "image");
        first.content_hash = Some(7777);
        repo.add_clipboard(&first).unwrap();

        let mut second = make_request(user_file.to_str().unwrap(), "image");
        second.content_hash = Some(7777);
        repo.add_clipboard(&second).unwrap();

        assert!(
            user_file.exists(),
            "files outside attachments must never be deleted"
        );

        let _ = std::fs::remove_dir_all(&data_dir);
        let _ = std::fs::remove_dir_all(&outside_dir);
    }

    fn backdate_file(path: &std::path::Path, secs: u64) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
        file.set_times(std::fs::FileTimes::new().set_modified(when))
            .unwrap();
    }

    #[test]
    fn trim_to_max_evicts_the_oldest_unpinned_entries() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-trim");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let insert = |content: &str, ts: i64, pinned: i32, hash: i64| -> i64 {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 VALUES (?1, 'text', 'test', ?2, ?1, ?3, '[]', ?4, 1, '', 0, ?2)",
                params![content, ts, hash, pinned],
            )
            .unwrap();
            conn.last_insert_rowid()
        };

        // Explicit, distinct timestamps: `add_clipboard` stamps with millisecond
        // precision, so six inserts in a row could tie and leave the order
        // ambiguous.
        let base = now_timestamp();
        let mut unpinned = Vec::new();
        for i in 0..5i64 {
            unpinned.push(insert(&format!("entry {}", i), base - (5 - i) * 1000, 0, 100 + i));
        }
        let pinned_id = insert("pinned", base - 99_000, 1, 999);

        db.lock().unwrap().execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES ('db.live_sync_enabled','true')", []
        ).unwrap();
        let removed = repo.trim_to_max(2, 100).unwrap();
        assert_no_synced_deletes(&db.lock().unwrap());
        assert_eq!(removed, 3, "keeps the newest two unpinned entries");

        let remaining: Vec<i64> = {
            let conn = db.lock().unwrap();
            let mut stmt = conn
                .prepare("SELECT id FROM clipboard_history ORDER BY timestamp")
                .unwrap();
            let rows = stmt.query_map([], |r| r.get(0)).unwrap();
            rows.filter_map(|r| r.ok()).collect()
        };

        assert!(remaining.contains(&pinned_id), "pinned rows are never evicted");
        assert_eq!(remaining.len(), 3);
        for id in &unpinned[..3] {
            assert!(!remaining.contains(id), "the oldest entries should be gone");
        }
        for id in &unpinned[3..] {
            assert!(remaining.contains(id), "the newest entries should survive");
        }

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn sweep_removes_only_stale_unreferenced_attachments() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-sweep");
        let _ = std::fs::remove_dir_all(&data_dir);
        let attachments = data_dir.join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let live = attachments.join("live.png");
        std::fs::write(&live, b"live").unwrap();
        let synced = attachments.join("synced.png");
        std::fs::write(&synced, b"synced").unwrap();
        let orphan = attachments.join("orphan.png");
        std::fs::write(&orphan, b"orphan").unwrap();
        let fresh = attachments.join("fresh.png");
        std::fs::write(&fresh, b"fresh").unwrap();

        for path in [&live, &synced, &orphan] {
            backdate_file(path, 3600);
        }

        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 VALUES (?1, 'image', 'test', ?2, 'p', 11, '[]', 0, 1, '', 0, ?2)",
                params![live.to_string_lossy().to_string(), now_timestamp()],
            )
            .unwrap();
            // A row that arrived through sync stores a path relative to data_dir.
            conn.execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 VALUES ('attachments/synced.png', 'image', 'test', ?1, 'p', 12, '[]', 0, 1, '', 0, ?1)",
                params![now_timestamp()],
            )
            .unwrap();
        }

        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 VALUES ('dpapi:!', 'image', 'test', 0, '', 13, '[]', 0, 1, '', 1, 0)",
                [],
            ).unwrap();
        }
        assert!(repo.sweep_orphan_attachments().is_err());
        assert!(orphan.exists());
        db.lock().unwrap().execute("DELETE FROM clipboard_history WHERE content_hash=13", []).unwrap();
        let archived: i64 = db.lock().unwrap().query_row(
            "SELECT id FROM clipboard_history WHERE content_hash=11", [], |r| r.get(0)
        ).unwrap();
        repo.trash_entries(&[archived], &[], &[]).unwrap();
        assert_eq!(repo.trash_image(archived).unwrap(), live.to_string_lossy());
        let removed = repo.sweep_orphan_attachments().unwrap();
        assert_eq!(removed, 1, "only the unreferenced, older-than-guard file goes");
        assert!(live.exists(), "trash must keep the attachment alive");
        repo.purge_trash(&[archived]).unwrap();
        assert!(!live.exists(), "permanent deletion removes the unshared attachment");
        assert!(synced.exists(), "relative sync paths must resolve by file name");
        assert!(!orphan.exists(), "unreferenced stale files must be removed");
        assert!(fresh.exists(), "files newer than the guard window are spared");

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    /// Capacity eviction must stay local: it may not queue tombstones (that would
    /// delete the same rows on every peer), must drop the attachment file, and
    /// must leave tagged entries — which the user curated — alone.
    #[test]
    fn trim_is_local_only_and_spares_tagged_entries() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-trim-local");
        let _ = std::fs::remove_dir_all(&data_dir);
        let attachments = data_dir.join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let image = attachments.join("evict.png");
        std::fs::write(&image, b"png").unwrap();

        let base = now_timestamp();
        {
            let conn = db.lock().unwrap();
            // Oldest row: an image whose file must be removed with it.
            conn.execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 VALUES (?1, 'image', 'test', ?2, 'p', 21, '[]', 0, 1, '', 0, ?2)",
                params![image.to_string_lossy().to_string(), base - 5000],
            )
            .unwrap();
            // A tagged row is user-curated and must survive automatic eviction.
            conn.execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                 VALUES ('tagged', 'text', 'test', ?1, 'tagged', 22, '[\"keep\"]', 0, 1, '', 0, ?1)",
                params![base - 4000],
            )
            .unwrap();
            for i in 0..3i64 {
                conn.execute(
                    "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, created_at)
                     VALUES (?1, 'text', 'test', ?2, ?1, ?3, '[]', 0, 1, '', 0, ?2)",
                    params![format!("entry {}", i), base - i * 1000, 30 + i],
                )
                .unwrap();
            }
        }

        // Keep the 2 newest eligible rows; the image (oldest) and one text go.
        let removed = repo.trim_to_max(2, 100).unwrap();
        assert_eq!(removed, 2);

        let (rows, tombstones): (i64, i64) = {
            let conn = db.lock().unwrap();
            let rows = conn
                .query_row("SELECT COUNT(*) FROM clipboard_history", [], |r| r.get(0))
                .unwrap();
            let tombstones = conn
                .query_row("SELECT COUNT(*) FROM sync_tombstones", [], |r| r.get(0))
                .unwrap();
            (rows, tombstones)
        };
        assert_eq!(rows, 3, "2 kept + 1 tagged");
        assert_eq!(tombstones, 0, "eviction must not be broadcast as a deletion");
        assert!(!image.exists(), "the evicted image file must be removed");

        let tagged_kept: i64 = {
            let conn = db.lock().unwrap();
            conn.query_row(
                "SELECT COUNT(*) FROM clipboard_history WHERE tags != '[]'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(tagged_kept, 1, "tagged entries are never evicted");

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn clear_history_keeps_pinned_and_recent_and_never_broadcasts() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-clear-history");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let old_ts = now_timestamp() - 40 * 86_400_000;
        {
            let conn = db.lock().unwrap();
            let insert = |content: &str, ts: i64, pinned: i64, hash: i64| {
                conn.execute(
                    "INSERT INTO clipboard_history (content, content_type, source_app, timestamp,
                        preview, content_hash, tags, is_pinned, use_count, rich_content,
                        is_sensitive, created_at)
                     VALUES (?1, 'text', 'test', ?2, ?1, ?3, '[]', ?4, 1, '', 0, ?2)",
                    params![content, ts, hash, pinned],
                )
                .unwrap();
            };
            insert("old free", old_ts, 0, 1);
            insert("old tagged", old_ts, 0, 2);
            insert("old pinned", old_ts, 1, 3);
            insert("recent free", now_timestamp(), 0, 4);
            let tagged_id: i64 = conn
                .query_row(
                    "SELECT id FROM clipboard_history WHERE content='old tagged'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            conn.execute(
                "INSERT INTO entry_tags (entry_id, tag) VALUES (?1, 'work')",
                [tagged_id],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO settings(key,value) VALUES ('db.live_sync_enabled','true')",
                [],
            )
            .unwrap();
        }

        // 30 days: both old unpinned rows go (tagged included — the count the
        // panel shows is unpinned rows); the pinned one survives the age rule.
        assert_eq!(repo.clear_history(30).unwrap(), 2);
        assert_no_synced_deletes(&db.lock().unwrap());
        {
            let conn = db.lock().unwrap();
            let mut stmt = conn
                .prepare("SELECT content FROM clipboard_history ORDER BY content")
                .unwrap();
            let rows: Vec<String> = stmt
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            assert_eq!(rows, vec!["old pinned", "recent free"]);
            let orphan_tags: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM entry_tags WHERE entry_id NOT IN (SELECT id FROM clipboard_history)",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(orphan_tags, 0, "entry_tags of deleted rows must go too");
        }
        let snapshots = |dir: &std::path::Path| -> usize {
            std::fs::read_dir(dir.join("snapshots"))
                .map(|it| it.flatten().count())
                .unwrap_or(0)
        };
        assert_eq!(snapshots(&data_dir), 1, "one pre-cleanup snapshot is taken");

        // Nothing eligible: early-out without a second snapshot.
        assert_eq!(repo.clear_history(30).unwrap(), 0);
        assert_eq!(snapshots(&data_dir), 1);

        // "All" is every unpinned entry; the pinned one still survives.
        assert_eq!(repo.clear_history(0).unwrap(), 1);
        let left: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM clipboard_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1);

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn clear_trash_empties_the_bin_including_expired_rows() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-clear-trash");
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);
        {
            let conn = db.lock().unwrap();
            for (id, deleted_at) in [(1_i64, 10_i64), (2, 20)] {
                conn.execute(
                    "INSERT INTO clipboard_trash (id, deleted_at, content, content_type,
                        source_app, timestamp, preview, content_hash, tags, is_pinned, use_count)
                     VALUES (?1, ?2, 'trash text', 'text', 'test', ?2, 'trash text', ?1, '[]', 0, 1)",
                    params![id, deleted_at],
                )
                .unwrap();
            }
        }
        assert_eq!(repo.clear_trash().unwrap(), 2);
        assert_eq!(repo.list_trash().unwrap().len(), 0);
        let left: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM clipboard_trash", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
        assert_eq!(
            std::fs::read_dir(data_dir.join("snapshots")).unwrap().flatten().count(),
            1,
            "the emptied bin took one pre-cleanup snapshot"
        );
        // An empty bin returns early instead of snapshotting nothing.
        assert_eq!(repo.clear_trash().unwrap(), 0);
        assert_eq!(
            std::fs::read_dir(data_dir.join("snapshots")).unwrap().flatten().count(),
            1
        );
        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn attachment_usage_matches_what_the_sweep_removes() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-attach-usage");
        let _ = std::fs::remove_dir_all(&data_dir);
        let attachments = data_dir.join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);

        let kept = attachments.join("kept.png");
        let orphan = attachments.join("orphan.png");
        let fresh = attachments.join("fresh.png");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(300);
        std::fs::write(&kept, [1u8; 100]).unwrap();
        std::fs::write(&orphan, [2u8; 50]).unwrap();
        std::fs::write(&fresh, [3u8; 10]).unwrap();
        for path in [&kept, &orphan] {
            std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp,
                    preview, content_hash, tags, is_pinned, use_count, rich_content,
                    is_sensitive, created_at)
                 VALUES (?1, 'image', 'test', 1, 'img', 7, '[]', 0, 1, '', 0, 1)",
                [kept.to_string_lossy().to_string()],
            )
            .unwrap();

        let usage = repo.attachment_usage().unwrap();
        assert_eq!(
            usage,
            AttachmentUsage { files: 3, bytes: 160, orphan_files: 1, orphan_bytes: 50 }
        );
        assert_eq!(repo.sweep_orphan_attachments().unwrap(), 1);
        assert!(!orphan.exists(), "the unreferenced old file is unlinked");
        assert!(kept.exists(), "a referenced file is never touched");
        assert!(fresh.exists(), "the 60-second grace spares the fresh file");
        assert_eq!(repo.sweep_orphan_attachments().unwrap(), 0);

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    #[test]
    fn attachment_usage_survives_a_path_that_cannot_be_decrypted() {
        let _guard = DATA_DIR_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (repo, _settings, db) = setup();
        let data_dir = std::env::temp_dir().join("clipnote-test-attach-encrypted");
        let _ = std::fs::remove_dir_all(&data_dir);
        let attachments = data_dir.join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        crate::global_state::set_current_data_dir(&data_dir);
        std::fs::write(attachments.join("a.png"), [0u8; 12]).unwrap();
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO clipboard_history (content, content_type, source_app, timestamp,
                    preview, content_hash, tags, is_pinned, use_count, rich_content,
                    is_sensitive, created_at)
                 VALUES ('dpapi:not-a-valid-ciphertext', 'image', 'test', 1, 'img', 7, '[]', 0, 1, '', 0, 1)",
                [],
            )
            .unwrap();
        // A row restored under another account cannot be judged; the stats still
        // report the folder and never mark anything as safe to delete.
        let usage = repo.attachment_usage().unwrap();
        assert_eq!(usage.files, 1);
        assert_eq!(usage.bytes, 12);
        assert_eq!(usage.orphan_files, 0, "unknown references never green-light a sweep");
        assert!(repo.sweep_orphan_attachments().is_err());
        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
