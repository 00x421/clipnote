use crate::AppState;
use crate::domain::models::ClipboardEntry;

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

#[tauri::command]
pub fn cleanup_expired(
    state: tauri::State<AppState>,
    retention_days: i64,
) -> Result<u64, String> {
    state.clipboard_repo.cleanup_expired(retention_days)
}

#[tauri::command]
pub fn ocr_extract_text(state: tauri::State<AppState>, id: i64) -> Result<String, String> {
    let entry = {
        let db = state.db.lock().map_err(|e| format!("数据库锁失败: {}", e))?;
        let mut stmt = db
            .prepare("SELECT content FROM clipboard_history WHERE id = ?1")
            .map_err(|e| format!("查询失败: {}", e))?;
        let row = stmt
            .query_row(rusqlite::params![id], |r| r.get::<_, String>(0))
            .map_err(|e| format!("记录不存在: {}", e))?;
        row
    };

    let text = crate::services::ocr::extract_text(&entry)?;

    match text {
        Some(t) => {
            let db = state.db.lock().map_err(|e| format!("数据库锁失败: {}", e))?;
            db.execute(
                "UPDATE clipboard_history SET rich_content = ?1 WHERE id = ?2",
                rusqlite::params![t, id],
            )
            .map_err(|e| format!("更新失败: {}", e))?;
            Ok(t)
        }
        None => Ok(String::new()),
    }
}
