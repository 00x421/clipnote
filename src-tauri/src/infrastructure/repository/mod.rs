pub mod clipboard_repo;
pub mod migrations;
pub mod settings_repo;
pub mod tag_repo;

use std::sync::{Arc, Mutex};
use crate::domain::models::ClipboardEntry;
use rusqlite::{params, Connection};

/// Remove entries whose referenced image file no longer exists on disk.
/// Shared by both clipboard_repo and tag_repo.
pub fn filter_missing_images(entries: Vec<ClipboardEntry>, conn: &Arc<Mutex<Connection>>) -> Vec<ClipboardEntry> {
    entries
        .into_iter()
        .filter(|e| {
            if e.content_type != "image" { return true; }
            if e.content.starts_with("data:") || e.content.starts_with("dpapi:") { return true; }
            let path = std::path::Path::new(&e.content);
            if path.is_absolute() && path.exists() { return true; }
            log::warn!("Removing stale image entry id={}: file not found", e.id);
            if let Ok(conn) = conn.lock() {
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
