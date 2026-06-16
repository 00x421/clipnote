use arboard::Clipboard;
use base64::Engine;
use std::process::Command;

use crate::domain::models::calc_hash;
use crate::services::clipboard_listener::get_icons_dir;
use crate::services::pipeline;

#[tauri::command]
pub fn get_clipboard_content() -> Result<String, String> {
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.get_text().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_clipboard_content(content: String) -> Result<(), String> {
    pipeline::mark_written_hash(calc_hash(&content));
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_text(&content).map_err(|e| e.to_string())
}

fn load_image_to_clipboard(content: &str) -> Result<(), String> {
    let rgba = if content.starts_with("data:") {
        let b64 = content.split(',').nth(1).ok_or("Invalid data URL")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| e.to_string())?;
        image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8()
    } else {
        let path = std::path::Path::new(content);
        if !path.exists() {
            return Err(format!("Image file not found: {}", content));
        }
        let img = image::open(path).map_err(|e| e.to_string())?;
        img.to_rgba8()
    };
    let (w, h) = rgba.dimensions();
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    let img_data = arboard::ImageData {
        width: w as usize,
        height: h as usize,
        bytes: rgba.as_raw().clone().into(),
    };
    clipboard.set_image(img_data).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_clipboard_image(data_url: String) -> Result<(), String> {
    load_image_to_clipboard(&data_url)
}

#[tauri::command]
pub fn get_app_icon_path(app_name: String) -> Option<String> {
    let path = get_icons_dir().join(format!("{}.png", app_name));
    if path.exists() {
        Some(path.to_string_lossy().to_string())
    } else {
        None
    }
}

#[tauri::command]
pub fn open_content(content: String, content_type: String) -> Result<(), String> {
    let temp_dir = std::env::temp_dir();
    let filename = format!("ClipNote_{}", chrono::Local::now().format("%Y%m%d_%H%M%S"));

    match content_type.as_str() {
        "url" => open_url(&content),
        "image" => {
            if content.starts_with("data:") {
                let path = save_data_url_to_temp(&content, &temp_dir, &filename)?;
                open_with_default_app(&path)
            } else if std::path::Path::new(&content).exists() {
                open_with_default_app(&content)
            } else {
                Err("Image file not found".to_string())
            }
        }
        "video" | "audio" | "file" => {
            let path = content.lines().next().unwrap_or(&content).trim();
            if std::path::Path::new(path).exists() {
                open_with_default_app(path)
            } else {
                Err("File not found".to_string())
            }
        }
        _ => {
            // text, code, color, other
            let path = save_text_to_temp(&content, &temp_dir, &filename)?;
            open_with_default_app(&path)
        }
    }
}

#[cfg(target_os = "windows")]
fn shell_execute(subject: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide: Vec<u16> = subject.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR::null(),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        shell_execute(url)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("open").arg(url).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn open_with_default_app(path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        shell_execute(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("open").arg(path).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn save_data_url_to_temp(
    data_url: &str,
    temp_dir: &std::path::Path,
    filename: &str,
) -> Result<String, String> {
    let b64 = data_url.split(',').nth(1).ok_or("Invalid data URL")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| e.to_string())?;

    let ext = if data_url.contains("image/gif") { "gif" } else { "png" };
    let path = temp_dir.join(format!("{}.{}", filename, ext));

    if ext == "gif" {
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    } else {
        let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        img.save(&path).map_err(|e| e.to_string())?;
    }

    Ok(path.to_string_lossy().to_string())
}

fn save_text_to_temp(
    content: &str,
    temp_dir: &std::path::Path,
    filename: &str,
) -> Result<String, String> {
    use std::io::Write;
    let path = temp_dir.join(format!("{}.txt", filename));
    let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    file.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn open_file(path: String) -> Result<(), String> {
    open_with_default_app(&path)
}

#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[tauri::command]
pub fn play_sound() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(pszSound: *const u16, hmod: *mut core::ffi::c_void, fdwSound: u32) -> i32;
        }
        let sound: Vec<u16> = "SystemAsterisk\0".encode_utf16().collect();
        let result = unsafe {
            PlaySoundW(sound.as_ptr(), std::ptr::null_mut(), 0x10001)
        };
        if result == 0 {
            log::warn!("PlaySoundW failed for SystemAsterisk");
        }
    }
    Ok(())
}

#[tauri::command]
pub fn prepare_drag_file(content: String, ext: String) -> Result<String, String> {
    let temp_dir = std::env::temp_dir().join("clipnote_drag");
    std::fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;
    let ts = chrono::Utc::now().timestamp_millis();
    let filename = format!("clipnote_{}.{}", ts, ext);
    let path = temp_dir.join(&filename);
    std::fs::write(&path, content.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn set_clipboard_html(html: String, text: String) -> Result<(), String> {
    pipeline::mark_written_hash(calc_hash(&text));
    write_html_and_text(&html, &text)
}

/// Write both CF_HTML (UTF-8 with proper header) and CF_UNICODETEXT to the
/// clipboard in a single atomic operation. Public so quick_panel::paste_content
/// can reuse it for the unified paste path.
pub fn write_html_and_text(html: &str, text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::DataExchange::{
            OpenClipboard, CloseClipboard, EmptyClipboard, SetClipboardData,
            RegisterClipboardFormatW,
        };
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        use windows::Win32::Foundation::HANDLE;
        use windows::core::PCWSTR;

        let html_payload = build_cf_html(html);

        unsafe {
            if OpenClipboard(None).is_err() {
                return Err("Failed to open clipboard".to_string());
            }

            let _ = EmptyClipboard();

            // CF_HTML
            let cf_html_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
            let cf_html = RegisterClipboardFormatW(PCWSTR(cf_html_name.as_ptr()));
            if cf_html != 0 {
                let alloc_size = html_payload.len() + 1; // +1 for null terminator
                if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, alloc_size) {
                    let ptr = GlobalLock(h_mem);
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(html_payload.as_ptr(), ptr as *mut u8, html_payload.len());
                        std::ptr::write(ptr.add(html_payload.len()) as *mut u8, 0u8);
                        let _ = GlobalUnlock(h_mem);
                        let _ = SetClipboardData(cf_html, Some(HANDLE(h_mem.0)));
                    }
                }
            }

            // CF_UNICODETEXT (plain text fallback for apps that don't read HTML)
            let text_wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0u16)).collect();
            let byte_len = text_wide.len() * 2;
            if let Ok(h_text) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
                let ptr = GlobalLock(h_text);
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(text_wide.as_ptr() as *const u8, ptr as *mut u8, byte_len);
                    let _ = GlobalUnlock(h_text);
                    let _ = SetClipboardData(0x000D_u32, Some(HANDLE(h_text.0))); // CF_UNICODETEXT = 13
                }
            }

            let _ = CloseClipboard();
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        // No CF_HTML on non-Windows; just write plain text.
        let _ = html;
        let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
        cb.set_text(text).map_err(|e| e.to_string())
    }
}

/// Build a CF_HTML byte payload with the required Version/StartHTML/EndHTML/
/// StartFragment/EndFragment header. All offsets are byte offsets into the
/// returned buffer (CF_HTML is UTF-8 on Windows).
#[cfg(target_os = "windows")]
fn build_cf_html(fragment: &str) -> Vec<u8> {
    let format_header = |start_html: usize, end_html: usize, start_fragment: usize, end_fragment: usize| -> String {
        format!(
            "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
            start_html, end_html, start_fragment, end_fragment,
        )
    };

    // Compute header length with a dummy pass so we know where HTML starts.
    let header_len = format_header(0, 0, 0, 0).len();

    let ctx_start = "<html><body>\r\n<!--StartFragment-->";
    let ctx_end = "<!--EndFragment-->\r\n</body>\r\n</html>";

    let start_html = header_len;
    let start_fragment = start_html + ctx_start.len();
    let end_fragment = start_fragment + fragment.as_bytes().len();
    let end_html = end_fragment + ctx_end.len();

    let header = format_header(start_html, end_html, start_fragment, end_fragment);
    debug_assert_eq!(header.len(), header_len);

    let mut bytes = Vec::with_capacity(end_html);
    bytes.extend_from_slice(header.as_bytes());
    bytes.extend_from_slice(ctx_start.as_bytes());
    bytes.extend_from_slice(fragment.as_bytes());
    bytes.extend_from_slice(ctx_end.as_bytes());
    bytes
}

#[cfg(test)]
#[cfg(target_os = "windows")]
mod tests {
    use super::*;

    fn parse_cf_html_header(payload: &[u8]) -> (usize, usize, usize, usize) {
        let s = std::str::from_utf8(payload).unwrap();
        let mut vals = [0usize; 4];
        let keys = ["StartHTML:", "EndHTML:", "StartFragment:", "EndFragment:"];
        for (i, key) in keys.iter().enumerate() {
            let pos = s.find(key).unwrap();
            let num_start = pos + key.len();
            let num_end = s[num_start..].find(|c: char| !c.is_ascii_digit()).map(|e| num_start + e).unwrap();
            vals[i] = s[num_start..num_end].parse().unwrap();
        }
        (vals[0], vals[1], vals[2], vals[3])
    }

    #[test]
    fn cf_html_offsets_correct_for_ascii_fragment() {
        let payload = build_cf_html("<b>Hello</b>");
        let (start_html, end_html, start_frag, end_frag) = parse_cf_html_header(&payload);

        // StartHTML points to "<html><body>"
        let html_tag = std::str::from_utf8(&payload[start_html..start_html + 5]).unwrap();
        assert_eq!(html_tag, "<html");

        // StartFragment points to "<b>"
        assert_eq!(payload[start_frag..].iter().take(3).copied().collect::<Vec<_>>(), b"<b>");

        // EndFragment points right after "</b>"
        assert_eq!(&payload[end_frag..end_frag + 7], b"<!--End");

        assert_eq!(end_html, payload.len());
        assert!(start_html < start_frag);
        assert!(start_frag < end_frag);
        assert!(end_frag < end_html);
    }

    #[test]
    fn cf_html_offsets_correct_for_multibyte_fragment() {
        // Chinese chars are 3 bytes each in UTF-8; offsets must be byte offsets,
        // not char counts. This is the bug class that broke the old impl.
        let fragment = "<p>你好世界</p>";
        let payload = build_cf_html(fragment);
        let (_, _, start_frag, end_frag) = parse_cf_html_header(&payload);

        let extracted = std::str::from_utf8(&payload[start_frag..end_frag]).unwrap();
        assert_eq!(extracted, fragment);
    }

    #[test]
    fn cf_html_header_has_required_fields() {
        let payload = build_cf_html("x");
        let s = std::str::from_utf8(&payload).unwrap();
        assert!(s.starts_with("Version:0.9\r\n"));
        assert!(s.contains("StartHTML:"));
        assert!(s.contains("EndHTML:"));
        assert!(s.contains("StartFragment:"));
        assert!(s.contains("EndFragment:"));
        assert!(s.contains("<!--StartFragment-->"));
        assert!(s.contains("<!--EndFragment-->"));
    }
}