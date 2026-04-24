use serde::{Deserialize, Serialize};
use scraper::{Html, Selector};

#[derive(Debug, Serialize, Deserialize)]
pub struct UrlMetadata {
    pub url: String,
    pub title: String,
    pub description: String,
    pub image: String,
    pub favicon: String,
    pub site_name: String,
    pub domain: String,
}

#[tauri::command]
pub fn fetch_url_metadata(url: String) -> Result<UrlMetadata, String> {
    let domain = extract_domain(&url);
    let favicon = format!(
        "https://www.google.com/s2/favicons?domain={}&sz=32",
        domain
    );

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
        )
        .build()
        .map_err(|e| e.to_string())?;

    let response = client.get(&url).send().map_err(|e| e.to_string())?;
    let body = response.text().map_err(|e| e.to_string())?;

    let document = Html::parse_document(&body);

    let title = extract_meta_content(&document, "og:title")
        .or_else(|| extract_tag_text(&document, "title"))
        .unwrap_or_default();

    let description = extract_meta_content(&document, "og:description")
        .or_else(|| extract_meta_content(&document, "description"))
        .or_else(|| extract_meta_content(&document, "twitter:description"))
        .unwrap_or_default();

    let image = extract_meta_content(&document, "og:image")
        .or_else(|| extract_meta_content(&document, "twitter:image"))
        .unwrap_or_default();

    let site_name = extract_meta_content(&document, "og:site_name")
        .unwrap_or_else(|| domain.clone());

    Ok(UrlMetadata {
        url,
        title,
        description,
        image,
        favicon,
        site_name,
        domain,
    })
}

// 这里参数名改为 url_str，避免和 url crate 冲突
fn extract_domain(url_str: &str) -> String {
    ::url::Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
        .unwrap_or_else(|| {
            let s = url_str.replace("https://", "").replace("http://", "");
            s.split('/').next().unwrap_or("").to_string()
        })
}

fn extract_meta_content(document: &Html, name: &str) -> Option<String> {
    let by_property = Selector::parse(&format!("meta[property=\"{}\"]", name)).ok();
    if let Some(sel) = by_property {
        if let Some(el) = document.select(&sel).next() {
            if let Some(val) = el.value().attr("content") {
                return Some(val.to_string());
            }
        }
    }

    let by_name = Selector::parse(&format!("meta[name=\"{}\"]", name)).ok();
    if let Some(sel) = by_name {
        if let Some(el) = document.select(&sel).next() {
            if let Some(val) = el.value().attr("content") {
                return Some(val.to_string());
            }
        }
    }

    None
}

fn extract_tag_text(document: &Html, tag: &str) -> Option<String> {
    let selector = Selector::parse(tag).ok()?;
    let element = document.select(&selector).next()?;
    let text = element.text().collect::<String>().trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}
