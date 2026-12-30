// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AppState;
use crate::services::pipeline;
use std::collections::VecDeque;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

pub struct PasteQueueState {
    pub items: VecDeque<i64>,
    pub last_action_was_paste: bool,
}

impl Default for PasteQueueState {
    fn default() -> Self {
        Self {
            items: VecDeque::new(),
            last_action_was_paste: false,
        }
    }
}

pub struct PasteQueue(pub Mutex<PasteQueueState>);

#[tauri::command]
pub fn get_paste_queue(state: State<'_, PasteQueue>) -> Vec<i64> {
    state
        .inner()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .items
        .iter()
        .copied()
        .collect()
}

#[tauri::command]
pub fn set_paste_queue(
    app_handle: tauri::AppHandle,
    state: State<'_, PasteQueue>,
    item_ids: Vec<i64>,
) -> Result<(), String> {
    if item_ids.is_empty() {
        let mut queue = state.inner().0.lock().unwrap_or_else(|e| e.into_inner());
        queue.items.clear();
        queue.last_action_was_paste = false;
        return Ok(());
    }

    let mut queue = state.inner().0.lock().unwrap_or_else(|e| e.into_inner());
    queue.items.clear();
    for id in item_ids {
        queue.items.push_back(id);
    }
    queue.last_action_was_paste = false;
    drop(queue);

    let _ = app_handle.emit("queue-ready", ());
    Ok(())
}

#[tauri::command]
pub async fn paste_next_step(app_handle: tauri::AppHandle) {
    let paste_state = app_handle.state::<PasteQueue>();
    let db_state = app_handle.state::<AppState>();

    let id_opt = {
        let mut queue = paste_state.inner().0.lock().unwrap_or_else(|e| e.into_inner());
        queue.items.pop_front()
    };

    if let Some(id) = id_opt {
        let entry_opt = db_state
            .clipboard_repo
            .get_entry_content_and_type(id)
            .unwrap_or(None);

        if let Some((content, content_type)) = entry_opt {
            // For files: hash the canonical (trimmed/filtered/re-joined) form so it
            // matches what transform_files hashed on ingestion. Raw stored content
            // may have whitespace/empties that the write path strips.
            let paths: Vec<String> = if content_type == "files" {
                content
                    .lines()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            } else {
                Vec::new()
            };

            let echo_hash = if content_type == "files" {
                pipeline::echo_hash_files(&paths)
            } else {
                pipeline::echo_hash_text(&content)
            };
            pipeline::mark_written_hash(echo_hash);

            // Write to clipboard: CF_HDROP for multi-file, text otherwise
            if content_type == "files" {
                let _ = crate::commands::system::write_files_to_clipboard(&paths);
            } else if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(&content);
            }

            // Restore foreground window and simulate Ctrl+V
            #[cfg(target_os = "windows")]
            {
                crate::commands::quick_panel::restore_foreground();
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                crate::commands::quick_panel::do_paste();
            }

            let _ = app_handle.emit("queue-item-pasted", id);
        }

        let is_empty = {
            let queue = paste_state.inner().0.lock().unwrap_or_else(|e| e.into_inner());
            queue.items.is_empty()
        };
        if is_empty {
            let _ = app_handle.emit("queue-finished", ());
        }
    } else {
        let _ = app_handle.emit("queue-finished", ());
    }
}
