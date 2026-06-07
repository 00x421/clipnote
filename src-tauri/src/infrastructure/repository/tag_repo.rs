use crate::domain::models::ClipboardEntry;
use crate::infrastructure::encryption;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct TagRepo {
    conn: Arc<Mutex<Connection>>,
    read_conn: Arc<Mutex<Connection>>,
}

impl TagRepo {
    pub fn new(conn: Arc<Mutex<Connection>>, read_conn: Arc<Mutex<Connection>>) -> Self {
        Self { conn, read_conn }
    }

    fn maybe_decrypt_text(&self, value: &str) -> String {
        if value.starts_with(crate::infrastructure::encryption::ENCRYPT_PREFIX) {
            encryption::decrypt_value(value).unwrap_or_else(|| value.to_string())
        } else {
            value.to_string()
        }
    }

    fn refresh_entry_tags_json(conn: &Connection, entry_id: i64) -> Result<(), String> {
        let mut stmt = conn
            .prepare("SELECT tag FROM entry_tags WHERE entry_id = ? ORDER BY tag")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![entry_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;

        let mut tags: Vec<String> = Vec::new();
        for row in rows {
            if let Ok(tag) = row {
                if !tag.trim().is_empty() {
                    tags.push(tag);
                }
            }
        }

        let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".to_string());
        conn.execute(
            "UPDATE clipboard_history SET tags = ? WHERE id = ?",
            params![tags_json, entry_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_entry_tags(&self, id: i64, tags: Vec<String>) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut seen: HashSet<String> = HashSet::new();
        let mut cleaned: Vec<String> = Vec::new();
        for tag in tags {
            let t = tag.trim();
            if t.is_empty() {
                continue;
            }
            let t_owned = t.to_string();
            if seen.insert(t_owned.clone()) {
                cleaned.push(t_owned);
            }
        }

        conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id])
            .map_err(|e| e.to_string())?;
        for tag in &cleaned {
            conn.execute(
                "INSERT OR IGNORE INTO entry_tags (entry_id, tag) VALUES (?1, ?2)",
                params![id, tag],
            )
            .map_err(|e| e.to_string())?;
        }

        let tags_json = serde_json::to_string(&cleaned).unwrap_or_else(|_| "[]".to_string());
        conn.execute(
            "UPDATE clipboard_history SET tags = ? WHERE id = ?",
            params![tags_json, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_all_with_counts(&self) -> Result<HashMap<String, i32>, String> {
        let conn = self.read_conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT tag, COUNT(*) FROM entry_tags GROUP BY tag")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i32>(1)?))
            })
            .map_err(|e| e.to_string())?;

        let mut tag_counts: HashMap<String, i32> = HashMap::new();
        for row in rows {
            if let Ok((tag, count)) = row {
                tag_counts.insert(tag, count);
            }
        }

        // Include saved tags with 0 count
        let mut stmt_saved = conn
            .prepare("SELECT name FROM saved_tags")
            .map_err(|e| e.to_string())?;
        let saved_rows = stmt_saved
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;

        for row in saved_rows {
            if let Ok(name) = row {
                tag_counts.entry(name).or_insert(0);
            }
        }

        Ok(tag_counts)
    }

    pub fn create(&self, name: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO saved_tags (name) VALUES (?)",
            params![name],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rename(&self, old_name: &str, new_name: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        let old_color: Option<String> = conn
            .query_row(
                "SELECT color FROM saved_tags WHERE name = ?",
                params![old_name],
                |row| row.get(0),
            )
            .ok();

        conn.execute(
            "INSERT OR IGNORE INTO saved_tags (name, color) VALUES (?1, ?2)",
            params![new_name, old_color],
        )
        .map_err(|e| e.to_string())?;

        let _ = conn.execute("DELETE FROM saved_tags WHERE name = ?", params![old_name]);

        let mut stmt = conn
            .prepare("SELECT entry_id FROM entry_tags WHERE tag = ?")
            .map_err(|e| e.to_string())?;
        let ids: Vec<i64> = stmt
            .query_map(params![old_name], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();

        for id in ids {
            conn.execute(
                "INSERT OR IGNORE INTO entry_tags (entry_id, tag) VALUES (?1, ?2)",
                params![id, new_name],
            )
            .map_err(|e| e.to_string())?;
            conn.execute(
                "DELETE FROM entry_tags WHERE entry_id = ? AND tag = ?",
                params![id, old_name],
            )
            .map_err(|e| e.to_string())?;
            Self::refresh_entry_tags_json(&conn, id)?;
        }
        Ok(())
    }

    pub fn delete_globally(&self, name: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        let _ = conn.execute("DELETE FROM saved_tags WHERE name = ?", params![name]);

        let mut stmt = conn
            .prepare("SELECT entry_id FROM entry_tags WHERE tag = ?")
            .map_err(|e| e.to_string())?;
        let ids: Vec<i64> = stmt
            .query_map(params![name], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();

        for id in ids {
            // Clean up attachment files for image entries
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
            let _ = conn.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
            let _ = conn.execute("DELETE FROM clipboard_history WHERE id = ?", params![id]);
        }
        Ok(())
    }

    pub fn set_color(&self, name: &str, color: Option<String>) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if let Some(c) = color {
            conn.execute(
                "INSERT INTO saved_tags (name, color) VALUES (?1, ?2)
                 ON CONFLICT(name) DO UPDATE SET color = ?2",
                params![name, c],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE saved_tags SET color = NULL WHERE name = ?1",
                params![name],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn get_colors(&self) -> Result<HashMap<String, String>, String> {
        let conn = self.read_conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT name, color FROM saved_tags WHERE color IS NOT NULL AND color != ''")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;

        let mut map = HashMap::new();
        for row in rows {
            if let Ok((name, color)) = row {
                map.insert(name, color);
            }
        }
        Ok(map)
    }

    pub fn get_entries_by_tag(&self, tag: &str) -> Result<Vec<ClipboardEntry>, String> {
        let conn = self.read_conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT ch.id, ch.content, ch.content_type, ch.source_app, ch.timestamp, ch.preview,
                    ch.content_hash, ch.tags, ch.is_pinned, ch.use_count, ch.rich_content,
                    ch.is_sensitive, ch.html_content, ch.link_title, ch.favicon_url, ch.created_at
             FROM clipboard_history ch
             INNER JOIN entry_tags et ON ch.id = et.entry_id
             WHERE et.tag = ?
             ORDER BY ch.is_pinned DESC, ch.timestamp DESC",
        ).map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([tag], |row| {
                let content_raw: String = row.get(1)?;
                let content_type: String = row.get(2)?;
                let tags_str: String = row.get(7).unwrap_or_else(|_| "[]".to_string());
                let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
                let rich_content: String = row.get(10).unwrap_or_default();
                let is_sensitive: i32 = row.get(11).unwrap_or(0);
                let html_content: Option<String> = row.get(12).unwrap_or(None);

                Ok(ClipboardEntry {
                    id: row.get(0)?,
                    content: crate::domain::models::truncate_content(&content_raw, &content_type),
                    content_type,
                    source_app: row.get(3)?,
                    timestamp: row.get(4)?,
                    preview: row.get(5)?,
                    content_hash: row.get(6)?,
                    tags,
                    is_pinned: row.get::<_, i32>(8)? == 1,
                    use_count: row.get(9)?,
                    is_external: crate::domain::models::is_image_content(&content_raw),
                    rich_content,
                    is_sensitive: is_sensitive == 1,
                    html_content,
                    link_title: row.get(13).unwrap_or_default(),
                    favicon_url: row.get(14).unwrap_or_default(),
                    created_at: row.get(15).unwrap_or_else(|_| row.get::<_, i64>(4).unwrap_or(0)),
                })
            })
            .map_err(|e| e.to_string())?;

        let mut history = Vec::new();
        for row in rows {
            if let Ok(entry) = row {
                history.push(entry);
            }
        }
        Ok(super::filter_missing_images(history, &self.conn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repository::clipboard_repo::ClipboardRepo;
    use crate::domain::models::AddClipboardRequest;

    fn setup() -> (TagRepo, ClipboardRepo) {
        let conn = Connection::open_in_memory().unwrap();
        super::super::migrations::run_migrations(&conn).unwrap();
        super::super::migrations::seed_default_settings(&conn).unwrap();
        let db = Arc::new(Mutex::new(conn));

        let tag_repo = TagRepo::new(db.clone(), db.clone());
        let clipboard_repo = ClipboardRepo::new(db.clone(), db, tag_repo.clone());

        (tag_repo, clipboard_repo)
    }

    fn make_request(content: &str) -> AddClipboardRequest {
        AddClipboardRequest {
            content: content.to_string(),
            content_type: "text".to_string(),
            source_app: "test".to_string(),
            preview: content.chars().take(100).collect(),
            rich_content: None,
            is_sensitive: Some(false),
            html_content: None,
        }
    }

    #[test]
    fn create_tag() {
        let (tag_repo, _) = setup();
        tag_repo.create("important").unwrap();
        let counts = tag_repo.get_all_with_counts().unwrap();
        assert_eq!(counts.get("important"), Some(&0));
    }

    #[test]
    fn get_all_with_counts_includes_saved_tags() {
        let (tag_repo, _) = setup();
        let counts = tag_repo.get_all_with_counts().unwrap();
        assert!(counts.contains_key("sensitive"));
        assert!(counts.contains_key("密码"));
    }

    #[test]
    fn update_entry_tags() {
        let (tag_repo, clip_repo) = setup();
        let id = clip_repo.add_clipboard(&make_request("tagged content")).unwrap();

        tag_repo.update_entry_tags(id, vec!["work".to_string(), "important".to_string()]).unwrap();

        let detail = clip_repo.get_clipboard_detail(id).unwrap();
        assert!(detail.tags.contains(&"work".to_string()));
        assert!(detail.tags.contains(&"important".to_string()));
    }

    #[test]
    fn rename_tag() {
        let (tag_repo, clip_repo) = setup();
        let id = clip_repo.add_clipboard(&make_request("renamed")).unwrap();
        tag_repo.update_entry_tags(id, vec!["old-tag".to_string()]).unwrap();

        tag_repo.create("old-tag").unwrap();
        tag_repo.rename("old-tag", "new-tag").unwrap();

        let detail = clip_repo.get_clipboard_detail(id).unwrap();
        assert!(detail.tags.contains(&"new-tag".to_string()));
        assert!(!detail.tags.contains(&"old-tag".to_string()));
    }

    #[test]
    fn delete_globally_removes_tagged_entries() {
        let (tag_repo, clip_repo) = setup();
        let id1 = clip_repo.add_clipboard(&make_request("entry1")).unwrap();
        let id2 = clip_repo.add_clipboard(&make_request("entry2")).unwrap();

        tag_repo.update_entry_tags(id1, vec!["temporary".to_string()]).unwrap();
        tag_repo.update_entry_tags(id2, vec!["temporary".to_string()]).unwrap();

        tag_repo.delete_globally("temporary").unwrap();

        assert!(clip_repo.get_clipboard_detail(id1).is_err());
        assert!(clip_repo.get_clipboard_detail(id2).is_err());
    }

    #[test]
    fn set_and_get_color() {
        let (tag_repo, _) = setup();
        tag_repo.create("colored").unwrap();
        tag_repo.set_color("colored", Some("#ff0000".to_string())).unwrap();

        let colors = tag_repo.get_colors().unwrap();
        assert_eq!(colors.get("colored"), Some(&"#ff0000".to_string()));
    }

    #[test]
    fn tag_counts_reflect_usage() {
        let (tag_repo, clip_repo) = setup();
        let id1 = clip_repo.add_clipboard(&make_request("a")).unwrap();
        let id2 = clip_repo.add_clipboard(&make_request("b")).unwrap();

        tag_repo.update_entry_tags(id1, vec!["shared".to_string()]).unwrap();
        tag_repo.update_entry_tags(id2, vec!["shared".to_string()]).unwrap();

        let counts = tag_repo.get_all_with_counts().unwrap();
        assert_eq!(counts.get("shared"), Some(&2));
    }
}
