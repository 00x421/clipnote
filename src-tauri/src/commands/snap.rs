use std::sync::atomic::Ordering;
use tauri::{Emitter, Manager};

use crate::domain::window_mode::{self, Edge, WindowMode};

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

/// Whether the current window should be recorded as "the geometry to come back
/// to".
///
/// Split out from the command so the decision can be tested without a window: it
/// is the difference between a recoverable and an unrecoverable bug. Recording a
/// panel-sized window as the user's geometry makes every later restore faithfully
/// restore panel dimensions, which is what a window stuck at panel size looks like.
fn should_snapshot(already_saved: bool, window: (u32, u32), panel: Option<(u32, u32)>) -> bool {
    if already_saved {
        return false;
    }
    match panel {
        // A tolerance of two pixels absorbs the rounding in DPI conversion without
        // accepting a genuinely different size.
        Some((panel_w, panel_h)) => {
            !(window.0.abs_diff(panel_w) <= 2 && window.1.abs_diff(panel_h) <= 2)
        }
        None => true,
    }
}

/// The physical size `snap_geometry` gives this edge.
///
/// Used to recognise a window that is still parked as a panel: recording that as
/// the user's geometry is what turned a restore that once failed into a window
/// permanently stuck at panel size.
fn panel_physical_size(window: &tauri::WebviewWindow, edge: Edge) -> Option<(u32, u32)> {
    let (wa_x, wa_y, wa_w, wa_h) = get_work_area(window).ok()?;
    let (_, _, w, h) = snap_geometry(edge.as_str(), wa_x, wa_y, wa_w, wa_h);
    let scale = window.scale_factor().ok()?;
    Some((
        (w * scale).round().max(0.0) as u32,
        (h * scale).round().max(0.0) as u32,
    ))
}

/// Append one line to `snap-diag.log` in the data directory.
///
/// A release build has no console, so `log::info!` from a snap session is
/// invisible after the fact and the only feedback loop was "it still looks
/// wrong". This stays tiny and best-effort: a diagnostic must never be able to
/// break the feature it observes.
fn diag(message: impl AsRef<str>) {
    let path = crate::global_state::get_current_data_dir().join("snap-diag.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 64 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let stamp = chrono::Local::now().format("%H:%M:%S%.3f");
        let _ = writeln!(file, "{stamp} {}", message.as_ref());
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

/// Make the main window opaque again.
///
/// `snap_enter` composites the window at alpha 0 until `snap_reveal` lifts the
/// gate, and every path that shows the window outside this command (tray click,
/// global hotkey) has to lift it first: a collapse inside the reveal window
/// cancels the watchdog, which would otherwise leave alpha at 0 and paint an
/// invisible shell the next time the window is shown.
pub fn force_opaque(app: &tauri::AppHandle) {
    reveal_window(app);
}

/// Present the main window as a normal window.
///
/// Every path that shows the window outside `snap_enter` goes through this. A
/// window left in snap/pill mode renders a collapsed panel (every child is
/// `display: none`) behind a lifted alpha gate, and it is still always-on-top
/// with hit testing on — a plain `show()` presented an invisible strip that
/// swallowed the clicks meant for whatever was underneath. Make it opaque, tell
/// the frontend to leave snap mode, and only then show it.
pub fn reveal_main_window(app: &tauri::AppHandle) {
    force_opaque(app);
    let _ = app.emit("show-main-window", ());
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Restores a window mode when it goes out of scope, unless committed.
///
/// Entering and restoring both move the window before the mode can be considered
/// settled, and every call in between can fail (`?`). Without this a single
/// failed enter left the mode set for the rest of the session, which disabled
/// drag-to-top docking for good. This one type covers both directions: enter
/// commits on success, restore simply never commits and lands on `Normal`.
struct RevertMode {
    target: WindowMode,
    armed: bool,
}

impl RevertMode {
    fn new(target: WindowMode) -> Self {
        RevertMode { target, armed: true }
    }

    /// The operation completed: leave the mode where it is.
    fn commit(mut self) {
        self.armed = false;
    }
}

impl Drop for RevertMode {
    fn drop(&mut self) {
        if self.armed {
            window_mode::force(self.target);
        }
    }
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
    let edge = Edge::parse(&edge);

    // A stale dock (the window was dragged to the top earlier) must not keep its
    // poll loop fighting the panel over this window. Its sliver geometry is not a
    // user position, so skip the pre-snap save when a dock existed. The table
    // refuses `Docked -> Snap` for the same reason: one owner at a time.
    let was_docked = crate::services::top_snap::force_standdown();

    // Claim the window before the first move: the panel's set_size/set_position
    // emit Moved events, and top_snap's debounced try_dock would otherwise read a
    // panel parked at the top edge as a drag-to-dock ~250 ms later and slide the
    // open panel off screen.
    let from = window_mode::transition(WindowMode::Snap(edge))?;
    let revert = RevertMode::new(from);

    // Snapshot what the window looked like as an ordinary window. Three guards
    // keep a panel from ever being recorded as the user's geometry, because that
    // is unrecoverable: a later restore would faithfully restore panel size.
    //   * a stale dock means the sliver on screen is not a user position;
    //   * an existing snapshot means this is a re-enter (pill -> snap), not a
    //     fresh one, so the original position must not be overwritten;
    //   * a window whose size already equals the panel geometry is a leftover
    //     from a restore that did not finish.
    if !was_docked {
        let size = window.outer_size().ok();
        let pos = window.outer_position().ok();
        match (size, pos) {
            (Some(size), Some(pos)) => {
                let panel = panel_physical_size(&window, edge);

                let mut geo = crate::global_state::PRE_SNAP_GEOMETRY
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if should_snapshot(geo.is_some(), (size.width, size.height), panel) {
                    let pinned = window.is_always_on_top().unwrap_or(false);
                    *geo = Some(crate::global_state::PreSnapGeometry {
                        x: pos.x,
                        y: pos.y,
                        width: size.width,
                        height: size.height,
                        pinned,
                    });
                    diag(format!(
                        "enter: saved {}x{} at ({}, {}) pinned={pinned}",
                        size.width, size.height, pos.x, pos.y
                    ));
                } else {
                    diag(format!(
                        "enter: not saving (already_saved={}) window {}x{}",
                        geo.is_some(),
                        size.width,
                        size.height
                    ));
                }
            }
            _ => diag("enter: could not read the window geometry, nothing saved"),
        }
    } else {
        diag("enter: skipped the save because a top dock was active");
    }

    let (px, py, pw, ph) = snap_geometry(edge.as_str(), wa_x, wa_y, wa_w, wa_h);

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

    // Every fallible window call above has succeeded: the panel owns the window
    // until `snap_restore` clears the flag.
    revert.commit();
    Ok(())
}

#[tauri::command]
pub fn snap_collapse(app: tauri::AppHandle, edge: String) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;
    // The mode knows which edge the panel is on; the argument is only a fallback
    // for the case where the two have already drifted apart.
    let edge = window_mode::mode().edge().unwrap_or_else(|| Edge::parse(&edge));
    // Hiding the window is the point of a collapse, so a refused transition (the
    // frontend and the backend drifted apart) must not leave a visible panel on
    // screen: record it and keep hiding.
    if let Err(e) = window_mode::transition(WindowMode::Pill(edge)) {
        log::warn!("snap_collapse: {}", e);
    }

    // This enter is over: cancel any watchdog still waiting to lift its alpha gate.
    SNAP_REVEAL_GEN.fetch_add(1, Ordering::SeqCst);

    // Hide rather than shrink to an invisible 2px strip. A visible-but-transparent
    // window still hit-tests, which is exactly what made the edge eat clicks and
    // react to hovers; a hidden window does not exist for the mouse at all. Reveal
    // is driven by the edge watcher polling GetCursorPos, which needs no window.
    // Put the gate back before hiding: the watchdog cancelled above would
    // otherwise leave alpha at 0, so the next show() (tray click, hotkey) would
    // present a fully transparent window.
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_window_alpha(HWND(hwnd.0), 255);
    }

    window.hide().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn snap_restore(app: tauri::AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;

    // Restoring always ends on `Normal`. The guard forces that even when a window
    // call below fails, so a half-finished restore cannot leave the window
    // claimed and drag-to-top docking dead for the rest of the session.
    let _finish = RevertMode::new(WindowMode::Normal);

    // Taken, not read: the snapshot describes one snap session and must not be
    // applied twice. If a call below fails the snapshot is gone rather than
    // stale, and `snap_enter`'s panel guard keeps the leftover panel geometry
    // from being recorded as the user's — the next exit then falls back to the
    // configured size instead of restoring panel dimensions forever.
    let saved = {
        let mut geo = crate::global_state::PRE_SNAP_GEOMETRY
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        geo.take()
    };
    let before = window.outer_size().ok();

    // Geometry before styles. `set_resizable` and `set_skip_taskbar` repaint the
    // frame (SWP_FRAMECHANGED), and a frame repaint between the two calls can
    // clamp or discard the size that was just set.
    window.set_resizable(true).map_err(|e| e.to_string())?;

    let pinned = match saved {
        Some(geometry) => {
            // Physical pixels, matching what `outer_size` / `outer_position`
            // return: no logical round trip, so no DPI rounding drift.
            window
                .set_size(tauri::PhysicalSize::new(geometry.width, geometry.height))
                .map_err(|e| e.to_string())?;
            window
                .set_position(tauri::PhysicalPosition::new(geometry.x, geometry.y))
                .map_err(|e| e.to_string())?;
            diag(format!(
                "restore: applied {}x{} at ({}, {}) pinned={}",
                geometry.width, geometry.height, geometry.x, geometry.y, geometry.pinned
            ));
            geometry.pinned
        }
        None => {
            // Nothing to restore: use the size the app starts with, read from
            // `tauri.conf.json` rather than a hard-coded literal. The old literal
            // said 600×500 while the config said 520×440, so this path resized
            // the window to a size it had never been.
            let default_size = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .map(|w| (w.width, w.height));
            if let Some((w, h)) = default_size {
                window
                    .set_size(tauri::LogicalSize::new(w, h))
                    .map_err(|e| e.to_string())?;
            }
            window.center().map_err(|e| e.to_string())?;
            diag("restore: no saved geometry, used the configured size and centered");
            false
        }
    };

    window.set_skip_taskbar(false).map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_window_alpha(HWND(hwnd.0), 255);
        set_click_through(HWND(hwnd.0), false);
    }
    // The panel may be hidden (collapsed), so restoring has to reveal it again.
    window.show().map_err(|e| e.to_string())?;

    // Pinned is part of "what the window looked like": `snap_enter` clears it, so
    // leaving it cleared would hand back an unpinned window whose title bar still
    // shows the pin as active. One implementation, shared with the pin button.
    let _ = crate::commands::quick_panel::set_window_pinned(app.clone(), pinned);
    if !pinned {
        let _ = window.set_focus();
    }

    let after = window.outer_size().ok();
    diag(format!(
        "restore: size {} -> {}",
        describe(before),
        describe(after)
    ));
    Ok(())
}

fn describe(size: Option<tauri::PhysicalSize<u32>>) -> String {
    match size {
        Some(s) => format!("{}x{}", s.width, s.height),
        None => "?".into(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL_TOP: (u32, u32) = (1936, 212);

    #[test]
    fn an_ordinary_window_is_recorded() {
        assert!(should_snapshot(false, (520, 440), Some(PANEL_TOP)));
    }

    #[test]
    fn a_panel_sized_window_is_never_recorded() {
        // This is the unrecoverable case: recording the panel as the user's
        // geometry makes every later restore put the panel size back.
        assert!(!should_snapshot(false, PANEL_TOP, Some(PANEL_TOP)));
    }

    #[test]
    fn a_size_within_rounding_tolerance_still_counts_as_the_panel() {
        assert!(!should_snapshot(false, (1936, 213), Some(PANEL_TOP)));
        assert!(!should_snapshot(false, (1935, 211), Some(PANEL_TOP)));
    }

    #[test]
    fn a_clearly_different_size_is_recorded() {
        // Taller than the panel by more than the tolerance: a real window.
        assert!(should_snapshot(false, (1936, 300), Some(PANEL_TOP)));
        // Same height but a normal width: also a real window.
        assert!(should_snapshot(false, (520, 212), Some(PANEL_TOP)));
    }

    #[test]
    fn an_existing_snapshot_is_never_overwritten() {
        // A re-enter (pill -> snap) must keep the original position, otherwise the
        // first exit would "restore" the panel it was already showing.
        assert!(!should_snapshot(true, (520, 440), Some(PANEL_TOP)));
        assert!(!should_snapshot(true, PANEL_TOP, Some(PANEL_TOP)));
    }

    #[test]
    fn an_unknown_panel_size_still_allows_a_snapshot() {
        // If the work area could not be read there is nothing to compare against;
        // recording something is better than losing the window's position.
        assert!(should_snapshot(false, (520, 440), None));
    }
}
