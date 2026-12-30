// SPDX-License-Identifier: GPL-3.0-or-later
use crate::global_state::LAST_ACTIVE_HWND;
use crate::services::pipeline;
use crate::commands::system::write_html_and_text;
use arboard::Clipboard;
use base64::Engine;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{Emitter, Manager};

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, SW_RESTORE,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Threading::AttachThreadInput;

#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX;
#[cfg(target_os = "windows")]
const WS_EX_NOACTIVATE: isize = 0x0800_0000;

#[cfg(target_os = "windows")]
fn set_no_activate(hwnd: HWND, on: bool) {
    unsafe {
        let index = WINDOW_LONG_PTR_INDEX(-20);
        let style = GetWindowLongPtrW(hwnd, index);
        let new_style = if on {
            style | WS_EX_NOACTIVATE
        } else {
            style & !WS_EX_NOACTIVATE
        };
        SetWindowLongPtrW(hwnd, index, new_style);
    }
}

#[cfg(target_os = "windows")]
fn force_set_foreground(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return;
        }

        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }

        let fg_tid = GetWindowThreadProcessId(fg, None);
        let target_tid = GetWindowThreadProcessId(hwnd, None);

        if fg_tid != 0 && target_tid != 0 && fg_tid != target_tid {
            let _ = AttachThreadInput(fg_tid, target_tid, true);
            let _ = SetForegroundWindow(hwnd);
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = BringWindowToTop(hwnd);
            let _ = AttachThreadInput(fg_tid, target_tid, false);
        } else {
            let _ = SetForegroundWindow(hwnd);
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = BringWindowToTop(hwnd);
        }
    }
}

#[cfg(target_os = "windows")]
fn release_modifiers() {
    unsafe {
        let release = [
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } } },
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_RWIN, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } } },
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } } },
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_SHIFT, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } } },
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_CONTROL, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } } },
        ];
        SendInput(&release, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(target_os = "windows")]
pub fn do_paste() {
    unsafe {
        let v_scan = MapVirtualKeyW(VK_V.0 as u32, MAPVK_VK_TO_VSC) as u16;
        let ctrl_scan = MapVirtualKeyW(VK_CONTROL.0 as u32, MAPVK_VK_TO_VSC) as u16;

        let key_down = [
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0), wScan: ctrl_scan, dwFlags: KEYEVENTF_SCANCODE, ..Default::default() } } },
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0), wScan: v_scan, dwFlags: KEYEVENTF_SCANCODE, ..Default::default() } } },
        ];
        SendInput(&key_down, std::mem::size_of::<INPUT>() as i32);
        std::thread::sleep(Duration::from_millis(50));

        let key_up = [
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0), wScan: v_scan, dwFlags: KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP, ..Default::default() } } },
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0), wScan: ctrl_scan, dwFlags: KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP, ..Default::default() } } },
        ];
        SendInput(&key_up, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn do_paste() {}

pub fn restore_foreground() {
    let hwnd_val = LAST_ACTIVE_HWND.load(Ordering::SeqCst);
    if hwnd_val != 0 {
        #[cfg(target_os = "windows")]
        {
            let hwnd = HWND(hwnd_val as *mut _);
            force_set_foreground(hwnd);
        }
    }
}

#[cfg(target_os = "windows")]
fn is_own_window_focused(app: &tauri::AppHandle) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(hwnd) = window.hwnd() {
            return fg.0 == hwnd.0;
        }
    }
    false
}

fn write_text_with_retry(content: &str) -> Result<(), String> {
    for _ in 0..5 {
        if let Ok(mut cb) = Clipboard::new() {
            if cb.set_text(content).is_ok() {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Err("Failed to write text to clipboard".into())
}

fn write_html_with_retry(html: &str, text: &str) -> Result<(), String> {
    for _ in 0..5 {
        if write_html_and_text(html, text).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Err("Failed to write HTML to clipboard".into())
}

fn write_image_with_retry(content: &str) -> Result<(), String> {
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
    let raw = rgba.as_raw().clone();
    // Mark the visual hash so the pipeline recognises this bitmap write as an
    // echo instead of storing it again (and re-saving it under attachments/).
    pipeline::mark_written_hash(crate::services::pipeline::image::visual_hash_of(&rgba) as i64);

    for _ in 0..5 {
        if let Ok(mut cb) = Clipboard::new() {
            let img_data = arboard::ImageData {
                width: w as usize,
                height: h as usize,
                bytes: raw.clone().into(),
            };
            if cb.set_image(img_data).is_ok() {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Err("Failed to write image to clipboard".into())
}

fn write_files_with_retry(paths: &[String]) -> Result<(), String> {
    for _ in 0..5 {
        if crate::commands::system::write_files_to_clipboard(paths).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Err("Failed to write files to clipboard".into())
}

/// Set window pinned mode: always_on_top + WS_EX_NOACTIVATE (prevents stealing focus)
#[tauri::command]
pub fn set_window_pinned(app: tauri::AppHandle, pinned: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_always_on_top(pinned);

        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = HWND(hwnd.0);
            set_no_activate(hwnd, pinned);
        }

        if pinned {
            let _ = window.set_focusable(false);
        } else {
            let _ = window.set_focusable(true);
        }
    }
    Ok(())
}

/// Unified paste: write clipboard → restore foreground → hide → Ctrl+V
#[tauri::command]
pub async fn paste_content(
    app: tauri::AppHandle,
    content: String,
    content_type: String,
    pinned: bool,
    html_content: Option<String>,
) -> Result<(), String> {
    // 0. Mark the echo hash before writing. Files hash their canonical
    // (trimmed/filtered/re-joined) form so it matches what transform_files
    // re-hashes after discovery reads the CF_HDROP back: raw stored content may
    // carry whitespace or empty lines that write_files_with_retry strips.
    let canonical_paths = || -> Vec<String> {
        content
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    match content_type.as_str() {
        "files" => pipeline::mark_written_hash(pipeline::echo_hash_files(&canonical_paths())),
        // Images are marked with their visual hash in write_image_with_retry,
        // where the pixels have already been decoded.
        "image" => {}
        _ => pipeline::mark_written_hash(pipeline::echo_hash_text(&content)),
    }

    // 1. Write to clipboard (with retry)
    if content_type == "files" {
        write_files_with_retry(&canonical_paths())?;
    } else if content_type == "image" {
        write_image_with_retry(&content)?;
    } else if let Some(html) = html_content.as_ref().filter(|h| !h.trim().is_empty()) {
        write_html_with_retry(html, &content)?;
    } else {
        write_text_with_retry(&content)?;
    }

    // 2. Restore previous foreground window WHILE we still own the foreground.
    //    SetForegroundWindow is restricted to the foreground process — any
    //    window modification (hide / set_focusable(false) / WS_EX_NOACTIVATE)
    //    can cause Windows to revoke our foreground privilege.
    restore_foreground();
    tokio::time::sleep(Duration::from_millis(150)).await;

    // 3. Verify foreground switched away from us, retry if needed
    #[cfg(target_os = "windows")]
    if is_own_window_focused(&app) {
        restore_foreground();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // 4. Now safe to modify our window
    if pinned {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focusable(false);
        }
    } else if let Some(window) = app.get_webview_window("main") {
        if window.hide().is_ok() {
            let _ = window.emit("main-hidden", ());
        }
    }

    // 5. Release stuck modifiers then simulate Ctrl+V
    #[cfg(target_os = "windows")]
    {
        release_modifiers();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    do_paste();

    // 6. For pinned mode, restore focus to target after paste
    if pinned {
        tokio::time::sleep(Duration::from_millis(30)).await;
        restore_foreground();
    }

    Ok(())
}
