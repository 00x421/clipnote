// SPDX-License-Identifier: GPL-3.0-or-later
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

use crate::domain::models::SENSITIVE_TAGS;
use crate::infrastructure::encryption::ENCRYPT_PREFIX;
use crate::AppState;

pub fn spawn_sensitive_alignment(app_handle: AppHandle) {
    thread::spawn(move || run_alignment(app_handle));
}

fn run_alignment(app_handle: AppHandle) {
    let state = app_handle.state::<AppState>();

    let done = state
        .settings_repo
        .get("db.sensitive_alignment_done")
        .unwrap_or(None)
        .unwrap_or_else(|| "false".to_string());
    if done == "true" {
        return;
    }

    let sensitive_tags_sql = {
        let parts: Vec<String> = SENSITIVE_TAGS
            .iter()
            .map(|t| format!("'{}'", t.replace('\'', "''")))
            .collect();
        format!("({})", parts.join(","))
    };

    let mut cursor_ts = i64::MAX;
    let mut cursor_id = i64::MAX;
    let batch_size = 200;

    loop {
        let conn_guard = match state.db.lock() {
            Ok(c) => c,
            Err(_) => {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
        };

        let sql = format!(
            "SELECT ch.id, ch.timestamp, ch.content, ch.preview, ch.html_content,
                    ch.is_sensitive = 1 OR EXISTS (
                        SELECT 1 FROM entry_tags se
                        WHERE se.entry_id = ch.id
                          AND se.tag COLLATE NOCASE IN {}
                    ) AS is_sensitive, COALESCE(ch.rich_content, '')
             FROM clipboard_history ch
             WHERE (ch.timestamp < ?1) OR (ch.timestamp = ?1 AND ch.id < ?2)
             ORDER BY ch.timestamp DESC, ch.id DESC
             LIMIT ?3",
            sensitive_tags_sql
        );

        let mut batch: Vec<(i64, i64, String, String, Option<String>, bool, String)> = Vec::new();
        {
            let mut stmt = match conn_guard.prepare(&sql) {
                Ok(s) => s,
                Err(e) => {
                    log::error!("sensitive_align: prepare failed: {}", e);
                    return;
                }
            };

            let rows = match stmt.query_map(
                [cursor_ts, cursor_id, batch_size],
                |row| {
                    let id: i64 = row.get(0)?;
                    let ts: i64 = row.get(1)?;
                    let content: String = row.get(2)?;
                    let preview: String = row.get(3)?;
                    let html: Option<String> = row.get(4)?;
                    let is_sensitive: i32 = row.get(5)?;
                    Ok((id, ts, content, preview, html, is_sensitive == 1, row.get(6)?))
                },
            ) {
                Ok(r) => r,
                Err(e) => {
                    log::error!("sensitive_align: query_map failed: {}", e);
                    return;
                }
            };

            for row in rows {
                match row {
                    Ok(item) => batch.push(item),
                    Err(e) => { log::error!("sensitive_align: row failed: {}", e); return; }
                }
            }
        }

        if batch.is_empty() {
            break;
        }

        for (id, _ts, content, preview, html, is_sensitive, rich) in batch.iter() {
            let content_encrypted = content.starts_with(ENCRYPT_PREFIX);
            let preview_encrypted = preview.starts_with(ENCRYPT_PREFIX);
            let html_encrypted = html
                .as_ref()
                .map(|h| h.starts_with(ENCRYPT_PREFIX))
                .unwrap_or(false);

            if *is_sensitive {
                if let Err(e) = state
                    .clipboard_repo
                    .encrypt_entry_with_conn(&conn_guard, *id)
                {
                    log::error!("sensitive_align: encrypt_entry {} failed: {}", id, e);
                    return;
                }
            } else if content_encrypted || preview_encrypted || html_encrypted || rich.starts_with(ENCRYPT_PREFIX) {
                if let Err(e) = state
                    .clipboard_repo
                    .decrypt_entry_with_conn(&conn_guard, *id)
                {
                    log::error!("sensitive_align: decrypt_entry {} failed: {}", id, e);
                    return;
                }
            }
        }

        if let Some((id, ts, _, _, _, _, _)) = batch.last() {
            cursor_ts = *ts;
            cursor_id = *id;
        } else {
            break;
        }

        drop(conn_guard);
        thread::sleep(Duration::from_millis(50));
    }

    // Persist the completion marker. Must use set_internal: this key is not in
    // the user-facing VALID_KEYS whitelist, so set_setting would silently fail
    // and every startup would rescan the whole encrypted table again.
    if let Err(e) = state
        .settings_repo
        .set_internal("db.sensitive_alignment_done", "true")
    {
        log::error!("sensitive_align: failed to persist completion marker: {}", e);
    }
}
