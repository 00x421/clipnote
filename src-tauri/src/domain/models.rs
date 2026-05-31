use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

// ── Domain constants ──────────────────────────────────────

pub const SENSITIVE_TAGS: &[&str] = &["sensitive", "密码", "password"];

pub fn has_sensitive_tag(tags: &[String]) -> bool {
    tags.iter()
        .any(|t| SENSITIVE_TAGS.iter().any(|s| s.eq_ignore_ascii_case(t)))
}

// ── Domain models ─────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClipboardEntry {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub timestamp: i64,
    pub preview: String,
    pub content_hash: i64,
    #[serde(default)]
    pub tags: Vec<String>,
    pub is_pinned: bool,
    pub use_count: i32,
    #[serde(default)]
    pub is_external: bool,
    #[serde(default)]
    pub rich_content: String,
    #[serde(default)]
    pub is_sensitive: bool,
    #[serde(default)]
    pub html_content: Option<String>,
    #[serde(default)]
    pub link_title: String,
    #[serde(default)]
    pub favicon_url: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClipboardDetail {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub timestamp: i64,
    pub preview: String,
    pub content_hash: i64,
    #[serde(default)]
    pub tags: Vec<String>,
    pub is_pinned: bool,
    pub use_count: i32,
    #[serde(default)]
    pub is_external: bool,
    #[serde(default)]
    pub rich_content: String,
    #[serde(default)]
    pub is_sensitive: bool,
    #[serde(default)]
    pub html_content: Option<String>,
    #[serde(default)]
    pub link_title: String,
    #[serde(default)]
    pub favicon_url: String,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct AddClipboardRequest {
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
    pub rich_content: Option<String>,
    pub is_sensitive: Option<bool>,
    pub html_content: Option<String>,
}

// ── Domain utility functions ──────────────────────────────

pub fn calc_hash(content: &str) -> i64 {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish() as i64
}

pub fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn is_image_content(content: &str) -> bool {
    content.contains("attachments\\img_")
        || content.contains("attachments/img_")
        || content.starts_with("data:image/")
}

const CONTENT_TRUNCATE_LEN: usize = 2000;
const TRUNCATE_SUFFIX: &str = "\n\n... [Truncated for speed]";

pub fn truncate_content(content: &str, content_type: &str) -> String {
    if content_type == "image" || content.len() <= CONTENT_TRUNCATE_LEN {
        return content.to_string();
    }
    let truncated: String = content.chars().take(CONTENT_TRUNCATE_LEN).collect();
    format!("{}{}", truncated, TRUNCATE_SUFFIX)
}

/// Remove entries whose referenced image file no longer exists on disk.
/// Deletes stale DB records as a side-effect (best-effort; errors logged, not propagated).
///
/// Pagination note: this may cause a single page to return fewer items than requested,
/// but stale records are cleaned on first read, so subsequent pages are unaffected.
pub fn filter_missing_images(
    db: &Arc<Mutex<rusqlite::Connection>>,
    entries: Vec<ClipboardEntry>,
) -> Vec<ClipboardEntry> {
    entries
        .into_iter()
        .filter(|e| {
            if e.content_type != "image" {
                return true;
            }
            // data: URIs and encrypted content are not file paths — keep them
            if e.content.starts_with("data:") || e.content.starts_with("dpapi:") {
                return true;
            }
            let path = std::path::Path::new(&e.content);
            if path.is_absolute() && path.exists() {
                return true;
            }
            // File is gone — clean up the stale DB record
            log::warn!("Removing stale image entry id={}: file not found", e.id);
            if let Ok(conn) = db.lock() {
                let _ = conn.execute(
                    "DELETE FROM entry_tags WHERE entry_id = ?",
                    rusqlite::params![e.id],
                );
                let _ = conn.execute(
                    "DELETE FROM clipboard_history WHERE id = ?",
                    rusqlite::params![e.id],
                );
            }
            false
        })
        .collect()
}
