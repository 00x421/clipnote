// SPDX-License-Identifier: GPL-3.0-or-later
use log::error;
use tauri::{AppHandle, Emitter};

use super::persistence::PersistedContent;

/// Distribute the persisted entry: emit event to frontend.
pub fn distribute(app: &AppHandle, persisted: &PersistedContent) {
    let payload = serde_json::json!({
        "id": persisted.id,
        "content": persisted.content,
        "content_type": persisted.content_type,
        "source_app": persisted.source_app,
        "preview": persisted.preview,
        "rich_content": persisted.rich_content,
        "html_content": persisted.html_content,
        "is_sensitive": persisted.is_sensitive,
    });

    if let Err(e) = app.emit("clipboard-change", payload) {
        error!("Failed to emit clipboard event: {}", e);
    }
}
