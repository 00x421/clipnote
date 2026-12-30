// SPDX-License-Identifier: GPL-3.0-or-later
/// Read HTML content from the clipboard (Windows-only, uses CF_HTML format).
#[cfg(target_os = "windows")]
pub fn get_clipboard_html() -> Option<String> {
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
                    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                    String::from_utf8(bytes[..end].to_vec()).ok()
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
pub fn get_clipboard_html() -> Option<String> {
    None
}

/// Strip the CF_HTML header (Version:0.9 ... StartHTML:... EndHTML:...) and
/// extract the fragment between <!--StartFragment--> and <!--EndFragment-->.
/// If no fragment markers, extract between StartHTML/EndHTML offsets.
pub fn clean_html_fragment(raw: &str) -> String {
    if let (Some(start), Some(end)) = (raw.find("<!--StartFragment-->"), raw.find("<!--EndFragment-->")) {
        let fragment_start = start + "<!--StartFragment-->".len();
        return raw[fragment_start..end].trim().to_string();
    }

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

    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_fragment_markers() {
        let raw = "Version:0.9\n<!--StartFragment--><b>Hello</b><!--EndFragment-->";
        assert_eq!(clean_html_fragment(raw), "<b>Hello</b>");
    }

    #[test]
    fn strip_cf_html_header() {
        let raw = "Version:0.9\nStartHTML:36\nEndHTML:52\n<html><b>Hi</b></html>";
        let result = clean_html_fragment(raw);
        assert!(result.contains("<b>Hi</b>"));
    }

    #[test]
    fn plain_html_unchanged() {
        let raw = "<p>Just a paragraph</p>";
        assert_eq!(clean_html_fragment(raw), raw);
    }
}
