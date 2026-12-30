// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useCallback, useEffect } from 'react';

interface UseContextMenuResult {
  ctxMenu: { x: number; y: number; itemId: number } | null;
  openContextMenu: (e: React.MouseEvent, itemId: number) => void;
  closeContextMenu: () => void;
}

interface UseContextMenuParams {
  selectedIds: Set<number>;
  setSelectedIds: React.Dispatch<React.SetStateAction<Set<number>>>;
}

export function useContextMenu({ selectedIds, setSelectedIds }: UseContextMenuParams): UseContextMenuResult {
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; itemId: number } | null>(null);

  const openContextMenu = useCallback((e: React.MouseEvent, itemId: number) => {
    e.preventDefault();
    if (!selectedIds.has(itemId)) {
      setSelectedIds(new Set([itemId]));
    }
    setCtxMenu({ x: e.clientX, y: e.clientY, itemId });
  }, [selectedIds, setSelectedIds]);

  const closeContextMenu = useCallback(() => setCtxMenu(null), []);

  useEffect(() => {
    if (!ctxMenu) return;
    window.addEventListener('blur', closeContextMenu);
    return () => window.removeEventListener('blur', closeContextMenu);
  }, [ctxMenu, closeContextMenu]);

  return { ctxMenu, openContextMenu, closeContextMenu };
}
