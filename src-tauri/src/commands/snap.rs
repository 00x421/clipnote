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

/// How long the panel takes to slide in. Short enough to feel immediate, long
/// enough to read as motion instead of a teleport.
const SLIDE_MS: u64 = 140;
const SLIDE_STEPS: u64 = 9;

/// Where the panel starts from: just outside the edge it belongs to, so the first
/// visible frame is already in motion.
fn slide_origin(edge: &str, px: f64, py: f64, pw: f64, ph: f64) -> (f64, f64) {
    match edge {
        "bottom" => (px, py + ph),
        "top" => (px, py - ph),
        _ => (px + pw, py),
    }
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

/// Walk the window from `from` to `to` in a few steps.
///
/// Only the position animates: resizing a WebView2 window every frame costs far
/// more than moving it, and the size is already final before the first frame.
fn slide_to(window: tauri::WebviewWindow, from: (f64, f64), to: (f64, f64)) {
    std::thread::spawn(move || {
        for step in 1..=SLIDE_STEPS {
            let t = ease_out(step as f64 / SLIDE_STEPS as f64);
            let x = from.0 + (to.0 - from.0) * t;
            let y = from.1 + (to.1 - from.1) * t;
            if window
                .set_position(tauri::LogicalPosition::new(x, y))
                .is_err()
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(SLIDE_MS / SLIDE_STEPS));
        }
        // Land exactly on the target even if a step was dropped.
        let _ = window.set_position(tauri::LogicalPosition::new(to.0, to.1));
    });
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

    // Size and style first, then reveal off-screen and slide in. Showing a
    // wrong-sized window, or teleporting it straight into place, is what made the
    // panel feel abrupt.
    window.set_size(tauri::LogicalSize::new(pw, ph)).map_err(|e| e.to_string())?;
    window.set_always_on_top(true).map_err(|e| e.to_string())?;
    window.set_skip_taskbar(true).map_err(|e| e.to_string())?;
    window.set_resizable(false).map_err(|e| e.to_string())?;
    window.set_focusable(true).map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_no_activate(HWND(hwnd.0), false);
        set_click_through(HWND(hwnd.0), false);
        set_window_alpha(HWND(hwnd.0), 255);
    }

    let origin = slide_origin(edge, px, py, pw, ph);
    window
        .set_position(tauri::LogicalPosition::new(origin.0, origin.1))
        .map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    slide_to(window, origin, (px, py));

    Ok(())
}

#[tauri::command]
pub fn snap_collapse(app: tauri::AppHandle, edge: String) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    // The edge is not needed to hide the window; it stays in the signature because
    // the frontend passes it (and a future appbar backend will use it).
    let _ = edge;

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
