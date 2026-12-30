// SPDX-License-Identifier: GPL-3.0-or-later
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
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(90))
            .build()
            .expect("WebDAV client")
    })
}

/// Bulk transfers (image blobs, op payloads, sealed archives) get the same
/// budget as `upload_archive`: a 90 s total timeout aborts a multi-megabyte PUT
/// on a slow link, and for sync a failed blob PUT holds the whole batch back.
fn bulk_client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .expect("WebDAV bulk client")
    })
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

    if resp.status().is_success() || resp.status().as_u16() == 201 || resp.status().as_u16() == 405
    {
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

    if resp.status().is_success() || resp.status().as_u16() == 204 || resp.status().as_u16() == 404
    {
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
    let client = bulk_client();
    let resp = client
        .put(url)
        .basic_auth(&info.username, Some(&info.password))
        .header("Content-Type", "application/octet-stream")
        .body(data)
        .send()
        .map_err(|e| format!("PUT 失败: {}", e))?;

    if resp.status().is_success() || resp.status().as_u16() == 201 || resp.status().as_u16() == 204
    {
        Ok(())
    } else {
        Err(format!("上传失败: {}", resp.status()))
    }
}

/// Download bytes from a URL (GET).
pub fn get_bytes(url: &str, info: &WebDavInfo) -> Result<Option<Vec<u8>>, String> {
    let client = bulk_client();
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

    let data = resp.bytes().map_err(|e| format!("读取响应失败: {}", e))?;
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

    if resp.status().is_success() || resp.status().as_u16() == 201 || resp.status().as_u16() == 204
    {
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
            let val = serde_json::from_slice(&data).map_err(|e| format!("JSON 解析失败: {}", e))?;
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

pub fn upload_archive(info: &WebDavInfo, url: &str, path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let bytes = file.metadata().map_err(|e| e.to_string())?.len();
    let response = client()
        .put(url)
        .basic_auth(&info.username, Some(&info.password))
        .header("If-None-Match", "*")
        .header("Content-Type", "application/zip")
        .timeout(std::time::Duration::from_secs(600))
        .body(reqwest::blocking::Body::sized(file, bytes))
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("云备份上传失败 HTTP {}", response.status()));
    }
    let response = client()
        .head(url)
        .basic_auth(&info.username, Some(&info.password))
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success()
        || response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            != Some(bytes)
    {
        return Err("未能核实云备份大小，旧版本已保留".into());
    }
    Ok(())
}

pub fn download_archive(info: &WebDavInfo, url: &str, path: &Path) -> Result<(), String> {
    let mut response = client()
        .get(url)
        .basic_auth(&info.username, Some(&info.password))
        .timeout(std::time::Duration::from_secs(600))
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("下载失败 HTTP {}", response.status()));
    }
    let mut file = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
    response.copy_to(&mut file).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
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

    let size = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let last_modified = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    Ok(Some(RemoteBackupInfo {
        size,
        last_modified,
    }))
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
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let own = url::Url::parse(base_url).ok();
    let mut entries = Vec::new();
    let mut href = None;
    let mut collection = false;
    let mut inside = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"response" => {
                inside = true;
                href = None;
                collection = false;
            }
            Ok(Event::Start(e))
                if inside && href.is_none() && e.local_name().as_ref() == b"href" =>
            {
                if let Ok(text) = reader.read_text(e.name()) {
                    href = quick_xml::escape::unescape(text.trim())
                        .ok()
                        .map(|s| s.into_owned());
                }
            }
            Ok(Event::Start(e) | Event::Empty(e))
                if inside && e.local_name().as_ref() == b"collection" =>
            {
                collection = true
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == b"response" => {
                inside = false;
                if let Some(href) = href.take() {
                    let h = href.trim_end_matches('/');
                    if !h.is_empty()
                        && h != base_url.trim_end_matches('/')
                        && !own
                            .as_ref()
                            .is_some_and(|u| u.path().trim_end_matches('/') == h)
                    {
                        entries.push(RemoteResource {
                            is_collection: collection || href.ends_with('/'),
                            href,
                        });
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    entries
}

#[test]
fn handles_dav_namespaces_and_missing_directory_slash() {
    let items = parse_propfind_response(
        r#"<D:multistatus xmlns:D="DAV:"><D:response><D:href>/dav/</D:href></D:response><D:response><D:href>/dav/backups</D:href><D:collection/></D:response><D:response><D:href>/dav/a.zip</D:href></D:response></D:multistatus>"#,
        "https://example.org/dav/",
    );
    assert_eq!(items.len(), 2);
    assert!(items[0].is_collection);
    assert!(!items[1].is_collection);
}

#[cfg(test)]
mod backup_failure_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn upload_rejects_storage_failure_and_incomplete_remote_copy() {
        for status in [507, 201] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/sample.zip", listener.local_addr().unwrap());
            let peer = std::thread::spawn(move || {
                for method in ["PUT", "HEAD"] {
                    let (mut socket, _) = listener.accept().unwrap();
                    socket
                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    let mut reader = BufReader::new(&socket);
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    assert!(line.starts_with(method));
                    loop {
                        line.clear();
                        assert!(reader.read_line(&mut line).unwrap() > 0);
                        if line.trim().is_empty() {
                            break;
                        }
                    }
                    if method == "PUT" {
                        reader.read_exact(&mut [0u8; 5]).unwrap();
                        write!(socket,"HTTP/1.1 {status} Response\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        if status == 507 {
                            break;
                        }
                    } else {
                        write!(
                            socket,
                            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n"
                        )
                        .unwrap();
                    }
                }
            });
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("sample.zip");
            std::fs::write(&path, b"12345").unwrap();
            let info = WebDavInfo {
                url: url.clone(),
                username: "test".into(),
                password: "test".into(),
            };
            let error = upload_archive(&info, &url, &path).unwrap_err();
            assert!(error.contains(if status == 507 { "507" } else { "大小" }));
            peer.join().unwrap();
        }
    }
}
