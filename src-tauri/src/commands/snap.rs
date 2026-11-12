use std::sync::atomic::Ordering;
use tauri::Manager;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetLayeredWindowAttributes, WINDOW_LONG_PTR_INDEX,
    LWA_ALPHA,
};
#[cfg(target_os = "windows")]
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
#[cfg(target_os = "windows")]
const WS_EX_LAYERED: isize = 0x0008_0000;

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

/// Make the window fully transparent (alpha=0) for invisible pill mode
#[cfg(target_os = "windows")]
fn set_window_alpha(hwnd: HWND, alpha: u8) {
    unsafe {
        let index = WINDOW_LONG_PTR_INDEX(-20);
        let style = GetWindowLongPtrW(hwnd, index);
        if alpha < 255 {
            SetWindowLongPtrW(hwnd, index, style | WS_EX_LAYERED);
        } else {
            SetWindowLongPtrW(hwnd, index, style & !WS_EX_LAYERED);
        }
        let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), alpha, LWA_ALPHA);
    }
}

/// Click-through for the collapsed pill.
///
/// `SetLayeredWindowAttributes(alpha = 0)` only makes the window invisible; it
/// still hit-tests, so a 2px strip pinned to the screen edge would eat the clicks
/// that belong to whatever is underneath — Win11's "show desktop" corner and the
/// resize border of a window touching the edge. The hover-to-expand path reads the
/// cursor position directly (`GetCursorPos`), so it keeps working without hits.
#[cfg(target_os = "windows")]
const WS_EX_TRANSPARENT: isize = 0x0000_0020;

#[cfg(target_os = "windows")]
fn set_click_through(hwnd: HWND, on: bool) {
    unsafe {
        let index = WINDOW_LONG_PTR_INDEX(-20);
        let style = GetWindowLongPtrW(hwnd, index);
        let new_style = if on {
            style | WS_EX_TRANSPARENT
        } else {
            style & !WS_EX_TRANSPARENT
        };
        SetWindowLongPtrW(hwnd, index, new_style);
    }
}

fn get_work_area(window: &tauri::WebviewWindow) -> Result<(f64, f64, f64, f64), String> {
    let monitor = window.current_monitor().map_err(|e| e.to_string())?
        .ok_or("No current monitor")?;
    let scale = monitor.scale_factor();
    let wa = monitor.work_area();
    let x = wa.position.x as f64 / scale;
    let y = wa.position.y as f64 / scale;
    let w = wa.size.width as f64 / scale;
    let h = wa.size.height as f64 / scale;
    Ok((x, y, w, h))
}

/// Compute snap panel geometry: (x, y, width, height)
fn snap_geometry(edge: &str, wa_x: f64, wa_y: f64, wa_w: f64, wa_h: f64) -> (f64, f64, f64, f64) {
    let overlap = 12.0_f64; // extend past screen edges to hide Win11 rounded corners
    match edge {
        "bottom" => {
            let h = 200.0_f64;
            (wa_x - overlap, wa_y + wa_h - h, wa_w + overlap * 2.0, h)
        }
        "top" => {
            let h = 200.0_f64;
            (wa_x - overlap, wa_y - overlap, wa_w + overlap * 2.0, h + overlap)
        }
        _ => {
            // "right" (default)
            let w = 360.0_f64;
            (wa_x + wa_w - w, wa_y - overlap, w + overlap, wa_h + overlap * 2.0)
        }
    }
}

/// Bumped on every reveal decision. A pending watchdog compares against the
/// generation it was spawned with, so it can never lift the gate of a later enter.
static SNAP_REVEAL_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const REVEAL_WATCHDOG_MS: u64 = 700;

fn reveal_window(app: &tauri::AppHandle) {
    #[cfg(target_os = "windows")]
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(raw) = window.hwnd() {
            set_window_alpha(HWND(raw.0), 255);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

/// Lift the alpha gate once the panel has painted a complete frame.
///
/// The frontend calls this from `useSnapMode` two animation frames after the panel
/// has been handed to React, which is the earliest point at which the revealed
/// window shows the whole panel instead of an empty translucent shell.
#[tauri::command]
pub fn snap_reveal(app: tauri::AppHandle) -> Result<(), String> {
    // Invalidate any watchdog still waiting for this enter.
    SNAP_REVEAL_GEN.fetch_add(1, Ordering::SeqCst);
    reveal_window(&app);
    Ok(())
}

#[tauri::command]
pub fn snap_enter(app: tauri::AppHandle, edge: String) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    let (wa_x, wa_y, wa_w, wa_h) = get_work_area(&window)?;
    let edge = if ["right", "bottom", "top"].contains(&edge.as_str()) { edge.as_str() } else { "right" };

    // Save current geometry before switching to snap layout (only on first entry from normal mode)
    {
        let mut geo = crate::global_state::PRE_SNAP_GEOMETRY.lock().unwrap_or_else(|e| e.into_inner());
        if geo.is_none() {
            if let Ok(size) = window.outer_size() {
                if let Ok(pos) = window.outer_position() {
                    let sf = window.scale_factor().unwrap_or(1.0);
                    *geo = Some((
                        pos.x as f64 / sf,
                        pos.y as f64 / sf,
                        size.width as f64 / sf,
                        size.height as f64 / sf,
                    ));
                }
            }
        }
    }

    let (px, py, pw, ph) = snap_geometry(edge, wa_x, wa_y, wa_w, wa_h);

    // Final geometry first, reveal second: no wrong-sized frame is ever visible.
    window.set_size(tauri::LogicalSize::new(pw, ph)).map_err(|e| e.to_string())?;
    window.set_position(tauri::LogicalPosition::new(px, py)).map_err(|e| e.to_string())?;
    window.set_always_on_top(true).map_err(|e| e.to_string())?;
    window.set_skip_taskbar(true).map_err(|e| e.to_string())?;
    window.set_resizable(false).map_err(|e| e.to_string())?;
    window.set_focusable(true).map_err(|e| e.to_string())?;

    // Alpha gate: the window is shown but composited fully transparent, so Chromium
    // treats the page as visible and rasters it at full rate while the user sees
    // nothing. `snap_reveal` lifts the gate once the panel has painted a whole
    // frame. Without it the first presented frame carries only the cheap layers —
    // the translucent surface fill and the border — while text and cards rasterize
    // a frame or two later, which is what showed an empty mask ahead of the content.
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_no_activate(HWND(hwnd.0), false);
        set_click_through(HWND(hwnd.0), false);
        set_window_alpha(HWND(hwnd.0), 0);
    }

    // Shown, not yet visible: the alpha gate above keeps the first frames off screen.
    window.show().map_err(|e| e.to_string())?;

    // If the webview never reports its first frame, do not leave an invisible window
    // sitting on top of the desktop.
    let gen = SNAP_REVEAL_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(REVEAL_WATCHDOG_MS));
        if SNAP_REVEAL_GEN.load(Ordering::SeqCst) == gen {
            reveal_window(&handle);
        }
    });

    Ok(())
}

#[tauri::command]
pub fn snap_collapse(app: tauri::AppHandle, edge: String) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    // The edge is not needed to hide the window; it stays in the signature because
    // the frontend passes it (and a future appbar backend will use it).
    let _ = edge;

    // This enter is over: cancel any watchdog still waiting to lift its alpha gate.
    SNAP_REVEAL_GEN.fetch_add(1, Ordering::SeqCst);

    // Hide rather than shrink to an invisible 2px strip. A visible-but-transparent
    // window still hit-tests, which is exactly what made the edge eat clicks and
    // react to hovers; a hidden window does not exist for the mouse at all. Reveal
    // is driven by the edge watcher polling GetCursorPos, which needs no window.
    window.hide().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn snap_restore(app: tauri::AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;

    let mut geo = crate::global_state::PRE_SNAP_GEOMETRY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((x, y, w, h)) = geo.take() {
        window.set_size(tauri::LogicalSize::new(w, h)).map_err(|e| e.to_string())?;
        window.set_position(tauri::LogicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    } else {
        // Fallback to default window size from tauri.conf.json
        window.set_size(tauri::LogicalSize::new(600.0, 500.0)).map_err(|e| e.to_string())?;
        window.center().map_err(|e| e.to_string())?;
    }
    window.set_always_on_top(false).map_err(|e| e.to_string())?;
    window.set_skip_taskbar(false).map_err(|e| e.to_string())?;
    window.set_resizable(true).map_err(|e| e.to_string())?;
    window.set_focusable(true).map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_no_activate(HWND(hwnd.0), false);
        set_window_alpha(HWND(hwnd.0), 255);
        set_click_through(HWND(hwnd.0), false);
    }
    // The panel may be hidden (collapsed), so restoring has to reveal it again.
    window.show().map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn get_screen_info(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    let (x, y, w, h) = get_work_area(&window)?;
    Ok(serde_json::json!({ "x": x, "y": y, "width": w, "height": h }))
}

#[tauri::command]
pub fn snap_watch_start(app: tauri::AppHandle, edge: String) -> Result<(), String> {
    crate::services::edge_watcher::start_edge_watcher(app, edge);
    Ok(())
}

#[tauri::command]
pub fn snap_watch_stop() -> Result<(), String> {
    crate::services::edge_watcher::stop_edge_watcher();
    Ok(())
}
