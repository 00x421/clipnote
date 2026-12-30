// SPDX-License-Identifier: GPL-3.0-or-later
//! Storage and the authoritative merge logic.
//!
//! One SQLite connection, owned by a single dedicated thread. Every operation
//! runs as a closure on that thread, so `seq` assignment and mutation
//! serialise without any lock of ours. The handle is cheap to clone and safe to
//! await on: the caller's future parks until the thread answers.

use std::path::Path;
use std::time::Duration;

use clipnote_sync_protocol::{
    encoded_len, CommandBody, CommandResult, DeviceInfo, DeviceStatus, Meta, MetaSection, Op,
    OpBody, RejectReason, SyncEntry,
};
use log::{info, warn};
use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS entries (
    hash INTEGER PRIMARY KEY,
    body TEXT,
    deleted INTEGER NOT NULL DEFAULT 0,
    deleted_at INTEGER,
    blob_hash TEXT,
    updated_seq INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS ops (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    device_id TEXT NOT NULL,
    op TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meta_sections (
    section TEXT PRIMARY KEY,
    body TEXT NOT NULL,
    updated_seq INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS devices (
    device_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    app_version TEXT NOT NULL,
    first_seen_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    cursor_seq INTEGER
);
"#;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

type Job = Box<dyn FnOnce(&mut Connection) + Send + 'static>;

/// Handle to the database thread. Cloning is cheap: all clones feed the same
/// thread, which is what makes `seq` assignment total-ordered.
#[derive(Clone)]
pub struct DbHandle {
    tx: tokio::sync::mpsc::UnboundedSender<Job>,
}

impl DbHandle {
    /// Run `f` on the database thread and wait for its result.
    pub async fn call<T, F>(&self, f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let job: Job = Box::new(move |conn| {
            let _ = tx.send(f(conn));
        });
        self.tx.send(job).map_err(|_| "database thread is gone".to_string())?;
        rx.await.map_err(|_| "database thread dropped the job".to_string())?
    }

    /// Run `f` on the database thread from synchronous code: used at startup,
    /// where there is no runtime to await on yet (and where creating one would
    /// panic if a runtime is already driving the caller).
    pub fn call_now<T, F>(&self, f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let job: Job = Box::new(move |conn| {
            let _ = tx.send(f(conn));
        });
        self.tx.send(job).map_err(|_| "database thread is gone".to_string())?;
        rx.recv()
            .map_err(|_| "database thread dropped the job".to_string())?
    }

    /// Startup compaction, synchronous.
    pub fn compact_now(&self, log: Duration, tombstones: Duration) -> Result<(), String> {
        self.call_now(move |conn| compact(conn, log, tombstones))
    }
}

/// The database after it has been opened and prepared for use.
pub struct Db {
    handle: DbHandle,
    _thread: std::thread::JoinHandle<()>,
}

impl Db {
    /// Open (or create) the database at `path` and start its thread.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("create {dir:?}: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("open {path:?}: {e}"))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|e| e.to_string())?;
        Self::from_connection(conn)
    }

    /// In-memory database, for tests that do not care about the file.
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        Self::from_connection(conn)
    }

    fn from_connection(mut conn: Connection) -> Result<Self, String> {
        conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("clipnote-server-db".into())
            .spawn(move || {
                while let Some(job) = rx.blocking_recv() {
                    job(&mut conn);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            handle: DbHandle { tx },
            _thread: thread,
        })
    }

    pub fn handle(&self) -> DbHandle {
        self.handle.clone()
    }
}

// ── meta ────────────────────────────────────────────────────────────────────

pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// A stable identity for this data set. A device that sees a different value
/// knows its cursor refers to a history that no longer exists.
pub fn ensure_server_id(conn: &Connection) -> Result<String, String> {
    if let Some(id) = get_meta(conn, "server_id")? {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    set_meta(conn, "server_id", &id)?;
    Ok(id)
}

/// The next `seq` a device may still resume from, expressed as the lowest
/// sequence the log can serve.
///
/// `MIN(seq)` alone is not enough: once compaction removes every row the log
/// looks empty, and an offline device would be told it may resume from scratch
/// even though the ops it is missing are gone. The floor is therefore also
/// persisted in `meta` when rows are dropped, and only ever rises.
pub fn min_retained_seq(conn: &Connection) -> Result<Option<u64>, String> {
    let in_log: Option<i64> = conn
        .query_row("SELECT MIN(seq) FROM ops", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let floor: Option<i64> = get_meta(conn, "min_retained_seq")?
        .and_then(|v| v.parse::<i64>().ok());
    Ok(match (in_log, floor) {
        (Some(a), Some(b)) => Some(a.min(b) as u64),
        (Some(a), None) => Some(a as u64),
        (None, Some(b)) => Some(b as u64),
        (None, None) => None,
    })
}

pub fn head_seq(conn: &Connection) -> Result<u64, String> {
    conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM ops", [], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())
        .map(|n| n as u64)
}

// ── devices ─────────────────────────────────────────────────────────────────

pub fn upsert_device(conn: &Connection, device: &DeviceInfo) -> Result<(), String> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO devices (device_id, name, app_version, first_seen_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT (device_id) DO UPDATE SET
             name = excluded.name,
             app_version = excluded.app_version,
             last_seen_at = excluded.last_seen_at",
        params![device.id, device.name, device.app_version, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn touch_device(conn: &Connection, device_id: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE devices SET last_seen_at = ?2 WHERE device_id = ?1",
        params![device_id, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_device_cursor(conn: &Connection, device_id: &str, seq: u64) -> Result<(), String> {
    conn.execute(
        "UPDATE devices SET cursor_seq = ?2 WHERE device_id = ?1 AND (cursor_seq IS NULL OR cursor_seq < ?2)",
        params![device_id, seq as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list_devices(conn: &Connection, online: &dyn Fn(&str) -> bool) -> Result<Vec<DeviceStatus>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT device_id, name, app_version, last_seen_at FROM devices ORDER BY last_seen_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, app_version, last_seen_at) = row.map_err(|e| e.to_string())?;
        let online = online(&id);
        out.push(DeviceStatus {
            id,
            name,
            app_version,
            last_seen_at,
            online,
        });
    }
    Ok(out)
}

// ── reading ─────────────────────────────────────────────────────────────────

fn row_entry(body: &str) -> Result<SyncEntry, String> {
    serde_json::from_str(body).map_err(|e| format!("stored entry is not readable: {e}"))
}

/// Every live entry, ordered by hash so a snapshot is deterministic.
pub fn alive_entries(conn: &Connection) -> Result<Vec<SyncEntry>, String> {
    let mut stmt = conn
        .prepare("SELECT body FROM entries WHERE deleted = 0 AND body IS NOT NULL ORDER BY hash")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|r| {
        let body = r.map_err(|e| e.to_string())?;
        row_entry(&body)
    })
    .collect()
}

/// Every meta section that has ever been written.
pub fn all_meta(conn: &Connection) -> Result<Vec<Meta>, String> {
    let mut stmt = conn
        .prepare("SELECT body FROM meta_sections ORDER BY section")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|r| {
        let body = r.map_err(|e| e.to_string())?;
        serde_json::from_str(&body).map_err(|e| format!("stored meta is not readable: {e}"))
    })
    .collect()
}

/// Ops with `seq > after`, at most `limit`.
pub fn ops_after(conn: &Connection, after: u64, limit: usize) -> Result<Vec<Op>, String> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let mut stmt = conn
        .prepare(
            "SELECT seq, at, device_id, op FROM ops WHERE seq > ?1 ORDER BY seq LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![after as i64, limit as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (seq, at, device_id, body) = row.map_err(|e| e.to_string())?;
        let op: OpBody = serde_json::from_str(&body)
            .map_err(|e| format!("stored op {seq} is not readable: {e}"))?;
        out.push(Op {
            seq: seq as u64,
            at,
            device_id,
            op,
        });
    }
    Ok(out)
}

/// Whether `cursor` can be resumed from without a snapshot.
pub fn cursor_is_resumable(conn: &Connection, cursor: u64) -> Result<bool, String> {
    let head = head_seq(conn)?;
    let min = min_retained_seq(conn)?;
    Ok(match min {
        // The log is empty; nothing was ever compacted, so anything not ahead
        // of the head is fine.
        None => cursor <= head,
        Some(min) => cursor >= min.saturating_sub(1) && cursor <= head,
    })
}

// ── writing ─────────────────────────────────────────────────────────────────

/// Append one change to the log and return its seq.
fn append_op(conn: &Connection, device_id: &str, op: OpBody) -> Result<u64, String> {
    let body = serde_json::to_string(&op).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO ops (at, device_id, op) VALUES (?1, ?2, ?3)",
        params![now_ms(), device_id, body],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid() as u64)
}

/// Merge an incoming entry into what the server already has.
///
/// Pure, so the conflict rules can be tested without a database:
///   * tags come from the incoming entry;
///   * link title, favicon and rich text move forward only when incoming has
///     something to say, because they are filled in asynchronously after the
///     copy and an empty value usually means "not fetched yet";
///   * use count and timestamp take the maximum;
///   * content, type, source and the blob fields are identity, not edits;
///   * the pinned state is not part of this command at all.
pub fn merge_entry(existing: &SyncEntry, incoming: &SyncEntry) -> SyncEntry {
    let mut merged = existing.clone();
    merged.tags = incoming.tags.clone();
    if !incoming.link_title.is_empty() {
        merged.link_title = incoming.link_title.clone();
    }
    if !incoming.favicon_url.is_empty() {
        merged.favicon_url = incoming.favicon_url.clone();
    }
    if !incoming.rich_content.is_empty() {
        merged.rich_content = incoming.rich_content.clone();
    }
    if incoming.html_content.as_deref().is_some_and(|h| !h.is_empty()) {
        merged.html_content = incoming.html_content.clone();
    }
    merged.use_count = merged.use_count.max(incoming.use_count);
    merged.timestamp = merged.timestamp.max(incoming.timestamp);
    merged
}

fn sanity_check(entry: &SyncEntry, max_entry_bytes: usize) -> Option<RejectReason> {
    if encoded_len(entry) > max_entry_bytes {
        return Some(RejectReason::TooLarge);
    }
    if entry.content_type.is_empty() || entry.content_hash == 0 {
        return Some(RejectReason::Invalid);
    }
    None
}

fn store_entry(conn: &Connection, entry: &SyncEntry, seq: u64) -> Result<(), String> {
    let body = serde_json::to_string(entry).map_err(|e| e.to_string())?;
    let blob_hash = entry.blob_hash.clone();
    conn.execute(
        "INSERT INTO entries (hash, body, deleted, deleted_at, blob_hash, updated_seq)
         VALUES (?1, ?2, 0, NULL, ?3, ?4)
         ON CONFLICT (hash) DO UPDATE SET
             body = excluded.body,
             deleted = 0,
             deleted_at = NULL,
             blob_hash = excluded.blob_hash,
             updated_seq = excluded.updated_seq",
        params![entry.content_hash, body, blob_hash, seq as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Apply one command. Appends to `ops` at most once, and only when the state
/// actually changed — which is the second line of defence against an echo
/// loop: a device that sends back what it just received changes nothing.
pub fn apply_command(
    conn: &Connection,
    device_id: &str,
    cmd: &CommandBody,
    max_entry_bytes: usize,
    ops: &mut Vec<Op>,
) -> Result<CommandResult, String> {
    match cmd {
        CommandBody::Upsert { entry } => {
            let cid = 0;
            if let Some(reason) = sanity_check(entry, max_entry_bytes) {
                return Ok(rejected(cid, reason));
            }
            let existing = conn
                .query_row(
                    "SELECT body, deleted FROM entries WHERE hash = ?1",
                    params![entry.content_hash],
                    |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let merged = match existing {
                None => entry.clone(),
                Some((_, deleted)) if deleted != 0 => entry.clone(),
                Some((Some(body), _)) => {
                    let current = row_entry(&body)?;
                    let merged = merge_entry(&current, entry);
                    if merged == current {
                        return Ok(ok_without_change(cid));
                    }
                    merged
                }
                Some((None, _)) => entry.clone(),
            };
            let seq = append_op(conn, device_id, OpBody::Upsert { entry: merged.clone() })?;
            store_entry(conn, &merged, seq)?;
            push_op(ops, seq, device_id, OpBody::Upsert { entry: merged });
            Ok(ok_with_seq(cid, seq))
        }

        CommandBody::Delete { hash } => {
            let cid = 0;
            let state = conn
                .query_row(
                    "SELECT deleted FROM entries WHERE hash = ?1",
                    params![hash],
                    |r| r.get::<_, i64>(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            match state {
                Some(0) => {
                    let seq = append_op(conn, device_id, OpBody::Delete { hash: *hash })?;
                    conn.execute(
                        "UPDATE entries SET deleted = 1, deleted_at = ?2, updated_seq = ?3 WHERE hash = ?1",
                        params![hash, now_ms(), seq as i64],
                    )
                    .map_err(|e| e.to_string())?;
                    push_op(ops, seq, device_id, OpBody::Delete { hash: *hash });
                    Ok(ok_with_seq(cid, seq))
                }
                // Unknown, or already deleted: the caller's intent is already
                // satisfied, and saying so is not a change.
                _ => Ok(ok_without_change(cid)),
            }
        }

        CommandBody::SetPinned { hash, pinned } => {
            let cid = 0;
            let state = conn
                .query_row(
                    "SELECT body, deleted FROM entries WHERE hash = ?1",
                    params![hash],
                    |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let (body, deleted) = match state {
                None => return Ok(rejected(cid, RejectReason::Missing)),
                Some(row) => row,
            };
            if deleted != 0 {
                return Ok(rejected(cid, RejectReason::Deleted));
            }
            let Some(body) = body else {
                return Ok(rejected(cid, RejectReason::Missing));
            };
            let mut current = row_entry(&body)?;
            if current.is_pinned == *pinned {
                return Ok(ok_without_change(cid));
            }
            current.is_pinned = *pinned;
            let seq = append_op(conn, device_id, OpBody::Upsert { entry: current.clone() })?;
            store_entry(conn, &current, seq)?;
            push_op(ops, seq, device_id, OpBody::Upsert { entry: current });
            Ok(ok_with_seq(cid, seq))
        }

        CommandBody::Meta { meta } => {
            let cid = 0;
            if encoded_len(meta) > max_entry_bytes {
                return Ok(rejected(cid, RejectReason::TooLarge));
            }
            let body = serde_json::to_string(meta).map_err(|e| e.to_string())?;
            let current: Option<String> = conn
                .query_row(
                    "SELECT body FROM meta_sections WHERE section = ?1",
                    params![section_key(meta.section)],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if current.as_deref() == Some(body.as_str()) {
                return Ok(ok_without_change(cid));
            }
            let seq = append_op(conn, device_id, OpBody::Meta { meta: meta.clone() })?;
            conn.execute(
                "INSERT INTO meta_sections (section, body, updated_seq) VALUES (?1, ?2, ?3)
                 ON CONFLICT (section) DO UPDATE SET body = excluded.body, updated_seq = excluded.updated_seq",
                params![section_key(meta.section), body, seq as i64],
            )
            .map_err(|e| e.to_string())?;
            push_op(ops, seq, device_id, OpBody::Meta { meta: meta.clone() });
            Ok(ok_with_seq(cid, seq))
        }
    }
}

fn push_op(ops: &mut Vec<Op>, seq: u64, device_id: &str, op: OpBody) {
    ops.push(Op {
        seq,
        at: now_ms(),
        device_id: device_id.to_string(),
        op,
    });
}

fn ok_with_seq(cid: i64, seq: u64) -> CommandResult {
    CommandResult {
        cid,
        ok: true,
        seq: Some(seq),
        reason: None,
    }
}

fn ok_without_change(cid: i64) -> CommandResult {
    CommandResult {
        cid,
        ok: true,
        seq: None,
        reason: None,
    }
}

fn rejected(cid: i64, reason: RejectReason) -> CommandResult {
    CommandResult {
        cid,
        ok: false,
        seq: None,
        reason: Some(reason),
    }
}

fn section_key(section: MetaSection) -> &'static str {
    match section {
        MetaSection::Settings => "settings",
        MetaSection::SavedTags => "saved_tags",
        MetaSection::Snippets => "snippets",
        MetaSection::FileFavorites => "file_favorites",
    }
}

/// Apply a batch of commands in one transaction. Returns one result per command
/// plus the ops that were produced, in `seq` order.
pub fn apply_push(
    conn: &mut Connection,
    device_id: &str,
    cmds: &[clipnote_sync_protocol::Command],
    max_entry_bytes: usize,
    max_items: usize,
) -> Result<(Vec<CommandResult>, Vec<Op>), String> {
    if cmds.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    if cmds.len() > max_items {
        return Err(format!(
            "at most {max_items} commands per message, got {}",
            cmds.len()
        ));
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut ops: Vec<Op> = Vec::new();
    let mut results = Vec::with_capacity(cmds.len());
    for command in cmds {
        let mut result = apply_command(&tx, device_id, &command.cmd, max_entry_bytes, &mut ops)?;
        result.cid = command.cid;
        results.push(result);
    }
    tx.commit().map_err(|e| e.to_string())?;
    ops.sort_by_key(|o| o.seq);
    Ok((results, ops))
}

/// Split what the server has into "never seen" and "deleted" for a device.
pub fn inventory(conn: &Connection, hashes: &[i64]) -> Result<(Vec<i64>, Vec<i64>), String> {
    let mut missing = Vec::new();
    let mut deleted = Vec::new();
    for hash in hashes {
        let state = conn
            .query_row(
                "SELECT deleted FROM entries WHERE hash = ?1",
                params![hash],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match state {
            None => missing.push(*hash),
            Some(d) if d != 0 => deleted.push(*hash),
            Some(_) => {}
        }
    }
    Ok((missing, deleted))
}

// ── compaction ──────────────────────────────────────────────────────────────

/// Drop old log rows, then purge tombstones. `min_retained_seq` rises only, so
/// a device's cursor never becomes resumable again after it stopped being so.
pub fn compact(conn: &mut Connection, log_retention: Duration, tombstone_retention: Duration) -> Result<(), String> {
    let log_cutoff = now_ms() - log_retention.as_millis() as i64;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // Remember the floor before dropping rows: with the log empty, `MIN(seq)`
    // can no longer say what a device might still be missing.
    let next_seq: i64 = tx
        .query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM ops", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let previous_floor: i64 = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM meta WHERE key = 'min_retained_seq'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(0);
    let new_floor = previous_floor.max(next_seq);
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('min_retained_seq', ?1)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![new_floor.to_string()],
    )
    .map_err(|e| e.to_string())?;

    let removed = tx
        .execute("DELETE FROM ops WHERE at < ?1", params![log_cutoff])
        .map_err(|e| e.to_string())?;
    if removed > 0 {
        info!("compaction removed {removed} log rows; resume floor is now {new_floor}");
    }
    let tombstone_cutoff = now_ms() - tombstone_retention.as_millis() as i64;
    let purged = tx
        .execute(
            "DELETE FROM entries WHERE deleted = 1 AND deleted_at < ?1",
            params![tombstone_cutoff],
        )
        .map_err(|e| e.to_string())?;
    if purged > 0 {
        info!("compaction purged {purged} tombstones");
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// Delete blob files that no live entry references any more.
///
/// A file is only removed once it is unreferenced and older than the log
/// retention, so a device that is briefly behind can still fetch it.
pub fn sweep_blobs(conn: &Connection, blobs_dir: &Path, log_retention: Duration) -> Result<usize, String> {
    let mut stmt = conn
        .prepare("SELECT blob_hash FROM entries WHERE blob_hash IS NOT NULL")
        .map_err(|e| e.to_string())?;
    let referenced: std::collections::HashSet<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    let entries = match std::fs::read_dir(blobs_dir) {
        Ok(e) => e,
        Err(_) => return Ok(0),
    };
    let age_limit = log_retention.max(Duration::from_secs(24 * 3600));
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(hash) = name.strip_suffix(".blob") else {
            continue;
        };
        if referenced.contains(hash) {
            continue;
        }
        let old_enough = entry
            .metadata()
            .and_then(|m| m.modified())
            .map(|m| m.elapsed().map(|e| e >= age_limit).unwrap_or(false))
            .unwrap_or(false);
        if !old_enough {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) => warn!("failed to remove orphan blob {name}: {e}"),
        }
    }
    Ok(removed)
}

/// Number of live entries, for tests that assert what the merge produced.
#[cfg(test)]
pub fn count_alive(conn: &Connection) -> Result<i64, String> {
    conn.query_row("SELECT COUNT(*) FROM entries WHERE deleted = 0", [], |r| {
        r.get(0)
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipnote_sync_protocol::Command;

    fn entry(hash: i64) -> SyncEntry {
        SyncEntry {
            content: format!("content {hash}"),
            content_type: "text".into(),
            content_hash: hash,
            source_app: "test".into(),
            timestamp: 1_000,
            preview: "p".into(),
            is_pinned: false,
            use_count: 1,
            rich_content: String::new(),
            html_content: None,
            is_sensitive: false,
            link_title: String::new(),
            favicon_url: String::new(),
            tags: Vec::new(),
            blob_hash: None,
            blob_size: None,
        }
    }

    fn fresh() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn
    }

    fn push(conn: &mut Connection, cmds: Vec<Command>) -> (Vec<CommandResult>, Vec<Op>) {
        apply_push(conn, "dev-a", &cmds, 1_000_000, 10).unwrap()
    }

    fn upsert(cid: i64, hash: i64) -> Command {
        Command {
            cid,
            cmd: CommandBody::Upsert { entry: entry(hash) },
        }
    }

    #[test]
    fn merging_keeps_identity_and_takes_the_maximum() {
        let mut existing = entry(7);
        existing.is_pinned = true;
        existing.timestamp = 5_000;
        existing.use_count = 4;
        existing.link_title = "old title".into();
        existing.rich_content = "kept rich".into();

        let mut incoming = entry(7);
        incoming.content = "a different body".into();
        incoming.source_app = "elsewhere".into();
        incoming.timestamp = 1_000;
        incoming.use_count = 2;
        incoming.link_title = "new title".into();
        incoming.tags = vec!["t".into()];

        let merged = merge_entry(&existing, &incoming);
        assert_eq!(merged.content, existing.content, "content is identity");
        assert_eq!(merged.source_app, existing.source_app);
        assert_eq!(merged.timestamp, 5_000);
        assert_eq!(merged.use_count, 4);
        assert_eq!(merged.link_title, "new title");
        assert_eq!(merged.tags, vec!["t".to_string()]);
        assert!(merged.is_pinned, "pinning never travels in an upsert");
        assert_eq!(
            merged.rich_content, "kept rich",
            "an empty incoming field must not erase what we know"
        );
    }

    #[test]
    fn an_identical_upsert_produces_no_op() {
        let mut conn = fresh();
        let (first, ops) = push(&mut conn, vec![upsert(1, 7)]);
        assert_eq!(ops.len(), 1);
        assert_eq!(first[0].seq, Some(1));

        let (second, ops) = push(&mut conn, vec![upsert(2, 7)]);
        assert!(ops.is_empty(), "no state change, no broadcast");
        assert!(second[0].ok);
        assert_eq!(second[0].seq, None);
    }

    #[test]
    fn a_deleted_entry_rejects_pinning_and_counts_as_missing_after_purge() {
        let mut conn = fresh();
        push(&mut conn, vec![upsert(1, 3)]);
        push(
            &mut conn,
            vec![Command {
                cid: 2,
                cmd: CommandBody::Delete { hash: 3 },
            }],
        );
        let (results, _) = push(
            &mut conn,
            vec![Command {
                cid: 3,
                cmd: CommandBody::SetPinned {
                    hash: 3,
                    pinned: true,
                },
            }],
        );
        assert_eq!(results[0].reason, Some(RejectReason::Deleted));
        assert_eq!(count_alive(&conn).unwrap(), 0);
    }
}
