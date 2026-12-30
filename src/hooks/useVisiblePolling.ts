// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect } from 'react';

// Only refresh visible status panels. Schedule the next read after this one settles.
export function useVisiblePolling(open: boolean, refresh: () => Promise<void>, interval: number | null) {
  useEffect(() => {
    if (!open) return;
    let disposed = false;
    let running = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    async function update() {
      clearTimeout(timer);
      if (disposed || document.hidden || running) return;
      running = true;
      try {
        await refresh();
      } finally {
        running = false;
        if (!disposed && !document.hidden && interval !== null) {
          timer = setTimeout(update, interval);
        }
      }
    }
    document.addEventListener('visibilitychange', update);
    void update();
    return () => {
      disposed = true;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', update);
    };
  }, [open, refresh, interval]);
}
