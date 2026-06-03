use tauri::Manager;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, WINDOW_LONG_PTR_INDEX};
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

#[tauri::command]
pub fn snap_enter(app: tauri::AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    let (wa_x, wa_y, wa_w, wa_h) = get_work_area(&window)?;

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

    let panel_w = 360.0_f64;

    let _ = window.show();
    window.set_size(tauri::LogicalSize::new(panel_w, wa_h)).map_err(|e| e.to_string())?;
    window.set_position(tauri::LogicalPosition::new(wa_x + wa_w - panel_w, wa_y)).map_err(|e| e.to_string())?;
    window.set_always_on_top(true).map_err(|e| e.to_string())?;
    window.set_skip_taskbar(true).map_err(|e| e.to_string())?;
    window.set_resizable(false).map_err(|e| e.to_string())?;
    window.set_focusable(true).map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_no_activate(HWND(hwnd.0), false);
    }

    Ok(())
}

#[tauri::command]
pub fn snap_collapse(app: tauri::AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    let (wa_x, wa_y, wa_w, wa_h) = get_work_area(&window)?;

    let edge_w = 12.0_f64;

    let _ = window.show();
    window.set_size(tauri::LogicalSize::new(edge_w, wa_h)).map_err(|e| e.to_string())?;
    window.set_position(tauri::LogicalPosition::new(wa_x + wa_w - edge_w, wa_y)).map_err(|e| e.to_string())?;
    window.set_focusable(false).map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_no_activate(HWND(hwnd.0), true);
    }

    Ok(())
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
    }

    Ok(())
}

#[tauri::command]
pub fn get_screen_info(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    let (_, _, w, h) = get_work_area(&window)?;
    Ok(serde_json::json!({ "width": w, "height": h }))
}
