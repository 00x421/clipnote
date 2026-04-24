use crate::AppState;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClipboardEntry {
    pub id: i64,
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub timestamp: i64,
    pub preview: String,
    pub content_hash: i64,
    pub tags: Vec<String>,
    pub is_pinned: bool,
    pub use_count: i32,
}

#[derive(Debug, Deserialize)]
pub struct AddClipboardRequest {
    pub content: String,
    pub content_type: String,
    pub source_app: String,
    pub preview: String,
}

fn calc_hash(content: &str) -> i64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish() as i64
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[tauri::command]
pub fn get_history(
    state: tauri::State<AppState>,
    limit: i32,
    offset: i32,
    content_type: Option<String>,
) -> Result<Vec<ClipboardEntry>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    let query = if let Some(ref ct) = content_type {
        format!(
            "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count
             FROM clipboard_history
             WHERE content_type = '{}'
             ORDER BY is_pinned DESC, timestamp DESC
             LIMIT {} OFFSET {}",
            ct, limit, offset
        )
    } else {
        format!(
            "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count
             FROM clipboard_history
             ORDER BY is_pinned DESC, timestamp DESC
             LIMIT {} OFFSET {}",
            limit, offset
        )
    };

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;

    let entries = stmt
        .query_map([], |row| {
            let tags_str: String = row.get(7)?;
            let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
            Ok(ClipboardEntry {
                id: row.get(0)?,
                content: row.get(1)?,
                content_type: row.get(2)?,
                source_app: row.get(3)?,
                timestamp: row.get(4)?,
                preview: row.get(5)?,
                content_hash: row.get(6)?,
                tags,
                is_pinned: row.get::<_, i32>(8)? == 1,
                use_count: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(entries)
}

#[tauri::command]
pub fn add_clipboard(
    state: tauri::State<AppState>,
    request: AddClipboardRequest,
) -> Result<i64, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    // 检查是否去重
    let hash = calc_hash(&request.content);
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM clipboard_history WHERE content_hash = ?",
            [hash],
            |row| row.get(0),
        )
        .ok();

    if let Some(id) = existing {
        // 更新时间戳
        conn.execute(
            "UPDATE clipboard_history SET timestamp = ? WHERE id = ?",
            [now_timestamp(), id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(id);
    }

    // 插入新记录
    conn.execute(
        "INSERT INTO clipboard_history (content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', 0, 1)",
        [
            &request.content,
            &request.content_type,
            &request.source_app,
            &now_timestamp().to_string(),
            &request.preview,
            &hash.to_string(),
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn delete_clipboard(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM clipboard_history WHERE id = ?", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn clear_history(state: tauri::State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    // 只删除未置顶的记录
    conn.execute("DELETE FROM clipboard_history WHERE is_pinned = 0", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn toggle_pin(state: tauri::State<AppState>, id: i64, pinned: bool) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE clipboard_history SET is_pinned = ? WHERE id = ?",
        [if pinned { 1 } else { 0 }, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn search_history(
    state: tauri::State<AppState>,
    query: String,
    limit: i32,
) -> Result<Vec<ClipboardEntry>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    let search_pattern = format!("%{}%", query);
    let mut stmt = conn
        .prepare(
            "SELECT id, content, content_type, source_app, timestamp, preview, content_hash, tags, is_pinned, use_count
             FROM clipboard_history
             WHERE content LIKE ?1 OR preview LIKE ?1
             ORDER BY timestamp DESC
             LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;

    let entries = stmt
        .query_map([&search_pattern, &limit.to_string()], |row| {
            let tags_str: String = row.get(7)?;
            let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
            Ok(ClipboardEntry {
                id: row.get(0)?,
                content: row.get(1)?,
                content_type: row.get(2)?,
                source_app: row.get(3)?,
                timestamp: row.get(4)?,
                preview: row.get(5)?,
                content_hash: row.get(6)?,
                tags,
                is_pinned: row.get::<_, i32>(8)? == 1,
                use_count: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(entries)
}

#[tauri::command]
pub fn update_tags(
    state: tauri::State<AppState>,
    id: i64,
    tags: Vec<String>,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let tags_json = serde_json::to_string(&tags).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE clipboard_history SET tags = ? WHERE id = ?",
        rusqlite::params![tags_json, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}