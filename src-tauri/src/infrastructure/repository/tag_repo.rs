// SPDX-License-Identifier: GPL-3.0-or-later
use crate::domain::models::ClipboardEntry;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Tags the schema seeds for itself on first run. They are not user clutter,
/// so the unused-tag cleanup leaves them alone.
fn is_builtin_tag(name: &str) -> bool {
    name.eq_ignore_ascii_case("sensitive") || name == "密码"
}

#[derive(Clone)]
pub struct TagRepo {
    conn: Arc<Mutex<Connection>>,
    read_conn: Arc<Mutex<Connection>>,
}

impl TagRepo {
    pub fn new(conn: Arc<Mutex<Connection>>, read_conn: Arc<Mutex<Connection>>) -> Self {
        Self { conn, read_conn }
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

    pub fn get_all_with_counts(&self) -> Result<Vec<(String, i32)>, String> {
        let conn = self.read_conn.lock().map_err(|e| e.to_string())?;

        // Count entries per tag from entry_tags
        let mut stmt = conn
            .prepare("SELECT tag, COUNT(*) FROM entry_tags GROUP BY tag")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i32>(1)?))
            })
            .map_err(|e| e.to_string())?;

        let mut counts: HashMap<String, i32> = HashMap::new();
        for row in rows {
            if let Ok((tag, count)) = row {
                counts.insert(tag, count);
            }
        }

        // Saved tags: ordered by user's sort_order, then name. Include any that
        // don't yet have entries (count 0).
        let mut stmt_saved = conn
            .prepare("SELECT name, sort_order FROM saved_tags ORDER BY sort_order ASC, name ASC")
            .map_err(|e| e.to_string())?;
        let saved_rows = stmt_saved
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;

        let mut ordered: Vec<(String, i32)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for row in saved_rows {
            if let Ok((name, _sort_order)) = row {
                let count = counts.remove(&name).unwrap_or(0);
                ordered.push((name.clone(), count));
                seen.insert(name);
            }
        }

        // Remaining tags (in entry_tags but not saved_tags): append after saved
        // tags, sorted by count desc then name. These are not user-reorderable
        // until they get promoted into saved_tags via reorder().
        let mut unsaved: Vec<(String, i32)> = counts
            .into_iter()
            .filter(|(n, _)| !seen.contains(n))
            .collect();
        unsaved.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ordered.extend(unsaved);

        Ok(ordered)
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

    /// Reorder tags to match the given name sequence. Any name not already in
    /// saved_tags is auto-saved (with default color NULL) so the user's chosen
    /// order is durable. sort_order is rewritten to 0..N for the provided names;
    /// saved_tags not in the input keep their existing relative order but are
    /// bumped past the end of the new sequence.
    pub fn reorder(&self, names: &[String]) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        // Promote any unknown names into saved_tags first.
        for name in names {
            tx.execute(
                "INSERT OR IGNORE INTO saved_tags (name) VALUES (?1)",
                params![name],
            )
            .map_err(|e| e.to_string())?;
        }

        // Assign sort_order based on the input position.
        for (idx, name) in names.iter().enumerate() {
            tx.execute(
                "UPDATE saved_tags SET sort_order = ?1 WHERE name = ?2",
                params![idx as i64, name],
            )
            .map_err(|e| e.to_string())?;
        }

        // Push any saved_tags not mentioned in `names` past the end of the new
        // sequence, preserving their existing relative order.
        let mut leftover: Vec<String> = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT name FROM saved_tags ORDER BY sort_order ASC, name ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for row in rows {
                if let Ok(name) = row {
                    if !names.contains(&name) {
                        leftover.push(name);
                    }
                }
            }
        }
        for (offset, name) in leftover.iter().enumerate() {
            tx.execute(
                "UPDATE saved_tags SET sort_order = ?1 WHERE name = ?2",
                params![(names.len() + offset) as i64, name],
            )
            .map_err(|e| e.to_string())?;
        }

        tx.commit().map_err(|e| e.to_string())?;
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

        let mut stmt = conn
            .prepare("SELECT entry_id FROM entry_tags WHERE tag = ?")
            .map_err(|e| e.to_string())?;
        let ids: Vec<i64> = stmt
            .query_map(params![name], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);

        let _ = conn.execute("DELETE FROM saved_tags WHERE name = ?", params![name]);
        let _ = conn.execute("DELETE FROM entry_tags WHERE tag = ?", params![name]);

        for id in ids {
            Self::refresh_entry_tags_json(&conn, id)?;
        }
        Ok(())
    }
    /// (total tags the tag manager shows, user-made saved tags no entry uses).
    /// The seeded system tags are never counted as unused — see
    /// `is_builtin_tag`.
    pub fn usage(&self) -> Result<(u64, u64), String> {
        let tags = self.get_all_with_counts()?;
        let total = tags.len() as u64;
        let unused = tags
            .iter()
            .filter(|(name, count)| *count == 0 && !is_builtin_tag(name))
            .count() as u64;
        Ok((total, unused))
    }

    /// Delete the tags `usage` counts as unused. Only `saved_tags` rows go:
    /// entries and their `entry_tags` are untouched, and the built-in seeds
    /// stay (removing one of those is the tag manager's explicit delete).
    pub fn delete_unused(&self) -> Result<u64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let unused: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT name FROM saved_tags s
                     WHERE NOT EXISTS (SELECT 1 FROM entry_tags e WHERE e.tag = s.name)",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };
        let mut removed = 0u64;
        for name in unused.into_iter().filter(|n| !is_builtin_tag(n)) {
            removed += conn
                .execute("DELETE FROM saved_tags WHERE name = ?", params![name])
                .map_err(|e| e.to_string())? as u64;
        }
        Ok(removed)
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
                let mut tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
                let rich_raw: String = row.get(10).unwrap_or_default();
                let is_sensitive: i32 = row.get(11).unwrap_or(0);
                let html_raw: Option<String> = row.get(12).unwrap_or(None);
                let preview_raw: String = row.get(5)?;

                // Mirror the main-list read path (clipboard_repo::parse_row):
                // decrypt DPAPI-ciphered fields and normalize the sensitive tag,
                // otherwise sensitive entries render as `dpapi:` garbage here.
                if is_sensitive == 1 && !tags.iter().any(|t| t.eq_ignore_ascii_case("sensitive")) {
                    tags.push("sensitive".to_string());
                }

                let content_plain = crate::infrastructure::encryption::maybe_decrypt(&content_raw);

                Ok(ClipboardEntry {
                    id: row.get(0)?,
                    content: crate::domain::models::truncate_content(&content_plain, &content_type),
                    content_type,
                    source_app: row.get(3)?,
                    timestamp: row.get(4)?,
                    preview: crate::infrastructure::encryption::maybe_decrypt(&preview_raw),
                    content_hash: row.get(6)?,
                    tags,
                    is_pinned: row.get::<_, i32>(8)? == 1,
                    use_count: row.get(9)?,
                    is_external: crate::domain::models::is_image_content(&content_raw),
                    rich_content: if rich_raw.is_empty() {
                        String::new()
                    } else {
                        crate::infrastructure::encryption::maybe_decrypt(&rich_raw)
                    },
                    is_sensitive: is_sensitive == 1,
                    html_content: html_raw.map(|h| crate::infrastructure::encryption::maybe_decrypt(&h)),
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
            content_hash: None,
        }
    }

    fn count_for(tags: &[(String, i32)], name: &str) -> Option<i32> {
        tags.iter().find(|(n, _)| n == name).map(|(_, c)| *c)
    }

    #[test]
    fn create_tag() {
        let (tag_repo, _) = setup();
        tag_repo.create("important").unwrap();
        let tags = tag_repo.get_all_with_counts().unwrap();
        assert_eq!(count_for(&tags, "important"), Some(0));
    }

    #[test]
    fn get_all_with_counts_includes_saved_tags() {
        let (tag_repo, _) = setup();
        let tags = tag_repo.get_all_with_counts().unwrap();
        assert!(tags.iter().any(|(n, _)| n == "sensitive"));
        assert!(tags.iter().any(|(n, _)| n == "密码"));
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
    fn delete_globally_removes_tag_but_keeps_entries() {
        let (tag_repo, clip_repo) = setup();
        let id1 = clip_repo.add_clipboard(&make_request("entry1")).unwrap();
        let id2 = clip_repo.add_clipboard(&make_request("entry2")).unwrap();

        tag_repo.update_entry_tags(id1, vec!["temporary".to_string()]).unwrap();
        tag_repo.update_entry_tags(id2, vec!["temporary".to_string()]).unwrap();

        tag_repo.delete_globally("temporary").unwrap();

        // entries themselves are preserved
        assert!(clip_repo.get_clipboard_detail(id1).is_ok());
        assert!(clip_repo.get_clipboard_detail(id2).is_ok());

        // tag no longer appears in the global tag list
        let tags = tag_repo.get_all_with_counts().unwrap();
        assert!(!tags.iter().any(|(n, _)| n == "temporary"));

        // the entries no longer carry this tag
        let detail1 = clip_repo.get_clipboard_detail(id1).unwrap();
        assert!(!detail1.tags.contains(&"temporary".to_string()));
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

        let tags = tag_repo.get_all_with_counts().unwrap();
        assert_eq!(count_for(&tags, "shared"), Some(2));
    }

    #[test]
    fn reorder_persists_sort_order() {
        let (tag_repo, _) = setup();
        // Defaults seeded by migration 3: sensitive, 密码
        tag_repo.create("alpha").unwrap();
        tag_repo.create("beta").unwrap();

        tag_repo
            .reorder(&["beta".to_string(), "alpha".to_string(), "sensitive".to_string()])
            .unwrap();

        let tags = tag_repo.get_all_with_counts().unwrap();
        let names: Vec<&str> = tags.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names[..3], ["beta", "alpha", "sensitive"]);
    }

    #[test]
    fn reorder_promotes_unsaved_tag() {
        let (tag_repo, _) = setup();
        // Reorder a name that doesn't exist in saved_tags yet
        tag_repo.reorder(&["new-one".to_string(), "sensitive".to_string()]).unwrap();

        let tags = tag_repo.get_all_with_counts().unwrap();
        let names: Vec<&str> = tags.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names[0], "new-one");
        assert_eq!(names[1], "sensitive");
    }

    #[test]
    fn get_entries_by_tag_decrypts_sensitive_entries() {
        let (tag_repo, clip_repo) = setup();
        // Sensitive entries are stored with DPAPI-ciphered content/preview.
        let mut req = make_request("secret-password-xyz-tagview");
        req.is_sensitive = Some(true);
        let id = clip_repo.add_clipboard(&req).unwrap();

        tag_repo.update_entry_tags(id, vec!["密码".to_string()]).unwrap();

        let entries = tag_repo.get_entries_by_tag("密码").unwrap();
        let entry = entries
            .iter()
            .find(|e| e.id == id)
            .expect("entry should appear in its tag view");
        // Must be plaintext, not `dpapi:` ciphertext.
        assert_eq!(entry.content, "secret-password-xyz-tagview");
        assert_eq!(entry.preview, "secret-password-xyz-tagview");
        assert!(!entry.content.starts_with(crate::infrastructure::encryption::ENCRYPT_PREFIX));
        // Sensitive flag normalized into the tag list like the main list does.
        assert!(entry.tags.iter().any(|t| t.eq_ignore_ascii_case("sensitive")));
    }
    #[test]
    fn unused_tag_cleanup_keeps_used_and_builtin_tags() {
        let (tag_repo, clip_repo) = setup();
        let id = clip_repo.add_clipboard(&make_request("tagged")).unwrap();
        tag_repo.update_entry_tags(id, vec!["used".to_string()]).unwrap();
        tag_repo.create("used").unwrap();
        tag_repo.create("stale").unwrap();
        // The seeded system tags also have no entries; `usage` must not count
        // them as unused, and `delete_unused` must keep them.
        assert_eq!(tag_repo.usage().unwrap().1, 1);
        assert_eq!(tag_repo.delete_unused().unwrap(), 1);
        let names: Vec<String> = tag_repo
            .get_all_with_counts()
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert!(names.contains(&"used".to_string()));
        for builtin in ["sensitive", "密码"] {
            assert!(names.contains(&builtin.to_string()), "{builtin} must survive");
        }
        assert!(!names.contains(&"stale".to_string()));
        assert_eq!(tag_repo.usage().unwrap().1, 0);
        assert_eq!(tag_repo.delete_unused().unwrap(), 0);
    }
}
