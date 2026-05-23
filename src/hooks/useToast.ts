import { useState, useCallback } from 'react';

export function useToast(duration = 1800) {
  const [text, setText] = useState('');
  const [visible, setVisible] = useState(false);

  const show = useCallback((msg: string) => {
    setText(msg);
    setVisible(true);
    setTimeout(() => setVisible(false), duration);
  }, [duration]);

  return { text, visible, show };
}
