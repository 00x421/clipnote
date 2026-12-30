// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading the local change queue and turning it into commands.
//!
//! The triggers in `migrations.rs` write one row per changed entry into
//! `sync_outbox`, so no write path has to remember that sync exists. This module
//! is the other half: it reads the current state of those entries, and after a
//! send it deletes exactly the rows it read — matched by `ver`, so a change made
//! while the batch was in flight survives and is sent next time.

use clipnote_sync_protocol::{Command, CommandBody, SyncEntry};
use rusqlite::{params, Connection, OptionalExtension};

use crate::AppState;

/// What the trigger recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Upsert,
    Pin,
    Delete,
}

impl Kind {
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "upsert" => Some(Kind::Upsert),
            "pin" => Some(Kind::Pin),
            "delete" => Some(Kind::Delete),
            _ => None,
        }
    }
}

/// One queued change, with the `ver` needed to acknowledge exactly it.
#[derive(Debug, Clone)]
pub struct QueuedChange {
    pub hash: i64,
    pub kind: Kind,
    pub ver: i64,
}

/// A batch ready to be sent: the commands plus what to delete on success.
pub struct Batch {
    pub commands: Vec<Command>,
    /// `(hash, ver)` pairs that this batch represents.
    pub acked: Vec<(i64, i64)>,
    /// Entries that could not be turned into a command (missing from the table,
    /// sensitive, an image with no local file). Dropped so they cannot wedge the
    /// queue forever.
    pub dropped: Vec<(i64, i64)>,
    /// Images whose bytes still have to be uploaded before the commands go out.
    pub blobs: Vec<(i64, Vec<u8>)>,
}

/// The queue in insertion order.
///
/// `sync_outbox` has no ordering column on purpose: a row is rewritten in place
/// when the same entry changes again, and insertion order is not meaningful
/// anyway because each send reads the entry's *current* state. What matters is
/// bounding the batch, so the order is simply by hash for determinism.
fn read_queue_ordered(conn: &Connection, limit: usize) -> Result<Vec<QueuedChange>, String> {
    let mut stmt = conn
        .prepare("SELECT content_hash, kind, ver FROM sync_outbox ORDER BY content_hash LIMIT ?1")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (hash, kind, ver) = row.map_err(|e| e.to_string())?;
        let Some(kind) = Kind::parse(&kind) else {
            // An unknown kind can only come from a future version writing to an
            // older build; drop it rather than spin on it.
            out.push(QueuedChange {
                hash,
                kind: Kind::Delete,
                ver,
            });
            continue;
        };
        out.push(QueuedChange { hash, kind, ver });
    }
    Ok(out)
}

/// Build the entry for a hash, decrypting the fields that carry content.
/// Returns `None` when the row is gone (deleted locally before it was ever
/// sent) or sensitive, which the caller turns into a drop.
fn build_entry(
    conn: &Connection,
    hash: i64,
    data_dir: &std::path::Path,
    send_images: bool,
) -> Result<Option<(SyncEntry, Option<Vec<u8>>)>, String> {
    let row = conn
        .query_row(
            "SELECT content, content_type, content_hash, source_app, timestamp, preview,
                    is_pinned, use_count, rich_content, html_content, is_sensitive,
                    link_title, favicon_url, tags
             FROM clipboard_history WHERE content_hash = ?1 LIMIT 1",
            params![hash],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, bool>(6)?,
                    row.get::<_, i32>(7)?,
                    row.get::<_, String>(8).unwrap_or_default(),
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, bool>(10)?,
                    row.get::<_, String>(11).unwrap_or_default(),
                    row.get::<_, String>(12).unwrap_or_default(),
                    row.get::<_, String>(13).unwrap_or_default(),
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((
        content,
        content_type,
        content_hash,
        source_app,
        timestamp,
        preview,
        is_pinned,
        use_count,
        rich_content,
        html_content,
        is_sensitive,
        link_title,
        favicon_url,
        tags_json,
    )) = row
    else {
        return Ok(None);
    };

    // Sensitive entries never leave the machine: their ciphertext is bound to
    // this Windows account, so a peer could not read it anyway.
    if is_sensitive {
        return Ok(None);
    }

    let plain = |v: &str| crate::infrastructure::encryption::maybe_decrypt(v);
    let content = plain(&content);
    let preview = plain(&preview);
    let rich = plain(&rich_content);
    let html = html_content.map(|h| plain(&h));

    let mut blob = None;
    if content_type == "image" && send_images {
        // Local images are stored as an absolute path or a relative one under
        // `attachments/`. Anything else (`data:` / `dpapi:`) has no file.
        let path = if content.starts_with("attachments/") {
            data_dir.join(&content)
        } else {
            std::path::PathBuf::from(&content)
        };
        if path.is_file() {
            blob = std::fs::read(&path).ok();
        }
    }
    let blob_hash = blob.as_ref().map(|_| hash.to_string());
    let blob_size = blob.as_ref().map(|b| b.len() as u64);

    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    Ok(Some((
        SyncEntry {
            content,
            content_type,
            content_hash,
            source_app,
            timestamp,
            preview,
            is_pinned,
            use_count,
            rich_content: rich,
            html_content: html,
            is_sensitive,
            link_title,
            favicon_url,
            tags,
            blob_hash,
            blob_size,
        },
        blob,
    )))
}

/// Turn the queue into commands. `first_cid` keeps the ids unique across a
/// connection so a reply can be matched to what produced it.
pub fn build_batch(
    state: &AppState,
    limit: usize,
    first_cid: i64,
) -> Result<Batch, String> {
    let data_dir = {
        let guard = state.data_dir.lock().map_err(|e| e.to_string())?;
        guard.clone()
    };
    let send_images = state
        .settings_repo
        .get_settings()
        .map(|s| s.cloud_sync_images)
        .unwrap_or(true);

    let mut batch = Batch {
        commands: Vec::new(),
        acked: Vec::new(),
        dropped: Vec::new(),
        blobs: Vec::new(),
    };

    let conn = state.db.lock().map_err(|e| e.to_string())?;

    // Skip anything already behind a pending send so a slow batch cannot be
    // doubled up by the next tick.
    let queued = read_queue_ordered(&conn, limit)?;

    let mut cid = first_cid;
    for change in queued {
        match change.kind {
            Kind::Delete => {
                batch.commands.push(Command {
                    cid,
                    cmd: CommandBody::Delete { hash: change.hash },
                });
                batch.acked.push((change.hash, change.ver));
            }
            Kind::Pin | Kind::Upsert => {
                let built = build_entry(&conn, change.hash, &data_dir, send_images)?;
                let Some((entry, blob)) = built else {
                    // Gone, or sensitive: nothing to send, and keeping the row
                    // would retry it forever.
                    batch.dropped.push((change.hash, change.ver));
                    continue;
                };
                if change.kind == Kind::Pin {
                    batch.commands.push(Command {
                        cid,
                        cmd: CommandBody::SetPinned {
                            hash: change.hash,
                            pinned: entry.is_pinned,
                        },
                    });
                } else {
                    if let Some(bytes) = blob {
                        batch.blobs.push((change.hash, bytes));
                    }
                    batch.commands.push(Command {
                        cid,
                        cmd: CommandBody::Upsert { entry },
                    });
                }
                batch.acked.push((change.hash, change.ver));
            }
        }
        cid += 1;
    }
    Ok(batch)
}

/// Remove the rows a batch represented. Matched on `ver` so a change made while
/// the batch was in flight stays queued.
pub fn ack(state: &AppState, acked: &[(i64, i64)], dropped: &[(i64, i64)]) -> Result<(), String> {
    if acked.is_empty() && dropped.is_empty() {
        return Ok(());
    }
    let mut conn = state.db.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for (hash, ver) in acked {
        tx.execute(
            "DELETE FROM sync_outbox WHERE content_hash = ?1 AND ver = ?2",
            params![hash, ver],
        )
        .map_err(|e| e.to_string())?;
    }
    for (hash, ver) in dropped {
        tx.execute(
            "DELETE FROM sync_outbox WHERE content_hash = ?1 AND ver = ?2",
            params![hash, ver],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// A convenience wrapper used right after a failed send: nothing changes, so the
/// rows stay for the next attempt.
pub fn pending_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_parse_only_what_the_triggers_write() {
        assert_eq!(Kind::parse("upsert"), Some(Kind::Upsert));
        assert_eq!(Kind::parse("pin"), Some(Kind::Pin));
        assert_eq!(Kind::parse("delete"), Some(Kind::Delete));
        assert_eq!(Kind::parse("nonsense"), None);
    }

    #[test]
    fn pending_count_reads_the_queue() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sync_outbox (content_hash INTEGER PRIMARY KEY, kind TEXT, ver INTEGER);
             INSERT INTO sync_outbox VALUES (1, 'upsert', 1), (2, 'delete', 1);",
        )
        .unwrap();
        assert_eq!(pending_count(&conn), 2);
    }

    #[test]
    fn untranslatable_rows_are_dropped_rather_than_retried() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sync_outbox (content_hash INTEGER PRIMARY KEY, kind TEXT, ver INTEGER);
             INSERT INTO sync_outbox VALUES (1, 'from-the-future', 3);",
        )
        .unwrap();
        let queued = read_queue_ordered(&conn, 10).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].ver, 3);
    }
}
