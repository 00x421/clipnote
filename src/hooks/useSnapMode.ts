import { useCallback, useEffect } from 'react';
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

  const enterSnap = useCallback(async () => {
    if (windowPinned) { setWindowPinned(false); await api.setWindowPinned(false); }
    await api.snapEnter();
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
  }, [dispatch, windowPinned, setWindowPinned]);

  const collapseToPill = useCallback(async () => {
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'pill' });
    await api.snapCollapse();
  }, [dispatch]);

  const expandFromPill = useCallback(async () => {
    await api.snapEnter();
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
  }, [dispatch]);

  const exitSnap = useCallback(async () => {
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'normal' });
    await api.snapRestore();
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

  return { windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap };
}
