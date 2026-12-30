// SPDX-License-Identifier: GPL-3.0-or-later
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct LinkMetadata {
    pub title: String,
    pub favicon: String,
}

#[tauri::command]
pub async fn fetch_link_title(url: String) -> Result<LinkMetadata, String> {
    let domain = extract_domain(&url);
    let favicon = build_favicon_url(&domain);

    let title = fetch_title(&url).await.unwrap_or_default();

    Ok(LinkMetadata {
        title,
        favicon,
    })
}

async fn fetch_title(url: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
        )
        .build()
        .ok()?;

    let response = client.get(url).send().await.ok()?;
    let body = response.text().await.ok()?;

    // Only parse first 50KB like PasteMemo
    let slice = truncate_on_char_boundary(&body, 50000);

    // Try to extract <title>...</title> with simple string matching
    extract_title(slice)
}

/// Truncate to at most `max` bytes, backing off to the nearest UTF-8 char boundary.
/// A plain `&s[..max]` panics when `max` lands inside a multi-byte character (e.g. CJK text).
fn truncate_on_char_boundary(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut idx = max;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    &s[..idx]
}

fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start_tag = lower.find("<title")?;
    let close_bracket = lower[start_tag..].find('>')?;
    let content_start = start_tag + close_bracket + 1;
    let end_tag = lower[content_start..].find("</title>")?;
    let raw = &html[content_start..content_start + end_tag];

    let title = raw
        .trim()
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#x2F;", "/");

    if title.is_empty() {
        None
    } else {
        // Truncate to 200 chars like PasteMemo
        let truncated: String = title.chars().take(200).collect();
        Some(truncated)
    }
}

fn extract_domain(url_str: &str) -> String {
    ::url::Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
        .unwrap_or_else(|| {
            let s = url_str.replace("https://", "").replace("http://", "");
            s.split('/').next().unwrap_or("").to_string()
        })
}

fn build_favicon_url(domain: &str) -> String {
    format!("https://favicon.yandex.net/favicon/v2/{}/?size=32", domain)
}

#[derive(Clone, Serialize)]
pub struct SavedLinkMetadata {
    id: i64,
    link_title: String,
    favicon_url: String,
}

/// Only notify the frontend about rows that were actually updated.
pub async fn fetch_and_store_metadata(
    entry_id: i64,
    url: String,
    db: std::sync::Arc<std::sync::Mutex<rusqlite::Connection>>,
) -> Option<SavedLinkMetadata> {
    let result = fetch_title(&url).await;
    let title = result.unwrap_or_default();
    let domain = extract_domain(&url);
    let favicon = build_favicon_url(&domain);

    tokio::task::spawn_blocking(move || {
        let conn = db.lock().ok()?;
        let changed = conn.execute(
            "UPDATE clipboard_history SET link_title = ?1, favicon_url = ?2 WHERE id = ?3",
            rusqlite::params![title, favicon, entry_id],
        ).ok()?;
        (changed == 1).then_some(SavedLinkMetadata {
            id: entry_id,
            link_title: title,
            favicon_url: favicon,
        })
    })
    .await
    .ok()
    .flatten()
}
