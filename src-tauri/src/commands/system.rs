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

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &shell_escape_arg(url)])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("open").arg(url).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn open_with_default_app(path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &shell_escape_arg(path)])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("open").arg(path).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn shell_escape_arg(s: &str) -> String {
    let needs_quoting = s.chars().any(|c| matches!(c, ' ' | '&' | '|' | '<' | '>' | '^' | '"' | '%'));
    if needs_quoting {
        let escaped = s.replace('"', "\"\"");
        format!("\"{}\"", escaped)
    } else {
        s.to_string()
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
pub fn set_clipboard_html(html: String) -> Result<(), String> {
    pipeline::mark_written_hash(calc_hash(&html));
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::DataExchange::{
            OpenClipboard, CloseClipboard, EmptyClipboard, SetClipboardData,
            RegisterClipboardFormatW,
        };
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        use windows::Win32::Foundation::HANDLE;
        use windows::core::PCWSTR;

        unsafe {
            if OpenClipboard(None).is_err() {
                return Err("Failed to open clipboard".to_string());
            }

            let _ = EmptyClipboard();

            let cf_html_name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
            let cf_html = RegisterClipboardFormatW(PCWSTR(cf_html_name.as_ptr()));

            let html_bytes = html.encode_utf16().chain(std::iter::once(0u16)).collect::<Vec<u16>>();
            let byte_len = html_bytes.len() * 2;

            let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len).map_err(|e| {
                let _ = CloseClipboard();
                e.to_string()
            })?;

            let ptr = GlobalLock(h_mem);
            if ptr.is_null() {
                let _ = CloseClipboard();
                return Err("Failed to lock memory".to_string());
            }

            std::ptr::copy_nonoverlapping(html_bytes.as_ptr() as *const u8, ptr as *mut u8, byte_len);
            let _ = GlobalUnlock(h_mem);

            let _ = SetClipboardData(cf_html, Some(HANDLE(h_mem.0)));

            // Close Win32 clipboard first so arboard can open it. There is a tiny
            // race window where another app could seize the clipboard between
            // CloseClipboard and arboard's OpenClipboard, but this ordering is still
            // safer than holding the Win32 clipboard open while arboard tries to open it.
            let _ = CloseClipboard();

            let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
            cb.set_text(&html).map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
        cb.set_text(&html).map_err(|e| e.to_string())?;
    }
    Ok(())
}