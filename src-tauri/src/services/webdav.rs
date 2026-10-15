use std::path::Path;
use std::sync::OnceLock;

pub struct WebDavInfo {
    pub url: String,
    pub username: String,
    pub password: String,
}

pub struct RemoteResource {
    pub href: String,
    pub is_collection: bool,
}

/// Shared reqwest client reused across every WebDAV request.
///
/// `reqwest::blocking::Client` owns an HTTP connection pool and TLS config.
/// Constructing one per request (the previous behaviour) threw away pooled
/// connections, forcing a fresh TCP + TLS handshake for every PROPFIND/PUT/GET.
/// A single incremental sync cycle can issue dozens of requests to the same
/// host, so this saves N × (handshake cost) per cycle.
///
/// The client binds NO credentials — `basic_auth` is applied per request in
/// each function below — so it is safe to reuse across different WebDAV
/// accounts. The connection pool is internally keyed by host/scheme, so a
/// host change just ages out the old idle connections with no correctness
/// impact.
fn client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::blocking::Client::new)
}

/// Test WebDAV connection by doing a PROPFIND on the base URL.
pub fn test_connection(info: &WebDavInfo) -> Result<(), String> {
    let client = client();
    let resp = client
        .request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), &info.url)
        .basic_auth(&info.username, Some(&info.password))
        .header("Depth", "0")
        .send()
        .map_err(|e| format!("连接失败: {}", e))?;

    if resp.status().is_success() || resp.status().as_u16() == 207 {
        Ok(())
    } else {
        Err(format!("服务器返回错误: {}", resp.status()))
    }
}

/// PROPFIND to list resources under a URL.
pub fn propfind_list(url: &str, info: &WebDavInfo) -> Result<Vec<RemoteResource>, String> {
    let client = client();
    let resp = client
        .request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), url)
        .basic_auth(&info.username, Some(&info.password))
        .header("Depth", "1")
        .send()
        .map_err(|e| format!("PROPFIND 失败: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(Vec::new());
    }
    if !resp.status().is_success() && resp.status().as_u16() != 207 {
        return Err(format!("PROPFIND 失败: {}", resp.status()));
    }

    let body = resp.text().map_err(|e| format!("读取响应失败: {}", e))?;
    Ok(parse_propfind_response(&body, url))
}

/// Create a remote directory (MKCOL).
pub fn mkcol(url: &str, info: &WebDavInfo) -> Result<(), String> {
    let client = client();
    let resp = client
        .request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), url)
        .basic_auth(&info.username, Some(&info.password))
        .send()
        .map_err(|e| format!("MKCOL 失败: {}", e))?;

    if resp.status().is_success() || resp.status().as_u16() == 201 || resp.status().as_u16() == 405 {
        // 405 = already exists
        Ok(())
    } else {
        Err(format!("创建目录失败: {}", resp.status()))
    }
}

/// Delete a remote resource.
#[allow(dead_code)]
pub fn delete_remote(url: &str, info: &WebDavInfo) -> Result<(), String> {
    let client = client();
    let resp = client
        .delete(url)
        .basic_auth(&info.username, Some(&info.password))
        .send()
        .map_err(|e| format!("DELETE 失败: {}", e))?;

    if resp.status().is_success() || resp.status().as_u16() == 204 || resp.status().as_u16() == 404 {
        Ok(())
    } else {
        Err(format!("删除失败: {}", resp.status()))
    }
}

/// Check if a remote resource exists (HEAD).
///
/// Currently unused: blob uploads are content-addressed and idempotent, so the
/// sync loop PUTs directly instead of paying a probe round trip per image.
/// Kept for callers that need a cheap existence check.
#[allow(dead_code)]
pub fn exists(url: &str, info: &WebDavInfo) -> Result<bool, String> {
    let client = client();
    let resp = client
        .head(url)
        .basic_auth(&info.username, Some(&info.password))
        .send()
        .map_err(|e| format!("HEAD 失败: {}", e))?;
    Ok(resp.status().is_success())
}

/// Upload raw bytes to a URL (PUT).
pub fn put_bytes(url: &str, info: &WebDavInfo, data: Vec<u8>) -> Result<(), String> {
    let client = client();
    let resp = client
        .put(url)
        .basic_auth(&info.username, Some(&info.password))
        .header("Content-Type", "application/octet-stream")
        .body(data)
        .send()
        .map_err(|e| format!("PUT 失败: {}", e))?;

    if resp.status().is_success() || resp.status().as_u16() == 201 || resp.status().as_u16() == 204 {
        Ok(())
    } else {
        Err(format!("上传失败: {}", resp.status()))
    }
}

/// Download bytes from a URL (GET).
pub fn get_bytes(url: &str, info: &WebDavInfo) -> Result<Option<Vec<u8>>, String> {
    let client = client();
    let resp = client
        .get(url)
        .basic_auth(&info.username, Some(&info.password))
        .send()
        .map_err(|e| format!("GET 失败: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("下载失败: {}", resp.status()));
    }

    let data = resp.bytes()
        .map_err(|e| format!("读取响应失败: {}", e))?;
    Ok(Some(data.to_vec()))
}

/// Upload JSON data to a URL.
pub fn put_json(url: &str, info: &WebDavInfo, json: &str) -> Result<(), String> {
    let client = client();
    let resp = client
        .put(url)
        .basic_auth(&info.username, Some(&info.password))
        .header("Content-Type", "application/json")
        .body(json.to_string())
        .send()
        .map_err(|e| format!("PUT JSON 失败: {}", e))?;

    if resp.status().is_success() || resp.status().as_u16() == 201 || resp.status().as_u16() == 204 {
        Ok(())
    } else {
        Err(format!("上传 JSON 失败: {}", resp.status()))
    }
}

/// Download and parse JSON from a URL.
pub fn get_json(url: &str, info: &WebDavInfo) -> Result<Option<serde_json::Value>, String> {
    let bytes = get_bytes(url, info)?;
    match bytes {
        Some(data) => {
            let val = serde_json::from_slice(&data)
                .map_err(|e| format!("JSON 解析失败: {}", e))?;
            Ok(Some(val))
        }
        None => Ok(None),
    }
}

/// Ensure a directory path exists on WebDAV by creating each segment.
pub fn ensure_dirs(info: &WebDavInfo, path_segments: &[&str]) -> Result<(), String> {
    let base = info.url.trim_end_matches('/');
    let mut current = base.to_string();
    for segment in path_segments {
        current = format!("{}/{}", current, segment);
        mkcol(&current, info)?;
    }
    Ok(())
}

// ── Legacy backup functions (kept for backup/restore feature) ──

pub fn upload_backup(data_dir: &Path, db: &rusqlite::Connection, info: &WebDavInfo) -> Result<(), String> {
    let tmp_dir = std::env::temp_dir().join("clipnote_cloud_backup");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let tmp_path = tmp_dir.join("clipnote_backup.zip");

    super::backup::create_backup(data_dir, db, &tmp_path)?;

    let url = build_url(&info.url, "clipnote_backup.zip");
    let file_data = std::fs::read(&tmp_path)
        .map_err(|e| format!("读取临时备份失败: {}", e))?;

    put_bytes(&url, info, file_data)?;

    let _ = std::fs::remove_file(&tmp_path);
    Ok(())
}

pub fn download_backup(info: &WebDavInfo, to_path: &Path) -> Result<(), String> {
    let url = build_url(&info.url, "clipnote_backup.zip");
    let data = get_bytes(&url, info)?
        .ok_or("云端无备份文件".to_string())?;
    std::fs::write(to_path, &data)
        .map_err(|e| format!("写入文件失败: {}", e))?;
    Ok(())
}

pub fn get_remote_info(info: &WebDavInfo) -> Result<Option<RemoteBackupInfo>, String> {
    let url = build_url(&info.url, "clipnote_backup.zip");
    let client = client();
    let resp = client
        .head(&url)
        .basic_auth(&info.username, Some(&info.password))
        .send()
        .map_err(|e| format!("连接失败: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("服务器返回错误: {}", resp.status()));
    }

    let size = resp.headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let last_modified = resp.headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    Ok(Some(RemoteBackupInfo { size, last_modified }))
}

pub struct RemoteBackupInfo {
    pub size: Option<u64>,
    pub last_modified: Option<String>,
}

// ── Helpers ──

fn build_url(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    format!("{}/{}", base, path)
}

/// Parse PROPFIND XML response to extract resource hrefs.
fn parse_propfind_response(xml: &str, base_url: &str) -> Vec<RemoteResource> {
    let base = base_url.trim_end_matches('/');
    let mut results = Vec::new();

    // Simple parsing: find all <d:href>...</d:href> or <href>...</href>
    let mut search_from = 0;
    while let Some(start) = xml[search_from..].find("<") {
        let rest = &xml[search_from + start..];
        if rest.starts_with("<d:href>") || rest.starts_with("<href>") {
            let open_len = if rest.starts_with("<d:href>") { 8 } else { 6 };
            let close_tag = if rest.starts_with("<d:href>") { "</d:href>" } else { "</href>" };
            if let Some(end) = rest[open_len..].find(close_tag) {
                let href = rest[open_len..open_len + end].trim();
                // Skip self-reference
                let normalized = href.trim_end_matches('/');
                if normalized != base && !normalized.is_empty() {
                    let is_collection = href.ends_with('/');
                    results.push(RemoteResource {
                        href: href.to_string(),
                        is_collection,
                    });
                }
                search_from += start + open_len + end + close_tag.len();
                continue;
            }
        }
        search_from += start + 1;
    }

    results
}
