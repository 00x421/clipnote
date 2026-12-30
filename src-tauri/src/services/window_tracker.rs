// SPDX-License-Identifier: GPL-3.0-or-later
use crate::global_state::LAST_ACTIVE_HWND;
use log::warn;
use std::path::Path;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, WindowFromPoint,
    EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT,
};
use windows::core::PWSTR;

#[derive(Debug, Clone, Default)]
pub struct AppInfo {
    pub app_name: String,
    pub exe_path: Option<String>,
}

fn unknown() -> AppInfo {
    AppInfo { app_name: "System".to_string(), exe_path: None }
}

/// Extract a meaningful app name from a window title.
fn extract_name_from_title(title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() { return None; }

    let parts: Vec<&str> = title.split(" - ").collect();
    if parts.len() >= 2 {
        let last = parts.last().unwrap().trim();
        if last.len() < 30 && !last.contains('/') && !last.contains('\\') {
            return Some(last.to_string());
        }
        let first = parts.first().unwrap().trim();
        if first.len() < 30 && !first.contains('/') && !first.contains('\\') {
            return Some(first.to_string());
        }
    }

    if title.len() < 30 {
        Some(title.to_string())
    } else {
        None
    }
}

fn resolve_from_hwnd(hwnd: HWND) -> Option<AppInfo> {
    if hwnd.0.is_null() { return None; }

    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 { return None; }

        // Try process path resolution
        if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 512];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut size);
            if ok.is_ok() && size > 0 {
                let path_str = String::from_utf16_lossy(&buf[..size as usize]);
                return Some(AppInfo {
                    app_name: Path::new(&path_str)
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("System")
                        .to_string(),
                    exe_path: Some(path_str),
                });
            }
        } else {
            warn!("OpenProcess failed for pid={}, trying window title fallback", pid);
        }

        // Fallback: use window title when process resolution fails
        let mut title_buf = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        if title_len > 0 {
            let title = String::from_utf16_lossy(&title_buf[..title_len as usize]);
            if let Some(name) = extract_name_from_title(&title) {
                return Some(AppInfo {
                    app_name: name,
                    exe_path: None,
                });
            }
        }

        None
    }
}

fn is_own_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() { return false; }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)); }
    pid != 0 && pid == unsafe { GetCurrentProcessId() }
}

/// Walk up from a child HWND to its top-level window via GetParent.
fn get_ancestor(hwnd: HWND) -> HWND {
    unsafe {
        let mut current = hwnd;
        for _ in 0..16 {
            let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(current)
                .unwrap_or(HWND::default());
            if parent.0.is_null() { break; }
            current = parent;
        }
        current
    }
}

fn is_system_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() { return true; }
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len == 0 { return false; }
    let class = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        class.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "TrayNotifyWnd"
            | "NotifyIconOverflowWindow" | "ReBarWindow32" | "MSTaskSwWClass"
            | "Button" | "ImmersiveLauncher" | "ShellExperienceHost"
            | "TaskSwitcherWnd" | "MultitaskingViewFrame"
    )
}

/// Multi-level fallback: ClipboardOwner → Foreground → Cursor → LAST_ACTIVE_HWND
pub fn get_source_app_info() -> AppInfo {
    unsafe {
        // Level 1: Clipboard owner
        // Note: windows crate wraps NULL HWND as Err — treat as "no owner".
        let owner = windows::Win32::System::DataExchange::GetClipboardOwner()
            .unwrap_or(HWND::default());
        if !owner.0.is_null() && !is_own_window(owner) {
            if let Some(info) = resolve_from_hwnd(owner) {
                return info;
            }
        }

        // Level 2: Foreground window
        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            if !is_own_window(fg) && !is_system_window(fg) {
                if let Some(info) = resolve_from_hwnd(fg) {
                    return info;
                }
            } else if is_own_window(fg) {
                // Level 2b: Our own window is foreground.
                // Check what window is under the mouse cursor — the user likely
                // clicked "copy" in a non-activating window (e.g. another clipboard manager).
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let cursor_hwnd = WindowFromPoint(pt);
                if !cursor_hwnd.0.is_null() && !is_own_window(cursor_hwnd) {
                    let top_level = get_ancestor(cursor_hwnd);
                    if let Some(info) = resolve_from_hwnd(top_level) {
                        return info;
                    }
                }
            }
        }

        // Level 3: Last tracked active window (via WinEvent hook)
        let last = LAST_ACTIVE_HWND.load(Ordering::SeqCst);
        if last != 0 {
            if let Some(info) = resolve_from_hwnd(HWND(last as *mut core::ffi::c_void)) {
                return info;
            }
        }

        unknown()
    }
}

pub fn start_window_tracking() {
    std::thread::spawn(|| {
        unsafe {
            let _hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(event_hook_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
                windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
            }
        }
    });
}

unsafe extern "system" fn event_hook_callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _dw_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && !hwnd.0.is_null() {
        if !unsafe { IsWindowVisible(hwnd).as_bool() } { return; }
        if is_own_window(hwnd) { return; }
        if is_system_window(hwnd) { return; }
        LAST_ACTIVE_HWND.store(hwnd.0 as usize, Ordering::SeqCst);
    }
}
