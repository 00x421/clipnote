import { useCallback, useEffect } from 'react';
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

  const enterSnap = useCallback(async () => {
    try {
      if (windowPinned) { setWindowPinned(false); await api.setWindowPinned(false); }
      await api.snapEnter(edge);
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
    } catch (e) { console.error('enterSnap failed:', e); }
  }, [dispatch, windowPinned, setWindowPinned, edge]);

  const collapseToPill = useCallback(async () => {
    try {
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'pill' });
      await api.snapCollapse(edge);
    } catch (e) { console.error('collapseToPill failed:', e); }
  }, [dispatch, edge]);

  const expandFromPill = useCallback(async () => {
    try {
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
      await api.snapEnter(edge);
    } catch (e) { console.error('expandFromPill failed:', e); }
  }, [dispatch, edge]);

  const exitSnap = useCallback(async () => {
    try {
      dispatch({ type: 'SET_WINDOW_MODE', payload: 'normal' });
      await api.snapRestore();
    } catch (e) { console.error('exitSnap failed:', e); }
  }, [dispatch]);

  useSnapShortcut(useCallback(() => {
    if (windowMode === 'normal') enterSnap();
    else if (windowMode === 'snap') collapseToPill();
    else expandFromPill();
  }, [windowMode, enterSnap, collapseToPill, expandFromPill]));

  useEffect(() => {
    if (windowMode !== 'snap') return;
    const handler = (e: KeyboardEvent) => {
      if (e.key === 'Escape') collapseToPill();
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [windowMode, collapseToPill]);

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

  return { windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap };
}
