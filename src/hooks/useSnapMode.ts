// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useSnapShortcut } from './useSnapShortcut';
import { useAppState } from '../store/AppContext';
import type { AppAction } from '../store/AppContext';
import * as api from './useApi';

interface UseSnapModeParams {
  windowPinned: boolean;
  setWindowPinned: React.Dispatch<React.SetStateAction<boolean>>;
  dispatch: React.Dispatch<AppAction>;
}

interface UseSnapModeResult {
  windowMode: string;
  enterSnap: () => Promise<void>;
  collapseToPill: () => Promise<void>;
  expandFromPill: () => Promise<void>;
  exitSnap: () => Promise<void>;
}

export function useSnapMode({ windowPinned, setWindowPinned, dispatch }: UseSnapModeParams): UseSnapModeResult {
  const { state } = useAppState();
  const windowMode = state.windowMode;
  const edge = state.settings.snap_edge;

  // The edge watcher emits asynchronously, and its thread only exits a poll later,
  // so an event can land after the panel already expanded. Re-entering snap re-ran
  // show()/resize/alpha on a window that was already open — a visible double flash.
  const modeRef = useRef(windowMode);
  useEffect(() => { modeRef.current = windowMode; }, [windowMode]);
  // Guards against a burst of watcher events while one transition is in flight.
  // This is not a mode of its own: the mode only changes once the backend has
  // answered, so a failed call cannot leave the UI ahead of the window.
  const busyRef = useRef(false);
  // Whether the window was pinned before snap mode cleared it. Entering clears the
  // pin, so exiting has to put both the window and this state back or the title bar
  // reports a pin that is no longer active.
  const pinnedBeforeSnap = useRef(false);
  // An exit that arrived while another transition was in flight. Dropping it left
  // the panel rendered over a window the backend had already restored, so the
  // request is remembered and run by whichever transition is finishing.
  const pendingExitRef = useRef(false);

  // Defined before the other transitions so they can hand a pending exit to it
  // directly: routing it through a ref existed only because `exitSnap` sits below
  // them, and the ref plus its effect were another thing to keep in sync.
  const exitSnap = useCallback(async () => {
    // Every other transition in this hook is gated this way, but an exit that is
    // merely dropped is worse than a dropped enter: the backend may already have
    // restored, leaving the panel rendered over a normal window with no way out.
    if (busyRef.current) {
      pendingExitRef.current = true;
      return;
    }
    busyRef.current = true;
    // Recorded before the await: `snap_restore` always hands back an unpinned window
    // and the panel's controller (this hook) is the only side that knows whether the
    // user had it pinned.
    modeRef.current = 'normal';
    try {
      // Restore the window first, then let React swap back to the main layout. The
      // other order mounts `.app-window` while the window is still panel sized, so
      // `useWindowManager` reads a 360 px client width and auto-collapses the sidebar.
      await api.snapRestore();
      await api.setWindowPinned(pinnedBeforeSnap.current);
    } catch (e) {
      // The backend lands on `normal` even when a window call fails, so the UI has to
      // follow it: otherwise the panel keeps rendering over a normal window and the
      // snap hotkey can no longer leave it.
      console.error('exitSnap failed:', e);
    } finally {
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'normal' });
      setWindowPinned(pinnedBeforeSnap.current);
      busyRef.current = false;
      // An exit requested while this one was running is already satisfied by it, so
      // the flag must not survive into the next transition and trigger a second,
      // pointless restore.
      pendingExitRef.current = false;
    }
  }, [dispatch, setWindowPinned]);

  // Clears the in-flight gate and runs an exit that was refused during this
  // transition. Only the non-exit transitions call it: an exit arriving during an
  // exit is already being served by that exit.
  const finishAndDrain = useCallback(() => {
    busyRef.current = false;
    if (!pendingExitRef.current) return;
    pendingExitRef.current = false;
    // `normal` means the enter never reached the backend, so there is nothing to
    // leave. Every other mode means a panel (or a collapsed pill) is on screen.
    if (modeRef.current === 'normal') return;
    void exitSnap();
  }, [exitSnap]);

  // `snap_enter` leaves the window alpha-gated (shown but fully transparent) until
  // the webview has painted a complete frame; see the comment on the Rust command.
  // Revealing earlier is what put an empty translucent shell on screen ahead of the
  // cards. The gate has to be lifted here rather than in `SnapPanel` because this
  // hook is the only funnel for every enter, including a re-enter of a panel that is
  // already mounted.
  const revealAfterPaint = useCallback(() => {
    requestAnimationFrame(() => {
      requestAnimationFrame(() => { void api.snapReveal(); });
    });
  }, []);

  const enterSnap = useCallback(async () => {
    if (busyRef.current) return;
    busyRef.current = true;
    try {
      pinnedBeforeSnap.current = windowPinned;
      if (windowPinned) { setWindowPinned(false); await api.setWindowPinned(false); }
      await api.snapEnter(edge);
      // Recorded with the dispatch, not by the effect on `windowMode`: that effect
      // runs a render later, and a `show-main-window` arriving in between read a
      // stale 'normal' and skipped the exit.
      modeRef.current = 'snap';
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
      revealAfterPaint();
    } catch (e) {
      console.error('enterSnap failed:', e);
      // The pin was already cleared above and no exit runs for a failed enter, so
      // put the user's preference back here or it is lost for the session.
      if (pinnedBeforeSnap.current) {
        setWindowPinned(true);
        await api.setWindowPinned(true).catch(() => {});
      }
    }
    finally { finishAndDrain(); }
  }, [dispatch, windowPinned, setWindowPinned, edge, revealAfterPaint, finishAndDrain]);

  // The backend owns the mode, so it is only adopted once the call returns. It
  // used to be dispatched first: a call that then failed left the UI claiming a
  // state the window was not in, which is how a collapsed panel ended up on
  // screen as an invisible strip.
  const collapseToPill = useCallback(async () => {
    if (busyRef.current || modeRef.current !== 'snap') return;
    busyRef.current = true;
    try {
      await api.snapCollapse(edge);
      modeRef.current = 'pill';
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'pill' });
    } catch (e) { console.error('collapseToPill failed:', e); }
    finally { finishAndDrain(); }
  }, [dispatch, edge, finishAndDrain]);

  const expandFromPill = useCallback(async () => {
    if (busyRef.current || modeRef.current !== 'pill') return;
    busyRef.current = true;
    try {
      await api.snapEnter(edge);
      modeRef.current = 'snap';
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
      revealAfterPaint();
    } catch (e) { console.error('expandFromPill failed:', e); }
    finally { finishAndDrain(); }
  }, [dispatch, edge, revealAfterPaint, finishAndDrain]);

  useSnapShortcut(useCallback(() => {
    if (windowMode === 'normal') enterSnap();
    else if (windowMode === 'snap') collapseToPill();
    else expandFromPill();
  }, [windowMode, enterSnap, collapseToPill, expandFromPill]));

  // Escape is handled inside SnapPanel, which alone knows whether the panel is
  // pinned: a second listener here collapsed the panel even when the user asked
  // to exit snap, and the two calls raced over PRE_SNAP_GEOMETRY.

  // Edge watcher: poll cursor position in pill mode, expand on hover near edge
  useEffect(() => {
    if (windowMode !== 'pill') return;

    api.snapWatchStart(edge);

    const unlisten = listen('snap-edge-hover', () => {
      expandFromPill();
    });

    return () => {
      api.snapWatchStop();
      unlisten.then(fn => fn());
    };
  }, [windowMode, edge, expandFromPill]);


  // The tray and the window hotkey show the window directly, bypassing this
  // hook. A window left in snap or pill mode renders a collapsed panel with
  // every child `display: none`, which reads as a translucent mask with nothing
  // in it — and it is still always-on-top, so it eats the clicks aimed at
  // whatever is underneath. Go back to a normal window instead, through the only
  // path that restores the saved geometry.
  useEffect(() => {
    const unlisten = listen('show-main-window', () => {
      // During snapEnter the frontend still says normal. Queue the tray request
      // until that call settles, or the new panel can cover the restored window.
      if (busyRef.current || modeRef.current !== 'normal') void exitSnap();
    });
    return () => { unlisten.then(fn => fn()); };
  }, [exitSnap]);
  return { windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap };
}
