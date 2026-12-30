// SPDX-License-Identifier: GPL-3.0-or-later
import { useMemo, useEffect, useCallback, useRef } from 'react';
import { VirtuosoHandle } from 'react-virtuoso';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { ClipboardEntry } from '../types';
import { resultAction } from '../utils/resultAction';
import { groupEntries } from '../utils/groupEntries';

interface UseKeyboardNavigationOptions {
  items: ClipboardEntry[];
  onSelect: (id: number) => void;
  onCopy: (id: number) => void;
  onPastePlain?: (id: number) => void;
  onPaste: (id: number) => void;
  onDelete: (id: number) => void;
  onDeleteSelected?: () => void;
  onSelectAll?: () => void;
  onClearSelection?: () => void;
  onFocusSearch: () => void;
  onEscapeFilter?: () => boolean;
  windowPinned: boolean;
  enabled: boolean;
  selectedIds?: Set<number>;
}

const appWindow = getCurrentWindow();

export function useKeyboardNavigation({
  items,
  onSelect,
  onCopy,
  onPaste,
  onPastePlain,
  onDelete,
  onDeleteSelected,
  onSelectAll,
  onClearSelection,
  onFocusSearch,
  onEscapeFilter,
  windowPinned,
  enabled,
  selectedIds,
}: UseKeyboardNavigationOptions) {
  // Track the selected record across insertions, reordering and filtering.
  const focusedIndex = useMemo(() => selectedIds?.size === 1
    ? items.findIndex(item => selectedIds.has(item.id))
    : -1, [items, selectedIds]);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemsRef = useRef(items);
  const callbacksRef = useRef({ onSelect, onCopy, onPaste, onPastePlain, onDelete, onDeleteSelected, onSelectAll, onClearSelection, onFocusSearch, onEscapeFilter, windowPinned });
  const enabledRef = useRef(enabled);
  const selectedIdsRef = useRef(selectedIds);
  const focusedIndexRef = useRef(focusedIndex);

  itemsRef.current = items;
  callbacksRef.current = { onSelect, onCopy, onPaste, onPastePlain, onDelete, onDeleteSelected, onSelectAll, onClearSelection, onFocusSearch, onEscapeFilter, windowPinned };
  enabledRef.current = enabled;
  selectedIdsRef.current = selectedIds;
  focusedIndexRef.current = focusedIndex;

  const selectItem = useCallback((index: number) => {
    const item = itemsRef.current[index];
    if (item) {
      callbacksRef.current.onSelect(item.id);
    }
  }, []);

  // Cache item→virtuoso index mapping per list identity. Rebuilding it on
  // every arrow key press (groupEntries is O(n) with allocations) made
  // navigation janky on large histories.
  const virtIndexCacheRef = useRef<{ items: ClipboardEntry[]; map: number[] }>({
    items: [],
    map: [],
  });

  const getItemVirtuosoIndex = useCallback((itemIndex: number): number => {
    const cache = virtIndexCacheRef.current;
    if (cache.items !== itemsRef.current) {
      const sections = groupEntries(itemsRef.current);
      const map: number[] = [];
      for (let vi = 0; vi < sections.length; vi++) {
        if (sections[vi].type === 'item') map.push(vi);
      }
      cache.items = itemsRef.current;
      cache.map = map;
    }
    return cache.map[itemIndex] ?? 0;
  }, []);

  const scrollToItem = useCallback((itemIndex: number) => {
    const vIndex = getItemVirtuosoIndex(itemIndex);
    virtuosoRef.current?.scrollIntoView({
      index: vIndex,
      align: 'center' as any,
      behavior: 'auto' as any,
    });
  }, [getItemVirtuosoIndex]);

  useEffect(() => {
    if (!enabled) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      if (!enabledRef.current || e.defaultPrevented || e.isComposing) return;
      const target = e.target as HTMLElement;
      const tag = target.tagName;
      if (target.isContentEditable || tag === 'SELECT' || target.closest?.('dialog, [role="menu"]')) return;
      if (tag === 'BUTTON' && ['Enter', ' ', 'Delete'].includes(e.key)) return;
      if (e.repeat && ['Delete', 'Enter', 'Escape'].includes(e.key)) return;
      const inSearch = target.matches?.('input.history-search-input');
      if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && e.key.toLowerCase() === 'f'
        && tag !== 'TEXTAREA' && (tag !== 'INPUT' || inSearch)) {
        e.preventDefault();
        callbacksRef.current.onFocusSearch();
        return;
      }
      const searching = inSearch && !!(target as HTMLInputElement).value.trim();
      if (tag === 'TEXTAREA' || (tag === 'INPUT' && !(inSearch && e.key === 'Escape') && (!searching ||
        !['ArrowUp', 'ArrowDown', 'Enter'].includes(e.key)))) return;
      if (searching && e.key !== 'Enter' && (e.altKey || e.shiftKey || e.ctrlKey || e.metaKey)) return;

      const items_ = itemsRef.current;
      const cb = callbacksRef.current;
      const fi = focusedIndexRef.current;

      // Ctrl+A: select all
      if (e.key === 'a' && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey) {
        e.preventDefault();
        cb.onSelectAll?.();
        return;
      }

      // Alt + 1~9: quick paste pinned items
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        const num = parseInt(e.key);
        if (num >= 1 && num <= 9) {
          e.preventDefault();
          const pinned = items_.filter(i => i.is_pinned);
          const target = pinned[num - 1];
          if (target) {
            cb.onPaste(target.id);
          }
          return;
        }
      }

      if (tag === 'BUTTON' && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) return;
      if (target.classList?.contains('clip-item') && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
        target.blur();
      }
      switch (e.key) {
        case 'ArrowDown': {
          e.preventDefault();
          const next = Math.min(fi + 1, items_.length - 1);
          if (next !== fi) {
            selectItem(next);
            scrollToItem(next);
          }
          break;
        }
        case 'ArrowUp': {
          e.preventDefault();
          const prev = fi < 0 ? items_.length - 1 : Math.max(fi - 1, 0);
          if (prev !== fi) {
            selectItem(prev);
            scrollToItem(prev);
          }
          break;
        }
        case 'Enter': {
          e.preventDefault();
          const item = items_[fi < 0 && searching && !selectedIdsRef.current?.size ? 0 : fi];
          if (!item) return;
          const action = resultAction(e, item.content_type);
          if (action === 'copy') cb.onCopy(item.id);
          if (action === 'plain') cb.onPastePlain?.(item.id);
          if (action === 'paste') cb.onPaste(item.id);
          break;
        }
        case 'Delete': {
          e.preventDefault();
          const sIds = selectedIdsRef.current;
          if (sIds && sIds.size > 1) {
            cb.onDeleteSelected?.();
          } else if (fi >= 0 && fi < items_.length) {
            cb.onDelete(items_[fi].id);
          }
          break;
        }
        case 'Escape': {
          e.preventDefault();
          if (cb.onEscapeFilter?.()) return;
          const sIds = selectedIdsRef.current;
          if (sIds && sIds.size > 0) {
            cb.onClearSelection?.();
          } else {
            appWindow.close();
          }
          break;
        }
        case '/': {
          if (!e.ctrlKey && !e.altKey && !e.shiftKey) {
            e.preventDefault();
            cb.onFocusSearch();
          }
          break;
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [enabled, selectItem, scrollToItem]);

  return {
    focusedIndex,
    virtuosoRef,
    selectItem,
  };
}
