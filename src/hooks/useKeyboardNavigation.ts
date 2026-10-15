import { useState, useEffect, useCallback, useRef } from 'react';
import { VirtuosoHandle } from 'react-virtuoso';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { ClipboardEntry } from '../types';
import { groupEntries } from '../utils/groupEntries';

interface UseKeyboardNavigationOptions {
  items: ClipboardEntry[];
  onSelect: (id: number) => void;
  onCopy: (id: number) => void;
  onPaste: (id: number) => void;
  onDelete: (id: number) => void;
  onDeleteSelected?: () => void;
  onSelectAll?: () => void;
  onClearSelection?: () => void;
  onFocusSearch: () => void;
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
  onDelete,
  onDeleteSelected,
  onSelectAll,
  onClearSelection,
  onFocusSearch,
  windowPinned,
  enabled,
  selectedIds,
}: UseKeyboardNavigationOptions) {
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemsRef = useRef(items);
  const callbacksRef = useRef({ onSelect, onCopy, onPaste, onDelete, onDeleteSelected, onSelectAll, onClearSelection, onFocusSearch, windowPinned });
  const enabledRef = useRef(enabled);
  const selectedIdsRef = useRef(selectedIds);
  const focusedIndexRef = useRef(focusedIndex);
  const lastSelectedIdRef = useRef<number | undefined>(undefined);

  itemsRef.current = items;
  callbacksRef.current = { onSelect, onCopy, onPaste, onDelete, onDeleteSelected, onSelectAll, onClearSelection, onFocusSearch, windowPinned };
  enabledRef.current = enabled;
  selectedIdsRef.current = selectedIds;
  focusedIndexRef.current = focusedIndex;

  const selectItem = useCallback((index: number) => {
    setFocusedIndex(index);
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
      const tag = (e.target as HTMLElement).tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA') return;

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
          const prev = Math.max(fi - 1, 0);
          if (prev !== fi) {
            selectItem(prev);
            scrollToItem(prev);
          }
          break;
        }
        case 'Enter': {
          e.preventDefault();
          if (fi >= 0 && fi < items_.length) {
            cb.onPaste(items_[fi].id);
          }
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
          const sIds = selectedIdsRef.current;
          if (sIds && sIds.size > 0) {
            cb.onClearSelection?.();
          } else {
            appWindow.hide();
          }
          break;
        }
        case 'f': {
          if (e.ctrlKey && !e.altKey && !e.shiftKey) {
            e.preventDefault();
            cb.onFocusSearch();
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

  useEffect(() => {
    // Clamp focusedIndex when items shrink (e.g. after deletion)
    if (items.length === 0) {
      if (focusedIndex !== -1) setFocusedIndex(-1);
    } else if (focusedIndex >= items.length) {
      setFocusedIndex(items.length - 1);
    } else if (focusedIndex >= 0) {
      // Re-select the item at the current index to keep it highlighted
      const item = items[focusedIndex];
      if (item && lastSelectedIdRef.current !== item.id) {
        lastSelectedIdRef.current = item.id;
        callbacksRef.current.onSelect(item.id);
      }
    }
  }, [items, focusedIndex]);

  return {
    focusedIndex,
    virtuosoRef,
    selectItem,
  };
}
