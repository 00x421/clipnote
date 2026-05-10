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

/// Validate the transformed content: check echo prevention.
/// Deduplication is handled at the persistence stage (DB-level).
/// Returns None if the entry should be skipped.
pub fn validate(transformed: &TransformedContent) -> Option<ValidatedContent> {
    // Echo prevention: skip if we just wrote this content ourselves
    if is_echo(transformed.content_hash) {
        return None;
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
