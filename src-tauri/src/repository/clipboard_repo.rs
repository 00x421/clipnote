use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

const CONTENT_TRUNCATE_LEN: usize = 2000;
const TRUNCATE_SUFFIX: &str = "\n\n... [Truncated for speed]";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClipboardEntry {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub timestamp: i64,
    pub preview: String,
    pub content_hash: i64,
    pub tags: Vec<String>,
    pub is_pinned: bool,
    pub use_count: i32,
    pub is_external: bool,
    pub rich_content: String,
    pub is_sensitive: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClipboardDetail {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub timestamp: i64,
    pub preview: String,
    pub content_hash: i64,
    pub tags: Vec<String>,
    pub is_pinned: bool,
    pub use_count: i32,
    pub is_external: bool,
    pub rich_content: String,
    pub is_sensitive: bool,
}

#[derive(Debug, Deserialize)]
pub struct AddClipboardRequest {
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
    pub rich_content: Option<String>,
    pub is_sensitive: Option<bool>,
}

fn calc_hash(content: &str) -> i64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish() as i64
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn is_image_content(content: &str) -> bool {
    content.contains("attachments\\img_") || content.contains("attachments/img_")
        || content.starts_with("data:image/")
}

fn truncate_content(content: &str, content_type: &str) -> String {
    if content_type == "image" {
        return content.to_string();
    }
    if content.len() <= CONTENT_TRUNCATE_LEN {
        return content.to_string();
    }
    let truncated: String = content.chars().take(CONTENT_TRUNCATE_LEN).collect();
    format!("{}{}", truncated, TRUNCATE_SUFFIX)
}

pub struct ClipboardRepo {
    db: Arc<Mutex<Connection>>,
}

impl ClipboardRepo {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    fn row_to_entry(row: &rusqlite::Row) -> rusqlite::Result<ClipboardEntry> {
        let content: String = row.get(1)?;
        let content_type: String = row.get(2)?;
        let tags_str: String = row.get(7)?;
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let rich_content: String = row.get(10).unwrap_or_default();
        let is_sensitive: i32 = row.get(11).unwrap_or(0);
        Ok(ClipboardEntry {
            id: row.get(0)?,
            content: truncate_content(&content, &content_type),
            content_type,
            source_app: row.get(3)?,
            timestamp: row.get(4)?,
            preview: row.get(5)?,
            content_hash: row.get(6)?,
            tags,
            is_pinned: row.get::<_, i32>(8)? == 1,
            use_count: row.get(9)?,
            is_external: is_image_content(&content),
            rich_content,
            is_sensitive: is_sensitive == 1,
        })
    }

    fn row_to_detail(row: &rusqlite::Row) -> rusqlite::Result<ClipboardDetail> {
        let content: String = row.get(1)?;
        let tags_str: String = row.get(7)?;
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let rich_content: String = row.get(10).unwrap_or_default();
        let is_sensitive: i32 = row.get(11).unwrap_or(0);
        Ok(ClipboardDetail {
            id: row.get(0)?,
            content: content.clone(),
            content_type: row.get(2)?,
            source_app: row.get(3)?,
            timestamp: row.get(4)?,
            preview: row.get(5)?,
            content_hash: row.get(6)?,
            tags,
            is_pinned: row.get::<_, i32>(8)? == 1,
            use_count: row.get(9)?,
            is_external: is_image_content(&content),
            rich_content,
            is_sensitive: is_sensitive == 1,
        })
    }

    pub fn get_history(&self, limit: i32, offset: i32, content_type: Option<&str>, source_app: Option<&str>, pinned_only: bool) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;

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

        let where_clause = if conditions.is_empty() { String::new() } else { format!("WHERE {}", conditions.join(" AND ")) };

        let query = format!(
            "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive
             FROM clipboard_history
             {} ORDER BY is_pinned DESC, timestamp DESC
             LIMIT ?{} OFFSET ?{}",
            where_clause, idx, idx + 1
        );

        param_values.push(Box::new(limit));
        param_values.push(Box::new(offset));

        let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();

        let entries: Vec<ClipboardEntry> = stmt
            .query_map(param_refs.as_slice(), Self::row_to_entry)
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();

        Ok(entries)
    }

    pub fn add_clipboard(&self, request: &AddClipboardRequest) -> Result<i64, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let hash = calc_hash(&request.content);

        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM clipboard_history WHERE content_hash = ?1",
                params![hash],
                |row| row.get(0),
            )
            .ok();

        if let Some(id) = existing {
            conn.execute(
                "UPDATE clipboard_history SET timestamp = ?1 WHERE id = ?2",
                params![now_timestamp(), id],
            )
            .map_err(|e| e.to_string())?;
            return Ok(id);
        }

        let rich = request.rich_content.as_deref().unwrap_or("");
        let sensitive = if request.is_sensitive.unwrap_or(false) { 1 } else { 0 };

        conn.execute(
            "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', 0, 1, ?7, ?8)",
            params![
                request.content,
                request.content_type,
                request.source_app,
                now_timestamp(),
                request.preview,
                hash,
                rich,
                sensitive,
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(conn.last_insert_rowid())
    }

    pub fn delete_clipboard(&self, id: i64) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM clipboard_history WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM clipboard_history WHERE is_pinned = 0", [])
            .map_err(|e| e.to_string())?;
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

    pub fn search_history(&self, query: &str, limit: i32, content_type: Option<&str>, source_app: Option<&str>) -> Result<Vec<ClipboardEntry>, String> {
        let use_fts = query.chars().count() >= 3;

        if use_fts {
            if let Ok(entries) = self.search_with_fts(query, limit, content_type, source_app) {
                return Ok(entries);
            }
        }

        self.search_with_like(query, limit, content_type, source_app)
    }

    fn search_with_fts(&self, query: &str, limit: i32, content_type: Option<&str>, source_app: Option<&str>) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;

        let mut conditions = Vec::new();
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
        let mut idx = 1;

        let escaped = query.replace('"', "\"\"");
        conditions.push(format!("cl.id IN (SELECT rowid FROM clip_fts WHERE clip_fts MATCH ?{})", idx));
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
            "SELECT cl.id, cl.content, cl.content_type, cl.source_app, cl.timestamp, cl.preview, cl.content_hash, cl.tags, cl.is_pinned, cl.use_count, cl.rich_content, cl.is_sensitive
             FROM clipboard_history cl
             WHERE {} ORDER BY cl.is_pinned DESC, cl.timestamp DESC LIMIT ?{}",
            conditions.join(" AND "), idx
        );

        param_values.push(Box::new(limit));
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let entries: Vec<ClipboardEntry> = stmt
            .query_map(param_refs.as_slice(), Self::row_to_entry)
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();

        Ok(entries)
    }

    fn search_with_like(&self, query: &str, limit: i32, content_type: Option<&str>, source_app: Option<&str>) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let pattern = format!("%{}%", query);

        let mut conditions = vec!["(cl.content LIKE ?1 OR cl.preview LIKE ?1 OR cl.tags LIKE ?1)".to_string()];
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
            "SELECT cl.id, cl.content, cl.content_type, cl.source_app, cl.timestamp, cl.preview, cl.content_hash, cl.tags, cl.is_pinned, cl.use_count, cl.rich_content, cl.is_sensitive
             FROM clipboard_history cl
             WHERE {} ORDER BY cl.is_pinned DESC, cl.timestamp DESC LIMIT ?{}",
            conditions.join(" AND "), idx
        );

        param_values.push(Box::new(limit));
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let entries = stmt
            .query_map(param_refs.as_slice(), Self::row_to_entry)
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();

        Ok(entries)
    }

    pub fn update_tags(&self, id: i64, tags: Vec<String>) -> Result<(), String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let tags_json = serde_json::to_string(&tags).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_history SET tags = ?1 WHERE id = ?2",
            params![tags_json, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_clipboard_detail(&self, id: i64) -> Result<ClipboardDetail, String> {
        let conn = self.db.lock().map_err(|e| e.to_string())?;
        let result = conn.query_row(
            "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count, rich_content, is_sensitive
             FROM clipboard_history WHERE id = ?1",
            params![id],
            Self::row_to_detail,
        );
        result.map_err(|e| e.to_string())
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
            .filter_map(|r| r.ok())
            .collect();

        for path in &deleted_rows {
            let p = std::path::Path::new(path);
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
        }

        let count = conn
            .execute(
                "DELETE FROM clipboard_history WHERE is_pinned = 0 AND timestamp < ?1",
                params![cutoff],
            )
            .map_err(|e| e.to_string())?;

        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("ClipNote")
            .join("attachments");
        if data_dir.exists() {
            let existing_paths: std::collections::HashSet<String> = conn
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

        Ok(count as u64)
    }
}
