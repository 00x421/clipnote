use crate::AppState;
use crate::domain::models::ClipboardEntry;

#[tauri::command]
pub async fn history_counts(state: tauri::State<'_, AppState>) -> Result<Vec<(String, String, i64, i64)>, String> {
    state.clipboard_repo.history_counts()
}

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
    state
        .clipboard_repo
        .search_history(&query, limit, content_type.as_deref(), source_app.as_deref())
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
pub fn increment_use_count(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    state.clipboard_repo.increment_use_count(id)
}

#[tauri::command]
pub fn get_clipboard_detail(
    state: tauri::State<AppState>,
    id: i64,
) -> Result<ClipboardEntry, String> {
    state.clipboard_repo.get_clipboard_detail(id)
}

#[tauri::command(async)]
pub fn cleanup_expired(
    state: tauri::State<AppState>,
    retention_days: i64,
) -> Result<u64, String> {
    state.clipboard_repo.cleanup_expired(retention_days)
}

#[tauri::command(async)]
pub fn ocr_extract_text(state: tauri::State<'_, AppState>, id: i64) -> Result<String, String> {
    // Read through the repository so flagged entries arrive decrypted; reading
    // the column directly would hand `dpapi:` ciphertext to the OCR engine.
    let entry = state
        .clipboard_repo
        .get_entry_content(id)?
        .ok_or_else(|| format!("记录不存在: {}", id))?;

    let text = crate::services::ocr::extract_text(&entry)?;

    match text {
        Some(t) => {
            // Repo helper keeps the encryption invariant for the derived field.
            state.clipboard_repo.set_rich_content(id, &t)?;
            Ok(t)
        }
        None => Ok(String::new()),
    }
}
