// SPDX-License-Identifier: GPL-3.0-or-later
//! Edge watcher: opens the snap panel when the pointer is pushed against the
//! screen edge.
//!
//! The trigger is *pinned to the edge and held*, not proximity. Reach for a
//! scrollbar, close button or resize border — all of which live on the screen edge
//! — and nothing happens, because the pointer is passing through rather than
//! pressing against the edge. This mirrors the mature implementations: Windows'
//! own auto-hide taskbar reveals from a hard band at the edge, and GNOME's hot
//! corner requires sustained pressure (100 px of continued push, 1 s timeout)
//! rather than arrival.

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
/// panel stops responding) or reset it to `true` again (the old thread survives —
/// two watchers emit per hover, so the panel expands twice). Every start takes a
/// fresh number and the loop checks its own, so a restart always leaves exactly
/// one watcher, on the current edge.
static WATCHER_GEN: AtomicU64 = AtomicU64::new(0);

const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// The pointer must be within this many pixels of the edge to count as pressed
/// against it. Deliberately tiny: a wide band is what made ordinary edge work
/// trigger the panel.
const EDGE_PIN_PX: i32 = 3;
/// How long the press has to be held. One or two polls — enough to reject a
/// pointer that merely crosses the edge on its way somewhere else.
const REVEAL_DWELL: Duration = Duration::from_millis(140);
/// After revealing, ignore further presses for a moment so the panel is not
/// re-opened while the user is already interacting with it.
const COOLDOWN: Duration = Duration::from_millis(400);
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

/// Whether the cursor is pressed against `edge`.
///
/// The right edge measures against the work area so a taskbar docked on the right
/// keeps its buttons usable; the top edge measures against the full monitor.
#[cfg(target_os = "windows")]
fn cursor_pinned_to_edge(cursor: POINT, rects: &MonitorRects, edge: &str) -> bool {
    match edge {
        // Win32 RECT excludes right and bottom. Check the other axis too:
        // adjacent displays can share the same top or right coordinate.
        "right" => {
            (rects.work.top..rects.work.bottom).contains(&cursor.y)
                && (rects.work.right - EDGE_PIN_PX..rects.work.right).contains(&cursor.x)
        }
        "top" => {
            (rects.monitor.left..rects.monitor.right).contains(&cursor.x)
                && (rects.monitor.top..=rects.monitor.top + EDGE_PIN_PX).contains(&cursor.y)
        }
        _ => false,
    }
}

/// Dwell-trigger state for one watcher.
///
/// Seeded from the cursor position at start so a watcher born under a
/// pointer that is already pressed against the edge does not read that
/// pressure as a fresh press (the bounce 708fa3a seeded away, lost when
/// the trigger was rewritten to dwell semantics).
#[cfg(target_os = "windows")]
struct Trigger {
    last_sample: Instant,
    pinned_since: Option<Instant>,
    last_emit: Instant,
    /// False until the cursor has left the band once since the watcher
    /// started: pressure present at start is a leftover press, not a new one.
    seen_leave: bool,
}

#[cfg(target_os = "windows")]
impl Trigger {
    fn new(now: Instant, starts_in_band: bool) -> Self {
        Trigger {
            last_sample: now,
            pinned_since: None,
            // Start with the cooldown already spent. A watcher is created on every
            // collapse, so charging the first press 400 ms instead of the 140 ms
            // dwell reads as "the edge stopped responding" for the opening press
            // of each session. The bounce this used to guard against is handled by
            // `seen_leave`, not by the cooldown.
            last_emit: now.checked_sub(COOLDOWN).unwrap_or(now),
            seen_leave: !starts_in_band,
        }
    }

    /// Feed one poll; true when the panel should be revealed.
    fn poll(&mut self, now: Instant, in_band: bool) -> bool {
        // Time spent asleep or on a locked desktop is not a continuous press.
        if now.duration_since(self.last_sample) > REVEAL_DWELL {
            *self = Self::new(now, in_band);
        }
        self.last_sample = now;
        if !in_band {
            // Leaving the edge disarms: the next reveal needs a fresh press.
            self.seen_leave = true;
            self.pinned_since = None;
            return false;
        }
        if !self.seen_leave {
            // Still the same press the watcher started under.
            return false;
        }
        let since = *self.pinned_since.get_or_insert(now);
        if now.duration_since(since) >= REVEAL_DWELL
            && now.duration_since(self.last_emit) >= COOLDOWN
        {
            self.last_emit = now;
            self.pinned_since = None;
            return true;
        }
        false
    }
}

#[cfg(target_os = "windows")]
pub fn start_edge_watcher(app: tauri::AppHandle, edge: String) {
    // Retire any watcher still running, then own the new generation.
    let my_gen = WATCHER_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    let edge = if ["right", "top"].contains(&edge.as_str()) {
        edge
    } else {
        "right".to_string()
    };

    std::thread::spawn(move || {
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

        // Seed the trigger from where the cursor already is: a watcher starts
        // the moment the panel collapses, and the collapse is often caused by
        // the window being pulled out from under a pointer still pressed
        // against the edge. Reading that pressure as a fresh press re-expands
        // the panel ~150 ms later and it visibly bounces.
        let mut trigger = {
            let mut p = POINT::default();
            let in_band = unsafe { GetCursorPos(&mut p) }
                .map(|_| cursor_pinned_to_edge(p, &rects, &edge))
                .unwrap_or(false);
            Trigger::new(Instant::now(), in_band)
        };

        while WATCHER_GEN.load(Ordering::SeqCst) == my_gen {
            std::thread::sleep(POLL_INTERVAL);
            if WATCHER_GEN.load(Ordering::SeqCst) != my_gen {
                break;
            }

            poll_count += 1;
            let now = Instant::now();
            if poll_count % REFRESH_INTERVAL == 0 || now.duration_since(trigger.last_sample) > REVEAL_DWELL {
                if let Some(r) = get_monitor_rects(hwnd) {
                    rects = r;
                } else {
                    continue;
                }
            }

            let mut cursor = POINT::default();
            if unsafe { GetCursorPos(&mut cursor) }.is_err() {
                continue;
            }

            if trigger.poll(now, cursor_pinned_to_edge(cursor, &rects, &edge)) {
                log::debug!(
                    "snap edge press: edge={} cursor=({}, {}) gen={}",
                    edge, cursor.x, cursor.y, my_gen
                );
                let _ = app.emit("snap-edge-hover", ());
            }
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

    #[test]
    fn a_sampling_gap_requires_a_fresh_edge_press() {
        let mut t = Instant::now();
        let mut trigger = Trigger::new(t, false);
        assert!(!trigger.poll(t, true));
        t += Duration::from_secs(60);
        for _ in 0..10 {
            assert!(!trigger.poll(t, true));
            t += POLL_INTERVAL;
        }
        assert!(!trigger.poll(t, false));
        assert!((0..10).any(|_| {
            t += POLL_INTERVAL;
            trigger.poll(t, true)
        }));
    }

    #[test]
    fn right_edge_requires_the_last_few_pixels() {
        let r = rects(1040);
        assert!(cursor_pinned_to_edge(POINT { x: 1919, y: 500 }, &r, "right"));
        assert!(!cursor_pinned_to_edge(POINT { x: 1920, y: 500 }, &r, "right"));
        assert!(cursor_pinned_to_edge(POINT { x: 1920 - EDGE_PIN_PX, y: 500 }, &r, "right"));
        // One pixel further in is "near the edge", not "pressed against it".
        assert!(!cursor_pinned_to_edge(POINT { x: 1920 - EDGE_PIN_PX - 1, y: 500 }, &r, "right"));
    }

    #[test]
    fn adjacent_displays_and_taskbars_do_not_trigger_a_hidden_panel() {
        let r = MonitorRects {
            monitor: RECT { left: -2560, top: -200, right: 0, bottom: 1240 },
            work: RECT { left: -2560, top: -200, right: -60, bottom: 1240 },
        };
        assert!(cursor_pinned_to_edge(POINT { x: -1, y: -200 }, &r, "top"));
        assert!(!cursor_pinned_to_edge(POINT { x: 0, y: -200 }, &r, "top"));
        assert!(cursor_pinned_to_edge(POINT { x: -61, y: -200 }, &r, "right"));
        assert!(!cursor_pinned_to_edge(POINT { x: -60, y: 100 }, &r, "right"));
        assert!(!cursor_pinned_to_edge(POINT { x: -61, y: 1240 }, &r, "right"));
        assert!(!cursor_pinned_to_edge(POINT { x: -61, y: -201 }, &r, "right"));
    }

    #[test]
    fn top_edge_and_unknown_edge() {
        let r = rects(1040);
        assert!(cursor_pinned_to_edge(POINT { x: 500, y: 0 }, &r, "top"));
        assert!(cursor_pinned_to_edge(POINT { x: 500, y: EDGE_PIN_PX }, &r, "top"));
        assert!(!cursor_pinned_to_edge(POINT { x: 500, y: EDGE_PIN_PX + 1 }, &r, "top"));
        assert!(!cursor_pinned_to_edge(POINT { x: 1919, y: 500 }, &r, "nonsense"));
    }

    #[test]
    fn a_press_present_at_start_is_not_a_fresh_press() {
        let t0 = Instant::now();
        let mut trig = Trigger::new(t0, true);
        // Held far past every threshold: the leftover press never emits.
        let mut t = t0;
        for _ in 0..50 {
            t += POLL_INTERVAL;
            assert!(!trig.poll(t, true));
        }
        // Leaving once re-arms; a fresh held press then emits exactly once
        // before the cooldown blocks the rest of the window.
        t += POLL_INTERVAL;
        assert!(!trig.poll(t, false));
        let mut emitted = 0;
        for _ in 0..10 {
            t += POLL_INTERVAL;
            if trig.poll(t, true) {
                emitted += 1;
            }
        }
        assert_eq!(emitted, 1);
    }

    #[test]
    fn a_watcher_started_out_of_band_fires_on_a_held_press() {
        let t0 = Instant::now();
        let mut trig = Trigger::new(t0, false);
        let mut t = t0;
        let mut emitted = 0;
        for _ in 0..10 {
            t += POLL_INTERVAL;
            if trig.poll(t, true) {
                emitted += 1;
            }
        }
        assert_eq!(emitted, 1);
    }

    /// The opening press of a pill session must cost the dwell, not the cooldown.
    ///
    /// A watcher is created on every collapse. If it started with the cooldown
    /// unspent, the first press needed 400 ms of pressure instead of 140 ms — a
    /// user who presses and releases within 200 ms saw nothing and concluded the
    /// edge had stopped working.
    #[test]
    fn the_first_press_of_a_session_uses_the_dwell_not_the_cooldown() {
        let t0 = Instant::now();
        let mut trig = Trigger::new(t0, false);
        let mut t = t0;
        let mut emitted_at = None;
        for i in 1..=10 {
            t += POLL_INTERVAL;
            if trig.poll(t, true) {
                emitted_at = Some(i);
                break;
            }
        }
        let poll = emitted_at.expect("a held press must reveal the panel");
        assert!(
            poll <= 4,
            "revealed only on poll {poll} ({:?}); the cooldown was charged to the first press",
            POLL_INTERVAL * poll
        );
    }
}
