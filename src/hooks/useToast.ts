// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useCallback, useRef, useEffect } from 'react';

export function useToast(duration = 1800) {
  const [text, setText] = useState('');
  const [visible, setVisible] = useState(false);
  const [error, setError] = useState(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const show = useCallback((msg: string, failed = false) => {
    if (timerRef.current) clearTimeout(timerRef.current);
    setError(failed);
    setText(msg);
    setVisible(true);
    timerRef.current = setTimeout(() => setVisible(false), failed ? 4500 : duration);
  }, [duration]);

  const showError = useCallback((msg: string) => show(msg, true), [show]);
  useEffect(() => () => {
    if (timerRef.current) clearTimeout(timerRef.current);
  }, []);

  return { text, visible, show, error, showError };
}
