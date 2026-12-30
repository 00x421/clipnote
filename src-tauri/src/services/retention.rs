// SPDX-License-Identifier: GPL-3.0-or-later
//! Background retention.
//!
//! `retention_days` used to be applied only when the frontend happened to call
//! `cleanup_expired` on its first paint, so an app left running for weeks never
//! expired anything and the attachments directory was swept just as rarely.

use log::{info, warn};
use std::time::Duration;
use tauri::{AppHandle, Manager};

use crate::AppState;

/// Retention is measured in days, so half-hourly is far more than enough and
/// keeps the cost invisible.
const TICK: Duration = Duration::from_secs(30 * 60);

/// Evictions per `trim_to_max` call while draining a backlog.
const TRIM_BATCH: usize = 2_000;
/// Upper bound on batches per tick, so one tick can never monopolise the DB.
const TRIM_BATCHES_PER_TICK: usize = 10;

pub fn start_retention_loop(app: AppHandle) {
    std::thread::spawn(move || {
        // Sweep once shortly after startup so orphans left by older builds (and
        // by a restore that never finished) are cleaned without waiting 30 min.
        {
            let state = app.state::<AppState>();
            if let Err(e) = state.clipboard_repo.purge_trash(&[]) {
                warn!("Trash expiry failed: {e}");
            }
            match state.clipboard_repo.sweep_orphan_attachments() {
                Ok(0) => {}
                Ok(removed) => info!("Removed {} orphaned attachment files", removed),
                Err(e) => warn!("Attachment sweep failed: {}", e),
            }
        }

        loop {
            std::thread::sleep(TICK);
            run_once(&app);
        }
    });
}

fn run_once(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Err(e) = state.clipboard_repo.purge_trash(&[]) {
        warn!("Trash expiry failed: {e}");
    }

    // ── Capacity ──
    let max_history = setting(&state, "max_history")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if max_history > 0 {
        let over_cap = state
            .clipboard_repo
            .count_entries()
            .map(|count| count > max_history as i64)
            .unwrap_or(false);

        if over_cap {
            // One snapshot before a bulk eviction, so a mistaken setting is
            // recoverable — `cleanup_expired` takes one for the same reason.
            // Trim only after that snapshot was actually written: it is refused
            // while a restore owns the database, and evicting afterwards would
            // hit the restored rows with no snapshot of them.
            match state.clipboard_repo.snapshot_before_cleanup() {
                Ok(()) => {
                    for _ in 0..TRIM_BATCHES_PER_TICK {
                        match state.clipboard_repo.trim_to_max(max_history, TRIM_BATCH) {
                            Ok(0) => break,
                            Ok(removed) => info!("Evicted {} entries beyond max_history={}", removed, max_history),
                            Err(e) => {
                                warn!("Trim failed: {}", e);
                                break;
                            }
                        }
                    }
                }
                Err(e) => warn!("Pre-trim snapshot failed, skipping trim: {}", e),
            }
        }
    }

    // ── Retention ──
    let retention_days = setting(&state, "retention_days")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    // `cleanup_expired` snapshots the database with VACUUM INTO first, so only
    // pay for it when something is actually due.
    match state.clipboard_repo.count_expired(retention_days) {
        Ok(0) => {}
        Ok(_) => match state.clipboard_repo.cleanup_expired(retention_days) {
            Ok(removed) => info!("Retention cleanup removed {} entries", removed),
            Err(e) => warn!("Retention cleanup failed: {}", e),
        },
        Err(e) => warn!("Retention check failed: {}", e),
    }

    match state.clipboard_repo.sweep_orphan_attachments() {
        Ok(0) => {}
        Ok(removed) => info!("Removed {} orphaned attachment files", removed),
        Err(e) => warn!("Attachment sweep failed: {}", e),
    }
}

fn setting(state: &tauri::State<AppState>, key: &str) -> Option<String> {
    state.settings_repo.get(key).ok().flatten()
}
