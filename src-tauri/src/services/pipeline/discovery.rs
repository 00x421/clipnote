// SPDX-License-Identifier: GPL-3.0-or-later
use arboard::Clipboard;

use super::RawClipboardContent;

/// Extract raw content from the OS clipboard.
/// Priority: image > files (CF_HDROP) > text.
pub fn discover() -> Option<RawClipboardContent> {
    let mut clipboard = match Clipboard::new() {
        Ok(c) => c,
        Err(_) => return None,
    };

    // Check image first (pixel data)
    if let Ok(image) = clipboard.get_image() {
        return Some(RawClipboardContent::Image {
            rgba: image.bytes.to_vec(),
            width: image.width,
            height: image.height,
        });
    }

    // Check file references (CF_HDROP) — when copying files in Explorer
    if let Some(paths) = get_file_drop_paths() {
        match paths.len() {
            0 => {}
            1 => return Some(RawClipboardContent::Text(paths.into_iter().next().unwrap())),
            _ => return Some(RawClipboardContent::Files(paths)),
        }
    }

    // Check text
    if let Ok(content) = clipboard.get_text() {
        let content = content.trim().to_string();
        if !content.is_empty() {
            return Some(RawClipboardContent::Text(content));
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn get_file_drop_paths() -> Option<Vec<String>> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }

        let result = (|| -> Option<Vec<String>> {
            let handle = GetClipboardData(0x000F_u32).ok()?; // CF_HDROP = 15
            let hglobal = HGLOBAL(handle.0 as *mut _);
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() {
                return None;
            }

            let hdrop = HDROP(ptr);
            let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
            if count == 0 {
                let _ = GlobalUnlock(hglobal);
                return None;
            }

            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; (len as usize) + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                if let Ok(s) = String::from_utf16(&buf[..len as usize]) {
                    paths.push(s);
                }
            }

            let _ = GlobalUnlock(hglobal);
            Some(paths)
        })();

        let _ = CloseClipboard();
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn get_file_drop_paths() -> Option<Vec<String>> {
    None
}
