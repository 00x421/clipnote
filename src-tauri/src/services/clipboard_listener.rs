use arboard::Clipboard;
use log::{error, info};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, GetClipboardData, GetClipboardOwner,
    OpenClipboard, RemoveClipboardFormatListener,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    SetWindowLongPtrW, GetWindowLongPtrW, GWLP_USERDATA, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CLIPBOARDUPDATE, WNDCLASSW,
};
#[cfg(target_os = "windows")]
use windows::core::PCWSTR;

/// 图标缓存目录
pub fn get_icons_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipNote")
        .join("icons")
}

static LISTENER_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn start_listener(app: AppHandle) {
    if LISTENER_RUNNING.swap(true, Ordering::SeqCst) {
        info!("Clipboard listener already running");
        return;
    }

    info!("Starting clipboard listener...");

    let app_clone = app.clone();
    thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            start_win32_listener(app_clone);
        }

        #[cfg(not(target_os = "windows"))]
        {
            start_polling_listener(app_clone);
        }
    });
}

// ─── Windows Event-Driven Listener ─────────────────────────────────

#[cfg(target_os = "windows")]
fn start_win32_listener(app: AppHandle) {
    unsafe {
        let instance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap();
        let class_name: Vec<u16> = "ClipNoteClipboardListener\0"
            .encode_utf16()
            .collect();

        let wnd_class = WNDCLASSW {
            lpfnWndProc: Some(clipboard_wnd_proc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };

        RegisterClassW(&wnd_class);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(std::ptr::null()),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(HINSTANCE(instance.0)),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                error!("Failed to create clipboard listener window: {:?}", e);
                LISTENER_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
        };

        // Store AppHandle in window user data
        let app_ptr = Box::into_raw(Box::new(app));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        if let Err(e) = AddClipboardFormatListener(hwnd) {
            error!("Failed to add clipboard format listener: {:?}", e);
            let _ = Box::from_raw(app_ptr);
            LISTENER_RUNNING.store(false, Ordering::SeqCst);
            return;
        }

        info!("Win32 event-driven clipboard listener started");

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }

        let _ = RemoveClipboardFormatListener(hwnd);
        let _ = Box::from_raw(app_ptr);
        LISTENER_RUNNING.store(false, Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn clipboard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if ptr != 0 {
                let app = &*(ptr as *const AppHandle);
                process_clipboard_change(app.clone());
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ─── Fallback Polling Listener (non-Windows) ──────────────────────

#[cfg(not(target_os = "windows"))]
fn start_polling_listener(app: AppHandle) {
    let mut clipboard = match Clipboard::new() {
        Ok(c) => c,
        Err(e) => {
            error!("Failed to initialize clipboard: {}", e);
            LISTENER_RUNNING.store(false, Ordering::SeqCst);
            return;
        }
    };

    let mut last_text: Option<String> = None;
    let mut last_image_hash: Option<u64> = None;

    while LISTENER_RUNNING.load(Ordering::SeqCst) {
        if let Ok(image) = clipboard.get_image() {
            let hash = calc_visual_hash_from_rgba(image.width, image.height, &image.bytes);
            let is_new = match &last_image_hash {
                Some(h) => *h != hash,
                None => true,
            };
            if is_new {
                last_image_hash = Some(hash);
                last_text = None;
                handle_new_image(&app, &image.bytes, image.width, image.height);
            }
        } else if let Ok(content) = clipboard.get_text() {
            let content = content.trim().to_string();
            if !content.is_empty() {
                let is_new = match &last_text {
                    Some(last) => *last != content,
                    None => true,
                };
                if is_new {
                    last_text = Some(content.clone());
                    last_image_hash = None;
                    handle_new_text(&app, &content);
                }
            }
        }
        thread::sleep(Duration::from_millis(500));
    }

    LISTENER_RUNNING.store(false, Ordering::SeqCst);
}

// ─── Clipboard Change Processing ──────────────────────────────────

fn process_clipboard_change(app: AppHandle) {
    let mut clipboard = match Clipboard::new() {
        Ok(c) => c,
        Err(_) => return,
    };

    // Check image first
    if let Ok(image) = clipboard.get_image() {
        let hash = calc_visual_hash_from_rgba(image.width, image.height, &image.bytes);
        handle_new_image_static(&app, &image.bytes, image.width, image.height, hash);
        return;
    }

    // Check text
    if let Ok(content) = clipboard.get_text() {
        let content = content.trim().to_string();
        if !content.is_empty() {
            handle_new_text(&app, &content);
        }
    }
}

fn handle_new_image(app: &AppHandle, bytes: &[u8], width: usize, height: usize) {
    let hash = calc_visual_hash_from_rgba(width, height, bytes);
    handle_new_image_static(app, bytes, width, height, hash);
}

fn handle_new_image_static(app: &AppHandle, bytes: &[u8], width: usize, height: usize, _hash: u64) {
    match save_clipboard_image(bytes, width, height) {
        Ok((path, _w, _h)) => {
            let source_app = get_source_app();
            let filename = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png");
            let payload = serde_json::json!({
                "content": path,
                "content_type": "image",
                "source_app": source_app,
                "preview": filename,
            });

            if let Err(e) = app.emit("clipboard-change", payload) {
                error!("Failed to emit image clipboard event: {}", e);
            }
        }
        Err(e) => {
            error!("Failed to save clipboard image: {}", e);
        }
    }
}

fn handle_new_text(app: &AppHandle, content: &str) {
    let content_type = detect_content_type(content);
    let preview = if content.chars().count() > 100 {
        let truncated: String = content.chars().take(100).collect();
        format!("{}...", truncated)
    } else {
        content.to_string()
    };

    let source_app = get_source_app();
    let rich_content = get_clipboard_html();
    let is_sensitive = crate::services::sensitive_detector::detect_sensitive(content);

    // If HTML content exists and is meaningful, mark as rich_text
    let final_type = if rich_content.is_some() && content_type == "text" {
        "rich_text".to_string()
    } else {
        content_type
    };

    let payload = serde_json::json!({
        "content": content,
        "content_type": final_type,
        "source_app": source_app,
        "preview": preview,
        "rich_content": rich_content,
        "is_sensitive": is_sensitive,
    });

    if let Err(e) = app.emit("clipboard-change", payload) {
        error!("Failed to emit clipboard event: {}", e);
    }
}

// ─── Visual Hash (32x32 perceptual hash) ───────────────────────────

fn calc_visual_hash_from_rgba(width: usize, height: usize, rgba: &[u8]) -> u64 {
    if let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, rgba.to_vec()) {
        let img = image::DynamicImage::ImageRgba8(buffer);
        calc_visual_hash(&img)
    } else {
        // Fallback to byte hash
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

// ─── Content Type Detection ────────────────────────────────────────

fn detect_content_type(content: &str) -> String {
    let trimmed = content.trim();

    if is_email(trimmed) {
        return "email".to_string();
    }
    if is_phone_number(trimmed) {
        return "phone".to_string();
    }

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

    if (trimmed.contains(":\\") || trimmed.starts_with("/"))
        && std::path::Path::new(trimmed).exists()
    {
        let lower = trimmed.to_lowercase();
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

fn is_email(s: &str) -> bool {
    if s.len() > 320 || !s.contains('@') {
        return false;
    }
    let parts: Vec<&str> = s.rsplitn(2, '@').collect();
    if parts.len() != 2 { return false; }
    let local = parts[1];
    let domain = parts[0];
    if local.is_empty() || domain.is_empty() { return false; }
    if !domain.contains('.') { return false; }
    let tld = domain.rsplit('.').next().unwrap_or("");
    if tld.len() < 2 { return false; }
    let local_valid = local.chars().all(|c| c.is_alphanumeric() || "._%+-".contains(c));
    let domain_valid = domain.chars().all(|c| c.is_alphanumeric() || ".-".contains(c));
    local_valid && domain_valid
}

fn is_phone_number(s: &str) -> bool {
    if s.starts_with('1') && s.len() == 11 && s[1..].chars().all(|c| c.is_ascii_digit()) {
        let second = s.chars().nth(1).unwrap_or('0');
        if ('3'..='9').contains(&second) {
            return true;
        }
    }
    if s.starts_with('+') && s.len() >= 8 && s.len() <= 16 && s[1..].chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    if s.starts_with('0') {
        let digits_only: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits_only.len() >= 10 && digits_only.len() <= 12 {
            return true;
        }
    }
    false
}

// ─── HTML Clipboard Reading ────────────────────────────────────────

#[cfg(target_os = "windows")]
fn get_clipboard_html() -> Option<String> {
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }

        let html_format: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        let cf_html = {
            let mut buf = [0u16; 64];
            let src = &html_format[..html_format.len()];
            buf[..src.len()].copy_from_slice(src);
            windows::Win32::System::DataExchange::RegisterClipboardFormatW(PCWSTR(buf.as_ptr()))
        };

        let result = if cf_html != 0 {
            if let Ok(handle) = GetClipboardData(cf_html) {
                let hglobal = windows::Win32::Foundation::HGLOBAL(handle.0 as *mut _);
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

// ─── Source App Detection ──────────────────────────────────────────

#[cfg(target_os = "windows")]
fn get_source_app() -> String {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        PROCESS_NAME_FORMAT,
    };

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
            windows::core::PWSTR(buf.as_mut_ptr()),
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

/// Cache app icon (extract exe icon → save as 32x32 PNG)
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

pub fn stop_listener() {
    LISTENER_RUNNING.store(false, Ordering::SeqCst);
}
