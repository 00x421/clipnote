import { useState, useEffect, useCallback, useRef } from 'react';
import { VirtuosoHandle } from 'react-virtuoso';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { ClipboardEntry } from '../types';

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

  itemsRef.current = items;
  callbacksRef.current = { onSelect, onCopy, onPaste, onDelete, onDeleteSelected, onSelectAll, onClearSelection, onFocusSearch, windowPinned };
  enabledRef.current = enabled;
  selectedIdsRef.current = selectedIds;

  const selectItem = useCallback((index: number) => {
    setFocusedIndex(index);
    const item = itemsRef.current[index];
    if (item) {
      callbacksRef.current.onSelect(item.id);
    }
  }, []);

  const getItemVirtuosoIndex = useCallback((itemIndex: number): number => {
    const items_ = itemsRef.current;
    const pinned = items_.filter(i => i.is_pinned);
    const unpinned = items_.filter(i => !i.is_pinned);
    const now = Date.now();
    const today = unpinned.filter(i => now - i.timestamp < 86400000);
    const older = unpinned.filter(i => now - i.timestamp >= 86400000);

    let offset = 0;
    let remaining = itemIndex;

    if (pinned.length > 0) {
      if (remaining < pinned.length) {
        return offset + 1 + remaining;
      }
      offset += 1 + pinned.length;
      remaining -= pinned.length;
    }
    if (today.length > 0) {
      if (remaining < today.length) {
        return offset + 1 + remaining;
      }
      offset += 1 + today.length;
      remaining -= today.length;
    }
    if (older.length > 0) {
      return offset + 1 + remaining;
    }
    return offset;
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
          const next = Math.min(focusedIndex + 1, items_.length - 1);
          if (next !== focusedIndex) {
            selectItem(next);
            scrollToItem(next);
          }
          break;
        }
        case 'ArrowUp': {
          e.preventDefault();
          const prev = Math.max(focusedIndex - 1, 0);
          if (prev !== focusedIndex) {
            selectItem(prev);
            scrollToItem(prev);
          }
          break;
        }
        case 'Enter': {
          e.preventDefault();
          if (focusedIndex >= 0 && focusedIndex < items_.length) {
            cb.onPaste(items_[focusedIndex].id);
          }
          break;
        }
        case 'Delete': {
          e.preventDefault();
          const sIds = selectedIdsRef.current;
          if (sIds && sIds.size > 1) {
            cb.onDeleteSelected?.();
          } else if (focusedIndex >= 0 && focusedIndex < items_.length) {
            cb.onDelete(items_[focusedIndex].id);
            const nextIdx = Math.min(focusedIndex, items_.length - 2);
            if (nextIdx >= 0) {
              selectItem(nextIdx);
            } else {
              setFocusedIndex(-1);
            }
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
  }, [enabled, focusedIndex, selectItem, scrollToItem]);

  useEffect(() => {
    if (focusedIndex >= items.length) {
      setFocusedIndex(items.length > 0 ? items.length - 1 : -1);
    }
  }, [items, focusedIndex]);

  return {
    focusedIndex,
    virtuosoRef,
    selectItem,
  };
}
