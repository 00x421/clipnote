// SPDX-License-Identifier: GPL-3.0-or-later
use log::error;

use crate::domain::models::calc_hash;
use crate::services::sensitive_detector;
use super::{RawClipboardContent, TransformedContent};

pub fn transform(raw: RawClipboardContent) -> Option<TransformedContent> {
    match raw {
        RawClipboardContent::Text(content) => transform_text(&content),
        RawClipboardContent::Image { rgba, width, height } => transform_image(rgba, width, height),
        RawClipboardContent::Files(paths) => transform_files(paths),
        RawClipboardContent::Empty => None,
    }
}

fn transform_text(content: &str) -> Option<TransformedContent> {
    let content_type = super::content_detect::detect_content_type(content);
    let preview = if content.chars().count() > 100 {
        let truncated: String = content.chars().take(100).collect();
        format!("{}...", truncated)
    } else {
        content.to_string()
    };

    let source_app = super::image::get_source_app();
    let rich_content = super::html::get_clipboard_html();
    let is_sensitive = {
        let patterns = crate::global_state::get_custom_sensitive_patterns();
        let cats = crate::global_state::get_privacy_categories();
        sensitive_detector::detect_sensitive(content, &cats, &patterns)
    };

    let final_type = if rich_content.is_some() && content_type == "text" {
        "rich_text".to_string()
    } else {
        content_type
    };

    let html_content = rich_content.as_ref().map(|html| super::html::clean_html_fragment(html));

    let content_hash = calc_hash(content);

    Some(TransformedContent {
        content: content.to_string(),
        content_type: final_type,
        source_app,
        preview,
        rich_content,
        html_content,
        is_sensitive,
        content_hash,
        image_path: None,
    })
}

fn transform_files(paths: Vec<String>) -> Option<TransformedContent> {
    if paths.is_empty() {
        return None;
    }
    let joined = paths.join("\n");
    let first_name = paths
        .first()
        .and_then(|p| std::path::Path::new(p).file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let preview = format!("{} 个文件 · {}", paths.len(), first_name);
    let source_app = super::image::get_source_app();
    let is_sensitive = {
        let patterns = crate::global_state::get_custom_sensitive_patterns();
        let cats = crate::global_state::get_privacy_categories();
        sensitive_detector::detect_sensitive(&joined, &cats, &patterns)
    };

    Some(TransformedContent {
        content: joined.clone(),
        content_type: "files".to_string(),
        source_app,
        preview,
        rich_content: None,
        html_content: None,
        is_sensitive,
        content_hash: calc_hash(&joined),
        image_path: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// End-to-end check: `is_sensitive` reflects whatever categories the user
    /// has enabled in global_state at the moment of transform.
    #[test]
    fn is_sensitive_respects_enabled_categories() {
        let email = "user@example.com";
        let ip = "192.168.1.1";

        // No categories enabled → nothing flagged.
        crate::global_state::set_privacy_categories("[]");
        crate::global_state::set_custom_sensitive_patterns("[]");
        let t = transform_text(email).unwrap();
        assert!(!t.is_sensitive, "email should not be sensitive when no categories enabled");

        // Only email enabled → email flagged, IP not.
        crate::global_state::set_privacy_categories(r#"["email"]"#);
        let t_email = transform_text(email).unwrap();
        let t_ip = transform_text(ip).unwrap();
        assert!(t_email.is_sensitive, "email flagged when email category enabled");
        assert!(!t_ip.is_sensitive, "IP not flagged when only email enabled");

        // Add ipv4 → both flagged.
        crate::global_state::set_privacy_categories(r#"["email","ipv4"]"#);
        let t_email = transform_text(email).unwrap();
        let t_ip = transform_text(ip).unwrap();
        assert!(t_email.is_sensitive);
        assert!(t_ip.is_sensitive);

        // Reset.
        crate::global_state::set_privacy_categories("[]");
    }

    #[test]
    fn transform_files_sets_type_and_preview() {
        let paths = vec!["C:\\dir\\a.txt".to_string(), "C:\\dir\\b.txt".to_string()];
        let t = transform_files(paths).unwrap();
        assert_eq!(t.content_type, "files");
        assert_eq!(t.content, "C:\\dir\\a.txt\nC:\\dir\\b.txt");
        assert_eq!(t.preview, "2 个文件 · a.txt");
        assert!(!t.is_sensitive);
        assert!(t.rich_content.is_none());
        assert!(t.html_content.is_none());
    }

    #[test]
    fn transform_files_hash_matches_joined_string() {
        // Echo-prevention requires transform_files and set_clipboard_files to
        // hash the exact same string. set_clipboard_files does calc_hash(&paths.join("\n")).
        let paths = vec!["C:\\x\\a.txt".to_string(), "C:\\x\\b.txt".to_string()];
        let t = transform_files(paths.clone()).unwrap();
        let expected = crate::domain::models::calc_hash(&paths.join("\n"));
        assert_eq!(t.content_hash, expected);
    }

    #[test]
    fn transform_files_empty_returns_none() {
        assert!(transform_files(vec![]).is_none());
    }
}

fn transform_image(rgba: Vec<u8>, width: usize, height: usize) -> Option<TransformedContent> {
    match super::image::save_clipboard_image(rgba, width, height) {
        Ok((path, visual_hash)) => {
            let source_app = super::image::get_source_app();
            let filename = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png")
                .to_string();

            // Reused downstream by add_clipboard for dedup; recomputing it
            // there would re-read and re-decode the PNG we just wrote.
            let content_hash = visual_hash as i64;

            Some(TransformedContent {
                content: path,
                content_type: "image".to_string(),
                source_app,
                preview: filename,
                rich_content: None,
                html_content: None,
                is_sensitive: false,
                content_hash,
                image_path: None,
            })
        }
        Err(e) => {
            error!("Failed to save clipboard image: {}", e);
            None
        }
    }
}

// Re-export for external consumers (clipboard_listener, clipboard_repo)
pub use super::image::{calc_visual_hash_from_bytes, calc_visual_hash_from_path, get_icons_dir};
