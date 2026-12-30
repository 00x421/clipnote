// SPDX-License-Identifier: GPL-3.0-or-later
//! Which mode owns the main window, and which transitions between them are legal.
//!
//! The window used to be claimed by three independent flags — the frontend's
//! `windowMode`, `global_state::SNAP_ACTIVE` and `top_snap::IS_DOCKED` — kept in
//! step by asynchronous events. Every flicker, every invisible strip that ate
//! clicks and every wrong window size traced back to two of them disagreeing
//! about who owned the window.
//!
//! There is now one answer to that question, and a transition the table below
//! does not allow is refused instead of quietly producing a window in a state no
//! code path knows how to leave.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Right,
    Top,
}

impl Edge {
    pub fn as_str(self) -> &'static str {
        match self {
            Edge::Right => "right",
            Edge::Top => "top",
        }
    }

    /// Parse a stored or requested edge. The bottom edge was removed because it
    /// shares the taskbar, so anything unknown falls back to the right edge.
    pub fn parse(raw: &str) -> Edge {
        match raw {
            "top" => Edge::Top,
            _ => Edge::Right,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowMode {
    /// Ordinary window the user positions.
    Normal,
    /// Snap panel expanded against an edge.
    Snap(Edge),
    /// Snap panel collapsed: the window is hidden and the edge watcher is armed.
    Pill(Edge),
    /// Dragged to the top and docked by `top_snap`.
    Docked,
}

impl WindowMode {
    /// Whether this mode claims the window from `top_snap`.
    pub fn owns_window(self) -> bool {
        !matches!(self, WindowMode::Normal)
    }

    pub fn edge(self) -> Option<Edge> {
        match self {
            WindowMode::Snap(edge) | WindowMode::Pill(edge) => Some(edge),
            _ => None,
        }
    }

    /// The transition table. Everything not listed is refused.
    ///
    /// `Docked -> Snap` is deliberately absent: entering snap mode has to stand
    /// the dock down first (back to `Normal`), so exactly one owner exists at a
    /// time — the dock's poll loop used to fight the panel over the same window.
    pub fn can_enter_with(self, next: WindowMode) -> bool {
        use WindowMode::*;
        matches!(
            (self, next),
            (Normal, Snap(_))
                | (Normal, Docked)
                | (Snap(_), Pill(_))
                | (Pill(_), Snap(_))
                | (Snap(_), Normal)
                | (Pill(_), Normal)
                | (Docked, Normal)
        )
    }

    fn code(self) -> u8 {
        match self {
            WindowMode::Normal => NORMAL,
            WindowMode::Snap(Edge::Right) => SNAP_RIGHT,
            WindowMode::Snap(Edge::Top) => SNAP_TOP,
            WindowMode::Pill(Edge::Right) => PILL_RIGHT,
            WindowMode::Pill(Edge::Top) => PILL_TOP,
            WindowMode::Docked => DOCKED,
        }
    }

    fn from_code(code: u8) -> WindowMode {
        match code {
            SNAP_RIGHT => WindowMode::Snap(Edge::Right),
            SNAP_TOP => WindowMode::Snap(Edge::Top),
            PILL_RIGHT => WindowMode::Pill(Edge::Right),
            PILL_TOP => WindowMode::Pill(Edge::Top),
            DOCKED => WindowMode::Docked,
            // `Normal` and any corrupt value.
            _ => WindowMode::Normal,
        }
    }
}

const NORMAL: u8 = 0;
const SNAP_RIGHT: u8 = 1;
const SNAP_TOP: u8 = 2;
const PILL_RIGHT: u8 = 3;
const PILL_TOP: u8 = 4;
const DOCKED: u8 = 5;

static WINDOW_MODE: AtomicU8 = AtomicU8::new(NORMAL);

pub fn mode() -> WindowMode {
    WindowMode::from_code(WINDOW_MODE.load(Ordering::SeqCst))
}

/// Move to `next` when the table allows it.
///
/// Returns the mode we came from so the caller can `force` it back when the
/// window calls that follow fail. Refusing an illegal transition is the point of
/// this module: it means two owners disagree, and carrying on would leave the
/// window somewhere no code path knows how to leave.
pub fn transition(next: WindowMode) -> Result<WindowMode, String> {
    let mut current = WINDOW_MODE.load(Ordering::SeqCst);
    loop {
        let from = WindowMode::from_code(current);
        if !from.can_enter_with(next) {
            return Err(format!(
                "illegal window transition {:?} -> {:?}",
                from, next
            ));
        }
        match WINDOW_MODE.compare_exchange(
            current,
            next.code(),
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => return Ok(from),
            // Another thread moved first; re-check the table against its result.
            Err(actual) => current = actual,
        }
    }
}

/// Set the mode without consulting the table.
///
/// Only for rolling back a transition whose window calls failed, and for tests.
pub fn force(next: WindowMode) {
    WINDOW_MODE.store(next.code(), Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legal_transitions_are_exactly_the_ones_we_think() {
        // A full N×N matrix, spelled out: if someone widens the table by
        // accident, this fails instead of a window ending up unreachable.
        let all = [
            WindowMode::Normal,
            WindowMode::Snap(Edge::Right),
            WindowMode::Snap(Edge::Top),
            WindowMode::Pill(Edge::Right),
            WindowMode::Pill(Edge::Top),
            WindowMode::Docked,
        ];
        for from in all {
            for to in all {
                let expected = matches!(
                    (from, to),
                    (WindowMode::Normal, WindowMode::Snap(_))
                        | (WindowMode::Normal, WindowMode::Docked)
                        | (WindowMode::Snap(_), WindowMode::Pill(_))
                        | (WindowMode::Pill(_), WindowMode::Snap(_))
                        | (WindowMode::Snap(_), WindowMode::Normal)
                        | (WindowMode::Pill(_), WindowMode::Normal)
                        | (WindowMode::Docked, WindowMode::Normal)
                );
                assert_eq!(
                    from.can_enter_with(to),
                    expected,
                    "{from:?} -> {to:?} should be {}",
                    if expected { "legal" } else { "refused" }
                );
            }
        }
    }

    #[test]
    fn the_dock_and_the_panel_never_own_the_window_together() {
        // The dock's poll loop and the panel's geometry fought over the same
        // window whenever both thought they owned it.
        assert!(!WindowMode::Docked.can_enter_with(WindowMode::Snap(Edge::Top)));
        assert!(!WindowMode::Snap(Edge::Top).can_enter_with(WindowMode::Docked));
        assert!(!WindowMode::Pill(Edge::Right).can_enter_with(WindowMode::Docked));
        assert!(!WindowMode::Docked.can_enter_with(WindowMode::Pill(Edge::Right)));
    }


    /// Every mode, for the exhaustive checks below.
    const ALL: [WindowMode; 6] = [
        WindowMode::Normal,
        WindowMode::Snap(Edge::Right),
        WindowMode::Snap(Edge::Top),
        WindowMode::Pill(Edge::Right),
        WindowMode::Pill(Edge::Top),
        WindowMode::Docked,
    ];

    /// `cargo test` runs tests in parallel and these share one global, so the
    /// tests that touch it hold this lock and start from `Normal`.
    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn reset() -> std::sync::MutexGuard<'static, ()> {
        let guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        force(WindowMode::Normal);
        guard
    }

    #[test]
    fn a_mode_cannot_transition_to_itself() {
        // Re-entering is how the panel used to double-flash: two paths both
        // thought they were opening a closed panel.
        for m in ALL {
            assert!(!m.can_enter_with(m), "{m:?} should not re-enter itself");
        }
    }

    #[test]
    fn normal_is_the_only_mode_that_releases_the_window() {
        assert!(!WindowMode::Normal.owns_window());
        for m in ALL {
            if m != WindowMode::Normal {
                assert!(m.owns_window(), "{m:?} must keep the dock away");
            }
        }
    }

    #[test]
    fn edge_parsing_falls_back_to_the_right_edge() {
        // The bottom edge was removed; a stored "bottom" is a right panel now.
        assert_eq!(Edge::parse("top"), Edge::Top);
        assert_eq!(Edge::parse("right"), Edge::Right);
        assert_eq!(Edge::parse("bottom"), Edge::Right);
        assert_eq!(Edge::parse(""), Edge::Right);
        assert_eq!(Edge::parse("nonsense"), Edge::Right);
        assert_eq!(Edge::Top.as_str(), "top");
        assert_eq!(Edge::Right.as_str(), "right");
    }

    #[test]
    fn codes_round_trip_through_the_atomic() {
        // The module rides on this encoding; a missing arm silently turns a
        // panel into a normal window.
        for m in ALL {
            assert_eq!(WindowMode::from_code(m.code()), m, "{m:?} lost its code");
        }
        assert_eq!(WindowMode::from_code(200), WindowMode::Normal);
    }

    #[test]
    fn the_global_state_machine_accepts_a_session_and_refuses_garbage() {
        let _guard = reset();

        // enter -> collapse -> expand -> restore, the ordinary session.
        assert_eq!(
            transition(WindowMode::Snap(Edge::Top)).expect("enter"),
            WindowMode::Normal
        );
        assert_eq!(
            transition(WindowMode::Pill(Edge::Top)).expect("collapse"),
            WindowMode::Snap(Edge::Top)
        );
        assert_eq!(
            transition(WindowMode::Snap(Edge::Top)).expect("expand"),
            WindowMode::Pill(Edge::Top)
        );
        assert_eq!(
            transition(WindowMode::Normal).expect("restore"),
            WindowMode::Snap(Edge::Top)
        );
        assert_eq!(mode(), WindowMode::Normal);

        // Re-entering the mode we are already in is a bug, not a no-op.
        assert!(transition(WindowMode::Normal).is_err());
        assert_eq!(mode(), WindowMode::Normal);

        // A refused transition leaves the state untouched.
        assert!(transition(WindowMode::Pill(Edge::Right)).is_err());
        assert_eq!(mode(), WindowMode::Normal);

        // Docked cannot jump straight into snap mode: the dock has to stand down
        // first, otherwise both own the window.
        transition(WindowMode::Docked).expect("dock");
        assert!(transition(WindowMode::Snap(Edge::Right)).is_err());
        assert_eq!(mode(), WindowMode::Docked);
        transition(WindowMode::Normal).expect("undock");

        // Rolling back a failed enter restores the previous owner.
        let previous = transition(WindowMode::Snap(Edge::Right)).expect("enter");
        force(previous);
        assert_eq!(mode(), WindowMode::Normal);
    }

    #[test]
    fn concurrent_enters_produce_exactly_one_winner() {
        let _guard = reset();

        let winners = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let winners = winners.clone();
            handles.push(std::thread::spawn(move || {
                // The guard is held by the parent thread, not this one: spawn a
                // bare thread that only touches the CAS path.
                if transition(WindowMode::Snap(Edge::Right)).is_ok() {
                    winners.fetch_add(1, Ordering::SeqCst);
                }
            }));
        }
        for h in handles {
            h.join().expect("thread");
        }
        assert_eq!(
            winners.load(Ordering::SeqCst),
            1,
            "two threads must not both believe they opened the panel"
        );
        assert_eq!(mode(), WindowMode::Snap(Edge::Right));
    }
}
