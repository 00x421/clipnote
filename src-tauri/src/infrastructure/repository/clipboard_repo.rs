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

pub struct ClipboardRepo {
    db: Arc<Mutex<Connection>>,
    read_db: Arc<Mutex<Connection>>,
    tag_repo: TagRepo,
}

impl ClipboardRepo {
    pub fn new(db: Arc<Mutex<Connection>>, read_db: Arc<Mutex<Connection>>, tag_repo: TagRepo) -> Self {
        Self { db, read_db, tag_repo }
    }

    fn maybe_encrypt_text(&self, value: &str) -> String {
        if value.starts_with(ENCRYPT_PREFIX) {
            return value.to_string();
        }
        encryption::encrypt_value(value).unwrap_or_else(|| value.to_string())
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
            conditions.push(format!("content_type = ?{}", idx));
            param_values.push(Box::new(ct.to_string()));
            idx += 1;
        }
        if let Some(app) = source_app {
            conditions.push(format!("source_app = ?{}", idx));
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
             {} ORDER BY is_pinned DESC, timestamp DESC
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
            final_content = self.maybe_encrypt_text(&final_content);
            final_preview = self.maybe_encrypt_text(&final_preview);
            final_html = final_html.map(|h| self.maybe_encrypt_text(&h));
            final_rich = final_rich.map(|r| self.maybe_encrypt_text(&r));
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

    pub fn delete_clipboard(&self, id: i64) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        // Record tombstone for cloud sync before deleting
        let meta: Option<(i64, String)> = conn
            .query_row(
                "SELECT content_hash, content_type FROM clipboard_history WHERE id = ?",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();
        // Clean up attachment files
        let content_opt: Option<String> = conn
            .query_row(
                "SELECT content FROM clipboard_history WHERE id = ?",
                params![id],
                |row| row.get(0),
            )
            .ok();
        if let Some(content) = content_opt {
            let decrypted = self.maybe_decrypt_text(&content);
            let path = std::path::Path::new(&decrypted);
            if decrypted.contains("attachments") && path.exists() {
                let _ = std::fs::remove_file(path);
            }
        }
        if let Err(err) = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]) {
            log::error!("Failed to delete entry_tags for {}: {}", id, err);
        }
        conn.execute("DELETE FROM clipboard_history WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        if let Some((hash, ct)) = meta {
            crate::services::cloud_sync::record_tombstone(&conn, hash, &ct);
        }
        Ok(())
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        // Collect attachment paths for files that will be deleted
        let attachment_paths: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT content FROM clipboard_history WHERE is_pinned = 0 AND tags = '[]' AND content_type = 'image'",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt.query_map([], |row| row.get(0)).map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok())
                .filter_map(|content: String| {
                    let decrypted = self.maybe_decrypt_text(&content);
                    if decrypted.contains("attachments") && std::path::Path::new(&decrypted).exists() {
                        Some(decrypted)
                    } else {
                        None
                    }
                })
                .collect()
        };

        // Record tombstones for cloud sync
        {
            let mut stmt = conn.prepare(
                "SELECT content_hash, content_type FROM clipboard_history WHERE is_pinned = 0 AND tags = '[]'"
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
            for row in rows.flatten() {
                crate::services::cloud_sync::record_tombstone(&conn, row.0, &row.1);
            }
        }

        // Delete entry_tags and history in two batch statements
        conn.execute(
            "DELETE FROM entry_tags WHERE entry_id IN (SELECT id FROM clipboard_history WHERE is_pinned = 0 AND tags = '[]')",
            [],
        ).map_err(|e| format!("clear_history: delete entry_tags: {}", e))?;
        conn.execute(
            "DELETE FROM clipboard_history WHERE is_pinned = 0 AND tags = '[]'",
            [],
        ).map_err(|e| format!("clear_history: delete entries: {}", e))?;

        // Clean up attachment files after successful DB deletion
        for path in attachment_paths {
            if let Err(err) = std::fs::remove_file(&path) {
                log::warn!("clear_history: failed to remove attachment {}: {}", path, err);
            }
        }

        let _ = conn.execute_batch("VACUUM;");
        Ok(())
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
        let use_fts = query.chars().count() >= 3;

        let entries = if use_fts {
            if let Ok(e) = self.search_with_fts(query, limit, content_type, source_app) {
                if !e.is_empty() {
                    e
                } else {
                    self.search_with_like(query, limit, content_type, source_app)?
                }
            } else {
                self.search_with_like(query, limit, content_type, source_app)?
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
    ) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;

        let mut conditions = Vec::new();
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        let mut idx = 1;

        let escaped = query.replace('"', "\"\"");
        conditions.push(format!(
            "cl.id IN (SELECT rowid FROM clip_fts WHERE clip_fts MATCH ?{})",
            idx
        ));
        param_values.push(Box::new(format!("\"{}\"", escaped)));
        idx += 1;

        if let Some(ct) = content_type {
            conditions.push(format!("cl.content_type = ?{}", idx));
            param_values.push(Box::new(ct.to_string()));
            idx += 1;
        }
        if let Some(app) = source_app {
            conditions.push(format!("cl.source_app = ?{}", idx));
            param_values.push(Box::new(app.to_string()));
            idx += 1;
        }

        let sql = format!(
            "SELECT cl.id, cl.content, cl.content_type, cl.source_app, cl.timestamp, cl.preview, cl.content_hash, cl.tags, cl.is_pinned, cl.use_count, cl.rich_content, cl.is_sensitive, cl.html_content, cl.link_title, cl.favicon_url
             FROM clipboard_history cl
             WHERE {} ORDER BY cl.is_pinned DESC, cl.timestamp DESC LIMIT ?{}",
            conditions.join(" AND "),
            idx
        );

        param_values.push(Box::new(limit));
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let entries: Vec<ClipboardEntry> = stmt
            .query_map(param_refs.as_slice(), |row| self.row_to_entry(row, true))
            .map_err(|e| e.to_string())?
            .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse FTS search row: {:?}", r); } r.ok() })
            .collect();

        Ok(entries)
    }

    fn search_with_like(
        &self,
        query: &str,
        limit: i32,
        content_type: Option<&str>,
        source_app: Option<&str>,
    ) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.read_db.lock().map_err(|e| e.to_string())?;
        let pattern = format!("%{}%", query);

        let mut conditions = vec![
            "(cl.content LIKE ?1 OR cl.preview LIKE ?1 OR cl.tags LIKE ?1 OR COALESCE(cl.rich_content, '') LIKE ?1)".to_string(),
        ];
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(pattern)];
        let mut idx = 2;

        if let Some(ct) = content_type {
            conditions.push(format!("cl.content_type = ?{}", idx));
            param_values.push(Box::new(ct.to_string()));
            idx += 1;
        }
        if let Some(app) = source_app {
            conditions.push(format!("cl.source_app = ?{}", idx));
            param_values.push(Box::new(app.to_string()));
            idx += 1;
        }

        let sql = format!(
            "SELECT cl.id, cl.content, cl.content_type, cl.source_app, cl.timestamp, cl.preview, cl.content_hash, cl.tags, cl.is_pinned, cl.use_count, cl.rich_content, cl.is_sensitive, cl.html_content, cl.link_title, cl.favicon_url
             FROM clipboard_history cl
             WHERE {} ORDER BY cl.is_pinned DESC, cl.timestamp DESC LIMIT ?{}",
            conditions.join(" AND "),
            idx
        );

        param_values.push(Box::new(limit));
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let entries = stmt
            .query_map(param_refs.as_slice(), |row| self.row_to_entry(row, true))
            .map_err(|e| e.to_string())?
            .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse LIKE search row: {:?}", r); } r.ok() })
            .collect();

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
            self.maybe_encrypt_text(text)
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
        conn.execute(
            &format!("VACUUM INTO '{}'", snapshot_path.display()),
            [],
        ).map_err(|e| format!("VACUUM INTO failed: {}", e))?;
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

        self.snapshot_before_cleanup()?;

        let cutoff = now_timestamp() - (retention_days * 86400000);
        let conn = self.db.lock().map_err(|e| e.to_string())?;

        // Collect image paths to clean up
        let image_paths: Vec<String> = conn
            .prepare(
                "SELECT content FROM clipboard_history
                 WHERE is_pinned = 0 AND timestamp < ?1 AND content_type = 'image'",
            )
            .map_err(|e| e.to_string())?
            .query_map(params![cutoff], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();

        // Batch delete expired entries (100 per batch)
        let mut total_deleted: u64 = 0;
        const BATCH_SIZE: usize = 100;

        loop {
            let expired_ids: Vec<i64> = conn
                .prepare(
                    "SELECT id FROM clipboard_history
                     WHERE is_pinned = 0 AND timestamp < ?1
                     LIMIT ?2",
                )
                .map_err(|e| e.to_string())?
                .query_map(params![cutoff, BATCH_SIZE as i64], |row| row.get(0))
                .map_err(|e| e.to_string())?
                .filter_map(|r| r.ok())
                .collect();

            if expired_ids.is_empty() { break; }

            for id in &expired_ids {
                let _ = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
            }

            let placeholders: Vec<String> = expired_ids.iter().enumerate()
                .map(|(i, _)| format!("?{}", i + 1))
                .collect();
            let sql = format!(
                "DELETE FROM clipboard_history WHERE id IN ({})",
                placeholders.join(",")
            );
            let params: Vec<Box<dyn rusqlite::types::ToSql>> = expired_ids.iter()
                .map(|id| Box::new(*id) as Box<dyn rusqlite::types::ToSql>)
                .collect();
            let refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();

            let deleted = conn.execute(&sql, refs.as_slice()).map_err(|e| e.to_string())?;
            total_deleted += deleted as u64;
        }

        // Clean up image files
        for path in &image_paths {
            let decrypted = self.maybe_decrypt_text(path);
            let p = std::path::Path::new(&decrypted);
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
        }

        // Clean up orphaned attachment files
        let data_dir = crate::global_state::get_current_data_dir().join("attachments");
        if data_dir.exists() {
            let existing_paths: HashSet<String> = conn
                .prepare("SELECT content FROM clipboard_history WHERE content_type = 'image'")
                .map_err(|e| e.to_string())?
                .query_map([], |row| row.get(0))
                .map_err(|e| e.to_string())?
                .filter_map(|r| r.ok())
                .collect();

            if let Ok(entries) = std::fs::read_dir(&data_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("png") {
                        let path_str = path.to_string_lossy().to_string();
                        if !existing_paths.contains(&path_str) {
                            let _ = std::fs::remove_file(&path);
                        }
                    }
                }
            }
        }

        Ok(total_deleted)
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
            if already_encrypted { return Ok(()); }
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
                self.maybe_encrypt_text(&content_plain),
                self.maybe_encrypt_text(&preview_plain),
                html_plain.as_ref().map(|h| self.maybe_encrypt_text(h)),
                if rich_plain.is_empty() { String::new() } else { self.maybe_encrypt_text(&rich_plain) },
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
            "UPDATE clipboard_history SET content = ?, preview = ?, html_content = ?, rich_content = ?, content_hash = ? WHERE id = ?",
            params![content_out, preview_out, html_out, rich_out, new_hash, id],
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repository::settings_repo::SettingsRepo;
    use std::sync::{Arc, Mutex};

    fn setup() -> (ClipboardRepo, SettingsRepo, Arc<Mutex<Connection>>) {
        let conn = Connection::open_in_memory().unwrap();
        super::super::migrations::run_migrations(&conn).unwrap();
        super::super::migrations::seed_default_settings(&conn).unwrap();

        // In-memory SQLite: share one connection for both read and write
        let db = Arc::new(Mutex::new(conn));

        let tag_repo = TagRepo::new(db.clone(), db.clone());
        let clipboard_repo = ClipboardRepo::new(db.clone(), db.clone(), tag_repo);
        let settings_repo = SettingsRepo::new(db.clone(), db.clone());

        (clipboard_repo, settings_repo, db)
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

        repo.delete_clipboard(history[0].id).unwrap();
        let history2 = repo.get_history(10, 0, None, None, false).unwrap();
        assert!(history2.is_empty());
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
    fn search_with_fts_trigram() {
        let (repo, _settings, _db) = setup();
        repo.add_clipboard(&make_request("剪贴板管理工具", "text")).unwrap();
        repo.add_clipboard(&make_request("普通文本内容", "text")).unwrap();

        let results = repo.search_history("剪贴板", 10, None, None).unwrap();
        assert_eq!(results.len(), 1);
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
        let (repo, _settings, _db) = setup();
        // Set a temp data dir so cleanup_expired doesn't panic
        crate::global_state::set_current_data_dir(std::path::Path::new("."));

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

        let deleted = repo.cleanup_expired(3).unwrap();
        assert_eq!(deleted, 1);

        let remaining = repo.get_history(10, 0, None, None, false).unwrap();
        assert_eq!(remaining.len(), 1);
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

}
