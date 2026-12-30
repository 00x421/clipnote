// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AppState;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileGroup {
    pub id: i64,
    pub name: String,
    pub sort_order: i32,
    pub created_at: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileFavorite {
    pub id: i64,
    pub group_id: i64,
    pub path: String,
    pub name: String,
    pub is_folder: bool,
    pub sort_order: i32,
    pub created_at: i64,
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[tauri::command]
pub fn get_file_groups(state: tauri::State<AppState>) -> Result<Vec<FileGroup>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare("SELECT id, name, sort_order, created_at FROM file_groups ORDER BY sort_order, id")
        .map_err(|e| e.to_string())?;

    let groups = stmt
        .query_map([], |row| {
            Ok(FileGroup {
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
pub fn create_file_group(state: tauri::State<AppState>, name: String) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("分组名称不能为空".to_string());
    }
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let now = now_timestamp();

    conn.execute(
        "INSERT INTO file_groups (name, sort_order, created_at) VALUES (?1, 0, ?2)",
        rusqlite::params![name, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn delete_file_group(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM file_groups WHERE id = ?", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn rename_file_group(state: tauri::State<AppState>, id: i64, name: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("UPDATE file_groups SET name = ?1 WHERE id = ?2", rusqlite::params![name, id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_file_favorites(
    state: tauri::State<AppState>,
    group_id: Option<i64>,
) -> Result<Vec<FileFavorite>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    let query = if let Some(_gid) = group_id {
        "SELECT id, group_id, path, name, is_folder, sort_order, created_at FROM file_favorites WHERE group_id = ?1 ORDER BY sort_order, id".to_string()
    } else {
        "SELECT id, group_id, path, name, is_folder, sort_order, created_at FROM file_favorites ORDER BY sort_order, id".to_string()
    };

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;

    let files = if group_id.is_some() {
        stmt.query_map(rusqlite::params![group_id], |row| {
            Ok(FileFavorite {
                id: row.get(0)?,
                group_id: row.get(1)?,
                path: row.get(2)?,
                name: row.get(3)?,
                is_folder: row.get::<_, i32>(4)? == 1,
                sort_order: row.get(5)?,
                created_at: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| { if r.is_err() { log::warn!("Failed to parse file_favorite row: {:?}", r); } r.ok() })
        .collect()
    } else {
        stmt.query_map([], |row| {
            Ok(FileFavorite {
                id: row.get(0)?,
                group_id: row.get(1)?,
                path: row.get(2)?,
                name: row.get(3)?,
                is_folder: row.get::<_, i32>(4)? == 1,
                sort_order: row.get(5)?,
                created_at: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect()
    };

    Ok(files)
}

#[tauri::command]
pub fn add_file_favorite(
    state: tauri::State<AppState>,
    group_id: i64,
    path: String,
    name: String,
    is_folder: bool,
) -> Result<i64, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("文件路径不能为空".to_string());
    }
    let p = std::path::Path::new(path);
    if !p.exists() {
        return Err(format!("路径不存在: {}", path));
    }
    // Trust the filesystem over the caller's flag — catches mismatches
    let actual_is_folder = p.is_dir();
    let _ = is_folder;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let now = now_timestamp();

    let folder_flag = if actual_is_folder { 1 } else { 0 };
    conn.execute(
        "INSERT INTO file_favorites (group_id, path, name, is_folder, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
        params![group_id, path, name, folder_flag, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn remove_file_favorite(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM file_favorites WHERE id = ?", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn pick_file_favorite(app: tauri::AppHandle, is_folder: bool) -> Result<Option<String>, String> {
    let picked = if is_folder {
        app.dialog()
            .file()
            .set_title("选择文件夹")
            .blocking_pick_folder()
    } else {
        app.dialog()
            .file()
            .set_title("选择文件")
            .blocking_pick_file()
    };
    Ok(picked.and_then(|fp| fp.into_path().ok().map(|p| p.to_string_lossy().to_string())))
}

#[tauri::command]
pub fn reorder_file_groups(state: tauri::State<AppState>, ids: Vec<i64>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    for (i, id) in ids.iter().enumerate() {
        conn.execute(
            "UPDATE file_groups SET sort_order = ?1 WHERE id = ?2",
            rusqlite::params![i as i32, id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn reorder_file_favorites(state: tauri::State<AppState>, ids: Vec<i64>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    for (i, id) in ids.iter().enumerate() {
        conn.execute(
            "UPDATE file_favorites SET sort_order = ?1 WHERE id = ?2",
            rusqlite::params![i as i32, id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}