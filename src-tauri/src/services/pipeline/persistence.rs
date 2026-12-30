// SPDX-License-Identifier: GPL-3.0-or-later
use log::error;
use tauri::{Manager, AppHandle, Emitter};

use crate::AppState;
use crate::domain::models::AddClipboardRequest;
use super::validation::ValidatedContent;

/// Result of a successful persistence operation.
pub struct PersistedContent {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
    pub rich_content: Option<String>,
    pub html_content: Option<String>,
    pub is_sensitive: bool,
    #[allow(dead_code)]
    pub content_hash: i64,
}

/// Persist the validated content to the database.
pub fn persist(app: &AppHandle, validated: &ValidatedContent) -> Option<PersistedContent> {
    let state = app.state::<AppState>();

    let request = AddClipboardRequest {
        content: validated.content.clone(),
        content_type: validated.content_type.clone(),
        source_app: validated.source_app.clone(),
        preview: validated.preview.clone(),
        rich_content: validated.rich_content.clone(),
        is_sensitive: Some(validated.is_sensitive),
        html_content: validated.html_content.clone(),
        content_hash: Some(validated.content_hash),
    };

    match state.clipboard_repo.add_clipboard(&request) {
        Ok(id) => {

            // Enforce the configured cap. `max_history` was stored and validated
            // but never applied, so the table grew without bound; eviction goes
            // through `delete_clipboard` so tags, files and sync tombstones all
            // stay consistent.
            let max_history = state
                .settings_repo
                .get("max_history")
                .ok()
                .flatten()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            // Bounded so a large backlog (an existing user upgrading to a real
            // cap) never stalls the clipboard worker: the retention thread
            // drains the rest in bigger batches.
            if let Ok(removed) = state.clipboard_repo.trim_to_max(max_history, 100) {
                if removed > 0 {
                    log::info!("Evicted {} entries beyond max_history={}", removed, max_history);
                }
            }
            // Background fetch link metadata for URL entries
            if !validated.is_sensitive && validated.content_type == "url" && !validated.content.is_empty() {
                let db = state.db.clone();
                let url = validated.content.clone();
                let entry_id = id;
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(metadata) =
                        crate::commands::url_preview::fetch_and_store_metadata(entry_id, url, db).await
                    {
                        let _ = app_handle.emit("link-metadata-updated", metadata);
                    }
                });
            }

            Some(PersistedContent {
                id,
                content: validated.content.clone(),
                content_type: validated.content_type.clone(),
                source_app: validated.source_app.clone(),
                preview: validated.preview.clone(),
                rich_content: validated.rich_content.clone(),
                html_content: validated.html_content.clone(),
                is_sensitive: validated.is_sensitive,
                content_hash: validated.content_hash,
            })
        }
        Err(e) => {
            if e == crate::infrastructure::encryption::PROTECTION_ERROR {
                let _ = app.emit("clipboard-protection-failed", ());
            }
            error!("Failed to persist clipboard entry: {}", e);
            None
        }
    }
}
