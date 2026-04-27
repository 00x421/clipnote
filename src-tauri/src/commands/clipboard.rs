use crate::AppState;
use crate::repository::clipboard_repo::{ClipboardEntry, ClipboardDetail, AddClipboardRequest};

#[tauri::command]
pub fn get_history(
    state: tauri::State<AppState>,
    limit: i32,
    offset: i32,
    content_type: Option<String>,
    source_app: Option<String>,
    pinned_only: Option<bool>,
) -> Result<Vec<ClipboardEntry>, String> {
    state.clipboard_repo.get_history(
        limit,
        offset,
        content_type.as_deref(),
        source_app.as_deref(),
        pinned_only.unwrap_or(false),
    )
}

#[tauri::command]
pub fn add_clipboard(
    state: tauri::State<AppState>,
    request: AddClipboardRequest,
) -> Result<i64, String> {
    state.clipboard_repo.add_clipboard(&request)
}

#[tauri::command]
pub fn delete_clipboard(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    state.clipboard_repo.delete_clipboard(id)
}

#[tauri::command]
pub fn clear_history(state: tauri::State<AppState>) -> Result<(), String> {
    state.clipboard_repo.clear_history()
}

#[tauri::command]
pub fn toggle_pin(state: tauri::State<AppState>, id: i64, pinned: bool) -> Result<(), String> {
    state.clipboard_repo.toggle_pin(id, pinned)
}

#[tauri::command]
pub fn search_history(
    state: tauri::State<AppState>,
    query: String,
    limit: i32,
    content_type: Option<String>,
    source_app: Option<String>,
) -> Result<Vec<ClipboardEntry>, String> {
    state.clipboard_repo.search_history(&query, limit, content_type.as_deref(), source_app.as_deref())
}

#[tauri::command]
pub fn update_tags(
    state: tauri::State<AppState>,
    id: i64,
    tags: Vec<String>,
) -> Result<(), String> {
    state.clipboard_repo.update_tags(id, tags)
}

#[tauri::command]
pub fn get_clipboard_detail(
    state: tauri::State<AppState>,
    id: i64,
) -> Result<ClipboardDetail, String> {
    state.clipboard_repo.get_clipboard_detail(id)
}

#[tauri::command]
pub fn cleanup_expired(state: tauri::State<AppState>, retention_days: i64) -> Result<u64, String> {
    state.clipboard_repo.cleanup_expired(retention_days)
}
