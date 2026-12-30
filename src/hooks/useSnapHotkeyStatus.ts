// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';

/**
 * Surfaces a backend notice when the fixed snap hotkey (Ctrl+`) could not be
 * registered because another program holds it. The backend no longer panics;
 * it emits `snap-hotkey-conflict` and keeps running without the toggle.
 */
export function useSnapHotkeyStatus(onNotify: (msg: string) => void) {
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    listen('snap-hotkey-conflict', () => {
      onNotify('靠贴模式快捷键 Ctrl+` 被其他程序占用，靠贴开关暂不可用');
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [onNotify]);
}
