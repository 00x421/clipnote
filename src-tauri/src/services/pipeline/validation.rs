// SPDX-License-Identifier: GPL-3.0-or-later
use super::{is_echo, TransformedContent};

/// A validated clipboard entry ready for persistence.
pub struct ValidatedContent {
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
    pub rich_content: Option<String>,
    pub html_content: Option<String>,
    pub is_sensitive: bool,
    pub content_hash: i64,
}

/// Validate the transformed content: check echo prevention and source-app blacklist.
/// Deduplication is handled at the persistence stage (DB-level).
/// Returns None if the entry should be skipped.
pub fn validate(transformed: &TransformedContent) -> Option<ValidatedContent> {
    // Echo prevention: skip if we just wrote this content ourselves
    if is_echo(transformed.content_hash) {
        return None;
    }

    // Source-app blacklist: skip captures from apps the user excluded
    // (e.g. password managers). Match is case-insensitive against exe name.
    if !transformed.source_app.is_empty() {
        let excluded = crate::global_state::get_excluded_apps();
        if excluded
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&transformed.source_app))
        {
            return None;
        }
    }

    Some(ValidatedContent {
        content: transformed.content.clone(),
        content_type: transformed.content_type.clone(),
        source_app: transformed.source_app.clone(),
        preview: transformed.preview.clone(),
        rich_content: transformed.rich_content.clone(),
        html_content: transformed.html_content.clone(),
        is_sensitive: transformed.is_sensitive,
        content_hash: transformed.content_hash,
    })
}
