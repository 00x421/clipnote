use log::error;

use crate::domain::models::calc_hash;
use crate::services::sensitive_detector;
use super::{RawClipboardContent, TransformedContent};

pub fn transform(raw: RawClipboardContent) -> Option<TransformedContent> {
    match raw {
        RawClipboardContent::Text(content) => transform_text(&content),
        RawClipboardContent::Image { rgba, width, height } => transform_image(&rgba, width, height),
        RawClipboardContent::Empty => None,
    }
}

fn transform_text(content: &str) -> Option<TransformedContent> {
    let content_type = detect_content_type(content);
    let preview = if content.chars().count() > 100 {
        let truncated: String = content.chars().take(100).collect();
        format!("{}...", truncated)
    } else {
        content.to_string()
    };

    let source_app = get_source_app();
    let rich_content = get_clipboard_html();
    let is_sensitive = sensitive_detector::detect_sensitive(content);

    // If HTML content exists and is meaningful, mark as rich_text
    let final_type = if rich_content.is_some() && content_type == "text" {
        "rich_text".to_string()
    } else {
        content_type
    };

    // Clean HTML fragment for storage (strip CF_HTML header)
    let html_content = rich_content.as_ref().map(|html| clean_html_fragment(html));

    let content_hash = calc_hash(content);

    Some(TransformedContent {
        content: content.to_string(),
        content_type: final_type,
        source_app,
        preview,
        rich_content,
        html_content,
        is_sensitive,
        content_hash,
        image_path: None,
    })
}

fn transform_image(rgba: &[u8], width: usize, height: usize) -> Option<TransformedContent> {
    match save_clipboard_image(rgba, width, height) {
        Ok((path, _w, _h)) => {
            let source_app = get_source_app();
            let filename = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png")
                .to_string();

            let content_hash = calc_visual_hash_from_rgba(width, height, rgba) as i64;

            Some(TransformedContent {
                content: path,
                content_type: "image".to_string(),
                source_app,
                preview: filename,
                rich_content: None,
                html_content: None,
                is_sensitive: false,
                content_hash,
                image_path: None,
            })
        }
        Err(e) => {
            error!("Failed to save clipboard image: {}", e);
            None
        }
    }
}

// ─── Content Type Detection ────────────────────────────────────────

fn detect_content_type(content: &str) -> String {
    let trimmed = content.trim();

    if (trimmed.starts_with('#')
        && (trimmed.len() == 4 || trimmed.len() == 5 || trimmed.len() == 7 || trimmed.len() == 9)
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit()))
        || trimmed.starts_with("rgb(")
        || trimmed.starts_with("rgba(")
        || trimmed.starts_with("hsl(")
        || trimmed.starts_with("hsla(")
    {
        return "color".to_string();
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let lower = trimmed.to_lowercase();
        if lower.contains("youtube.com/watch") || lower.contains("youtu.be/")
            || lower.contains("bilibili.com/video") || lower.contains("vimeo.com/")
        {
            return "video".to_string();
        }
        if lower.ends_with(".mp4") || lower.ends_with(".webm") || lower.ends_with(".mov")
            || lower.ends_with(".avi") || lower.ends_with(".mkv") || lower.ends_with(".flv")
        {
            return "video".to_string();
        }
        if lower.ends_with(".mp3") || lower.ends_with(".wav") || lower.ends_with(".ogg")
            || lower.ends_with(".flac") || lower.ends_with(".aac") || lower.ends_with(".m4a")
        {
            return "audio".to_string();
        }
        return "url".to_string();
    }

    // File path(s) — check each line for type
    if trimmed.contains(":\\") || trimmed.starts_with("/") {
        let first_line = trimmed.lines().next().unwrap_or(trimmed);
        if std::path::Path::new(first_line).exists() {
            let lower = first_line.to_lowercase();
            if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")
                || lower.ends_with(".gif") || lower.ends_with(".bmp") || lower.ends_with(".webp")
                || lower.ends_with(".ico") || lower.ends_with(".svg") || lower.ends_with(".tiff")
                || lower.ends_with(".tif") || lower.ends_with(".avif")
            {
                return "image".to_string();
            }
            if lower.ends_with(".mp4") || lower.ends_with(".webm") || lower.ends_with(".mov")
                || lower.ends_with(".avi") || lower.ends_with(".mkv") || lower.ends_with(".flv")
            {
                return "video".to_string();
            }
            if lower.ends_with(".mp3") || lower.ends_with(".wav") || lower.ends_with(".ogg")
                || lower.ends_with(".flac") || lower.ends_with(".aac") || lower.ends_with(".m4a")
            {
                return "audio".to_string();
            }
            return "file".to_string();
        }
    }

    let mut score = 0;
    let keywords = [
        "import ", "const ", "let ", "var ", "function ", "class ",
        "pub fn ", "impl ", "#include", "package ", "interface ",
        "namespace ", "void ", "return ", "if (", "for (", "while ",
        "=>", "async ", "await ", "struct ", "enum ", "match ",
        "fn ", "-> ", "::", "use ",
    ];
    for k in &keywords {
        if content.contains(k) { score += 1; }
    }
    if content.contains(";") { score += 1; }
    if content.contains("{") && content.contains("}") { score += 1; }
    if content.contains("</") && content.contains(">"){ score += 2; }
    if score >= 2 {
        return "code".to_string();
    }
    if trimmed.starts_with("{") && trimmed.ends_with("}")
        && content.contains(":") && content.contains("\"")
    {
        return "code".to_string();
    }

    if trimmed.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ',') && !trimmed.is_empty() {
        return "other".to_string();
    }

    "text".to_string()
}

// ─── HTML Clipboard Reading ────────────────────────────────────────

#[cfg(target_os = "windows")]
fn get_clipboard_html() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::core::PCWSTR;

    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }

        let html_format: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        let cf_html = {
            let mut buf = [0u16; 64];
            let src = &html_format[..html_format.len()];
            buf[..src.len()].copy_from_slice(src);
            RegisterClipboardFormatW(PCWSTR(buf.as_ptr()))
        };

        let result = if cf_html != 0 {
            if let Ok(handle) = GetClipboardData(cf_html) {
                let hglobal = HGLOBAL(handle.0 as *mut _);
                let ptr = GlobalLock(hglobal);
                if !ptr.is_null() {
                    let len = GlobalSize(hglobal);
                    let bytes = std::slice::from_raw_parts(ptr as *const u8, len).to_vec();
                    let _ = GlobalUnlock(hglobal);
                    String::from_utf8(bytes).ok()
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let _ = CloseClipboard();
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn get_clipboard_html() -> Option<String> {
    None
}

/// Strip the CF_HTML header (Version:0.9 ... StartHTML:... EndHTML:...) and
/// extract the fragment between <!--StartFragment--> and <!--EndFragment-->.
/// If no fragment markers, extract between StartHTML/EndHTML offsets.
fn clean_html_fragment(raw: &str) -> String {
    // Try to extract between fragment markers first
    if let (Some(start), Some(end)) = (raw.find("<!--StartFragment-->"), raw.find("<!--EndFragment-->")) {
        let fragment_start = start + "<!--StartFragment-->".len();
        return raw[fragment_start..end].trim().to_string();
    }

    // Try to parse CF_HTML header and extract by offset
    let mut start_html: Option<usize> = None;
    let mut end_html: Option<usize> = None;

    for line in raw.lines().take(20) {
        let line = line.trim();
        if let Some(val) = line.strip_prefix("StartHTML:") {
            if let Ok(v) = val.trim().parse::<usize>() {
                start_html = Some(v);
            }
        }
        if let Some(val) = line.strip_prefix("EndHTML:") {
            if let Ok(v) = val.trim().parse::<usize>() {
                end_html = Some(v);
            }
        }
    }

    if let (Some(start), Some(end)) = (start_html, end_html) {
        if end <= raw.len() && start < end {
            return raw[start..end].trim().to_string();
        }
    }

    // Return as-is if nothing to strip
    raw.to_string()
}

// ─── Image Saving ──────────────────────────────────────────────────

fn save_clipboard_image(
    rgba_bytes: &[u8],
    width: usize,
    height: usize,
) -> Result<(String, usize, usize), String> {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote");
    let attachments_dir = data_dir.join("attachments");
    std::fs::create_dir_all(&attachments_dir).map_err(|e| e.to_string())?;

    let now = chrono::Local::now();
    let filename = format!("screenshot_{}_{}x{}.png", now.format("%Y%m%d_%H%M%S"), width, height);
    let filepath = attachments_dir.join(&filename);

    let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba_bytes.to_vec())
        .ok_or("Failed to create image from raw RGBA data")?;
    img.save(&filepath).map_err(|e| e.to_string())?;

    let path_str = filepath.to_string_lossy().to_string();
    Ok((path_str, width, height))
}

// ─── Visual Hash ───────────────────────────────────────────────────

fn calc_visual_hash_from_rgba(width: usize, height: usize, rgba: &[u8]) -> u64 {
    if let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, rgba.to_vec()) {
        let img = image::DynamicImage::ImageRgba8(buffer);
        calc_visual_hash(&img)
    } else {
        calc_byte_hash(rgba)
    }
}

pub fn calc_visual_hash_from_bytes(bytes: &[u8]) -> u64 {
    if let Ok(img) = image::load_from_memory(bytes) {
        calc_visual_hash(&img)
    } else {
        calc_byte_hash(bytes)
    }
}

pub fn calc_visual_hash_from_path(path: &str) -> u64 {
    if let Ok(bytes) = std::fs::read(path) {
        calc_visual_hash_from_bytes(&bytes)
    } else {
        0
    }
}

fn calc_visual_hash(img: &image::DynamicImage) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let thumb = img.resize_exact(32, 32, image::imageops::FilterType::Nearest);
    let mut hasher = DefaultHasher::new();
    thumb.as_bytes().hash(&mut hasher);
    hasher.finish()
}

fn calc_byte_hash(bytes: &[u8]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

// ─── Source App Detection ──────────────────────────────────────────

#[cfg(target_os = "windows")]
fn get_source_app() -> String {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        PROCESS_NAME_FORMAT,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    use windows::Win32::System::DataExchange::GetClipboardOwner;
    use windows::core::PWSTR;

    unsafe {
        let Ok(hwnd) = GetClipboardOwner() else {
            return "System".to_string();
        };
        if hwnd.is_invalid() || hwnd == HWND::default() {
            return "System".to_string();
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return "System".to_string();
        }

        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return "System".to_string();
        };

        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let Ok(()) = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        ) else {
            return "System".to_string();
        };

        let exe_path = String::from_utf16_lossy(&buf[..size as usize]);
        let exe_name = std::path::Path::new(&exe_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("System")
            .to_string();

        cache_app_icon(&exe_path, &exe_name);

        exe_name
    }
}

#[cfg(not(target_os = "windows"))]
fn get_source_app() -> String {
    "System".to_string()
}

/// Icons directory path (kept in sync with the original).
pub fn get_icons_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote")
        .join("icons")
}

/// Cache app icon (extract exe icon -> save as 32x32 PNG).
fn cache_app_icon(exe_path: &str, app_name: &str) {
    let icons_dir = get_icons_dir();
    let _ = std::fs::create_dir_all(&icons_dir);
    let icon_path = icons_dir.join(format!("{}.png", app_name));
    if icon_path.exists() {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(png_bytes) = extract_icon_from_exe(exe_path) {
            let _ = std::fs::write(&icon_path, png_bytes);
        }
    }
}

#[cfg(target_os = "windows")]
fn extract_icon_from_exe(exe_path: &str) -> Option<Vec<u8>> {
    use windows::Win32::UI::Shell::ExtractIconExW;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL, HICON};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, BI_RGB, HGDIOBJ, RGBQUAD,
    };
    use windows::core::PCWSTR;

    const ICON_SIZE: i32 = 32;

    let path_wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();

    let mut large_icon = HICON::default();
    let mut small_icon = HICON::default();
    let count = unsafe {
        ExtractIconExW(
            PCWSTR(path_wide.as_ptr()),
            0,
            Some(&mut large_icon),
            Some(&mut small_icon),
            1,
        )
    };
    if count == 0 {
        return None;
    }

    let icon = if !small_icon.0.is_null() {
        if !large_icon.0.is_null() && large_icon.0 != small_icon.0 {
            unsafe { let _ = DestroyIcon(large_icon); }
        }
        small_icon
    } else if !large_icon.0.is_null() {
        large_icon
    } else {
        return None;
    };

    let result = (|| -> Option<Vec<u8>> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.0.is_null() {
                return None;
            }

            let bitmap_info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: ICON_SIZE,
                    biHeight: -ICON_SIZE,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                bmiColors: [RGBQUAD::default()],
            };

            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                None,
                &bitmap_info,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            ).ok()?;

            if bits.is_null() {
                let _ = DeleteDC(dc);
                return None;
            }

            let old_bmp = SelectObject(dc, HGDIOBJ(bitmap.0));

            let pixel_len = (ICON_SIZE as usize) * (ICON_SIZE as usize) * 4;
            std::slice::from_raw_parts_mut(bits as *mut u8, pixel_len).fill(0);

            DrawIconEx(dc, 0, 0, icon, ICON_SIZE, ICON_SIZE, 0, None, DI_NORMAL).ok()?;

            let bgra = std::slice::from_raw_parts(bits as *const u8, pixel_len);
            let mut rgba = vec![0u8; pixel_len];
            for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = src[3];
            }

            let _ = SelectObject(dc, old_bmp);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);

            let img = image::RgbaImage::from_raw(ICON_SIZE as u32, ICON_SIZE as u32, rgba)?;
            let mut png_bytes = Vec::new();
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            img.write_to(&mut cursor, image::ImageFormat::Png).ok()?;

            Some(png_bytes)
        }
    })();

    unsafe { let _ = DestroyIcon(icon); }
    result
}
