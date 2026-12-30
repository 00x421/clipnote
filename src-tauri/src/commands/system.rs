// SPDX-License-Identifier: GPL-3.0-or-later
use arboard::Clipboard;
use base64::Engine;
use std::process::Command;

use crate::services::clipboard_listener::get_icons_dir;
use crate::services::pipeline;

#[tauri::command]
pub fn get_clipboard_content() -> Result<String, String> {
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.get_text().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_clipboard_content(content: String) -> Result<(), String> {
    pipeline::mark_written_hash(pipeline::echo_hash_text(&content));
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
    copy_rgba(&rgba)
}

pub(super) fn copy_rgba(rgba: &image::RgbaImage) -> Result<(), String> {
    let (w, h) = rgba.dimensions();
    // Mark the visual hash so the pipeline treats the re-read bitmap as an echo
    // instead of capturing (and re-saving) our own write. Both sides derive this
    // hash from the RGBA buffer, so they agree by construction.
    pipeline::mark_written_hash(crate::services::pipeline::image::visual_hash_of(&rgba) as i64);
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
        "files" => {
            let first = content.lines().next().unwrap_or(&content).trim();
            if first.is_empty() {
                return Err("No file path".to_string());
            }
            if !std::path::Path::new(first).exists() {
                return Err("File not found".to_string());
            }
            open_folder_with_selection(first)
        }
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

/// Open the parent folder of `path` in Explorer with `path` selected.
/// Mirrors `open_folder`'s direct-spawn approach (do NOT route through
/// shell_execute — it would treat "explorer /select,..." as a file path).
fn open_folder_with_selection(path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,\"{}\"", path))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        open_with_default_app(path)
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
    if !std::path::Path::new(&path).exists() {
        return Err("File not found".to_string());
    }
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
    pipeline::mark_written_hash(pipeline::echo_hash_text(&text));
    write_html_and_text(&html, &text)
}

#[tauri::command]
pub fn set_clipboard_files(paths: Vec<String>) -> Result<(), String> {
    pipeline::mark_written_hash(pipeline::echo_hash_files(&paths));
    write_files_to_clipboard(&paths)
}

/// Write a list of file paths to the clipboard as CF_HDROP so Explorer and
/// other file-aware apps accept a paste. Also writes CF_UNICODETEXT with the
/// `\n`-joined paths as a fallback so text-only targets (Notepad, browser
/// search boxes, terminals) still produce a usable paste — Windows does not
/// auto-synthesize CF_UNICODETEXT from CF_HDROP.
///
/// Public so quick_panel::paste_content and paste_queue::paste_next_step
/// can reuse it.
pub fn write_files_to_clipboard(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No paths to write".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::DataExchange::{
            OpenClipboard, CloseClipboard, EmptyClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        use windows::Win32::Foundation::HANDLE;

        let hdrop_payload = build_hdrop_payload(paths);
        let joined = paths.join("\n");
        let text_wide: Vec<u16> = joined.encode_utf16().chain(std::iter::once(0u16)).collect();
        let text_bytes = text_wide.len() * 2;

        unsafe {
            if OpenClipboard(None).is_err() {
                return Err("Failed to open clipboard".to_string());
            }

            let result = (|| -> Result<(), String> {
                let _ = EmptyClipboard();

                // CF_HDROP (0x000F)
                let h_drop = GlobalAlloc(GMEM_MOVEABLE, hdrop_payload.len())
                    .map_err(|e| format!("GlobalAlloc(CF_HDROP) failed: {}", e))?;
                let transferred_drop;
                {
                    let ptr = GlobalLock(h_drop);
                    if ptr.is_null() {
                        return Err("GlobalLock(CF_HDROP) returned null".to_string());
                    }
                    std::ptr::copy_nonoverlapping(
                        hdrop_payload.as_ptr(),
                        ptr as *mut u8,
                        hdrop_payload.len(),
                    );
                    let _ = GlobalUnlock(h_drop);
                    let r = SetClipboardData(0x000F_u32, Some(HANDLE(h_drop.0)));
                    transferred_drop = r.is_ok();
                }
                if !transferred_drop {
                    // Ownership did not transfer to the system. windows-rs 0.61 no
                    // longer exposes GlobalFree, so we cannot reclaim the allocation
                    // here — match the write_html_and_text pattern (best-effort).
                    return Err("SetClipboardData(CF_HDROP) failed".to_string());
                }

                // CF_UNICODETEXT (0x000D) — fallback so text targets accept the paste
                let h_text = GlobalAlloc(GMEM_MOVEABLE, text_bytes)
                    .map_err(|e| format!("GlobalAlloc(CF_UNICODETEXT) failed: {}", e))?;
                {
                    let ptr = GlobalLock(h_text);
                    if ptr.is_null() {
                        // CF_HDROP already succeeded; the text fallback is best-effort.
                        return Ok(());
                    }
                    std::ptr::copy_nonoverlapping(
                        text_wide.as_ptr() as *const u8,
                        ptr as *mut u8,
                        text_bytes,
                    );
                    let _ = GlobalUnlock(h_text);
                    if SetClipboardData(0x000D_u32, Some(HANDLE(h_text.0))).is_err() {
                        // Best-effort: CF_HDROP already on clipboard.
                    }
                }
                Ok(())
            })();

            let _ = CloseClipboard();
            result?;
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        // Non-Windows: no CF_HDROP equivalent via arboard; degrade to text.
        let joined = paths.join("\n");
        let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
        cb.set_text(joined).map_err(|e| e.to_string())
    }
}

/// Build the CF_HDROP byte payload from a list of file paths.
///
/// Layout (little-endian throughout):
///   - 20-byte DROPFILES header: { pFiles=20, pt.x=0, pt.y=0, fNC=0, fWide=1 }
///   - Each path as UTF-16 LE, NUL-terminated (one extra 0u16 after each path)
///   - One additional 0u16 terminator after the last path
///
/// `BOOL` in Win32 is `int` (4 bytes); value 1 encodes as `[1, 0, 0, 0]`.
/// Total bytes = 20 + sum((path.len_utf16 + 1) * 2 for each path) + 2.
pub fn build_hdrop_payload(paths: &[String]) -> Vec<u8> {
    let path_bytes: usize = paths
        .iter()
        .map(|p| (p.encode_utf16().count() + 1) * 2)
        .sum();
    let mut buf = Vec::with_capacity(20 + path_bytes + 2);

    buf.extend_from_slice(&20u32.to_le_bytes()); // pFiles: offset to path data
    buf.extend_from_slice(&0i32.to_le_bytes());  // pt.x
    buf.extend_from_slice(&0i32.to_le_bytes());  // pt.y
    buf.extend_from_slice(&0i32.to_le_bytes());  // fNC (BOOL = int)
    buf.extend_from_slice(&1i32.to_le_bytes());  // fWide: UTF-16 (BOOL = int)

    for p in paths {
        for u in p.encode_utf16() {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        buf.extend_from_slice(&0u16.to_le_bytes()); // per-path NUL terminator
    }
    buf.extend_from_slice(&0u16.to_le_bytes()); // list terminator

    buf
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

#[cfg(test)]
mod hdrop_tests {
    use super::build_hdrop_payload;

    /// Decode the DROPFILES header (20 bytes) and return (pFiles, fNC, fWide).
    fn parse_header(buf: &[u8]) -> (u32, i32, i32) {
        assert!(buf.len() >= 20, "payload shorter than 20-byte header");
        let p_files = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let f_nc = i32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
        let f_wide = i32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]);
        (p_files, f_nc, f_wide)
    }

    /// Extract UTF-16 LE path strings from the payload body (starting at byte 20).
    fn extract_paths(buf: &[u8]) -> Vec<String> {
        let body = &buf[20..];
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let mut paths = Vec::new();
        let mut current = Vec::new();
        for u in units {
            if u == 0 {
                if current.is_empty() {
                    break; // final terminator
                }
                let s = String::from_utf16_lossy(&current);
                paths.push(s);
                current.clear();
            } else {
                current.push(u);
            }
        }
        paths
    }

    #[test]
    fn header_layout_is_correct() {
        let payload = build_hdrop_payload(&["C:\\a.txt".to_string()]);
        let (p_files, f_nc, f_wide) = parse_header(&payload);
        assert_eq!(p_files, 20, "pFiles must point to byte 20");
        assert_eq!(f_nc, 0, "fNC must be 0 (client coords)");
        assert_eq!(f_wide, 1, "fWide must be 1 (UTF-16)");
    }

    #[test]
    fn single_path_has_two_terminators() {
        // 1 path → 1 per-path NUL + 1 list terminator = 2 NUL units (4 bytes)
        let payload = build_hdrop_payload(&["C:\\a.txt".to_string()]);
        // 20 header + 8 utf16 chars * 2 + 2 NULs * 2 = 20 + 16 + 4 = 40
        assert_eq!(payload.len(), 40);

        let paths = extract_paths(&payload);
        assert_eq!(paths, vec!["C:\\a.txt".to_string()]);
    }

    #[test]
    fn two_paths_have_three_terminators() {
        // 2 paths → 2 per-path NULs + 1 list terminator = 3 NUL units
        let payload = build_hdrop_payload(&[
            "C:\\a.txt".to_string(),
            "C:\\b.txt".to_string(),
        ]);
        let paths = extract_paths(&payload);
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0], "C:\\a.txt");
        assert_eq!(paths[1], "C:\\b.txt");
    }

    #[test]
    fn chinese_path_utf16_le_encoded() {
        // 中文 path: C:\测试\文件.txt
        let path = "C:\\测试\\文件.txt";
        let payload = build_hdrop_payload(&[path.to_string()]);
        let paths = extract_paths(&payload);
        assert_eq!(paths, vec![path.to_string()]);
    }

    #[test]
    fn empty_path_list_produces_terminator_only_body() {
        // Even with no paths, header + list terminator should be valid.
        let payload = build_hdrop_payload(&[]);
        assert_eq!(payload.len(), 22); // 20 header + 2-byte terminator
        let paths = extract_paths(&payload);
        assert!(paths.is_empty());
    }
}

/// Whether this process was launched with `--minimized` (as the autostart entry
/// does). The frontend skips revealing the window in that case and leaves the app
/// in the tray.
#[tauri::command]
pub fn started_minimized() -> bool {
    crate::global_state::is_started_minimized()
}