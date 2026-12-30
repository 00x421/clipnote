// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect } from 'react';

export function useGlobalError(onError: (msg: string) => void) {
  useEffect(() => {
    const handler = (e: Event) => {
      const msg = (e as CustomEvent<string>).detail;
      if (msg) onError(msg);
    };
    window.addEventListener('app-error', handler);
    return () => window.removeEventListener('app-error', handler);
  }, [onError]);
}
