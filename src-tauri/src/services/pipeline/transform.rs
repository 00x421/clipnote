use log::error;

use crate::domain::models::calc_hash;
use crate::services::sensitive_detector;
use super::{RawClipboardContent, TransformedContent};

pub fn transform(raw: RawClipboardContent) -> Option<TransformedContent> {
    match raw {
        RawClipboardContent::Text(content) => transform_text(&content),
        RawClipboardContent::Image { rgba, width, height } => transform_image(&rgba, width, height),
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
        sensitive_detector::detect_sensitive_with_custom(content, &patterns)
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

fn transform_image(rgba: &[u8], width: usize, height: usize) -> Option<TransformedContent> {
    match super::image::save_clipboard_image(rgba, width, height) {
        Ok((path, _w, _h)) => {
            let source_app = super::image::get_source_app();
            let filename = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png")
                .to_string();

            let content_hash = super::image::calc_visual_hash_from_rgba(width, height, rgba) as i64;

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
