// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from 'react';
import { restoreTrash } from '../hooks/useApi';

export function DeleteUndo() {
  const [ids, setIds] = useState<number[]>([]);
  const [hover, setHover] = useState(false);
  const remaining = useRef(5000);
  const busy = useRef(false);

  useEffect(() => {
    const add = (event: Event) => {
      const added = (event as CustomEvent<number[]>).detail;
      setIds(prev => [...prev, ...added]);
    };
    window.addEventListener('trash-undo', add);
    return () => window.removeEventListener('trash-undo', add);
  }, []);
  useEffect(() => { remaining.current = 5000; }, [ids]);
  useEffect(() => {
    if (!ids.length || hover) return;
    const start = performance.now();
    const timer = window.setTimeout(() => setIds([]), remaining.current);
    return () => {
      clearTimeout(timer);
      remaining.current -= performance.now() - start;
    };
  }, [ids, hover]);

  async function undo() {
    if (busy.current || !ids.length) return;
    busy.current = true;
    try {
      const count = await restoreTrash(ids);
      setIds(current => current.filter(id => !ids.includes(id)));
      setHover(false);
      if (count < ids.length) window.dispatchEvent(new CustomEvent('app-error', {
        detail: '部分记录已存在或已过期，请查看回收站',
      }));
    } catch { /* useApi reports the error */ }
    finally { busy.current = false; }
  }
  useEffect(() => {
    if (!ids.length) return;
    const key = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.key.toLowerCase() !== 'z' ||
        e.isComposing || e.repeat || e.defaultPrevented) return;
      if (e.target instanceof HTMLElement && (e.target.isContentEditable ||
        e.target.closest('input,textarea,select,[role="textbox"]'))) return;
      e.preventDefault();
      void undo();
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [ids]);

  if (!ids.length) return null;
  return <div className="delete-undo" role="status" onMouseEnter={() => setHover(true)}
    onMouseLeave={() => setHover(false)}>
    已删除 {ids.length} 条
    <button title="撤销 (Ctrl+Z)" onClick={undo}>撤销</button>
  </div>;
}
