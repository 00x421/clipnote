use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::Emitter;

#[cfg(target_os = "windows")]
use tauri::Manager;
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFOEXW, MONITOR_DEFAULTTONULL,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Generation driving the watcher's lifecycle.
///
/// A single "am I running" boolean cannot express a stop-then-start pair: the old
/// thread only re-reads the flag every 50ms, so a restart inside that window
/// either saw it still `true` (early return — the new watcher never starts, so the
/// panel stops responding to hover) or reset it to `true` again (the old thread
/// survives — two watchers now emit one event per hover, so the panel expands
/// twice). Both read as an unstable, flickering panel, and each stop/start pair can
/// leak another thread. Every start takes a fresh number and the loop checks its
/// own, so a restart always leaves exactly one watcher, on the current edge.
static WATCHER_GEN: AtomicU64 = AtomicU64::new(0);

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const HOT_ZONE_PX: i32 = 20;
const COOLDOWN: Duration = Duration::from_millis(500);
const REFRESH_INTERVAL: u64 = 100; // polls (≈5s at 50ms)

/// Full monitor rect + work area rect
#[cfg(target_os = "windows")]
struct MonitorRects {
    monitor: RECT,
    work: RECT,
}

#[cfg(target_os = "windows")]
fn get_monitor_rects(hwnd: HWND) -> Option<MonitorRects> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) };
    if monitor.is_invalid() {
        return None;
    }
    let mut mi: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let ok = unsafe { GetMonitorInfoW(monitor, &mut mi.monitorInfo) };
    if ok.as_bool() {
        Some(MonitorRects {
            monitor: mi.monitorInfo.rcMonitor,
            work: mi.monitorInfo.rcWork,
        })
    } else {
        None
    }
}

/// Check if cursor is in the hot zone.
/// Bottom: only triggers at the very bottom edge of the screen (within taskbar area),
/// so the user must flick all the way down past the taskbar.
#[cfg(target_os = "windows")]
fn cursor_in_hot_zone(cursor: POINT, rects: &MonitorRects, edge: &str) -> bool {
    match edge {
        "right" => cursor.x >= rects.work.right - HOT_ZONE_PX && cursor.x <= rects.work.right,
        "bottom" => cursor.y >= rects.monitor.bottom - 4 && cursor.y <= rects.monitor.bottom,
        "top" => cursor.y >= rects.monitor.top && cursor.y <= rects.monitor.top + HOT_ZONE_PX,
        _ => false,
    }
}

#[cfg(target_os = "windows")]
pub fn start_edge_watcher(app: tauri::AppHandle, edge: String) {
    // Retire any watcher still running, then own the new generation.
    let my_gen = WATCHER_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    let edge = if ["right", "bottom", "top"].contains(&edge.as_str()) {
        edge
    } else {
        "right".to_string()
    };

    std::thread::spawn(move || {
        let mut was_in_zone = false;
        let mut last_emit = Instant::now() - COOLDOWN;
        let mut poll_count: u64 = 0;

        let window = match app.get_webview_window("main") {
            Some(w) => w,
            None => return,
        };
        let hwnd = match window.hwnd() {
            Ok(h) => HWND(h.0),
            Err(_) => return,
        };

        let mut rects = match get_monitor_rects(hwnd) {
            Some(r) => r,
            None => return,
        };

        // Seed the edge state from where the cursor already is. Otherwise a
        // collapse triggered while the pointer happens to sit in the hot zone
        // reads as "just entered" and bounces the panel straight back open.
        let mut seed = POINT::default();
        if unsafe { GetCursorPos(&mut seed) }.is_ok() {
            was_in_zone = cursor_in_hot_zone(seed, &rects, &edge);
            last_emit = Instant::now();
        }

        while WATCHER_GEN.load(Ordering::SeqCst) == my_gen {
            std::thread::sleep(POLL_INTERVAL);

            poll_count += 1;
            if poll_count % REFRESH_INTERVAL == 0 {
                if let Some(r) = get_monitor_rects(hwnd) {
                    rects = r;
                }
            }

            let mut cursor = POINT::default();
            let Ok(_) = (unsafe { GetCursorPos(&mut cursor) }) else {
                continue;
            };

            let in_zone = cursor_in_hot_zone(cursor, &rects, &edge);

            if in_zone && !was_in_zone && last_emit.elapsed() >= COOLDOWN {
                log::debug!(
                    "snap edge hover: edge={} cursor=({}, {}) gen={}",
                    edge, cursor.x, cursor.y, my_gen
                );
                let _ = app.emit("snap-edge-hover", ());
                last_emit = Instant::now();
            }

            was_in_zone = in_zone;
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn start_edge_watcher(_app: tauri::AppHandle, _edge: String) {}

pub fn stop_edge_watcher() {
    // Bump rather than clear: a watcher that has not observed the change yet still
    // exits on its next poll, and a watcher started after this call is untouched.
    WATCHER_GEN.fetch_add(1, Ordering::SeqCst);
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    fn rects(work_bottom: i32) -> MonitorRects {
        MonitorRects {
            monitor: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
            work: RECT { left: 0, top: 0, right: 1920, bottom: work_bottom },
        }
    }

    /// The watcher seeds its edge state from these bounds on start, so a wrong
    /// zone here means either a panel that never opens or one that bounces back.
    #[test]
    fn right_zone_is_the_innermost_hot_zone() {
        let r = rects(1040);
        assert!(cursor_in_hot_zone(POINT { x: 1919, y: 500 }, &r, "right"));
        assert!(cursor_in_hot_zone(POINT { x: 1920 - HOT_ZONE_PX, y: 500 }, &r, "right"));
        assert!(!cursor_in_hot_zone(POINT { x: 1920 - HOT_ZONE_PX - 1, y: 500 }, &r, "right"));
    }

    #[test]
    fn bottom_zone_requires_flicking_past_the_taskbar() {
        // Deliberately measured against the full monitor, not the work area: the
        // taskbar occupies the gap, so an ordinary cursor near the bottom must
        // not trigger the panel.
        let r = rects(1040);
        assert!(cursor_in_hot_zone(POINT { x: 500, y: 1079 }, &r, "bottom"));
        assert!(!cursor_in_hot_zone(POINT { x: 500, y: 1040 }, &r, "bottom"));
    }

    #[test]
    fn top_zone_and_unknown_edge() {
        let r = rects(1040);
        assert!(cursor_in_hot_zone(POINT { x: 500, y: 0 }, &r, "top"));
        assert!(cursor_in_hot_zone(POINT { x: 500, y: HOT_ZONE_PX }, &r, "top"));
        assert!(!cursor_in_hot_zone(POINT { x: 500, y: HOT_ZONE_PX + 1 }, &r, "top"));
        assert!(!cursor_in_hot_zone(POINT { x: 1919, y: 500 }, &r, "nonsense"));
    }
}
