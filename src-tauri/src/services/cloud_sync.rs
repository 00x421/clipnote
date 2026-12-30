// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use log::{info, error, warn, debug};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use crate::AppState;
use super::webdav::{self, WebDavInfo};
// The data types are shared with the live sync protocol crate, so the WebDAV
// op format and the server wire format cannot drift apart.
use clipnote_sync_protocol::{
    SyncEntry, SyncFileFavorite, SyncFileGroup, SyncSavedTag, SyncSnippet, SyncSnippetGroup,
    SyncDeletion,
};

static SYNC_RUNNING: AtomicBool = AtomicBool::new(false);
static SYNC_STOP: AtomicBool = AtomicBool::new(false);
static SYNC_REQUESTED: AtomicBool = AtomicBool::new(false);

const DEFAULT_SYNC_FOLDER: &str = "clipnote_sync";
const BATCH_SIZE: usize = 200;
const TOMBSTONE_EXPIRY_DAYS: i64 = 7;

/// Settings keys that are allowed to be synced between devices. Applied
/// symmetrically on upload (filter local keys) and on download (reject
/// unknown keys from remote) so a buggy or malicious peer cannot pollute
/// the local settings table.
pub(crate) const SYNCABLE_SETTINGS_KEYS: &[&str] = &[
    "theme", "style", "surface_opacity", "hotkey",
    "retention_days", "max_history", "deduplicate",
    "privacy_prefix_visible", "privacy_suffix_visible", "privacy_categories",
    "sequential_mode", "clipboard_monitoring", "snap_edge", "custom_sensitive_patterns",
];

// ── Types ──

/// Policy for handling a missing op (404 from WebDAV) during download.
///
/// Returns `Break` after 5 consecutive misses (assumes device is exhausted),
/// otherwise `Continue` with the new consecutive-miss count.
///
/// Extracted as a pure function so we can unit-test the policy without
/// mocking WebDAV. The 5-strike threshold tolerates transient 404s and
/// small gaps in the op sequence (e.g. from a previously failed upload).
#[derive(Debug, PartialEq, Eq)]
pub enum MissingOpDecision {
    Break,
    Continue(u32),
}

const MISSING_OP_BREAK_THRESHOLD: u32 = 5;

fn missing_op_decision(consecutive_missing_before: u32) -> MissingOpDecision {
    let new_count = consecutive_missing_before + 1;
    if new_count >= MISSING_OP_BREAK_THRESHOLD {
        MissingOpDecision::Break
    } else {
        MissingOpDecision::Continue(new_count)
    }
}

/// Retry-queue state for upload failures, persisted as JSON in
/// `sync_upload_state.failed_seqs`. Pure data type — DB I/O is handled
/// by the caller, which makes the policy testable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedSeqQueue {
    seqs: Vec<u64>,
}

impl FailedSeqQueue {
    pub fn new(seqs: Vec<u64>) -> Self {
        Self { seqs }
    }

    pub fn from_json(s: &str) -> Result<Self, String> {
        let seqs: Vec<u64> = serde_json::from_str(s)
            .map_err(|e| format!("parse failed_seqs JSON: {}", e))?;
        Ok(Self { seqs })
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.seqs).unwrap_or_else(|_| "[]".into())
    }

    /// Returns a new queue with `seq` appended. Immutable so callers can
    /// read the old state right up to the swap.
    pub fn with_pushed(&self, seq: u64) -> Self {
        let mut next = self.seqs.clone();
        next.push(seq);
        Self { seqs: next }
    }

    /// Returns a new queue with the first occurrence of `seq` removed.
    pub fn with_removed(&self, seq: u64) -> Self {
        let mut next = self.seqs.clone();
        if let Some(pos) = next.iter().position(|s| *s == seq) {
            next.remove(pos);
        }
        Self { seqs: next }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SyncStatus {
    pub enabled: bool,
    pub device_id: String,
    pub device_name: String,
    pub last_sync_ts: i64,
    pub last_full_sync_ts: i64,
    pub is_syncing: bool,
    pub error: Option<String>,
    pub entries_synced: i64,
    pub remote_device_count: usize,
    pub pending_uploads: i64,
    pub days_since_sync: Option<u32>,
    pub failed_queue_size: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct SyncOp {
    device_id: String,
    seq: u64,
    timestamp: i64,
    entries: Vec<SyncEntry>,
    deletions: Vec<SyncDeletion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved_tags: Option<Vec<SyncSavedTag>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snippet_groups: Option<Vec<SyncSnippetGroup>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snippets: Option<Vec<SyncSnippet>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file_groups: Option<Vec<SyncFileGroup>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file_favorites: Option<Vec<SyncFileFavorite>>,
}


// ── Public API ──

pub fn start_sync_loop(app: tauri::AppHandle) {
    if SYNC_RUNNING.load(Ordering::SeqCst) {
        return;
    }
    // Only one transport may be writing at a time. The live sync keeps its own
    // cursor on `sync_live_state`, so letting both run would double every entry
    // and leave the two cursors disagreeing about what has been sent.
    if crate::services::live_sync::is_running() {
        log::warn!("[sync] live sync is active; the WebDAV loop stays off");
        return;
    }
    SYNC_RUNNING.store(true, Ordering::SeqCst);
    SYNC_STOP.store(false, Ordering::SeqCst);

    thread::spawn(move || {
        info!("[sync] Sync loop started");
        let state = app.state::<AppState>();
        let mut full_cycle_counter: u32 = 0;

        loop {
            let settings = match state.settings_repo.get_settings() {
                Ok(s) => s,
                Err(e) => {
                    error!("[sync] Failed to read settings: {}", e);
                    thread::sleep(Duration::from_secs(30));
                    continue;
                }
            };

            if !settings.cloud_sync_enabled || settings.webdav_url.is_empty() {
                thread::sleep(Duration::from_secs(5));
                continue;
            }

            if SYNC_STOP.load(Ordering::SeqCst) {
                break;
            }

            let interval = settings.cloud_sync_interval.max(30) as u64;

            // Run incremental cycle
            if let Err(e) = run_incremental_cycle(&app, &state) {
                error!("[sync] Incremental sync failed: {}", e);
                let _ = app.emit("sync-error", &e);
            }

            full_cycle_counter += 1;
            let full_interval_cycles = (settings.cloud_sync_full_interval.max(600) as u64) / interval;
            if full_cycle_counter as u64 >= full_interval_cycles {
                full_cycle_counter = 0;
                if let Err(e) = run_full_cycle(&app, &state) {
                    error!("[sync] Full sync failed: {}", e);
                }
            }

            // Wait for next interval or manual trigger
            SYNC_REQUESTED.store(false, Ordering::SeqCst);
            let start = std::time::Instant::now();
            loop {
                if SYNC_STOP.load(Ordering::SeqCst) { break; }
                if SYNC_REQUESTED.load(Ordering::SeqCst) { break; }
                if start.elapsed().as_secs() >= interval { break; }
                thread::sleep(Duration::from_secs(1));
            }
        }

        SYNC_RUNNING.store(false, Ordering::SeqCst);
        info!("[sync] Sync loop stopped");
    });
}

pub fn stop_sync_loop() {
    SYNC_STOP.store(true, Ordering::SeqCst);
}

pub fn request_sync() {
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
}

pub fn is_sync_running() -> bool {
    SYNC_RUNNING.load(Ordering::SeqCst)
}

pub fn get_status(state: &AppState) -> Result<SyncStatus, String> {
    let settings = state.settings_repo.get_settings().map_err(|e| e.to_string())?;

    let (device_id, device_name, last_inc, last_full, entries_synced, last_uploaded_id, failed_seqs_json) = {
        let conn = state.db.lock().map_err(|e| format!("数据库锁失败: {}", e))?;

        let did: String = conn.query_row(
            "SELECT device_id FROM sync_device WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or_default();
        let dn: String = conn.query_row(
            "SELECT device_name FROM sync_device WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or_default();
        let li: i64 = conn.query_row(
            "SELECT last_incremental_ts FROM sync_upload_state WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or(0);
        let lf: i64 = conn.query_row(
            "SELECT last_full_sync_ts FROM sync_upload_state WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or(0);
        let ec: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_applied_ops", [],
            |r| r.get(0),
        ).unwrap_or(0);
        let lui: i64 = conn.query_row(
            "SELECT last_uploaded_id FROM sync_upload_state WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or(0);
        let fsj: String = conn.query_row(
            "SELECT failed_seqs FROM sync_upload_state WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or_else(|_| "[]".into());
        (did, dn, li, lf, ec, lui, fsj)
    };

    // Compute pending uploads (entries newer than last_uploaded_id)
    let pending_uploads: i64 = {
        let conn = state.db.lock().map_err(|e| format!("数据库锁失败: {}", e))?;
        conn.query_row(
            "SELECT COUNT(*) FROM clipboard_history WHERE id > ?",
            params![last_uploaded_id],
            |r| r.get(0),
        ).unwrap_or(0)
    };

    // Compute days since sync
    let days_since_sync = if last_inc > 0 {
        let now_ms = crate::domain::models::now_timestamp();
        let delta_ms = now_ms - last_inc;
        Some((delta_ms / 86_400_000).max(0) as u32)
    } else {
        None
    };

    // Compute failed_queue_size from JSON
    let failed_queue_size: i64 = serde_json::from_str::<Vec<i64>>(&failed_seqs_json)
        .map(|v| v.len() as i64)
        .unwrap_or(0);

    Ok(SyncStatus {
        enabled: settings.cloud_sync_enabled,
        device_id,
        device_name: if device_name.is_empty() { settings.cloud_sync_device_name } else { device_name },
        last_sync_ts: last_inc,
        last_full_sync_ts: last_full,
        is_syncing: SYNC_RUNNING.load(Ordering::SeqCst),
        error: None,
        entries_synced: entries_synced,
        remote_device_count: 0,
        pending_uploads,
        days_since_sync,
        failed_queue_size,
    })
}

// ── Incremental Sync ──

fn run_incremental_cycle(app: &tauri::AppHandle, state: &AppState) -> Result<(), String> {
    let settings = state.settings_repo.get_settings().map_err(|e| e.to_string())?;
    let info = WebDavInfo {
        url: settings.webdav_url.clone(),
        username: settings.webdav_username.clone(),
        password: settings.webdav_password.clone(),
    };
    let data_dir = state.data_dir.lock().map_err(|e| e.to_string())?.clone();
    let sync_images = settings.cloud_sync_images;
    let sync_folder = if settings.cloud_sync_folder.is_empty() { DEFAULT_SYNC_FOLDER } else { &settings.cloud_sync_folder };
    let device_name = if settings.cloud_sync_device_name.is_empty() {
        hostname::get().map(|h| h.to_string_lossy().to_string()).unwrap_or_else(|_| "Unknown".into())
    } else {
        settings.cloud_sync_device_name.clone()
    };

    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let device_id = ensure_device_id(&conn, &device_name)?;
    drop(conn);

    // Ensure remote directory structure
    webdav::ensure_dirs(&info, &[sync_folder, "devices", &device_id, "ops"])?;
    webdav::ensure_dirs(&info, &[sync_folder, "blobs"])?;

    // Upload phase
    upload_incremental(&state, &info, &data_dir, &device_id, sync_images, sync_folder)?;

    // Download phase
    download_incremental(app, &state, &info, &data_dir, &device_id, sync_images, sync_folder)?;

    let _ = app.emit("sync-status-change", ());
    Ok(())
}

fn upload_incremental(
    state: &AppState,
    info: &WebDavInfo,
    data_dir: &PathBuf,
    device_id: &str,
    sync_images: bool,
    sync_folder: &str,
) -> Result<(), String> {
    // Phase 1: Collect all data under lock
    let (last_id, last_seq, _last_ts, device_name, collected) = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;

        let (last_id, last_seq, last_ts): (i64, u64, i64) = conn.query_row(
            "SELECT last_uploaded_id, last_op_seq, last_incremental_ts FROM sync_upload_state WHERE id = 1",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).unwrap_or((0, 0, 0));

        let device_name: String = conn.query_row(
            "SELECT device_name FROM sync_device WHERE id = 1", [],
            |r| r.get(0),
        ).unwrap_or_default();

        // Collect new entries + their image bytes
        let mut stmt = conn.prepare(
            "SELECT id, content, content_type, content_hash, source_app, timestamp, preview,
                    is_pinned, use_count, rich_content, html_content, is_sensitive,
                    link_title, favicon_url, tags
             FROM clipboard_history WHERE id > ? AND content_hash <> 0 ORDER BY id ASC LIMIT ?"
        ).map_err(|e| e.to_string())?;

        let entries_rows = stmt.query_map(params![last_id, BATCH_SIZE as i64], |row| {
            let id: i64 = row.get(0)?;
            let content: String = row.get(1)?;
            let content_type: String = row.get(2)?;
            let content_hash: i64 = row.get(3)?;
            let source_app: String = row.get(4)?;
            let timestamp: i64 = row.get(5)?;
            let preview: String = row.get(6)?;
            let is_pinned: bool = row.get(7)?;
            let use_count: i32 = row.get(8)?;
            let rich_content: String = row.get(9)?;
            let html_content: Option<String> = row.get(10)?;
            let is_sensitive: bool = row.get(11)?;
            let link_title: String = row.get(12)?;
            let favicon_url: String = row.get(13)?;
            // Selected up front: looking it up per row inside the loop meant up
            // to BATCH_SIZE additional queries on this connection.
            let tags: String = row.get(14)?;
            Ok((id, content, content_type, content_hash, source_app, timestamp, preview,
                is_pinned, use_count, rich_content, html_content, is_sensitive, link_title, favicon_url, tags))
        }).map_err(|e| e.to_string())?;

        let mut max_id = last_id;
        let mut entries_with_blobs: Vec<(SyncEntry, Option<Vec<u8>>)> = Vec::new();
        let mut skipped_sensitive = 0usize;

        for row in entries_rows {
            let (id, content, content_type, content_hash, source_app, timestamp, preview,
                 is_pinned, use_count, rich_content, html_content, is_sensitive, link_title, favicon_url, tags_json) = row.map_err(|e| e.to_string())?;
            max_id = max_id.max(id);

            // ── Privacy stop-gap (pre-E2E) ──
            // Sensitive entries never leave this device. Uploading their
            // decrypted plaintext would expose secrets to the WebDAV server,
            // and their DPAPI-ciphered preview/rich/html fields would arrive
            // as unreadable garbage on other machines regardless.
            // `max_id` above still advances past them, so they are not
            // rescanned on every cycle; E2E-encrypted sync is planned as a
            // follow-up feature.
            if is_sensitive {
                skipped_sensitive += 1;
                continue;
            }

            // Defensive decrypt: any stray DPAPI-ciphered field (e.g. left
            // over from a sensitivity reclassification before alignment ran)
            // goes out as readable plaintext. Normal plaintext passes through.
            let plain_content = crate::infrastructure::encryption::maybe_decrypt(&content);
            let plain_preview = crate::infrastructure::encryption::maybe_decrypt(&preview);
            let plain_rich = crate::infrastructure::encryption::maybe_decrypt(&rich_content);
            let plain_html = html_content.map(|h| crate::infrastructure::encryption::maybe_decrypt(&h));

            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();

            // Read image bytes from local disk (fast, no network). An empty or
            // unreadable attachment is published as an entry without a blob:
            // upload_blobs rejects empty bytes, and one such entry would
            // otherwise fail its batch on every cycle forever.
            let blob_bytes = if content_type == "image" && sync_images {
                let img_path = data_dir.join(&plain_content);
                std::fs::read(&img_path).ok().filter(|b| !b.is_empty())
            } else {
                None
            };

            let (blob_hash, blob_size) = if blob_bytes.is_some() {
                (Some(format!("{}", content_hash)), blob_bytes.as_ref().map(|b| b.len() as u64))
            } else {
                (None, None)
            };

            entries_with_blobs.push((SyncEntry {
                content: plain_content,
                content_type,
                content_hash,
                source_app,
                timestamp,
                preview: plain_preview,
                is_pinned,
                use_count,
                rich_content: plain_rich,
                html_content: plain_html,
                is_sensitive,
                link_title,
                favicon_url,
                tags,
                blob_hash,
                blob_size,
            }, blob_bytes));
        }

        if skipped_sensitive > 0 {
            info!("[sync] Skipped {} sensitive entries (kept local-only until E2E sync)", skipped_sensitive);
        }

        // Collect tombstones
        let mut del_stmt = conn.prepare(
            "SELECT content_hash, content_type, deleted_at FROM sync_tombstones WHERE deleted_at > ? AND content_hash <> 0"
        ).map_err(|e| e.to_string())?;
        let tomb_rows = del_stmt.query_map(params![last_ts], |row| {
            Ok(SyncDeletion {
                content_hash: row.get(0)?,
                content_type: row.get(1)?,
                deleted_at: row.get(2)?,
            })
        }).map_err(|e| e.to_string())?;

        let mut deletions = Vec::new();
        for row in tomb_rows {
            let del = row.map_err(|e| e.to_string())?;
            deletions.push(del);
        }

        (last_id, last_seq, last_ts, device_name, (max_id, entries_with_blobs, deletions))
    }; // Lock dropped here

    let (max_id, entries_with_blobs, deletions) = collected;
    let needs_upload = max_id > last_id || !deletions.is_empty();
    if !needs_upload {
        return Ok(());
    }

    // Phase 2: Network I/O (no lock) — upload image blobs.
    //
    // No HEAD probe per blob: names are content-addressed so the PUT is
    // idempotent, and probing doubled the round trips for the common case (a
    // blob that does not exist yet). Directory creation is memoized per prefix
    // so a batch sharing the same two hex chars issues MKCOL once, not N times.
    let mut ensured_prefixes: std::collections::HashSet<String> = std::collections::HashSet::new();
    let sync_entries = upload_blobs(entries_with_blobs, |hash, bytes| {
        let prefix = hash[..hash.len().min(2)].to_string();
        let blob_url = format!("{}/{}/blobs/{}/{}.blob",
            info.url.trim_end_matches('/'), sync_folder, prefix, hash);
        if ensured_prefixes.insert(prefix.clone()) {
            webdav::ensure_dirs(info, &[sync_folder, "blobs", &prefix])?;
        }
        webdav::put_bytes(&blob_url, info, bytes)
            .map_err(|e| format!("图片上传失败，本批次将在下次同步重试：{e}"))
    })?;

    // Build and upload op
    let new_seq = last_seq + 1;
    let op = SyncOp {
        device_id: device_id.to_string(),
        seq: new_seq,
        timestamp: now_millis(),
        entries: sync_entries,
        deletions,
        settings: None,
        saved_tags: None,
        snippet_groups: None,
        snippets: None,
        file_groups: None,
        file_favorites: None,
    };

    let op_json = serde_json::to_string(&op).map_err(|e| format!("序列化失败: {}", e))?;
    let op_url = format!("{}/{}/devices/{}/ops/{:08}.json",
        info.url.trim_end_matches('/'), sync_folder, device_id, new_seq);
    if let Err(e) = webdav::put_json(&op_url, info, &op_json) {
        // Don't abort the whole cycle. Record the seq for visibility (UI in 改动 7)
        // and let the download phase still run. last_uploaded_id is NOT advanced,
        // so next cycle's upload_incremental will naturally regenerate this op
        // from the same entries (idempotent retry via existing state mechanism).
        warn!("[sync] op {} upload failed, recording for visibility: {}", new_seq, e);
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let failed_json: String = conn.query_row(
            "SELECT failed_seqs FROM sync_upload_state WHERE id = 1",
            [], |r| r.get(0),
        ).unwrap_or_else(|_| "[]".into());
        let queue = FailedSeqQueue::from_json(&failed_json)
            .unwrap_or_else(|err| {
                warn!("[sync] failed_seqs JSON parse failed ({}), resetting to empty queue. Original JSON: {}", err, failed_json);
                FailedSeqQueue::new(vec![])
            });
        // Avoid duplicate accumulation: remove existing entry before push.
        // NOTE: this dedup pattern caps occurrences per seq at 1, so a count-based
        // poison threshold won't work for v0.1.13. The v0.1.13 implementer must
        // either change this call site or track failures at entry level (see spec).
        let queue = queue.with_removed(new_seq).with_pushed(new_seq);
        conn.execute(
            "UPDATE sync_upload_state SET failed_seqs = ? WHERE id = 1",
            params![queue.to_json()],
        ).map_err(|e| e.to_string())?;
        return Ok(());
    }

    // Upload device info
    let info_json = serde_json::json!({
        "device_id": device_id,
        "name": device_name,
        "last_seq": new_seq,
        "last_seen": now_millis(),
    }).to_string();
    let info_url = format!("{}/{}/devices/{}/info.json",
        info.url.trim_end_matches('/'), sync_folder, device_id);
    webdav::put_json(&info_url, info, &info_json)?;

    // Phase 3: Update local state under lock
    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let now = now_millis();
        conn.execute(
            "UPDATE sync_upload_state
             SET last_uploaded_id = ?, last_op_seq = ?, last_incremental_ts = ?, failed_seqs = '[]'
             WHERE id = 1",
            params![max_id, new_seq as i64, now],
        ).map_err(|e| e.to_string())?;
    }

    info!("[sync] Uploaded op {} ({} entries, {} deletions)", new_seq, op.entries.len(), op.deletions.len());
    Ok(())
}

fn download_incremental(
    app: &tauri::AppHandle,
    state: &AppState,
    info: &WebDavInfo,
    data_dir: &PathBuf,
    own_device_id: &str,
    sync_images: bool,
    sync_folder: &str,
) -> Result<(), String> {
    // Phase 1: Discover remote devices (no lock)
    let devices_url = format!("{}/{}/devices/", info.url.trim_end_matches('/'), sync_folder);
    let resources = webdav::propfind_list(&devices_url, info)?;

    let device_ids: Vec<String> = resources.iter()
        .filter(|r| r.is_collection)
        .filter_map(|r| {
            let href = r.href.trim_end_matches('/');
            href.rsplit('/').next().map(|s| s.to_string())
        })
        .filter(|id| id != own_device_id)
        .collect();

    // Phase 2: Download ops + blobs (no lock)
    struct PendingOp {
        device_id: String,
        seq: u64,
        op: SyncOp,
        blobs: HashMap<String, Vec<u8>>,
    }

    let mut pending_ops: Vec<PendingOp> = Vec::new();
    let mut incomplete = false;

    for device_id in &device_ids {
        // Get remote device info
        let info_url = format!("{}/{}/devices/{}/info.json",
            info.url.trim_end_matches('/'), sync_folder, device_id);
        let remote_info = match webdav::get_json(&info_url, info) {
            Ok(Some(v)) => v,
            _ => continue,
        };
        let remote_last_seq: u64 = remote_info["last_seq"].as_u64().unwrap_or(0);

        // Brief lock to read cursor
        let cursor: u64 = {
            let conn = state.db.lock().map_err(|e| e.to_string())?;
            conn.query_row(
                "SELECT COALESCE(MAX(seq), 0) FROM sync_applied_ops WHERE device_id = ?",
                params![device_id],
                |r| r.get(0),
            ).unwrap_or(0)
        }; // Lock dropped

        if cursor >= remote_last_seq {
            continue;
        }

        // Download ops and their image blobs (no lock)
        let mut consecutive_missing: u32 = 0;
        'ops: for seq in (cursor + 1)..=remote_last_seq {
            let op_url = format!("{}/{}/devices/{}/ops/{:08}.json",
                info.url.trim_end_matches('/'), sync_folder, device_id, seq);

            let op_json = match webdav::get_json(&op_url, info) {
                Ok(Some(v)) => {
                    consecutive_missing = 0;
                    v
                }
                Ok(None) => {
                    match missing_op_decision(consecutive_missing) {
                        MissingOpDecision::Break => {
                            warn!(
                                "[sync] {} consecutive missing ops at seq {}, assume device {} is exhausted",
                                MISSING_OP_BREAK_THRESHOLD, seq, device_id
                            );
                            break;
                        }
                        MissingOpDecision::Continue(new_count) => {
                            consecutive_missing = new_count;
                            debug!(
                                "[sync] op {} missing ({} consecutive), skipping",
                                seq, consecutive_missing
                            );
                            continue;
                        }
                    }
                }
                Err(e) => {
                    warn!("[sync] Failed to download op {}: {}", seq, e);
                    incomplete = true;
                    break;
                }
            };

            let op: SyncOp = match serde_json::from_value(op_json) {
                Ok(o) => o,
                Err(e) => { warn!("[sync] Failed to parse op: {}", e); incomplete = true; break; }
            };

            // Pre-download image blobs
            let mut blobs = HashMap::new();
            if sync_images {
                for entry in &op.entries {
                    if entry.content_type == "image" {
                        if let Some(ref blob_hash) = entry.blob_hash {
                            // A blob the publisher never stored (older builds
                            // shipped the op even when the PUT failed), a broken
                            // key or a truncated upload is permanent: waiting for
                            // it would hold this device's cursor at this op for
                            // good. Drop the image entry, keep the rest of the op.
                            // Only a transient network error is worth retrying.
                            if !valid_blob_key(blob_hash) {
                                warn!("[sync] Invalid blob key, skipping the image entry");
                                continue;
                            }
                            let prefix = &blob_hash[..blob_hash.len().min(2)];
                            let blob_url = format!("{}/{}/blobs/{}/{}.blob",
                                info.url.trim_end_matches('/'), sync_folder, prefix, blob_hash);
                            let data = match webdav::get_bytes(&blob_url, info) {
                                Ok(Some(data)) => data,
                                Ok(None) => {
                                    warn!("[sync] Blob {} is missing on the server, skipping the image entry", blob_hash);
                                    continue;
                                }
                                Err(e) => {
                                    warn!("[sync] Blob {} download failed, retrying next cycle: {}", blob_hash, e);
                                    incomplete = true;
                                    break 'ops;
                                }
                            };
                            if data.is_empty() || entry.blob_size.is_some_and(|n| n != data.len() as u64) {
                                warn!("[sync] Blob {} is empty or has an unexpected size, skipping the image entry", blob_hash);
                                continue;
                            }
                            blobs.insert(blob_hash.clone(), data);
                        }
                    }
                }
            }

            pending_ops.push(PendingOp {
                device_id: device_id.clone(),
                seq,
                op,
                blobs,
            });
        }
    }

    // Phase 3: Apply all ops under lock (no network I/O)
    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        for pending in &pending_ops {
            apply_and_ack(&conn, data_dir, &pending.op, &pending.blobs, &pending.device_id, pending.seq)?;
        }
    }

    let _ = app.emit("sync-status-change", ());
    if incomplete {
        return Err("部分同步记录或图片下载不完整，已保留进度供下次重试".into());
    }
    Ok(())
}

// Only produce a publishable batch after all referenced files are available.
fn upload_blobs(
    entries: Vec<(SyncEntry, Option<Vec<u8>>)>,
    mut put: impl FnMut(String, Vec<u8>) -> Result<(), String>,
) -> Result<Vec<SyncEntry>, String> {
    let mut ready = Vec::with_capacity(entries.len());
    for (entry, data) in entries {
        if let Some(hash) = &entry.blob_hash {
            let bytes = data.filter(|b| !b.is_empty()).ok_or("同步图片为空或缺失")?;
            put(hash.clone(), bytes)?;
        }
        ready.push(entry);
    }
    Ok(ready)
}

fn valid_blob_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 128
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn apply_and_ack(
    conn: &rusqlite::Connection,
    data_dir: &PathBuf,
    op: &SyncOp,
    blobs: &HashMap<String, Vec<u8>>,
    device: &str,
    seq: u64,
) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    apply_op_to_db(&tx, data_dir, op, blobs)?;
    tx.execute(
        "INSERT OR IGNORE INTO sync_applied_ops (device_id, seq, applied_at) VALUES (?, ?, ?)",
        params![device, seq, now_millis()],
    ).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// Apply a sync op to the database using pre-downloaded blobs.
/// No network I/O — caller must pre-download blobs and pass them in.
fn apply_op_to_db(
    conn: &rusqlite::Connection,
    data_dir: &PathBuf,
    op: &SyncOp,
    blobs: &HashMap<String, Vec<u8>>,
) -> Result<(), String> {
    for entry in &op.entries {
        if entry.content_hash == 0 {
            continue;
        }
        let exists: bool = conn.query_row(
            "SELECT COUNT(*) FROM clipboard_history WHERE content_hash = ?",
            params![entry.content_hash],
            |r| r.get::<_, i64>(0).map(|c| c > 0),
        ).unwrap_or(false);

        if exists {
            conn.execute(
                "UPDATE clipboard_history SET use_count = MAX(use_count, ?), is_pinned = is_pinned OR ? WHERE content_hash = ?",
                params![entry.use_count, entry.is_pinned, entry.content_hash],
            ).map_err(|e| e.to_string())?;
            continue;
        }

        // Resolve image content from pre-downloaded blobs
        let content = if entry.content_type == "image" {
            if let Some(ref blob_hash) = entry.blob_hash {
                if let Some(data) = blobs.get(blob_hash) {
                    let filename = format!("sync_{}.png", blob_hash);
                    let attachments_dir = data_dir.join("attachments");
                    std::fs::create_dir_all(&attachments_dir).map_err(|e| e.to_string())?;
                    let local_path = attachments_dir.join(&filename);
                    if !valid_blob_key(blob_hash) {
                        return Err("无效的图片标识".into());
                    }
                    crate::infrastructure::atomic_file::replace(&local_path, data.as_slice())
                        .map_err(|e| e.to_string())?;
                    format!("attachments/{}", filename)
                } else {
                    // Blob not pre-downloaded (sync_images disabled or download failed) — skip entry
                    continue;
                }
            } else {
                // Image entry without blob_hash — no blob to sync, skip
                continue;
            }
        } else {
            entry.content.clone()
        };

        // Sensitive entries arriving from peers (only possible from ops written
        // by older versions — current uploads skip sensitive entries) are
        // encrypted across ALL fields so the stored shape matches what
        // add_clipboard produces locally.
        use crate::infrastructure::encryption::protect as enc;
        let (final_content, final_preview, final_rich, final_html) = if entry.is_sensitive {
            // DPAPI refusing one field must not fail the whole op: the ack is
            // written in the same transaction, so the op would be retried and
            // fail again forever, freezing every later op from this device.
            // Skip the entry (never store it in plaintext) and keep going.
            let protected = (|| -> Result<_, String> {
                Ok((
                    enc(&content)?,
                    enc(&entry.preview)?,
                    if entry.rich_content.is_empty() { String::new() } else { enc(&entry.rich_content)? },
                    entry.html_content.as_deref().map(enc).transpose()?,
                ))
            })();
            match protected {
                Ok(fields) => fields,
                Err(e) => {
                    warn!("[sync] Skipping a sensitive entry that could not be protected: {}", e);
                    continue;
                }
            }
        } else {
            (
                content,
                entry.preview.clone(),
                entry.rich_content.clone(),
                entry.html_content.clone(),
            )
        };

        let tags_json = serde_json::to_string(&entry.tags).unwrap_or_else(|_| "[]".into());

        conn.execute(
            "INSERT INTO clipboard_history (content, content_type, content_hash, source_app, timestamp, preview,
             is_pinned, use_count, rich_content, html_content, is_sensitive, link_title, favicon_url, tags, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                final_content, entry.content_type, entry.content_hash, entry.source_app,
                entry.timestamp, final_preview, entry.is_pinned, entry.use_count,
                final_rich, final_html, entry.is_sensitive,
                entry.link_title, entry.favicon_url, tags_json, entry.timestamp,
            ],
        ).map_err(|e| format!("插入条目失败: {}", e))?;
    }

    for del in &op.deletions {
        if del.content_hash == 0 {
            continue;
        }
        conn.execute(
            "DELETE FROM clipboard_history WHERE content_hash = ? AND is_pinned = 0",
            params![del.content_hash],
        ).map_err(|e| e.to_string())?;
    }

    Ok(())
}

// ── Full Sync ──

fn run_full_cycle(app: &tauri::AppHandle, state: &AppState) -> Result<(), String> {
    let settings = state.settings_repo.get_settings().map_err(|e| e.to_string())?;
    let info = WebDavInfo {
        url: settings.webdav_url.clone(),
        username: settings.webdav_username.clone(),
        password: settings.webdav_password.clone(),
    };
    let sync_folder = if settings.cloud_sync_folder.is_empty() { DEFAULT_SYNC_FOLDER } else { &settings.cloud_sync_folder };

    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let device_id = get_device_id(&conn)?;
    drop(conn);

    // Upload full snapshot
    upload_full_snapshot(&state, &info, &device_id, sync_folder)?;

    // Download and apply remote full snapshots
    download_full_snapshot(app, &state, &info, &device_id, sync_folder)?;

    // Cleanup old tombstones
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let cutoff = now_millis() - TOMBSTONE_EXPIRY_DAYS * 86400 * 1000;
    conn.execute("DELETE FROM sync_tombstones WHERE deleted_at < ?", params![cutoff])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE sync_upload_state SET last_full_sync_ts = ? WHERE id = 1",
        params![now_millis()],
    ).map_err(|e| e.to_string())?;

    info!("[sync] Full sync cycle completed");
    let _ = app.emit("sync-status-change", ());
    Ok(())
}

fn upload_full_snapshot(state: &AppState, info: &WebDavInfo, device_id: &str, sync_folder: &str) -> Result<(), String> {
    let snapshot = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;

        // Collect settings (excluding sync/webdav keys)
    let mut settings_map = HashMap::new();
    let mut stmt = conn.prepare("SELECT key, value FROM settings").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    }).map_err(|e| e.to_string())?;
    for row in rows.flatten() {
        if SYNCABLE_SETTINGS_KEYS.contains(&row.0.as_str()) {
            settings_map.insert(row.0, row.1);
        }
    }

    // Collect saved_tags
    let mut saved_tags = Vec::new();
    let mut tag_stmt = conn.prepare("SELECT name, color FROM saved_tags").map_err(|e| e.to_string())?;
    let tag_rows = tag_stmt.query_map([], |row| {
        Ok(SyncSavedTag {
            name: row.get(0)?,
            color: row.get(1).ok(),
        })
    }).map_err(|e| e.to_string())?;
    for row in tag_rows.flatten() { saved_tags.push(row); }

    // Collect snippet_groups + snippets
    let mut snippet_groups = Vec::new();
    let mut sg_stmt = conn.prepare("SELECT name, sort_order FROM snippet_groups ORDER BY sort_order").map_err(|e| e.to_string())?;
    let sg_rows = sg_stmt.query_map([], |row| {
        Ok(SyncSnippetGroup { name: row.get(0)?, sort_order: row.get(1)? })
    }).map_err(|e| e.to_string())?;
    for row in sg_rows.flatten() { snippet_groups.push(row); }

    let mut snippets = Vec::new();
    let mut sn_stmt = conn.prepare(
        "SELECT s.content, s.title, s.sort_order, g.name FROM snippets s JOIN snippet_groups g ON s.group_id = g.id ORDER BY g.sort_order, s.sort_order"
    ).map_err(|e| e.to_string())?;
    let sn_rows = sn_stmt.query_map([], |row| {
        Ok(SyncSnippet {
            content: row.get(0)?, title: row.get(1)?, sort_order: row.get(2)?,
            group_name: row.get(3)?,
        })
    }).map_err(|e| e.to_string())?;
    for row in sn_rows.flatten() { snippets.push(row); }

    // Collect file_groups + file_favorites
    let mut file_groups = Vec::new();
    let mut fg_stmt = conn.prepare("SELECT name, sort_order FROM file_groups ORDER BY sort_order").map_err(|e| e.to_string())?;
    let fg_rows = fg_stmt.query_map([], |row| {
        Ok(SyncFileGroup { name: row.get(0)?, sort_order: row.get(1)? })
    }).map_err(|e| e.to_string())?;
    for row in fg_rows.flatten() { file_groups.push(row); }

    let mut file_favorites = Vec::new();
    let mut ff_stmt = conn.prepare(
        "SELECT f.path, f.name, f.is_folder, f.sort_order, g.name FROM file_favorites f JOIN file_groups g ON f.group_id = g.id ORDER BY g.sort_order, f.sort_order"
    ).map_err(|e| e.to_string())?;
    let ff_rows = ff_stmt.query_map([], |row| {
        Ok(SyncFileFavorite {
            path: row.get(0)?, name: row.get(1)?, is_folder: row.get(2)?,
            sort_order: row.get(3)?, group_name: row.get(4)?,
        })
    }).map_err(|e| e.to_string())?;
    for row in ff_rows.flatten() { file_favorites.push(row); }

    SyncOp {
        device_id: device_id.to_string(),
        seq: 0,
        timestamp: now_millis(),
        entries: Vec::new(),
        deletions: Vec::new(),
        settings: Some(settings_map),
        saved_tags: Some(saved_tags),
        snippet_groups: Some(snippet_groups),
        snippets: Some(snippets),
        file_groups: Some(file_groups),
        file_favorites: Some(file_favorites),
    }

    }; // end of conn scope — snapshot now holds the SyncOp

    let json = serde_json::to_string(&snapshot).map_err(|e| format!("序列化快照失败: {}", e))?;
    let url = format!("{}/{}/devices/{}/full.json",
        info.url.trim_end_matches('/'), sync_folder, device_id);
    webdav::put_json(&url, info, &json)?;

    Ok(())
}

fn download_full_snapshot(
    app: &tauri::AppHandle,
    state: &AppState,
    info: &WebDavInfo,
    own_device_id: &str,
    sync_folder: &str,
) -> Result<(), String> {
    // Phase 1: Discover devices + download all snapshots (no lock)
    let devices_url = format!("{}/{}/devices/", info.url.trim_end_matches('/'), sync_folder);
    let resources = webdav::propfind_list(&devices_url, info)?;

    let device_ids: Vec<String> = resources.iter()
        .filter(|r| r.is_collection)
        .filter_map(|r| r.href.trim_end_matches('/').rsplit('/').next().map(|s| s.to_string()))
        .filter(|id| id != own_device_id)
        .collect();

    let mut snapshots: Vec<SyncOp> = Vec::new();
    for device_id in &device_ids {
        let url = format!("{}/{}/devices/{}/full.json",
            info.url.trim_end_matches('/'), sync_folder, device_id);
        let json = match webdav::get_json(&url, info) {
            Ok(Some(v)) => v,
            _ => continue,
        };
        match serde_json::from_value::<SyncOp>(json) {
            Ok(s) => snapshots.push(s),
            Err(e) => { warn!("[sync] Failed to parse full snapshot: {}", e); continue; }
        }
    }

    // Phase 2: Apply all snapshots under lock (no network I/O)
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    for snapshot in &snapshots {
        // Apply settings — filter through the same allowlist as the upload path
        // so a malicious or buggy remote cannot land arbitrary keys (or values
        // for keys we never wrote) into our local settings table.
        if let Some(ref settings) = snapshot.settings {
            for (key, value) in settings {
                if !SYNCABLE_SETTINGS_KEYS.contains(&key.as_str()) {
                    warn!("[sync] Skipping unknown setting key from remote: {}", key);
                    continue;
                }
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                    params![key, value],
                );
            }
        }

        // Apply saved_tags (union)
        if let Some(ref tags) = snapshot.saved_tags {
            for tag in tags {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO saved_tags (name, color) VALUES (?1, ?2)",
                    params![tag.name, tag.color],
                );
            }
        }

        // Apply snippet_groups + snippets (merge — never delete local data)
        if let (Some(groups), Some(snippets)) = (&snapshot.snippet_groups, &snapshot.snippets) {
            // Merge groups: insert only if name doesn't exist locally
            for group in groups {
                let exists: bool = conn.query_row(
                    "SELECT COUNT(*) FROM snippet_groups WHERE name = ?",
                    params![group.name],
                    |r| r.get::<_, i64>(0).map(|c| c > 0),
                ).unwrap_or(false);
                if !exists {
                    let _ = conn.execute(
                        "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES (?1, ?2, ?3)",
                        params![group.name, group.sort_order, now_millis()],
                    );
                }
            }

            // Merge snippets by (group_id, title): update if exists, insert if new
            // For empty titles, use (group_id, content) to avoid multi-row UPDATE
            for snippet in snippets {
                let group_id: Option<i64> = conn.query_row(
                    "SELECT id FROM snippet_groups WHERE name = ?",
                    params![snippet.group_name],
                    |r| r.get(0),
                ).ok();
                if let Some(gid) = group_id {
                    if snippet.title.is_empty() {
                        // Empty title: dedupe by content to avoid ambiguous UPDATE
                        let existing_id: Option<i64> = conn.query_row(
                            "SELECT id FROM snippets WHERE group_id = ? AND content = ?",
                            params![gid, snippet.content],
                            |r| r.get(0),
                        ).ok();
                        if existing_id.is_some() {
                            let _ = conn.execute(
                                "UPDATE snippets SET sort_order = ? WHERE group_id = ? AND content = ?",
                                params![snippet.sort_order, gid, snippet.content],
                            );
                        } else {
                            let _ = conn.execute(
                                "INSERT INTO snippets (group_id, content, title, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                                params![gid, snippet.content, snippet.title, snippet.sort_order, now_millis()],
                            );
                        }
                    } else {
                        let existing_id: Option<i64> = conn.query_row(
                            "SELECT id FROM snippets WHERE group_id = ? AND title = ?",
                            params![gid, snippet.title],
                            |r| r.get(0),
                        ).ok();
                        if existing_id.is_some() {
                            let _ = conn.execute(
                                "UPDATE snippets SET content = ?, sort_order = ? WHERE id = (SELECT id FROM snippets WHERE group_id = ? AND title = ? LIMIT 1)",
                                params![snippet.content, snippet.sort_order, gid, snippet.title],
                            );
                        } else {
                            let _ = conn.execute(
                                "INSERT INTO snippets (group_id, content, title, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                                params![gid, snippet.content, snippet.title, snippet.sort_order, now_millis()],
                            );
                        }
                    }
                }
            }
        }

        // Apply file_groups + file_favorites (merge — never delete local data)
        if let (Some(groups), Some(favorites)) = (&snapshot.file_groups, &snapshot.file_favorites) {
            for group in groups {
                let exists: bool = conn.query_row(
                    "SELECT COUNT(*) FROM file_groups WHERE name = ?",
                    params![group.name],
                    |r| r.get::<_, i64>(0).map(|c| c > 0),
                ).unwrap_or(false);
                if !exists {
                    let _ = conn.execute(
                        "INSERT INTO file_groups (name, sort_order, created_at) VALUES (?1, ?2, ?3)",
                        params![group.name, group.sort_order, now_millis()],
                    );
                }
            }
            for fav in favorites {
                let group_id: Option<i64> = conn.query_row(
                    "SELECT id FROM file_groups WHERE name = ?",
                    params![fav.group_name],
                    |r| r.get(0),
                ).ok();
                if let Some(gid) = group_id {
                    let existing: bool = conn.query_row(
                        "SELECT COUNT(*) FROM file_favorites WHERE group_id = ? AND path = ?",
                        params![gid, fav.path],
                        |r| r.get::<_, i64>(0).map(|c| c > 0),
                    ).unwrap_or(false);
                    if existing {
                        let _ = conn.execute(
                            "UPDATE file_favorites SET name = ?, is_folder = ?, sort_order = ? WHERE group_id = ? AND path = ?",
                            params![fav.name, fav.is_folder, fav.sort_order, gid, fav.path],
                        );
                    } else {
                        let _ = conn.execute(
                            "INSERT INTO file_favorites (group_id, path, name, is_folder, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                            params![gid, fav.path, fav.name, fav.is_folder, fav.sort_order, now_millis()],
                        );
                    }
                }
            }
        }
    }

    let _ = app.emit("sync-status-change", ());
    Ok(())
}

// ── Device Identity ──

fn ensure_device_id(conn: &rusqlite::Connection, device_name: &str) -> Result<String, String> {
    let existing: String = conn.query_row(
        "SELECT device_id FROM sync_device WHERE id = 1", [],
        |r| r.get(0),
    ).unwrap_or_default();

    if !existing.is_empty() {
        return Ok(existing);
    }

    let id = uuid::Uuid::new_v4().to_string();
    let now = now_millis();
    conn.execute(
        "UPDATE sync_device SET device_id = ?, device_name = ?, created_at = ? WHERE id = 1",
        params![id, device_name, now],
    ).map_err(|e| e.to_string())?;
    info!("[sync] Generated device ID: {}", id);
    Ok(id)
}

fn get_device_id(conn: &rusqlite::Connection) -> Result<String, String> {
    conn.query_row("SELECT device_id FROM sync_device WHERE id = 1", [], |r| r.get(0))
        .map_err(|e| e.to_string())
}

// ── Tombstone hooks (called from clipboard_repo) ──

pub fn record_tombstone(conn: &rusqlite::Connection, content_hash: i64, content_type: &str) {
    if content_hash == 0 {
        return;
    }
    let _ = conn.execute(
        "INSERT OR IGNORE INTO sync_tombstones (content_hash, content_type, deleted_at) VALUES (?1, ?2, ?3)",
        params![content_hash, content_type, now_millis()],
    );
}

// ── Helpers ──

fn now_millis() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

mod hostname {
    pub fn get() -> Result<std::ffi::OsString, ()> {
        #[cfg(windows)]
        {
            std::env::var("COMPUTERNAME").map(|s| s.into()).map_err(|_| ())
        }
        #[cfg(not(windows))]
        {
            std::env::var("HOSTNAME").map(|s| s.into()).map_err(|_| ())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_op_policy_continues_on_first_404() {
        // First consecutive missing: should NOT break, counter advances
        let decision = missing_op_decision(0);
        assert!(matches!(decision, MissingOpDecision::Continue(1)));
    }

    #[test]
    fn missing_op_policy_breaks_after_5_consecutive_404() {
        // 5th consecutive missing (counter was 4, now becomes 5): should break
        let decision = missing_op_decision(4);
        assert!(matches!(decision, MissingOpDecision::Break));
    }

    #[test]
    fn missing_op_policy_resets_counter_on_success() {
        // Successful fetch resets counter to 0
        // (Implicit: caller passes 0 to missing_op_decision after a success)
        let decision = missing_op_decision(0);
        assert!(matches!(decision, MissingOpDecision::Continue(1)));
    }

    #[test]
    fn missing_op_policy_4_consecutive_does_not_break() {
        // 4th consecutive missing (counter was 3, now becomes 4): should NOT break yet
        let decision = missing_op_decision(3);
        assert!(matches!(decision, MissingOpDecision::Continue(4)));
    }

    #[test]
    fn failed_seq_queue_add_returns_new_array() {
        let q = FailedSeqQueue::new(vec![]);
        let q2 = q.with_pushed(5);
        assert_eq!(q2.to_json(), "[5]");
    }

    #[test]
    fn failed_seq_queue_push_appends() {
        let q = FailedSeqQueue::new(vec![3, 4]);
        let q2 = q.with_pushed(5);
        assert_eq!(q2.to_json(), "[3,4,5]");
    }

    #[test]
    fn failed_seq_queue_remove_returns_new_array() {
        let q = FailedSeqQueue::new(vec![3, 4, 5]);
        let q2 = q.with_removed(4);
        assert_eq!(q2.to_json(), "[3,5]");
    }

    #[test]
    fn failed_seq_queue_remove_missing_is_noop() {
        let q = FailedSeqQueue::new(vec![3, 4]);
        let q2 = q.with_removed(99);
        assert_eq!(q2.to_json(), "[3,4]");
    }

    #[test]
    fn failed_seq_queue_parse_from_json() {
        let q = FailedSeqQueue::from_json("[3,4,5]").unwrap();
        assert_eq!(q.to_json(), "[3,4,5]");
    }

    #[test]
    fn failed_seq_queue_to_json_roundtrip() {
        let q = FailedSeqQueue::new(vec![3, 4, 5]);
        let json = q.to_json();
        let q2 = FailedSeqQueue::from_json(&json).unwrap();
        assert_eq!(q2.to_json(), "[3,4,5]");
    }

    // ── apply_op_to_db ────────────────────────────────────────────────────────
    //
    // The only place remote data is written into the local database, and until now
    // the only major path in this module with no coverage. Every test below is
    // about what must survive a sync: no duplicate rows, no lost pins, no
    // half-materialised image entries, no plaintext for sensitive content.

    fn db() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::infrastructure::repository::migrations::run_migrations(&conn).unwrap();
        conn
    }

    struct TempDataDir(PathBuf);

    impl TempDataDir {
        fn new() -> Self {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "clipnote-sync-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempDataDir(dir)
        }

        fn path(&self) -> &PathBuf {
            &self.0
        }
    }

    impl Drop for TempDataDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn entry(hash: i64) -> SyncEntry {
        SyncEntry {
            content: format!("content-{hash}"),
            content_type: "text".into(),
            content_hash: hash,
            source_app: "peer".into(),
            timestamp: 1_700_000_000_000,
            preview: format!("content-{hash}"),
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

    fn deletion(hash: i64) -> SyncDeletion {
        SyncDeletion {
            content_hash: hash,
            content_type: "text".into(),
            deleted_at: 1_700_000_000_000,
        }
    }

    fn op(entries: Vec<SyncEntry>, deletions: Vec<SyncDeletion>) -> SyncOp {
        SyncOp {
            device_id: "peer".into(),
            seq: 1,
            timestamp: 1_700_000_000_000,
            entries,
            deletions,
            settings: None,
            saved_tags: None,
            snippet_groups: None,
            snippets: None,
            file_groups: None,
            file_favorites: None,
        }
    }

    fn apply(conn: &rusqlite::Connection, dir: &TempDataDir, op: &SyncOp) -> Result<(), String> {
        apply_op_to_db(conn, dir.path(), op, &HashMap::new())
    }

    fn rows(conn: &rusqlite::Connection, hash: i64) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM clipboard_history WHERE content_hash = ?",
            [hash],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn failed_blob_upload_prevents_publishing_the_batch() {
        let make = || {
            let mut image = entry(42);
            image.content_type = "image".into();
            image.blob_hash = Some("42".into());
            vec![(entry(41), None), (image, Some(vec![1, 2, 3]))]
        };
        assert!(upload_blobs(make(), |_, _| Err("offline".into())).is_err());
        let ready = upload_blobs(make(), |key, bytes| {
            assert_eq!(key, "42");
            assert_eq!(bytes, [1, 2, 3]);
            Ok(())
        }).unwrap();
        assert_eq!(ready.len(), 2);
    }

    #[test]
    fn failed_cursor_write_rolls_back_data_and_allows_retry() {
        let conn = db();
        let dir = TempDataDir::new();
        let batch = op(vec![entry(10), entry(11)], vec![]);
        conn.execute_batch(
            "CREATE TRIGGER reject_cursor BEFORE INSERT ON sync_applied_ops
             BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
        ).unwrap();
        let run = || apply_and_ack(&conn, dir.path(), &batch, &HashMap::new(), "peer", 1);
        assert!(run().is_err());
        assert_eq!((rows(&conn, 10), rows(&conn, 11)), (0, 0));
        conn.execute_batch("DROP TRIGGER reject_cursor").unwrap();
        run().unwrap();
        assert_eq!((rows(&conn, 10), rows(&conn, 11)), (1, 1));
    }

    #[test]
    fn blob_keys_are_single_safe_path_components() {
        for bad in ["", "..", "../bad", "a/b", "a\\b", "图", "a:b"] {
            assert!(!valid_blob_key(bad));
        }
        assert!(valid_blob_key("-123456"));
    }

    #[test]
    fn applying_the_same_op_twice_leaves_one_row() {
        let conn = db();
        let dir = TempDataDir::new();
        let op = op(vec![entry(42)], vec![]);

        apply(&conn, &dir, &op).unwrap();
        apply(&conn, &dir, &op).unwrap();

        assert_eq!(
            rows(&conn, 42),
            1,
            "re-applying an op must not duplicate the entry"
        );
    }

    #[test]
    fn use_count_takes_the_maximum_not_the_sum() {
        let conn = db();
        let dir = TempDataDir::new();
        let mut first = entry(42);
        first.use_count = 3;
        apply(&conn, &dir, &op(vec![first], vec![])).unwrap();

        // Pasted twice more locally than the peer knows about.
        conn.execute(
            "UPDATE clipboard_history SET use_count = 5 WHERE content_hash = 42",
            [],
        )
        .unwrap();
        let mut again = entry(42);
        again.use_count = 3;
        apply(&conn, &dir, &op(vec![again], vec![])).unwrap();

        let use_count: i32 = conn
            .query_row(
                "SELECT use_count FROM clipboard_history WHERE content_hash = 42",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(use_count, 5, "a sync must not lose local use counts");
    }

    #[test]
    fn a_remote_pin_reaches_the_local_entry() {
        let conn = db();
        let dir = TempDataDir::new();
        apply(&conn, &dir, &op(vec![entry(42)], vec![])).unwrap();

        let mut pinned = entry(42);
        pinned.is_pinned = true;
        apply(&conn, &dir, &op(vec![pinned], vec![])).unwrap();

        let is_pinned: bool = conn
            .query_row(
                "SELECT is_pinned FROM clipboard_history WHERE content_hash = 42",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(is_pinned, "a pin made on another device must arrive");
    }

    #[test]
    fn a_local_pin_is_never_revoked_by_a_peer() {
        // Pinning is a local decision. A peer that never saw the pin must not be
        // able to clear it by sending `is_pinned = false`.
        let conn = db();
        let dir = TempDataDir::new();
        let mut pinned = entry(42);
        pinned.is_pinned = true;
        apply(&conn, &dir, &op(vec![pinned], vec![])).unwrap();

        apply(&conn, &dir, &op(vec![entry(42)], vec![])).unwrap();

        let is_pinned: bool = conn
            .query_row(
                "SELECT is_pinned FROM clipboard_history WHERE content_hash = 42",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(is_pinned, "a peer must not unpin a local entry");
    }

    #[test]
    fn local_only_rows_are_not_remote_targets_or_tombstones() {
        let conn = db();
        let dir = TempDataDir::new();
        apply(&conn, &dir, &op(vec![entry(42)], vec![])).unwrap();
        conn.execute("UPDATE clipboard_history SET content_hash=0 WHERE content_hash=42", []).unwrap();
        apply(&conn, &dir, &op(vec![entry(0)], vec![deletion(0)])).unwrap();
        assert_eq!(rows(&conn, 0), 1);
        record_tombstone(&conn, 0, "text");
        let count: i64 = conn.query_row("SELECT count(*) FROM sync_tombstones", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn a_deletion_removes_the_unpinned_entry() {
        let conn = db();
        let dir = TempDataDir::new();
        apply(&conn, &dir, &op(vec![entry(42)], vec![])).unwrap();

        apply(&conn, &dir, &op(vec![], vec![deletion(42)])).unwrap();

        assert_eq!(rows(&conn, 42), 0);
    }

    #[test]
    fn a_deletion_spares_the_pinned_entry() {
        // The delete statement carries `is_pinned = 0` on purpose: a pinned entry
        // survives even when a peer says it was deleted.
        let conn = db();
        let dir = TempDataDir::new();
        let mut pinned = entry(42);
        pinned.is_pinned = true;
        apply(&conn, &dir, &op(vec![pinned], vec![])).unwrap();

        apply(&conn, &dir, &op(vec![], vec![deletion(42)])).unwrap();

        assert_eq!(rows(&conn, 42), 1, "a tombstone must not remove a pinned entry");
    }

    #[test]
    fn failed_protection_skips_a_legacy_sensitive_entry_without_blocking_the_op() {
        let conn = db();
        let dir = TempDataDir::new();
        let mut sensitive = entry(42);
        sensitive.is_sensitive = true;
        sensitive.html_content = Some("legacy-html".into());
        let batch = op(vec![sensitive, entry(43)], vec![]);
        crate::infrastructure::encryption::FAIL_VALUE.set(Some("legacy-html"));
        let result = apply_and_ack(&conn, dir.path(), &batch, &HashMap::new(), "peer", 7);
        crate::infrastructure::encryption::FAIL_VALUE.set(None);
        result.unwrap();
        // Nothing that could not be protected is stored, in plaintext or otherwise.
        assert_eq!(rows(&conn, 42), 0);
        // The rest of the op lands and its ack sticks, so later ops are not blocked.
        assert_eq!(rows(&conn, 43), 1);
        let acked: i64 = conn
            .query_row(
                "SELECT count(*) FROM sync_applied_ops WHERE device_id = 'peer' AND seq = 7",
                [], |r| r.get(0),
            )
            .unwrap();
        assert_eq!(acked, 1);
    }

    #[test]
    fn a_sensitive_entry_arrives_encrypted_in_all_four_fields() {
        let conn = db();
        let dir = TempDataDir::new();
        let mut sensitive = entry(42);
        sensitive.is_sensitive = true;
        sensitive.preview = "secret-preview".into();
        sensitive.rich_content = "secret-rich".into();
        sensitive.html_content = Some("secret-html".into());

        apply(&conn, &dir, &op(vec![sensitive], vec![])).unwrap();

        let (content, preview, rich, html): (String, String, String, Option<String>) = conn
            .query_row(
                "SELECT content, preview, rich_content, html_content \
                 FROM clipboard_history WHERE content_hash = 42",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();

        #[cfg(target_os = "windows")]
        {
            // DPAPI is the only real backend; the other target's `encrypt_value`
            // is a passthrough, so there is nothing to assert there.
            for (name, value) in [
                ("content", &content),
                ("preview", &preview),
                ("rich_content", &rich),
            ] {
                assert!(
                    value.starts_with("dpapi:"),
                    "{name} must be encrypted, got {value:?}"
                );
            }
            let html = html.expect("html_content was present");
            assert!(
                html.starts_with("dpapi:"),
                "html_content must be encrypted, got {html:?}"
            );
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (content, preview, rich, html);
    }

    #[test]
    fn an_image_without_its_blob_is_skipped() {
        let conn = db();
        let dir = TempDataDir::new();
        let mut image = entry(42);
        image.content_type = "image".into();
        image.blob_hash = Some("abc123".into());

        // Empty blob map: sync_images is off, or the download failed.
        apply(&conn, &dir, &op(vec![image], vec![])).unwrap();

        assert_eq!(
            rows(&conn, 42),
            0,
            "a half-materialised image entry must not be inserted"
        );
    }

    #[test]
    fn an_image_with_its_blob_is_written_to_attachments() {
        let conn = db();
        let dir = TempDataDir::new();
        let mut image = entry(42);
        image.content_type = "image".into();
        image.blob_hash = Some("abc123".into());
        let mut blobs = HashMap::new();
        blobs.insert("abc123".to_string(), vec![1u8, 2, 3]);

        apply_op_to_db(&conn, dir.path(), &op(vec![image], vec![]), &blobs).unwrap();

        let content: String = conn
            .query_row(
                "SELECT content FROM clipboard_history WHERE content_hash = 42",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(content, "attachments/sync_abc123.png");
        let on_disk = std::fs::read(dir.path().join("attachments").join("sync_abc123.png"))
            .expect("the blob must be written to attachments/");
        assert_eq!(on_disk, vec![1u8, 2, 3], "the exact blob bytes must land on disk");
    }
}
