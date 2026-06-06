use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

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
    content.contains("attachments\\screenshot_")
        || content.contains("attachments/screenshot_")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calc_hash_deterministic() {
        let h1 = calc_hash("hello world");
        let h2 = calc_hash("hello world");
        assert_eq!(h1, h2);
    }

    #[test]
    fn calc_hash_different_inputs() {
        let h1 = calc_hash("hello");
        let h2 = calc_hash("world");
        assert_ne!(h1, h2);
    }

    #[test]
    fn is_image_content_paths() {
        assert!(is_image_content("C:\\appdata\\attachments\\screenshot_123.png"));
        assert!(is_image_content("/home/user/attachments/screenshot_456.png"));
        assert!(is_image_content("data:image/png;base64,abc"));
        assert!(!is_image_content("plain text content"));
    }

    #[test]
    fn truncate_content_short() {
        let result = truncate_content("short text", "text");
        assert_eq!(result, "short text");
    }

    #[test]
    fn truncate_content_image_never_truncated() {
        let long = "x".repeat(5000);
        let result = truncate_content(&long, "image");
        assert_eq!(result.len(), 5000);
    }

    #[test]
    fn truncate_content_long_text() {
        let long = "a".repeat(3000);
        let result = truncate_content(&long, "text");
        assert!(result.len() < long.len());
        assert!(result.ends_with(TRUNCATE_SUFFIX));
    }

    #[test]
    fn has_sensitive_tag_works() {
        assert!(has_sensitive_tag(&["sensitive".to_string()]));
        assert!(has_sensitive_tag(&["password".to_string()]));
        assert!(has_sensitive_tag(&["密码".to_string()]));
        assert!(!has_sensitive_tag(&["work".to_string()]));
        assert!(!has_sensitive_tag(&[]));
    }
}
