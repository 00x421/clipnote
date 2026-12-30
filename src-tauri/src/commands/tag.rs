// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AppState;
use crate::domain::models::ClipboardEntry;
use std::collections::HashMap;

#[tauri::command]
pub fn get_all_tags(state: tauri::State<AppState>) -> Result<Vec<(String, i32)>, String> {
    state.tag_repo.get_all_with_counts()
}

#[tauri::command]
pub fn create_tag(state: tauri::State<AppState>, name: String) -> Result<(), String> {
    state.tag_repo.create(&name)
}

#[tauri::command]
pub fn rename_tag_globally(
    state: tauri::State<AppState>,
    old_name: String,
    new_name: String,
) -> Result<(), String> {
    state.tag_repo.rename(&old_name, &new_name)
}

#[tauri::command]
pub fn delete_tag_globally(
    state: tauri::State<AppState>,
    name: String,
) -> Result<(), String> {
    state.tag_repo.delete_globally(&name)
}

#[tauri::command]
pub fn set_tag_color(
    state: tauri::State<AppState>,
    name: String,
    color: Option<String>,
) -> Result<(), String> {
    state.tag_repo.set_color(&name, color)
}

#[tauri::command]
pub fn get_tag_colors(
    state: tauri::State<AppState>,
) -> Result<HashMap<String, String>, String> {
    state.tag_repo.get_colors()
}

#[tauri::command]
pub fn get_entries_by_tag(
    state: tauri::State<AppState>,
    tag: String,
) -> Result<Vec<ClipboardEntry>, String> {
    state.tag_repo.get_entries_by_tag(&tag)
}

#[tauri::command]
pub fn reorder_tags(
    state: tauri::State<AppState>,
    names: Vec<String>,
) -> Result<(), String> {
    state.tag_repo.reorder(&names)
}
