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
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
      revealAfterPaint();
    } catch (e) { console.error('enterSnap failed:', e); }
    finally { busyRef.current = false; }
  }, [dispatch, windowPinned, setWindowPinned, edge, revealAfterPaint]);

  // The backend owns the mode, so it is only adopted once the call returns. It
  // used to be dispatched first: a call that then failed left the UI claiming a
  // state the window was not in, which is how a collapsed panel ended up on
  // screen as an invisible strip.
  const collapseToPill = useCallback(async () => {
    if (busyRef.current || modeRef.current !== 'snap') return;
    busyRef.current = true;
    try {
      await api.snapCollapse(edge);
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'pill' });
    } catch (e) { console.error('collapseToPill failed:', e); }
    finally { busyRef.current = false; }
  }, [dispatch, edge]);

  const expandFromPill = useCallback(async () => {
    if (busyRef.current || modeRef.current !== 'pill') return;
    busyRef.current = true;
    try {
      await api.snapEnter(edge);
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
      revealAfterPaint();
    } catch (e) { console.error('expandFromPill failed:', e); }
    finally { busyRef.current = false; }
  }, [dispatch, edge, revealAfterPaint]);

  const exitSnap = useCallback(async () => {
    try {
      // Restore the window first, then let React swap back to the main layout.
      // The other order mounts `.app-window` while the window is still panel
      // sized, so `useWindowManager` reads a 360 px client width, auto-collapses
      // the sidebar, and the window looks unrestored even when it is not.
      await api.snapRestore();
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'normal' });
      setWindowPinned(pinnedBeforeSnap.current);
    } catch (e) { console.error('exitSnap failed:', e); }
  }, [dispatch, setWindowPinned]);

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
      if (modeRef.current !== 'normal') exitSnap();
    });
    return () => { unlisten.then(fn => fn()); };
  }, [exitSnap]);
  return { windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap };
}
