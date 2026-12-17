//! Writing remote changes into the local database.
//!
//! One batch, one transaction, and the outbox triggers muted for the duration:
//! the gate is `sync_live_state.apply_depth`, which the triggers in
//! `migrations.rs` check. That is what stops a change we just received from
//! being queued and sent straight back.

use std::path::{Path, PathBuf};

use clipnote_sync_protocol::{Meta, Op, OpBody, SyncEntry, SyncFileFavorite, SyncFileGroup, SyncSavedTag, SyncSnippet, SyncSnippetGroup};
use log::{debug, warn};
use rusqlite::{params, Connection, OptionalExtension};

use crate::AppState;

/// Settings that are allowed to travel between devices. Applied on the way out
/// (filter local keys) and on the way in (reject unknown keys), so a buggy or
/// hostile peer cannot write arbitrary settings.
pub const SYNCABLE_SETTINGS_KEYS: &[&str] = &[
    "theme",
    "style",
    "surface_opacity",
    "hotkey",
    "autostart",
    "retention_days",
    "max_history",
    "deduplicate",
    "privacy_prefix_visible",
    "privacy_suffix_visible",
    "privacy_categories",
    "sequential_mode",
    "clipboard_monitoring",
    "snap_edge",
    "custom_sensitive_patterns",
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub entries: usize,
    pub deletions: usize,
    pub settings: usize,
}


/// Apply a batch of changes at `cursor`. Returns what was applied.
///
/// Idempotent: an `upsert` sets the entry to the server's state and a `delete`
/// removes it, so replaying the same batch after a crash produces the same rows.
pub fn apply_batch(
    state: &AppState,
    ops: &[Op],
    blobs: &std::collections::HashMap<i64, PathBuf>,
    cursor: u64,
) -> Result<Applied, String> {
    if ops.is_empty() {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        set_cursor(&conn, cursor)?;
        return Ok(Applied::default());
    }
    let data_dir = {
        let guard = state.data_dir.lock().map_err(|e| e.to_string())?;
        guard.clone()
    };
    let privacy = privacy_rules(state);

    let mut conn = state.db.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    // Muted before the first write, unmuted only if the whole batch commits.
    tx.execute(
        "UPDATE sync_live_state SET apply_depth = apply_depth + 1 WHERE id = 1",
        [],
    )
    .map_err(|e| e.to_string())?;

    let mut applied = Applied::default();
    for op in ops {
        match &op.op {
            OpBody::Upsert { entry } => {
                if apply_entry(&tx, &data_dir, entry, blobs, &privacy)? {
                    applied.entries += 1;
                }
            }
            OpBody::Delete { hash } => {
                applied.deletions += remove_entry(&tx, *hash)?;
            }
            OpBody::Meta { meta } => {
                applied.settings += apply_meta(&tx, meta)?;
            }
        }
    }

    set_cursor(&tx, cursor)?;
    tx.execute(
        "UPDATE sync_live_state SET apply_depth = MAX(0, apply_depth - 1) WHERE id = 1",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(applied)
}


fn set_cursor(conn: &Connection, cursor: u64) -> Result<(), String> {
    conn.execute(
        "UPDATE sync_live_state SET applied_seq = ?1, last_sync_ts = ?2 WHERE id = 1",
        params![cursor as i64, super::now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// What the local privacy rules say, so a remote entry is classified the same
/// way a local copy would have been.
struct PrivacyRules {
    categories: Vec<String>,
    patterns: Vec<String>,
}

fn privacy_rules(_state: &AppState) -> PrivacyRules {
    PrivacyRules {
        categories: crate::global_state::get_privacy_categories(),
        patterns: crate::global_state::get_custom_sensitive_patterns(),
    }
}

impl PrivacyRules {
    fn is_sensitive(&self, text: &str) -> bool {
        crate::services::sensitive_detector::detect_sensitive(text, &self.categories, &self.patterns)
    }
}

/// Insert or update one entry. Returns true when something changed.
fn apply_entry(
    conn: &Connection,
    data_dir: &Path,
    entry: &SyncEntry,
    blobs: &std::collections::HashMap<i64, PathBuf>,
    privacy: &PrivacyRules,
) -> Result<bool, String> {
    // A sensitive entry must not arrive at all; if one does (an older peer, or a
    // rule that changed since), it is dropped rather than stored in the clear.
    if entry.content_hash == 0 {
        return Ok(false);
    }
    let local_sensitive = privacy.is_sensitive(&entry.content);
    if entry.is_sensitive || local_sensitive {
        debug!("dropping remote entry {}: it is sensitive here", entry.content_hash);
        return Ok(false);
    }

    // Images need their bytes. Without them there is nothing to show, so the
    // entry waits for a later pass rather than appearing as a broken card.
    let content = if entry.content_type == "image" {
        let Some(blob) = blobs.get(&entry.content_hash) else {
            debug!("remote image {} has no data block yet", entry.content_hash);
            return Ok(false);
        };
        let attachments = data_dir.join("attachments");
        std::fs::create_dir_all(&attachments).map_err(|e| e.to_string())?;
        let name = format!("sync_{}.png", entry.content_hash);
        let path = attachments.join(&name);
        if !path.is_file() {
            let source = std::fs::File::open(blob).map_err(|e| e.to_string())?;
            crate::infrastructure::atomic_file::replace(&path, source)
                .map_err(|e| format!("copy blob: {e}"))?;
        }
        format!("attachments/{name}")
    } else {
        entry.content.clone()
    };

    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM clipboard_history WHERE content_hash = ?1",
            params![entry.content_hash],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let tags_json = serde_json::to_string(&entry.tags).unwrap_or_else(|_| "[]".into());

    if let Some(id) = existing {
        // Timestamp is deliberately left alone: a remote change must not
        // reshuffle this device's list order.
        let changed = conn
            .execute(
                "UPDATE clipboard_history SET
                    is_pinned = ?1,
                    tags = ?2,
                    link_title = ?3,
                    favicon_url = ?4,
                    rich_content = ?5,
                    html_content = COALESCE(?6, html_content),
                    use_count = MAX(use_count, ?7)
                 WHERE id = ?8",
                params![
                    entry.is_pinned,
                    tags_json,
                    entry.link_title,
                    entry.favicon_url,
                    entry.rich_content,
                    entry.html_content,
                    entry.use_count,
                    id
                ],
            )
            .map_err(|e| e.to_string())?;
        if changed > 0 {
            replace_tags(conn, id, &entry.tags)?;
        }
        return Ok(changed > 0);
    }

    conn.execute(
        "INSERT INTO clipboard_history
            (content, content_type, content_hash, source_app, timestamp, preview,
             is_pinned, use_count, rich_content, html_content, is_sensitive,
             link_title, favicon_url, tags, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12, ?13, ?5)",
        params![
            content,
            entry.content_type,
            entry.content_hash,
            entry.source_app,
            entry.timestamp,
            entry.preview,
            entry.is_pinned,
            entry.use_count,
            entry.rich_content,
            entry.html_content,
            entry.link_title,
            entry.favicon_url,
            tags_json
        ],
    )
    .map_err(|e| format!("insert remote entry: {e}"))?;
    let id = conn.last_insert_rowid();
    replace_tags(conn, id, &entry.tags)?;
    Ok(true)
}

fn replace_tags(conn: &Connection, id: i64, tags: &[String]) -> Result<(), String> {
    conn.execute("DELETE FROM entry_tags WHERE entry_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        conn.execute(
            "INSERT OR IGNORE INTO entry_tags (entry_id, tag) VALUES (?1, ?2)",
            params![id, tag],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Remove an entry by hash, dropping any pending local change for it too: a
/// deletion on the server outranks an intent made while this device was offline.
fn remove_entry(conn: &Connection, hash: i64) -> Result<usize, String> {
    if hash == 0 {
        return Ok(0);
    }
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, content FROM clipboard_history WHERE content_hash = ?1",
            params![hash],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM sync_outbox WHERE content_hash = ?1",
        params![hash],
    )
    .map_err(|e| e.to_string())?;
    let Some((id, content)) = row else {
        return Ok(0);
    };
    conn.execute("DELETE FROM entry_tags WHERE entry_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM clipboard_history WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    // Only files this app owns are touched: a path that does not contain
    // `attachments` belongs to the user's disk, not to us.
    let plain = crate::infrastructure::encryption::maybe_decrypt(&content);
    if plain.contains("attachments") {
        let path = Path::new(&plain);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(1)
}

/// Apply one meta section, replacing what was there.
fn apply_meta(conn: &Connection, meta: &Meta) -> Result<usize, String> {
    match meta.section {
        clipnote_sync_protocol::MetaSection::Settings => {
            let Some(map) = &meta.settings else {
                return Ok(0);
            };
            let mut written = 0;
            for (key, value) in map {
                if !SYNCABLE_SETTINGS_KEYS.contains(&key.as_str()) {
                    warn!("ignoring remote setting {key}: not in the allowlist");
                    continue;
                }
                conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                    params![key, value],
                )
                .map_err(|e| e.to_string())?;
                written += 1;
            }
            Ok(written)
        }

        clipnote_sync_protocol::MetaSection::SavedTags => {
            let Some(tags) = &meta.saved_tags else {
                return Ok(0);
            };
            // Union, not replacement: deleting a tag locally is a local
            // decision, and re-adding one that a peer still has is harmless.
            for SyncSavedTag { name, color } in tags {
                conn.execute(
                    "INSERT INTO saved_tags (name, color) VALUES (?1, ?2)
                     ON CONFLICT (name) DO UPDATE SET color = COALESCE(excluded.color, saved_tags.color)",
                    params![name, color],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(tags.len())
        }

        clipnote_sync_protocol::MetaSection::Snippets => {
            let (Some(groups), Some(snippets)) = (&meta.snippet_groups, &meta.snippets) else {
                return Ok(0);
            };
            apply_snippets(conn, groups, snippets)
        }

        clipnote_sync_protocol::MetaSection::FileFavorites => {
            let (Some(groups), Some(favorites)) = (&meta.file_groups, &meta.file_favorites) else {
                return Ok(0);
            };
            apply_favorites(conn, groups, favorites)
        }
    }
}

fn apply_snippets(
    conn: &Connection,
    groups: &[SyncSnippetGroup],
    snippets: &[SyncSnippet],
) -> Result<usize, String> {
    let mut written = 0;
    for group in groups {
        let exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM snippet_groups WHERE name = ?1",
                params![group.name],
                |r| r.get::<_, i64>(0).map(|c| c > 0),
            )
            .unwrap_or(false);
        if !exists {
            conn.execute(
                "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES (?1, ?2, ?3)",
                params![group.name, group.sort_order, super::now_ms()],
            )
            .map_err(|e| e.to_string())?;
            written += 1;
        }
    }
    for snippet in snippets {
        let group_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM snippet_groups WHERE name = ?1",
                params![snippet.group_name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(group_id) = group_id else { continue };
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM snippets WHERE group_id = ?1 AND title = ?2",
                params![group_id, snippet.title],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match existing {
            Some(id) => {
                conn.execute(
                    "UPDATE snippets SET content = ?1, sort_order = ?2 WHERE id = ?3",
                    params![snippet.content, snippet.sort_order, id],
                )
                .map_err(|e| e.to_string())?;
            }
            None => {
                conn.execute(
                    "INSERT INTO snippets (group_id, content, title, sort_order, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        group_id,
                        snippet.content,
                        snippet.title,
                        snippet.sort_order,
                        super::now_ms()
                    ],
                )
                .map_err(|e| e.to_string())?;
                written += 1;
            }
        }
    }
    Ok(written)
}

fn apply_favorites(
    conn: &Connection,
    groups: &[SyncFileGroup],
    favorites: &[SyncFileFavorite],
) -> Result<usize, String> {
    let mut written = 0;
    for group in groups {
        let exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM file_groups WHERE name = ?1",
                params![group.name],
                |r| r.get::<_, i64>(0).map(|c| c > 0),
            )
            .unwrap_or(false);
        if !exists {
            conn.execute(
                "INSERT INTO file_groups (name, sort_order, created_at) VALUES (?1, ?2, ?3)",
                params![group.name, group.sort_order, super::now_ms()],
            )
            .map_err(|e| e.to_string())?;
            written += 1;
        }
    }
    for fav in favorites {
        let group_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM file_groups WHERE name = ?1",
                params![fav.group_name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(group_id) = group_id else { continue };
        let existing: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM file_favorites WHERE group_id = ?1 AND path = ?2",
                params![group_id, fav.path],
                |r| r.get::<_, i64>(0).map(|c| c > 0),
            )
            .unwrap_or(false);
        if existing {
            conn.execute(
                "UPDATE file_favorites SET name = ?1, is_folder = ?2, sort_order = ?3
                 WHERE group_id = ?4 AND path = ?5",
                params![fav.name, fav.is_folder, fav.sort_order, group_id, fav.path],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO file_favorites (group_id, path, name, is_folder, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    group_id,
                    fav.path,
                    fav.name,
                    fav.is_folder,
                    fav.sort_order,
                    super::now_ms()
                ],
            )
            .map_err(|e| e.to_string())?;
            written += 1;
        }
    }
    Ok(written)
}

/// What a fresh device should tell the server it has, for the post-snapshot
/// inventory. Sensitive entries are left out: the server must never learn they
/// exist.
pub fn local_inventory(state: &AppState, limit: usize) -> Result<Vec<i64>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT content_hash FROM clipboard_history
             WHERE is_sensitive = 0 AND content_hash <> 0 LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// Queue every local entry that the server does not have. Used after the
/// inventory reply, so a fresh pairing uploads what this device already knows.
pub fn queue_missing(state: &AppState, hashes: &[i64]) -> Result<usize, String> {
    if hashes.is_empty() {
        return Ok(0);
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let mut queued = 0;
    for hash in hashes {
        if *hash == 0 {
            continue;
        }
        // Skip sensitive entries: they are not eligible for upload.
        let sensitive: Option<i64> = conn
            .query_row(
                "SELECT is_sensitive FROM clipboard_history WHERE content_hash = ?1",
                params![hash],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if sensitive.unwrap_or(0) != 0 {
            continue;
        }
        conn.execute(
            "INSERT INTO sync_outbox (content_hash, kind, ver) VALUES (?1, 'upsert', 1)
             ON CONFLICT (content_hash) DO UPDATE SET kind = 'upsert', ver = sync_outbox.ver + 1",
            params![hash],
        )
        .map_err(|e| e.to_string())?;
        queued += 1;
    }
    Ok(queued)
}

/// Drop locally the entries the server says it deleted.
pub fn remove_deleted(state: &AppState, hashes: &[i64]) -> Result<usize, String> {
    if hashes.is_empty() {
        return Ok(0);
    }
    let mut conn = state.db.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE sync_live_state SET apply_depth = apply_depth + 1 WHERE id = 1",
        [],
    )
    .map_err(|e| e.to_string())?;
    let mut removed = 0;
    for hash in hashes {
        removed += remove_entry(&tx, *hash)?;
    }
    tx.execute(
        "UPDATE sync_live_state SET apply_depth = MAX(0, apply_depth - 1) WHERE id = 1",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_delete_cannot_match_the_local_only_sentinel() {
        let conn = Connection::open_in_memory().unwrap();
        assert_eq!(remove_entry(&conn, 0).unwrap(), 0);
    }

    #[test]
    fn the_setting_allowlist_covers_what_webdav_syncs() {
        // The two transports must agree on what may travel, or a setting would
        // sync over one path and not the other.
        for key in crate::services::cloud_sync::SYNCABLE_SETTINGS_KEYS {
            assert!(
                SYNCABLE_SETTINGS_KEYS.contains(key),
                "{key} is missing from the live sync allowlist"
            );
        }
    }
}
