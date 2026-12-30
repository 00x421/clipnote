// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';

export function useSnapShortcut(onToggle: () => void) {
  const onToggleRef = useRef(onToggle);
  onToggleRef.current = onToggle;

  useEffect(() => {
    const unlisten = listen('snap-toggle', () => {
      onToggleRef.current();
    });

    return () => {
      unlisten.then(fn => fn());
    };
  }, []);
}
