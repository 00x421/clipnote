import { useState, useCallback, useEffect } from 'react';
import { useAppState } from '../store/AppContext';

interface UseContextMenuResult {
  ctxMenu: { x: number; y: number; itemId: number } | null;
  openContextMenu: (e: React.MouseEvent, itemId: number) => void;
  closeContextMenu: () => void;
  isPinned: boolean;
}

interface UseContextMenuParams {
  selectedIds: Set<number>;
  setSelectedIds: React.Dispatch<React.SetStateAction<Set<number>>>;
}

export function useContextMenu({ selectedIds, setSelectedIds }: UseContextMenuParams): UseContextMenuResult {
  const { state } = useAppState();
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; itemId: number } | null>(null);

  const openContextMenu = useCallback((e: React.MouseEvent, itemId: number) => {
    e.preventDefault();
    if (!selectedIds.has(itemId)) {
      setSelectedIds(new Set([itemId]));
    }
    const menuWidth = 230;
    const menuHeight = 200;
    let x = e.clientX;
    let y = e.clientY;
    if (x + menuWidth > window.innerWidth) x = window.innerWidth - menuWidth - 8;
    if (y + menuHeight > window.innerHeight) y = window.innerHeight - menuHeight - 8;
    setCtxMenu({ x, y, itemId });
  }, [selectedIds, setSelectedIds]);

  const closeContextMenu = useCallback(() => setCtxMenu(null), []);

  useEffect(() => {
    if (!ctxMenu) return;
    const handler = (e: KeyboardEvent) => { if (e.key === 'Escape') closeContextMenu(); };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [ctxMenu, closeContextMenu]);

  const isPinned = ctxMenu ? (state.clipboardHistory.find(e => e.id === ctxMenu.itemId)?.is_pinned ?? false) : false;

  return { ctxMenu, openContextMenu, closeContextMenu, isPinned };
}
