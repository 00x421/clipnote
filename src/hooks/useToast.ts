import { useState, useCallback, useRef } from 'react';

export function useToast(duration = 1800) {
  const [text, setText] = useState('');
  const [visible, setVisible] = useState(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const show = useCallback((msg: string) => {
    if (timerRef.current) clearTimeout(timerRef.current);
    setText(msg);
    setVisible(true);
    timerRef.current = setTimeout(() => setVisible(false), duration);
  }, [duration]);

  return { text, visible, show };
}
