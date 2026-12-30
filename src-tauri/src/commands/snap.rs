// SPDX-License-Identifier: GPL-3.0-or-later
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

/// Work area in logical pixels plus the scale factor it was divided by.
///
/// Both come from one monitor read: converting a logical panel size back to
/// physical pixels with a different scale is what made a panel-sized window stop
/// matching its own signature.
fn work_area_and_scale(
    window: &tauri::WebviewWindow,
) -> Result<(f64, f64, f64, f64, f64), String> {
    let monitor = window.current_monitor().map_err(|e| e.to_string())?
        .ok_or("No current monitor")?;
    let scale = monitor.scale_factor();
    let wa = monitor.work_area();
    let x = wa.position.x as f64 / scale;
    let y = wa.position.y as f64 / scale;
    let w = wa.size.width as f64 / scale;
    let h = wa.size.height as f64 / scale;
    Ok((x, y, w, h, scale))
}

fn get_work_area(window: &tauri::WebviewWindow) -> Result<(f64, f64, f64, f64), String> {
    let (x, y, w, h, _) = work_area_and_scale(window)?;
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
///
/// `panels` holds every edge's panel size, not just the one being entered: a
/// window left parked at the *other* edge by an earlier failed restore is just as
/// much a panel, and the user can switch `snap_edge` between the two.
fn should_snapshot(already_saved: bool, window: (u32, u32), panels: &[(u32, u32)]) -> bool {
    if already_saved {
        return false;
    }
    // A tolerance of two pixels absorbs the rounding in DPI conversion without
    // accepting a genuinely different size.
    let matches_a_panel = panels
        .iter()
        .any(|(w, h)| window.0.abs_diff(*w) <= 2 && window.1.abs_diff(*h) <= 2);
    !matches_a_panel
}

/// The physical *outer* size `snap_geometry` gives one edge at `scale`.
///
/// One definition for both sides of the comparison this feeds: `snap_enter`
/// resizes the window to exactly this, and `should_snapshot` /
/// `looks_like_a_panel` recognise it. Deriving the two independently is what let
/// a panel-sized window be mistaken for the user's geometry.
fn panel_size_for(edge: Edge, wa: (f64, f64, f64, f64), scale: f64) -> (u32, u32) {
    let (_, _, w, h) = snap_geometry(edge.as_str(), wa.0, wa.1, wa.2, wa.3);
    (
        (w * scale).round().max(0.0) as u32,
        (h * scale).round().max(0.0) as u32,
    )
}

/// Every edge's panel size in physical pixels on the current monitor.
fn panel_sizes(window: &tauri::WebviewWindow) -> Vec<(u32, u32)> {
    let Ok((wa_x, wa_y, wa_w, wa_h, scale)) = work_area_and_scale(window) else {
        return Vec::new();
    };
    let wa = (wa_x, wa_y, wa_w, wa_h);
    [Edge::Right, Edge::Top]
        .into_iter()
        .map(|edge| panel_size_for(edge, wa, scale))
        .collect()
}

/// The client size that makes the window's outer rect measure `outer`.
///
/// `set_size` sizes the client area, while `outer_size`, `PreSnapGeometry` and
/// the panel signatures are all outer rectangles. A `decorations: false` window
/// that is still resizable carries the invisible resize frame (18×10 px at
/// 125 %), so handing an outer size to `set_size` made the window that much
/// larger than asked every time.
fn inner_target(outer: (u32, u32), frame: (u32, u32)) -> (u32, u32) {
    (
        outer.0.saturating_sub(frame.0),
        outer.1.saturating_sub(frame.1),
    )
}

/// The frame the OS puts around the client area, in physical pixels.
fn frame_delta(window: &tauri::WebviewWindow) -> (u32, u32) {
    match (window.outer_size(), window.inner_size()) {
        (Ok(outer), Ok(inner)) => (
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        ),
        _ => (0, 0),
    }
}

/// Size the window so its outer rect measures `width × height` physical pixels.
///
/// The frame is read right before the resize, so it reflects the style the
/// window has at the moment `set_size` runs: resizable (frame present) on entry
/// and during a restore, frameless in the re-enters from the pill.
fn set_outer_size(window: &tauri::WebviewWindow, width: u32, height: u32) -> Result<(), String> {
    let (w, h) = inner_target((width, height), frame_delta(window));
    window
        .set_size(tauri::PhysicalSize::new(w, h))
        .map_err(|e| e.to_string())
}

/// Physical y of the current monitor's top edge — where an expanded dock sits.
fn monitor_top(window: &tauri::WebviewWindow) -> Option<i32> {
    window.current_monitor().ok().flatten().map(|m| m.position().y)
}

/// Whether the window is currently parked at one of the panel sizes.
fn looks_like_a_panel(window: &tauri::WebviewWindow) -> bool {
    match window.outer_size() {
        Ok(size) => !should_snapshot(false, (size.width, size.height), &panel_sizes(window)),
        Err(_) => false,
    }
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
    // A panel owns the window: restore its geometry BEFORE showing it, or the user
    // watches the panel shape snap to the real size a frame later. `show: false`
    // keeps this function from showing the window itself, so the show at the bottom
    // is the only one. It still runs before the frontend has processed the event, so
    // the panel layout can be visible for a frame — at the correct size, which is the
    // part that reads as a bug when it is wrong.
    match window_mode::mode() {
        mode if mode.edge().is_some() => {
            if let Err(e) = restore(app, false) {
                log::warn!("reveal_main_window: restoring the window failed: {e}");
            }
        }
        // `Docked` owns the window too, but its state lives in `top_snap`
        // (IS_DOCKED / IS_HIDDEN and a running poll loop), so `restore` would force
        // the mode to `Normal` behind the dock's back. Standing it down is the only
        // path that clears both the flags and the off-screen position: a docked
        // window sits ~99 % above the screen top and is non-focusable, so a plain
        // `show()` presented an unreachable window.
        WindowMode::Docked => crate::services::top_snap::stand_down_and_reveal(app),
        _ => {}
    }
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
    let (wa_x, wa_y, wa_w, wa_h, scale) = work_area_and_scale(&window)?;
    let edge = Edge::parse(&edge);

    // A stale dock (the window was dragged to the top earlier) must not keep its
    // poll loop fighting the panel over this window. Its sliver geometry is not a
    // user position, so the docked window's position is clamped back on screen
    // below instead of trusted; the table refuses `Docked -> Snap` for the same
    // one-owner-at-a-time reason.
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
    //   * a window whose size already equals a panel size is a leftover from an
    //     enter whose restore did not finish;
    //   * an existing snapshot means this is a re-enter (pill -> snap), not a
    //     fresh one, so the original position must not be overwritten;
    //   * a stale dock's position is off-screen by design, so it is clamped back
    //     to the monitor top rather than trusted — but its size and x are still
    //     the user's, and skipping the snapshot on a dock lost them for good
    //     (the exit could only fall back to the configured size).
    if let (Ok(size), Ok(pos)) = (window.outer_size(), window.outer_position()) {
        // Everything that talks to the window or the disk is done before the
        // mutex is taken: `panel_sizes` reaches the event loop, and the lock
        // is also taken by `snap_restore`, which the tray and hotkey handlers
        // can reach. Holding it across a blocking call there is a freeze.
        let panels = panel_sizes(&window);
        let already_saved = crate::global_state::PRE_SNAP_GEOMETRY
            .lock()
            .map(|geo| geo.is_some())
            .unwrap_or(false);
        if should_snapshot(already_saved, (size.width, size.height), &panels) {
            let y = if was_docked {
                pos.y.max(monitor_top(&window).unwrap_or(pos.y))
            } else {
                pos.y
            };
            let geometry = crate::global_state::PreSnapGeometry {
                x: pos.x,
                y,
                width: size.width,
                height: size.height,
            };
            if let Ok(mut geo) = crate::global_state::PRE_SNAP_GEOMETRY.lock() {
                *geo = Some(geometry);
            }
            diag(format!(
                "enter: saved {}x{} at ({}, {}){}",
                size.width, size.height, pos.x, pos.y,
                if was_docked { " from a top dock" } else { "" }
            ));
        } else {
            diag(format!(
                "enter: not saving (already_saved={}, was_docked={}) window {}x{}",
                already_saved, was_docked, size.width, size.height
            ));
        }
    } else {
        diag("enter: could not read the window geometry, nothing saved");
    }

    let (px, py, _, _) = snap_geometry(edge.as_str(), wa_x, wa_y, wa_w, wa_h);
    let panel = panel_size_for(edge, (wa_x, wa_y, wa_w, wa_h), scale);

    // Final geometry first, reveal second: no wrong-sized frame is ever visible.
    // Outer rectangle, so the panel lands on the exact physical size `panel_sizes`
    // reports and the next enter recognises it as a panel instead of recording it.
    set_outer_size(&window, panel.0, panel.1)?;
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

    // Hiding after a paste or collapse must reach the listener that clears a
    // revealed sensitive preview, exactly like closing to the tray does.
    window.hide().map_err(|e| e.to_string())?;
    let _ = window.emit("main-hidden", ());
    Ok(())
}

/// Puts the snapshot back when a restore does not reach the point where the
/// geometry has been applied.
///
/// Taking the snapshot was not enough on its own: every early return between
/// taking it and applying it (a failing `set_resizable`, a failing `set_size`)
/// used to leave the snapshot gone, so the window stayed at panel size with
/// nothing left to restore it from for the rest of the session — exactly the
/// failure this module exists to prevent.
struct SnapshotGuard {
    saved: Option<crate::global_state::PreSnapGeometry>,
    committed: bool,
}

impl SnapshotGuard {
    fn take() -> Self {
        let saved = crate::global_state::PRE_SNAP_GEOMETRY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        Self {
            saved,
            committed: false,
        }
    }

    /// The geometry has been applied: the snapshot is spent.
    fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for SnapshotGuard {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        let Some(saved) = self.saved else { return };
        let mut geo = crate::global_state::PRE_SNAP_GEOMETRY
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // Never clobber a snapshot a newer enter has already recorded.
        if geo.is_none() {
            *geo = Some(saved);
            // The only feedback loop this feature has. A restore that drops the
            // geometry on the floor is exactly the case worth a line in the log.
            diag("restore: geometry not applied, snapshot kept for the next attempt");
        }
    }
}

/// Undo snap mode.
///
/// `show` is false when the caller reveals the window itself
/// (`reveal_main_window`): showing it here would present the collapsed panel
/// before the frontend has swapped back to the main layout, which is the
/// invisible-strip-eats-clicks failure this module documents.
fn restore(app: &tauri::AppHandle, show: bool) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("No main window")?;

    // Restoring always ends on `Normal`. The guard forces that even when a window
    // call below fails, so a half-finished restore cannot leave the window
    // claimed and drag-to-top docking dead for the rest of the session.
    let _finish = RevertMode::new(WindowMode::Normal);

    let mut snapshot = SnapshotGuard::take();
    let before = window.outer_size().ok();

    // Geometry before styles. `set_resizable` and `set_skip_taskbar` repaint the
    // frame (SWP_FRAMECHANGED), and a frame repaint between the two calls can
    // clamp or discard the size that was just set. A failure here is logged rather
    // than returned: the snapshot is still worth applying.
    if let Err(e) = window.set_resizable(true) {
        log::warn!("snap_restore: set_resizable: {e}");
    }

    match snapshot.saved {
        Some(geometry) => {
            // Physical pixels, matching what `outer_size` / `outer_position`
            // return: no logical round trip, so no DPI rounding drift.
            // `set_outer_size`, not `set_size`: the snapshot records the outer rect,
            // and `set_size` would add the window frame to it on every restore.
            let applied = set_outer_size(&window, geometry.width, geometry.height).and_then(|_| {
                window
                    .set_position(tauri::PhysicalPosition::new(geometry.x, geometry.y))
                    .map_err(|e| e.to_string())
            });
            match applied {
                Ok(()) => {
                    snapshot.commit();
                    diag(format!(
                        "restore: applied {}x{} at ({}, {})",
                        geometry.width, geometry.height, geometry.x, geometry.y
                    ));
                }
                Err(e) => {
                    diag(format!("restore: applying the geometry failed: {e}"));
                    return Err(e.to_string());
                }
            }
        }
        None => {
            // Nothing to restore. Resizing unconditionally here is what let a second
            // restore (tray double click, or the frontend's handler racing the panel's
            // close button) throw away the geometry the first one had just restored,
            // so the configured size is only applied to a window that is still parked
            // as a panel. Anything else is already a normal window: leave it alone.
            if looks_like_a_panel(&window) {
                // The size the app starts with, read from `tauri.conf.json` rather
                // than a hard-coded literal. The old literal said 600×500 while the
                // config said 520×440, so this path resized the window to a size it
                // had never been.
                let default_size = app
                    .config()
                    .app
                    .windows
                    .iter()
                    .find(|w| w.label == "main")
                    .map(|w| (w.width, w.height));
                if let Some((w, h)) = default_size {
                    // The configured size is logical (tauri.conf.json); the helper takes
                    // the physical outer size, so convert with the window's own scale.
                    let scale = window.scale_factor().unwrap_or(1.0);
                    let target = (
                        (w * scale).round().max(0.0) as u32,
                        (h * scale).round().max(0.0) as u32,
                    );
                    if let Err(e) = set_outer_size(&window, target.0, target.1) {
                        log::warn!("snap_restore: set the configured size: {e}");
                    }
                }
                if let Err(e) = window.center() {
                    log::warn!("snap_restore: center: {e}");
                }
                diag("restore: no saved geometry and the window was still a panel, used the configured size and centered");
            } else {
                diag("restore: no saved geometry, window already normal, left untouched");
            }
        }
    }

    // The style calls below are deliberately non-fatal. The geometry is already
    // applied at this point, and returning early would hand back a window that is
    // always-on-top, off the taskbar and possibly hidden — worse than a window that
    // came back at the right size with the wrong z-order.
    if let Err(e) = window.set_skip_taskbar(false) {
        log::warn!("snap_restore: clear skip_taskbar: {e}");
    }

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_window_alpha(HWND(hwnd.0), 255);
        set_click_through(HWND(hwnd.0), false);
    }
    // The panel may be hidden (collapsed), so restoring has to reveal it again.
    if show {
        if let Err(e) = window.show() {
            log::warn!("snap_restore: show: {e}");
        }
    }

    // Always hand back an unpinned window: `snap_enter` set always-on-top for the
    // panel, and leaving it would make the restored window float over everything.
    // `useSnapMode` re-applies the user's own pin preference afterwards, which is
    // the only side that knows it (it clears the pin before calling `snap_enter`).
    let _ = crate::commands::quick_panel::set_window_pinned(app.clone(), false);
    if show {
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

#[tauri::command]
pub fn snap_restore(app: tauri::AppHandle) -> Result<(), String> {
    restore(&app, true)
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

    /// A 1920×1080 work area at 100 %: the top strip is screen-wide and 200+12
    /// tall, the right panel 360+12 wide and screen-high.
    const PANELS_100: [(u32, u32); 2] = [(372, 1080), (1920, 212)];
    /// The same screen at 150 %: every panel dimension scales, and this is where an
    /// off-by-one in the DPI maths would make the guard stop matching.
    const PANELS_150: [(u32, u32); 2] = [(558, 1620), (2880, 318)];

    #[test]
    fn an_ordinary_window_is_recorded() {
        assert!(should_snapshot(false, (520, 440), &PANELS_100));
    }

    #[test]
    fn a_panel_sized_window_is_never_recorded() {
        // The unrecoverable case: recording the panel as the user's geometry makes
        // every later restore put the panel size back.
        for panel in PANELS_100 {
            assert!(
                !should_snapshot(false, panel, &PANELS_100),
                "{panel:?} must not be recorded"
            );
        }
    }

    #[test]
    fn the_other_edges_panel_is_also_refused() {
        // A window left at the right panel's size by an earlier failed restore is a
        // panel even while the user is entering from the top edge.
        assert!(!should_snapshot(false, (372, 1080), &PANELS_100));
    }

    #[test]
    fn the_guard_still_matches_at_a_higher_scale_factor() {
        assert!(!should_snapshot(false, (2880, 318), &PANELS_150));
        assert!(should_snapshot(false, (520, 440), &PANELS_150));
    }

    #[test]
    fn a_size_within_rounding_tolerance_still_counts_as_the_panel() {
        assert!(!should_snapshot(false, (1920, 213), &PANELS_100));
        assert!(!should_snapshot(false, (1919, 211), &PANELS_100));
    }

    #[test]
    fn a_clearly_different_size_is_recorded() {
        // Taller than the top panel by more than the tolerance: a real window.
        assert!(should_snapshot(false, (1920, 300), &PANELS_100));
        // Same height but a normal width: also a real window.
        assert!(should_snapshot(false, (520, 212), &PANELS_100));
    }

    #[test]
    fn an_existing_snapshot_is_never_overwritten() {
        // A re-enter (pill -> snap) must keep the original position, otherwise the
        // first exit would "restore" the panel it was already showing.
        assert!(!should_snapshot(true, (520, 440), &PANELS_100));
        assert!(!should_snapshot(true, PANELS_100[1], &PANELS_100));
    }

    #[test]
    fn an_unreadable_work_area_still_allows_a_snapshot() {
        // No panel sizes means nothing to compare against; recording something is
        // better than losing where the window was.
        assert!(should_snapshot(false, (520, 440), &[]));
    }

    /// 1920×1080 at 125 %: the top panel is 1560×212 logical = 1950×265 physical,
    /// the right panel 372×888 = 465×1110.
    const WA_125: (f64, f64, f64, f64) = (0.0, 0.0, 1536.0, 864.0);

    #[test]
    fn the_panel_target_is_its_outer_size_in_physical_pixels() {
        assert_eq!(panel_size_for(Edge::Top, WA_125, 1.25), (1950, 265));
        assert_eq!(panel_size_for(Edge::Right, WA_125, 1.25), (465, 1110));
    }

    /// The regression: `set_size` sizes the client area, and a resizable
    /// undecorated window carries an invisible 18×10 frame at 125 %. Asking for
    /// the outer size directly landed the panel on 1968×275, which the guard no
    /// longer matched — so the panel was recorded as the user's geometry and
    /// every later restore left the window a 212-px strip.
    #[test]
    fn a_panel_applied_through_the_window_frame_is_still_recognised() {
        let frame = (18_u32, 10_u32);
        let top = panel_size_for(Edge::Top, WA_125, 1.25);
        let client = inner_target(top, frame);
        assert_eq!(client, (1932, 255));
        let outer = (client.0 + frame.0, client.1 + frame.1);
        assert_eq!(outer, top, "the applied outer size must equal the signature");
        let panels = [
            panel_size_for(Edge::Right, WA_125, 1.25),
            panel_size_for(Edge::Top, WA_125, 1.25),
        ];
        assert!(!should_snapshot(false, outer, &panels));
    }

    #[test]
    fn a_frame_larger_than_the_target_cannot_underflow() {
        assert_eq!(inner_target((10, 10), (18, 10)), (0, 0));
        assert_eq!(inner_target((520, 440), (0, 0)), (520, 440));
    }
}
