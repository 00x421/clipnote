// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::{BufRead, BufReader, Seek};
use std::path::{Path, PathBuf};
use tauri::Manager;

const SMALL: usize = 384;
const LARGE: usize = 1280;
static DECODER: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

// Both sync transports store attachments relative to the current data directory.
// Restrict relative records to a single file directly inside attachments.
fn preview_path(content: &str, data_dir: &Path) -> Option<PathBuf> {
    let path = Path::new(content);
    if path.is_absolute() {
        return Some(path.to_owned());
    }
    if path.parent()? != Path::new("attachments") {
        return None;
    }
    let root = data_dir.join("attachments").canonicalize().ok()?;
    let file = root.join(path.file_name()?).canonicalize().ok()?;
    (file.parent()? == root).then_some(file)
}

// The caller supplies only a record id. Resolve the path from the local DB and
// enforce the same filesystem scope as the WebView asset protocol.
#[tauri::command]
pub async fn image_preview(app: tauri::AppHandle, id: i64, expanded: bool, trash: Option<bool>) -> tauri::ipc::Response {
    let permit = DECODER
        .acquire()
        .await
        .expect("preview semaphore is never closed");
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let state = app.state::<crate::AppState>();
        let content = if trash.unwrap_or(false) {
            state.clipboard_repo.trash_image(id)?
        } else {
            let (content, kind) = state.clipboard_repo.get_entry_content_and_type(id).ok()??;
            if kind != "image" { return None; }
            content
        };
        let path = preview_path(&content, &crate::global_state::get_current_data_dir())?;
        if !path.is_absolute() || !app.asset_protocol_scope().is_allowed(&path) {
            return None;
        }
        let file = std::fs::File::open(path).ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        resize_png(BufReader::new(file), if expanded { LARGE } else { SMALL })
    })
    .await
    .ok()
    .flatten();
    // Empty response preserves the existing viewer for unsupported formats.
    tauri::ipc::Response::new(result.unwrap_or_default())
}

// Accumulate a band of source rows in premultiplied alpha. No full-size pixel
// buffer, no second copy of the input file, and no thumbnail files on disk.
fn resize_png(input: impl BufRead + Seek, edge: usize) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(input);
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (w, h) = (info.width as usize, info.height as usize);
    if info.interlaced
        || info.animation_control.is_some()
        || w.max(h) > 65536
        || w.checked_mul(h)? > 100_000_000
    {
        return None;
    }
    let side = w.max(h).max(edge);
    let dw = (w * edge / side).max(1);
    let dh = (h * edge / side).max(1);
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight {
        return None;
    }
    let channels = color.samples();
    let columns: Vec<_> = (0..w).map(|x| x * dw / w).collect();
    let mut sums = vec![[0u64; 5]; dw];
    let mut pixels = Vec::with_capacity(dw * dh * 4);
    for y in 0..h {
        let row = reader.next_row().ok()??;
        for (pixel, &x) in row.data().chunks_exact(channels).zip(&columns) {
            let (r, g, b, a) = match pixel {
                &[r, g, b, a] => (r, g, b, a),
                &[r, g, b] => (r, g, b, 255),
                &[v, a] => (v, v, v, a),
                &[v] => (v, v, v, 255),
                _ => return None,
            };
            let dst = &mut sums[x];
            let alpha = u64::from(a);
            dst[0] += u64::from(r) * alpha;
            dst[1] += u64::from(g) * alpha;
            dst[2] += u64::from(b) * alpha;
            dst[3] += alpha;
            dst[4] += 1;
        }
        if (y + 1) * dh / h != y * dh / h {
            for dst in &mut sums {
                let [r, g, b, a, n] = *dst;
                let divisor = a.max(1);
                pixels.extend_from_slice(&[
                    (r / divisor) as u8,
                    (g / divisor) as u8,
                    (b / divisor) as u8,
                    ((a + n / 2) / n) as u8,
                ]);
                *dst = [0; 5];
            }
        }
    }
    // Original dimensions precede the PNG so the details view can show them.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(w as u32).to_le_bytes());
    bytes.extend_from_slice(&(h as u32).to_le_bytes());
    {
        let mut encoder = png::Encoder::new(&mut bytes, dw as u32, dh as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
        writer.finish().ok()?;
    }
    Some(bytes)
}

#[tauri::command]
pub fn set_webview_idle(window: tauri::WebviewWindow, idle: bool) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;
        // Hint only: never suspend JS. Tray, shortcut and sync events must still run.
        let _ = window.with_webview(move |view| unsafe {
            if let Ok(core) = view.controller().CoreWebView2() {
                if let Ok(target) = core.cast::<ICoreWebView2_19>() {
                    let _ = target.SetMemoryUsageTargetLevel(if idle {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    });
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn sync_paths_are_confined_to_attachments() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let root = dir.join("attachments");
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("sync_1.png");
        std::fs::write(&file, b"fixture").unwrap();
        assert_eq!(
            preview_path("attachments/sync_1.png", &dir),
            file.canonicalize().ok()
        );
        assert_eq!(preview_path("attachments/../sync_1.png", &dir), None);
        assert_eq!(preview_path("sync_1.png", &dir), None);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn preserves_dimensions_and_transparency() {
        let mut img = image::RgbaImage::new(4, 2);
        for y in 0..2 {
            img.put_pixel(0, y, image::Rgba([0, 255, 0, 255]));
            img.put_pixel(1, y, image::Rgba([255, 0, 0, 0]));
        }
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.set_position(0);
        let bytes = resize_png(buf, 2).unwrap();
        assert_eq!(&bytes[..8], &[4, 0, 0, 0, 2, 0, 0, 0]);
        let output = image::load_from_memory(&bytes[8..]).unwrap().to_rgba8();
        assert_eq!(output.dimensions(), (2, 1));
        assert_eq!(output.get_pixel(0, 0).0, [0, 255, 0, 128]);
        assert_eq!(output.get_pixel(1, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn no_upscale_and_invalid_input_falls_back() {
        assert!(resize_png(Cursor::new(b"broken"), SMALL).is_none());
        let mut buf = Cursor::new(Vec::new());
        image::GrayImage::new(1, 3)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.set_position(0);
        let bytes = resize_png(buf, SMALL).unwrap();
        assert_eq!(
            image::load_from_memory(&bytes[8..])
                .unwrap()
                .to_rgba8()
                .dimensions(),
            (1, 3)
        );
    }
}


/// Return true when the existing viewer can receive a request immediately.
#[tauri::command]
pub async fn ensure_image_viewer(app: tauri::AppHandle) -> Result<bool, String> {
    if app.get_webview_window("image-viewer").is_some() {
        return Ok(true);
    }
    let builder = tauri::WebviewWindowBuilder::new(
        &app, "image-viewer", tauri::WebviewUrl::App("index.html".into()),
    ).title("图片预览").visible(false).focused(false)
        .decorations(false).resizable(true).min_inner_size(280., 200.)
        .disable_drag_drop_handler();
    #[cfg(windows)]
    let builder = builder.owner(&app.get_webview_window("main").ok_or("主窗口不可用")?)
        .map_err(|e| e.to_string())?;
    builder.build().map_err(|e| e.to_string())?;
    Ok(false)
}

#[tauri::command]
pub fn original_image(app: tauri::AppHandle, id: i64) -> Result<String, String> {
    let (content, kind) = app.state::<crate::AppState>().clipboard_repo
        .get_entry_content_and_type(id)?.ok_or("图片已删除")?;
    if kind != "image" { return Err("不是图片".into()); }
    if content.starts_with("data:image/") { return Ok(content); }
    let path = preview_path(&content, &crate::global_state::get_current_data_dir())
        .filter(|p| p.is_file())
        .ok_or("找不到原图")?;
    if app.asset_protocol_scope().is_allowed(&path) {
        return Ok(path.to_string_lossy().into_owned());
    }
    // A copied image *file* is recorded with its absolute path, which lies
    // outside the asset scope. Hand this record's own bytes over inline instead
    // of refusing to preview, pin, save or drag it.
    let bytes = std::fs::read(&path).map_err(|e| format!("找不到原图: {}", e))?;
    let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
    use base64::Engine;
    Ok(format!(
        "data:{};base64,{}",
        format.to_mime_type(),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[tauri::command]
pub async fn save_original_image(window: tauri::WebviewWindow, id: i64) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let src = original_image(window.app_handle().clone(), id)?;
    let bytes = image_bytes(&src)?;
    let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
    let ext = format.extensions_str().first().ok_or("不支持的图片格式")?;
    let Some(dest) = window.dialog().file().set_parent(&window)
        .set_title("图片另存为").set_file_name(format!("ClipNote-{id}.{ext}"))
        .add_filter("图片", &[*ext]).blocking_save_file() else { return Ok(false) };
    std::fs::write(dest.into_path().map_err(|e| e.to_string())?, bytes)
        .map_err(|e| e.to_string())?;
    Ok(true)
}

#[derive(serde::Serialize)]
pub struct FileInfo {
    path: String,
    size: Option<u64>,
    modified: Option<u64>,
    folder: bool,
}

#[tauri::command]
pub async fn preview_files(paths: Vec<String>) -> Vec<FileInfo> {
    paths.into_iter().map(|path| {
        let meta = std::fs::metadata(&path).ok();
        FileInfo {
            path,
            size: meta.as_ref().map(|m| m.len()),
            modified: meta.as_ref().and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d|d.as_secs()),
            folder: meta.is_some_and(|m|m.is_dir()),
        }
    }).collect()
}

pub(super) fn image_bytes(src: &str) -> Result<Vec<u8>,String> {
    use base64::Engine;
    if src.starts_with("data:image/") {
        let (_,data) = src.split_once(',').ok_or("无效图片")?;
        base64::engine::general_purpose::STANDARD.decode(data).map_err(|e|e.to_string())
    } else { std::fs::read(src).map_err(|e|e.to_string()) }
}

/// Files materialised for drag-out are copies of (possibly decrypted) images.
/// Remove leftovers older than `max_age`: at startup with zero (the 600 s
/// expiry task died with the previous process) and before writing again.
pub fn sweep_drag_temp(max_age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir().join("clipnote_drag")) else {
        return;
    };
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= max_age);
        if stale && entry.path().is_file() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[tauri::command]
pub async fn drag_paths(app: tauri::AppHandle, ids: Vec<i64>) -> Result<Vec<String>,String> {
    let mut paths = Vec::new();
    for id in ids {
        let (content, kind) = app.state::<crate::AppState>().clipboard_repo
            .get_entry_content_and_type(id)?.ok_or("记录不存在")?;
        match kind.as_str() {
            "image" => {
                let src = original_image(app.clone(), id)?;
                if src.starts_with("data:") {
                    let bytes = image_bytes(&src)?;
                    let format = image::guess_format(&bytes).map_err(|e|e.to_string())?;
                    let ext = format.extensions_str().first().ok_or("不支持的图片格式")?;
                    let dir = std::env::temp_dir().join("clipnote_drag");
                    std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
                    sweep_drag_temp(std::time::Duration::from_secs(600));
                    let file = dir.join(format!("{}.{}",uuid::Uuid::new_v4(),ext));
                    std::fs::write(&file,bytes).map_err(|e|e.to_string())?;
                    paths.push(file.to_string_lossy().into_owned());
                    // Only expire files materialized for an inline image, never user paths.
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                        let _ = std::fs::remove_file(file);
                    });
                } else { paths.push(src); }
            }
            "files" | "file" | "audio" | "video" => paths.extend(content.lines().map(str::trim)
                .filter(|p|!p.is_empty()).map(String::from)),
            _ => return Err("此记录不能作为文件拖出".into())
        }
    }
    if paths.is_empty() || paths.iter().any(|p| !Path::new(p).is_absolute() || !Path::new(p).exists()) {
        return Err("原文件不存在或无法访问".into());
    }
    Ok(paths)
}

#[tauri::command]
pub async fn pin_picture(app:tauri::AppHandle,id:i64) -> Result<(),String> {
    #[cfg(windows)]
    {
        let src = original_image(app.clone(),id)?;
        let pixels = image::load_from_memory(&image_bytes(&src)?).map_err(|e|e.to_string())?.to_rgba8();
        super::pin_picture::show(app,pixels)
    }
    #[cfg(not(windows))]
    Err("仅支持 Windows".into())
}
