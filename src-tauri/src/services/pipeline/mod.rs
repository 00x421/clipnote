// SPDX-License-Identifier: GPL-3.0-or-later
pub mod discovery;
pub mod transform;
pub mod validation;
pub mod persistence;
pub mod distribution;
pub mod content_detect;
pub mod html;
pub mod image;

use log::{info, error};
use tauri::AppHandle;

/// Echo prevention: remembers what ClipNote itself last wrote to the clipboard so
/// the validation stage can skip re-capturing our own write.
///
/// Bounded by a hash *and* a time window. A bare hash kept forever (the previous
/// implementation) also swallowed a genuine copy of the same content made later
/// in another app, until our next write happened to replace it.
struct LastWrite {
    hash: i64,
    at: std::time::Instant,
}

/// How long after our own write a matching clipboard event still counts as an echo.
const ECHO_WINDOW: std::time::Duration = std::time::Duration::from_millis(1500);

static LAST_WRITE: std::sync::Mutex<Option<LastWrite>> = std::sync::Mutex::new(None);

/// Record a hash that we wrote (call before writing to clipboard).
pub fn mark_written_hash(hash: i64) {
    if let Ok(mut slot) = LAST_WRITE.lock() {
        *slot = Some(LastWrite {
            hash,
            at: std::time::Instant::now(),
        });
    }
}

/// Test-only entry point so the window boundary can be asserted deterministically
/// instead of racing the wall clock.
#[cfg(test)]
fn mark_written_hash_at(hash: i64, at: std::time::Instant) {
    if let Ok(mut slot) = LAST_WRITE.lock() {
        *slot = Some(LastWrite { hash, at });
    }
}

/// Check whether this hash is the echo of our own recent write.
pub fn is_echo(hash: i64) -> bool {
    is_echo_at(hash, std::time::Instant::now())
}

fn is_echo_at(hash: i64, now: std::time::Instant) -> bool {
    match LAST_WRITE.lock() {
        Ok(slot) => slot.as_ref().map_or(false, |last| {
            last.hash == hash && now.duration_since(last.at) <= ECHO_WINDOW
        }),
        Err(_) => false,
    }
}

/// Echo hash for text payloads.
///
/// `discovery` trims before `transform` hashes, so a writer that hashed the raw
/// string never matched its own echo whenever the content had leading or
/// trailing whitespace: the guard failed *and* the entry got stored again.
pub fn echo_hash_text(content: &str) -> i64 {
    crate::domain::models::calc_hash(content.trim())
}

/// Echo hash for file lists: the canonical form `transform_files` re-hashes after
/// discovery reads the paths back from CF_HDROP.
pub fn echo_hash_files(paths: &[String]) -> i64 {
    crate::domain::models::calc_hash(&paths.join("\n"))
}

/// Raw clipboard content discovered from the OS.
pub enum RawClipboardContent {
    Text(String),
    Image { rgba: Vec<u8>, width: usize, height: usize },
    Files(Vec<String>),
    #[allow(dead_code)]
    Empty,
}

/// Content after transformation (type detected, source identified, HTML cleaned).
pub struct TransformedContent {
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
    pub rich_content: Option<String>,
    pub html_content: Option<String>,
    pub is_sensitive: bool,
    pub content_hash: i64,
    // For image entries, the saved file path
    #[allow(dead_code)]
    pub image_path: Option<String>,
}

/// Main pipeline entry point. Called by clipboard_listener when OS clipboard changes.
pub fn process_clipboard_change(app: &AppHandle) {
    // Stage 1: Discovery — extract raw content from clipboard
    let raw = match discovery::discover() {
        Some(r) => r,
        None => return,
    };

    // Stage 2: Transform — detect type, identify source, clean HTML
    let transformed = match transform::transform(raw) {
        Some(t) => t,
        None => return,
    };

    // Stage 3: Validation — deduplicate, echo prevention
    let validated = match validation::validate(&transformed) {
        Some(v) => v,
        None => {
            info!("Clipboard entry skipped (duplicate or echo)");
            return;
        }
    };

    // Stage 4: Persistence — save to database
    let persisted = match persistence::persist(app, &validated) {
        Some(p) => p,
        None => {
            error!("Failed to persist clipboard entry");
            return;
        }
    };

    // Stage 5: Distribution — notify frontend
    distribution::distribute(app, &persisted);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::calc_hash;
    use std::time::{Duration, Instant};

    #[test]
    fn echo_hash_text_ignores_surrounding_whitespace() {
        assert_eq!(echo_hash_text("  hello \n"), calc_hash("hello"));
        assert_eq!(echo_hash_text("hello"), calc_hash("hello"));
    }

    #[test]
    fn echo_hash_files_matches_transform_files() {
        let paths = vec!["C:\\a.txt".to_string(), "C:\\b.txt".to_string()];
        assert_eq!(echo_hash_files(&paths), calc_hash("C:\\a.txt\nC:\\b.txt"));
    }

    /// Both parts matter: the window is what stops a later genuine copy of the
    /// same content from being swallowed.
    #[test]
    fn echo_requires_matching_hash_within_the_window() {
        let t0 = Instant::now();
        mark_written_hash_at(4242, t0);

        assert!(is_echo_at(4242, t0));
        assert!(is_echo_at(4242, t0 + ECHO_WINDOW));
        assert!(!is_echo_at(4242, t0 + ECHO_WINDOW + Duration::from_millis(1)));
        assert!(!is_echo_at(4243, t0));

        mark_written_hash_at(7, t0);
        assert!(!is_echo_at(4242, t0), "only the latest write counts");
        assert!(is_echo_at(7, t0));
    }
}
