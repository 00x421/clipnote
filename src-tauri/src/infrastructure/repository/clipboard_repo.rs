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
        if value.starts_with(ENCRYPT_PREFIX) {
            encryption::decrypt_value(value).unwrap_or_else(|| value.to_string())
        } else {
            value.to_string()
        }
    }

    fn parse_row(&self, row: &rusqlite::Row) -> rusqlite::Result<RowData> {
        let content_raw: String = row.get(1)?;
        let content_type: String = row.get(2)?;
        let tags_str: String = row.get(7)?;
        let mut tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let rich_content: String = row.get(10).unwrap_or_default();
        let is_sensitive: i32 = row.get(11).unwrap_or(0);
        let html_raw: Option<String> = row.get(12).unwrap_or(None);

        if is_sensitive == 1 && !tags.iter().any(|t| t.eq_ignore_ascii_case("sensitive")) {
            tags.push("sensitive".to_string());
        }

        let html_content = html_raw.map(|h| self.maybe_decrypt_text(&h));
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

    fn row_to_entry(&self, row: &rusqlite::Row) -> rusqlite::Result<ClipboardEntry> {
        let d = self.parse_row(row)?;
        let content = self.maybe_decrypt_text(&d.content_raw);
        Ok(ClipboardEntry {
            id: d.id,
            content: truncate_content(&content, &d.content_type),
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

    fn row_to_detail(&self, row: &rusqlite::Row) -> rusqlite::Result<ClipboardDetail> {
        let d = self.parse_row(row)?;
        let content = self.maybe_decrypt_text(&d.content_raw);
        Ok(ClipboardDetail {
            id: d.id,
            content: content.clone(),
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
            .query_map(param_refs.as_slice(), |row| self.row_to_entry(row))
            .map_err(|e| e.to_string())?
            .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse history row: {:?}", r); } r.ok() })
            .collect();

        Ok(self.filter_missing_images(entries))
    }

    pub fn add_clipboard(&self, request: &AddClipboardRequest) -> Result<i64, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;

        // Determine if encryption is needed
        let _tags: Vec<String> = Vec::new();
        let should_encrypt = request.is_sensitive.unwrap_or(false);

        let mut final_content = request.content.clone();
        let mut final_preview = request.preview.clone();
        let mut final_html = request.html_content.clone();

        if should_encrypt {
            final_content = self.maybe_encrypt_text(&final_content);
            final_preview = self.maybe_encrypt_text(&final_preview);
            final_html = final_html.map(|h| self.maybe_encrypt_text(&h));
        }

        let hash = if request.content_type == "image" {
            crate::services::clipboard_listener::calc_visual_hash_from_path(&request.content) as i64
        } else {
            calc_hash(&request.content)
        };

        // Deduplication
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM clipboard_history WHERE content_hash = ?1",
                params![hash],
                |row| row.get(0),
            )
            .ok();

        if let Some(id) = existing {
            conn.execute(
                "UPDATE clipboard_history SET timestamp = ?1, source_app = ?2, use_count = use_count + 1 WHERE id = ?3",
                params![now_timestamp(), request.source_app, id],
            )
            .map_err(|e| e.to_string())?;
            return Ok(id);
        }

        let rich = request.rich_content.as_deref().unwrap_or("");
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

        Ok(self.filter_missing_images(entries))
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
            .query_map(param_refs.as_slice(), |row| self.row_to_entry(row))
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
            "(cl.content LIKE ?1 OR cl.preview LIKE ?1 OR cl.tags LIKE ?1)".to_string(),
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
            .query_map(param_refs.as_slice(), |row| self.row_to_entry(row))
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

    pub fn get_clipboard_detail(&self, id: i64) -> Result<ClipboardDetail, String> {
        let detail = self.read_db.lock().map_err(|e| e.to_string())?
            .query_row(
                "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive, html_content, link_title, favicon_url, created_at
                 FROM clipboard_history WHERE id = ?1",
                params![id],
                |row| self.row_to_detail(row),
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

    pub fn update_link_metadata(&self, id: i64, title: &str, favicon: &str) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET link_title = ?1, favicon_url = ?2 WHERE id = ?3",
            params![title, favicon, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn cleanup_expired(&self, retention_days: i64) -> Result<u64, String> {
        let cutoff = now_timestamp() - (retention_days * 86400000);
        let conn = self.db.lock().map_err(|e| e.to_string())?;

        let deleted_rows: Vec<String> = conn
            .prepare(
                "SELECT content FROM clipboard_history
                 WHERE is_pinned = 0 AND timestamp < ?1 AND content_type = 'image'",
            )
            .map_err(|e| e.to_string())?
            .query_map(params![cutoff], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse cleanup image path row: {:?}", r); } r.ok() })
            .collect();

        for path in &deleted_rows {
            let decrypted = self.maybe_decrypt_text(path);
            let p = std::path::Path::new(&decrypted);
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
        }

        // Delete expired entries and their tags
        let expired_ids: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id FROM clipboard_history WHERE is_pinned = 0 AND timestamp < ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt.query_map(params![cutoff], |row| row.get(0)).map_err(|e| e.to_string())?;
            rows.filter_map(|r| { if r.is_err() { log::warn!("Failed to parse cleanup expired id row: {:?}", r); } r.ok() }).collect()
        };

        for id in &expired_ids {
            let _ = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
        }

        let count = conn
            .execute(
                "DELETE FROM clipboard_history WHERE is_pinned = 0 AND timestamp < ?1",
                params![cutoff],
            )
            .map_err(|e| e.to_string())?;

        // Clean up orphaned attachment files
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("ClipNote")
            .join("attachments");
        if data_dir.exists() {
            let existing_paths: HashSet<String> = conn
                .prepare("SELECT content FROM clipboard_history WHERE content_type = 'image'")
                .map_err(|e| e.to_string())?
                .query_map([], |row| row.get(0))
                .map_err(|e| e.to_string())?
                .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse orphan image path row: {:?}", r); } r.ok() })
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

        Ok(count as u64)
    }

    // ── Image self-healing ───────────────────────────────

    /// Remove entries whose referenced image file no longer exists on disk.
    /// Deletes stale DB records as a side-effect (best-effort; errors logged, not propagated).
    fn filter_missing_images(&self, entries: Vec<ClipboardEntry>) -> Vec<ClipboardEntry> {
        entries
            .into_iter()
            .filter(|e| {
                if e.content_type != "image" { return true; }
                if e.content.starts_with("data:") || e.content.starts_with("dpapi:") { return true; }
                let path = std::path::Path::new(&e.content);
                if path.is_absolute() && path.exists() { return true; }
                log::warn!("Removing stale image entry id={}: file not found", e.id);
                if let Ok(conn) = self.db.lock() {
                    if let Err(err) = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![e.id]) {
                        log::error!("Failed to delete entry_tags for stale image {}: {}", e.id, err);
                    }
                    if let Err(err) = conn.execute("DELETE FROM clipboard_history WHERE id = ?", params![e.id]) {
                        log::error!("Failed to delete stale image entry {}: {}", e.id, err);
                    }
                }
                false
            })
            .collect()
    }

    // ── Encryption alignment helpers ──────────────────────

    pub fn encrypt_entry_with_conn(
        &self,
        conn: &Connection,
        id: i64,
    ) -> Result<(), String> {
        let (content_raw, preview_raw, html_raw, content_type, content_hash): (
            String,
            String,
            Option<String>,
            String,
            i64,
        ) = conn
            .query_row(
                "SELECT content, preview, html_content, content_type, content_hash FROM clipboard_history WHERE id = ?",
                params![id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2).ok(),
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .map_err(|e| e.to_string())?;

        let already_encrypted = content_raw.starts_with(ENCRYPT_PREFIX)
            && preview_raw.starts_with(ENCRYPT_PREFIX)
            && html_raw
                .as_ref()
                .map(|h| h.starts_with(ENCRYPT_PREFIX))
                .unwrap_or(true);
        if already_encrypted {
            return Ok(());
        }

        let content_plain = self.maybe_decrypt_text(&content_raw);
        let preview_plain = self.maybe_decrypt_text(&preview_raw);
        let html_plain = html_raw.map(|h| self.maybe_decrypt_text(&h));

        let content_enc = self.maybe_encrypt_text(&content_plain);
        let preview_enc = self.maybe_encrypt_text(&preview_plain);
        let html_enc = html_plain.as_ref().map(|h| self.maybe_encrypt_text(h));
        let new_hash = if content_type != "image" {
            calc_hash(&content_plain)
        } else {
            content_hash
        };

        conn.execute(
            "UPDATE clipboard_history SET content = ?, preview = ?, html_content = ?, content_hash = ? WHERE id = ?",
            params![content_enc, preview_enc, html_enc, new_hash, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn decrypt_entry_with_conn(
        &self,
        conn: &Connection,
        id: i64,
    ) -> Result<(), String> {
        let (content_raw, preview_raw, html_raw, content_type, content_hash): (
            String,
            String,
            Option<String>,
            String,
            i64,
        ) = conn
            .query_row(
                "SELECT content, preview, html_content, content_type, content_hash FROM clipboard_history WHERE id = ?",
                params![id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2).ok(),
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .map_err(|e| e.to_string())?;

        let any_encrypted = content_raw.starts_with(ENCRYPT_PREFIX)
            || preview_raw.starts_with(ENCRYPT_PREFIX)
            || html_raw
                .as_ref()
                .map(|h| h.starts_with(ENCRYPT_PREFIX))
                .unwrap_or(false);
        if !any_encrypted {
            return Ok(());
        }

        let content_plain = self.maybe_decrypt_text(&content_raw);
        let preview_plain = self.maybe_decrypt_text(&preview_raw);
        let html_plain = html_raw.map(|h| self.maybe_decrypt_text(&h));
        let new_hash = if content_type != "image" {
            calc_hash(&content_plain)
        } else {
            content_hash
        };

        conn.execute(
            "UPDATE clipboard_history SET content = ?, preview = ?, html_content = ?, content_hash = ? WHERE id = ?",
            params![content_plain, preview_plain, html_plain, new_hash, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}
