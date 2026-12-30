// SPDX-License-Identifier: GPL-3.0-or-later
//! Top-edge snap: drag the main window to the screen top to dock it.
//!
//! Hybrid approach to minimise idle CPU and avoid long-running polling:
//! - Idle (not docked): event-driven via `WindowEvent::Moved`. A 250ms debounce
//!   fires once the user releases the drag, then we test the window's Y against
//!   the screen top. No polling runs in this state.
//! - Docked: a short-lived polling loop runs (150ms cadence) only while the
//!   window is docked. It handles slide-out on mouse approach, re-hide when
//!   the pointer leaves, and full undock when the window is dragged away.
//!   The loop self-terminates as soon as `IS_DOCKED` flips back to false.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri::async_runtime::JoinHandle;

use crate::domain::window_mode::WindowMode;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, WINDOW_LONG_PTR_INDEX,
};

#[cfg(target_os = "windows")]
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
#[cfg(target_os = "windows")]
const GWL_EXSTYLE: WINDOW_LONG_PTR_INDEX = WINDOW_LONG_PTR_INDEX(-20);

const MOVED_DEBOUNCE_MS: u64 = 250;
const POLL_MS: u64 = 150;
const DOCK_THRESHOLD: i32 = 5;
const HIDE_SIZE: i32 = 3;
const MOUSE_NEAR_THRESHOLD: i32 = 5;

static IS_DOCKED: AtomicBool = AtomicBool::new(false);
static IS_HIDDEN: AtomicBool = AtomicBool::new(false);
static MOVED_TIMER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static POLL_HANDLE: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

#[cfg(target_os = "windows")]
fn set_no_activate(hwnd: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_style = if on {
            style | WS_EX_NOACTIVATE
        } else {
            style & !WS_EX_NOACTIVATE
        };
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
    }
}

/// Called from `WindowEvent::Moved` on the main window. Idempotent under docked
/// state — `set_position` while docked also fires Moved, so we early-return.
///
/// Also ignores every move while a snap panel owns the window: `snap_enter`
/// parks the panel at the screen edge and the top panel's `rect.top` sits
/// above the dock threshold, so the panel's own resize/position moves would
/// read as a drag-to-dock 250 ms later and slide the open panel off screen.
pub fn on_window_moved(app: AppHandle) {
    // Any mode that already owns the window means this move is not a user drag:
    // the panel parked itself here, or our own dock slid the window off screen.
    if crate::domain::window_mode::mode().owns_window() {
        return;
    }
    let mut guard = MOVED_TIMER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = guard.take() {
        h.abort();
    }
    let handle = tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(MOVED_DEBOUNCE_MS)).await;
        if let Err(e) = try_dock(&app) {
            log::warn!("top_snap try_dock: {}", e);
        }
    });
    *guard = Some(handle);
}

/// Clear the dock state without touching window styles.
///
/// Called by `snap_enter`, which applies its own geometry and styles right
/// after: the stand-down only resets the flags, and the dock poll loop
/// observes `IS_DOCKED` and terminates on its next tick. Returns `true` when a
/// dock was actually cleared, telling the caller the window's geometry is
/// currently the docked sliver — not a user position worth saving as pre-snap
/// geometry.
pub fn force_standdown() -> bool {
    let was_docked = IS_DOCKED.swap(false, Ordering::Relaxed);
    if was_docked {
        IS_HIDDEN.store(false, Ordering::Relaxed);
    }
    // Hand the window back unconditionally: the caller is about to claim it, and
    // the table refuses `Docked -> Snap` for exactly the same reason.
    if crate::domain::window_mode::mode() == WindowMode::Docked {
        crate::domain::window_mode::force(WindowMode::Normal);
    }
    was_docked
}

/// Hand the window back the way the dock found it.
///
/// The dock makes the window always-on-top, non-focusable and invisible to
/// activation (`WS_EX_NOACTIVATE`); leaving any of those set presents a window the
/// user cannot use. Both stand-down paths need exactly this list, and one owner is
/// what stops them drifting apart.
fn release_window_styles(window: &tauri::WebviewWindow) {
    let _ = window.set_always_on_top(false);
    let _ = window.set_focusable(true);
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        set_no_activate(HWND(hwnd.0), false);
    }
}

/// Undock and put the window back where the user can reach it.
///
/// A docked window is slid almost entirely above the screen top (a 3 px sliver is
/// all that shows) and made non-focusable, so simply showing it presents something
/// that cannot be clicked or focused. There is no saved pre-dock geometry to return
/// to, so the size and horizontal position are kept and only the vertical offset is
/// corrected — enough to make the window usable while moving as little as possible.
pub fn stand_down_and_reveal(app: &tauri::AppHandle) {
    // Clears `IS_DOCKED` and `IS_HIDDEN` together. The poll loop notices on its next
    // tick and exits, which is why `poll_docked` re-checks the flag before acting.
    force_standdown();

    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    release_window_styles(&window);

    if let Ok(Some(monitor)) = window.current_monitor() {
        let screen_top = monitor.position().y;
        if let Ok(position) = window.outer_position() {
            if position.y < screen_top {
                let _ = window
                    .set_position(tauri::PhysicalPosition::new(position.x, screen_top));
            }
        }
    }
    let _ = app.emit("top-snap-state", "restored");
}

#[cfg(target_os = "windows")]
fn try_dock(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    let settings = state.settings_repo.get_settings()?;
    if !settings.enable_top_snap {
        return Ok(());
    }
    // Only a normal window may dock: the panel and an existing dock own it, and
    // a timer armed just before `snap_enter` still fires here after the switch.
    if crate::domain::window_mode::mode() != WindowMode::Normal {
        return Ok(());
    }

    let window = match app.get_webview_window("main") {
        Some(w) => w,
        None => return Ok(()),
    };
    let hwnd = match window.hwnd() {
        Ok(h) => HWND(h.0),
        Err(_) => return Ok(()),
    };

    let rect = window_rect(hwnd)?;
    let monitor = match window.current_monitor() {
        Ok(Some(m)) => m,
        _ => return Ok(()),
    };
    let screen_top = monitor.position().y;
    if rect.top > screen_top + DOCK_THRESHOLD {
        return Ok(());
    }

    // Confirm the drag has actually ended (LButton released) and the cursor is
    // no longer over the window — otherwise we'd dock mid-interaction.
    let lbutton_down = unsafe { (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 };
    if lbutton_down {
        return Ok(());
    }
    let point = cursor_pos();
    if in_rect(&point, &rect) {
        return Ok(());
    }

    // Claim the window before it moves: the table refuses a dock while the panel
    // owns it, and moving first would have slid the window off screen anyway.
    if let Err(e) = crate::domain::window_mode::transition(WindowMode::Docked) {
        log::debug!("top_snap: {}", e);
        return Ok(());
    }

    // Dock: slide the window mostly off-screen, leaving a 3px sliver.
    let height = rect.bottom - rect.top;
    let _ = window.set_position(tauri::PhysicalPosition::new(
        rect.left,
        screen_top - height + HIDE_SIZE,
    ));
    let _ = window.set_always_on_top(true);
    let _ = window.set_focusable(false);
    set_no_activate(hwnd, true);

    IS_DOCKED.store(true, Ordering::Relaxed);
    IS_HIDDEN.store(true, Ordering::Relaxed);
    let _ = app.emit("top-snap-state", "docked");

    start_dock_poll(app.clone());
    Ok(())
}

#[cfg(target_os = "windows")]
fn start_dock_poll(app: AppHandle) {
    let mut guard = POLL_HANDLE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return;
    }
    let handle = tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(POLL_MS)).await;
            if !IS_DOCKED.load(Ordering::Relaxed) {
                break;
            }
            if let Err(e) = poll_docked(&app) {
                log::warn!("top_snap poll: {}", e);
            }
        }
        let mut g = POLL_HANDLE.lock().unwrap_or_else(|e| e.into_inner());
        *g = None;
    });
    *guard = Some(handle);
}

#[cfg(target_os = "windows")]
fn poll_docked(app: &AppHandle) -> Result<(), String> {
    // The loop only reads `IS_DOCKED` between ticks, so a stand-down (the tray or the
    // window hotkey calling `reveal_main_window`) can land after that read and before
    // this call. Without the re-check the tick below re-hides a window that was just
    // revealed — slid back off screen with no dock state left to recover it.
    if !IS_DOCKED.load(Ordering::Relaxed) {
        return Ok(());
    }

    // Setting toggled off while docked — fully undock.
    let state = app.state::<crate::AppState>();
    let settings = state.settings_repo.get_settings()?;
    if !settings.enable_top_snap {
        return undock(app);
    }

    let window = match app.get_webview_window("main") {
        Some(w) => w,
        None => return Ok(()),
    };
    let hwnd = match window.hwnd() {
        Ok(h) => HWND(h.0),
        Err(_) => return Ok(()),
    };

    let rect = window_rect(hwnd)?;
    let monitor = match window.current_monitor() {
        Ok(Some(m)) => m,
        _ => return Ok(()),
    };
    let screen_top = monitor.position().y;
    let point = cursor_pos();

    let at_top = rect.top <= screen_top + DOCK_THRESHOLD;
    let height = rect.bottom - rect.top;
    let mouse_in_window = in_rect(&point, &rect);
    let lbutton_down = unsafe { (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 };

    if IS_HIDDEN.load(Ordering::Relaxed) {
        // Sliver visible: slide out when the cursor approaches the top edge.
        let mouse_near_top = point.y <= screen_top + MOUSE_NEAR_THRESHOLD
            && point.x >= rect.left
            && point.x <= rect.right;
        if mouse_near_top {
            let _ = window.show();
            let _ = window.set_position(tauri::PhysicalPosition::new(rect.left, screen_top));
            IS_HIDDEN.store(false, Ordering::Relaxed);
            let _ = app.emit("top-snap-state", "expanded");
        }
        return Ok(());
    }

    // Expanded (visible at top). Either re-hide, or fully undock if dragged off.
    if at_top {
        if !mouse_in_window && !lbutton_down {
            let _ = window.set_position(tauri::PhysicalPosition::new(
                rect.left,
                screen_top - height + HIDE_SIZE,
            ));
            IS_HIDDEN.store(true, Ordering::Relaxed);
            let _ = app.emit("top-snap-state", "hidden");
        }
    } else {
        undock(app)?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn undock(app: &AppHandle) -> Result<(), String> {
    if !IS_DOCKED.swap(false, Ordering::Relaxed) {
        return Ok(());
    }
    // The dock no longer owns the window. `force` rather than a table check: an
    // undock is also reached when the user turns the setting off mid-dock, and it
    // must always hand the window back.
    crate::domain::window_mode::force(WindowMode::Normal);
    IS_HIDDEN.store(false, Ordering::Relaxed);
    if let Some(window) = app.get_webview_window("main") {
        release_window_styles(&window);
    }
    let _ = app.emit("top-snap-state", "restored");
    Ok(())
}

#[cfg(target_os = "windows")]
fn window_rect(hwnd: HWND) -> Result<RECT, String> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).map_err(|e| e.to_string())?; }
    Ok(rect)
}

#[cfg(target_os = "windows")]
fn cursor_pos() -> POINT {
    let mut point = POINT::default();
    unsafe { let _ = GetCursorPos(&mut point); }
    point
}

#[cfg(target_os = "windows")]
fn in_rect(point: &POINT, rect: &RECT) -> bool {
    point.x >= rect.left
        && point.x <= rect.right
        && point.y >= rect.top
        && point.y <= rect.bottom
}

#[cfg(not(target_os = "windows"))]
pub fn on_window_moved(_app: AppHandle) {}
