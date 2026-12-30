// SPDX-License-Identifier: GPL-3.0-or-later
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
    // Three triggers call apply():
    //   1. ResizeObserver on the current .app-window — fires on DOM layout
    //      changes, reads clientWidth (CSS pixels, no scaleFactor math).
    //   2. Tauri's native onResized — backup signal for fast drags / cold
    //      layout where the DOM lags behind the actual OS window. Payload is
    //      PhysicalSize so we don't read it — only use it as a re-check ping.
    //   3. MutationObserver on document.body — re-attaches RO when the app
    //      swaps between .app-window (normal mode) and .snap-root (snap/pill).
    //      Without this, RO would hold a stale reference to the unmounted
    //      .app-window after exiting snap, and auto-collapse would silently
    //      stop working for the rest of the session.
    let ro: ResizeObserver | null = null;
    let currentEl: HTMLElement | null = null;
    let unlisten: (() => void) | null = null;
    let cancelled = false;

    const apply = () => {
      const el = document.querySelector('.app-window') as HTMLElement | null;
      if (!el) return;
      const w = el.clientWidth;
      setTitleCompact(w <= 600);
      if (w <= 500) {
        if (!sidebarManualRef.current) setSidebarCollapsed(true);
      } else {
        sidebarManualRef.current = false;
        setSidebarCollapsed(false);
      }
    };

    const sync = () => {
      const el = document.querySelector('.app-window') as HTMLElement | null;
      if (el === currentEl) return;
      ro?.disconnect();
      ro = null;
      currentEl = el;
      if (!el) return;
      ro = new ResizeObserver(apply);
      ro.observe(el);
      apply();
    };

    sync();
    const mo = new MutationObserver(sync);
    mo.observe(document.body, { childList: true, subtree: true });

    appWindow.onResized(() => apply()).then(fn => {
      // Cleanup may have run before the promise resolved (e.g. StrictMode
      // double-mount in dev). In that case unsubscribe immediately so we
      // don't leak a native listener holding a stale DOM closure.
      if (cancelled) fn();
      else unlisten = fn;
    });

    return () => {
      cancelled = true;
      mo.disconnect();
      ro?.disconnect();
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (shown) return;
    let cancelled = false;

    const reveal = async () => {
      // An autostart launch carries --minimized: leave the window hidden in the
      // tray rather than taking focus at login. The window is created hidden, so
      // skipping show() is all that is needed — the hotkey and the tray can bring
      // it up later.
      const minimized = await api.startedMinimized().catch(() => false);
      if (cancelled || minimized) return;

      requestAnimationFrame(() => {
        if (cancelled) return;
        requestAnimationFrame(() => {
          if (cancelled) return;
          appWindow.show();
          setShown(true);
        });
      });
    };

    reveal();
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
