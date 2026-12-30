// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AppState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SnippetGroup {
    pub id: i64,
    pub name: String,
    pub sort_order: i32,
    pub created_at: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Snippet {
    pub id: i64,
    pub group_id: i64,
    pub content: String,
    pub title: String,
    pub sort_order: i32,
    pub created_at: i64,
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[tauri::command]
pub fn get_snippet_groups(state: tauri::State<AppState>) -> Result<Vec<SnippetGroup>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare("SELECT id, name, sort_order, created_at FROM snippet_groups ORDER BY sort_order, id")
        .map_err(|e| e.to_string())?;

    let groups = stmt
        .query_map([], |row| {
            Ok(SnippetGroup {
                id: row.get(0)?,
                name: row.get(1)?,
                sort_order: row.get(2)?,
                created_at: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(groups)
}

#[tauri::command]
pub fn create_snippet_group(state: tauri::State<AppState>, name: String) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("分组名称不能为空".to_string());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let now = now_timestamp();

    conn.execute(
        "INSERT INTO snippet_groups (name, sort_order, created_at) VALUES (?1, 0, ?2)",
        rusqlite::params![name, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn delete_snippet_group(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM snippet_groups WHERE id = ?", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn rename_snippet_group(state: tauri::State<AppState>, id: i64, name: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("UPDATE snippet_groups SET name = ?1 WHERE id = ?2", rusqlite::params![name, id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn reorder_snippet_groups(state: tauri::State<AppState>, ids: Vec<i64>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    for (i, id) in ids.iter().enumerate() {
        conn.execute(
            "UPDATE snippet_groups SET sort_order = ?1 WHERE id = ?2",
            rusqlite::params![i as i32, id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_snippets(
    state: tauri::State<AppState>,
    group_id: Option<i64>,
) -> Result<Vec<Snippet>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    let query = if let Some(_gid) = group_id {
        "SELECT id, group_id, content, title, sort_order, created_at FROM snippets WHERE group_id = ?1 ORDER BY sort_order, id".to_string()
    } else {
        "SELECT id, group_id, content, title, sort_order, created_at FROM snippets ORDER BY sort_order, id".to_string()
    };

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;

    let snippets = if group_id.is_some() {
        stmt.query_map(rusqlite::params![group_id], |row| {
            Ok(Snippet {
                id: row.get(0)?,
                group_id: row.get(1)?,
                content: row.get(2)?,
                title: row.get(3)?,
                sort_order: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse snippet row: {:?}", r); } r.ok() })
        .collect()
    } else {
        stmt.query_map([], |row| {
            Ok(Snippet {
                id: row.get(0)?,
                group_id: row.get(1)?,
                content: row.get(2)?,
                title: row.get(3)?,
                sort_order: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect()
    };

    Ok(snippets)
}

#[tauri::command]
pub fn create_snippet(
    state: tauri::State<AppState>,
    group_id: i64,
    content: String,
    title: String,
) -> Result<i64, String> {
    let content = content.trim();
    if content.is_empty() {
        return Err("短语内容不能为空".to_string());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let now = now_timestamp();

    conn.execute(
        "INSERT INTO snippets (group_id, content, title, sort_order, created_at) VALUES (?1, ?2, ?3, 0, ?4)",
        rusqlite::params![group_id, content, title, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn update_snippet(
    state: tauri::State<AppState>,
    id: i64,
    content: String,
    title: String,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE snippets SET content = ?1, title = ?2 WHERE id = ?3",
        rusqlite::params![content, title, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_snippet(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM snippets WHERE id = ?", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}