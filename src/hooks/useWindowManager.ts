import { useState, useEffect, useCallback, useRef } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import * as api from './useApi';

const appWindow = getCurrentWindow();

interface UseWindowManagerResult {
  sidebarCollapsed: boolean;
  setSidebarCollapsed: React.Dispatch<React.SetStateAction<boolean>>;
  sidebarManualRef: React.MutableRefObject<boolean>;
  titleCompact: boolean;
  windowPinned: boolean;
  setWindowPinned: React.Dispatch<React.SetStateAction<boolean>>;
  togglePinWindow: () => Promise<void>;
  shown: boolean;
}

export function useWindowManager(): UseWindowManagerResult {
  const [windowPinned, setWindowPinned] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const sidebarManualRef = useRef(false);
  const [titleCompact, setTitleCompact] = useState(false);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    const initSize = async () => {
      try {
        const factor = await appWindow.scaleFactor();
        const size = await appWindow.outerSize();
        const w = size.width / factor;
        setTitleCompact(w <= 600);
        if (w <= 520) setSidebarCollapsed(true);
      } catch (e) { console.warn('Failed to get window size:', e); }
    };
    initSize();
    const unlisten = appWindow.onResized(({ payload: size }) => {
      const w = size.width;
      if (w <= 520) {
        if (!sidebarManualRef.current) setSidebarCollapsed(true);
      } else {
        sidebarManualRef.current = false;
        setSidebarCollapsed(false);
      }
      setTitleCompact(w <= 600);
    });
    return () => { unlisten.then(fn => fn()); };
  }, []);

  useEffect(() => {
    if (shown) return;
    let cancelled = false;
    requestAnimationFrame(() => {
      if (cancelled) return;
      requestAnimationFrame(() => {
        if (cancelled) return;
        appWindow.show();
        setShown(true);
      });
    });
    return () => { cancelled = true; };
  }, [shown]);

  const togglePinWindow = useCallback(async () => {
    const next = !windowPinned;
    setWindowPinned(next);
    await api.setWindowPinned(next);
  }, [windowPinned]);

  return {
    sidebarCollapsed,
    setSidebarCollapsed,
    sidebarManualRef,
    titleCompact,
    windowPinned,
    setWindowPinned,
    togglePinWindow,
    shown,
  };
}
