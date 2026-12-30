// SPDX-License-Identifier: GPL-3.0-or-later
pub mod clipboard_repo;
pub mod migrations;
pub mod settings_repo;
pub mod tag_repo;

use std::sync::{Arc, Mutex};
use crate::domain::models::ClipboardEntry;
use rusqlite::{params, Connection};

/// Filter out entries whose referenced image file no longer exists on disk.
/// Stale IDs are queued for background deletion instead of being removed synchronously.
pub fn filter_missing_images(entries: Vec<ClipboardEntry>, conn: &Arc<Mutex<Connection>>) -> Vec<ClipboardEntry> {
    let (valid, stale_ids): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| {
        if e.content_type != "image" { return true; }
        if e.content.starts_with("data:") || e.content.starts_with("dpapi:") { return true; }
        let path = std::path::Path::new(&e.content);
        !path.is_absolute() || path.exists()
    });

    if !stale_ids.is_empty() {
        let ids: Vec<i64> = stale_ids.iter().map(|e| e.id).collect();
        log::warn!("Queuing {} stale image entries for cleanup: {:?}", ids.len(), ids);
        let conn_clone = conn.clone();
        std::thread::spawn(move || {
            if let Ok(mut conn) = conn_clone.lock() {
                // Delete entry_tags then history rows inside ONE transaction.
                // (The previous version opened a transaction but executed the
                // DELETEs on the outer connection, so each delete auto-committed.)
                match conn.transaction() {
                    Ok(tx) => {
                        for id in &ids {
                            let _ = tx.execute("DELETE FROM entry_tags WHERE entry_id = ?", params![id]);
                        }
                        for id in &ids {
                            let _ = tx.execute("DELETE FROM clipboard_history WHERE id = ?", params![id]);
                        }
                        if let Err(e) = tx.commit() {
                            log::error!("filter_missing_images: commit failed: {}", e);
                        }
                    }
                    Err(e) => log::error!("filter_missing_images: begin transaction failed: {}", e),
                }
            }
        });
    }

    valid
}
