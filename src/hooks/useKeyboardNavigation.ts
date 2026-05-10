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
  onFocusSearch: () => void;
  windowPinned: boolean;
  enabled: boolean;
}

const appWindow = getCurrentWindow();

export function useKeyboardNavigation({
  items,
  onSelect,
  onCopy,
  onPaste,
  onDelete,
  onFocusSearch,
  windowPinned,
  enabled,
}: UseKeyboardNavigationOptions) {
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemsRef = useRef(items);
  const callbacksRef = useRef({ onSelect, onCopy, onPaste, onDelete, onFocusSearch, windowPinned });
  const enabledRef = useRef(enabled);

  itemsRef.current = items;
  callbacksRef.current = { onSelect, onCopy, onPaste, onDelete, onFocusSearch, windowPinned };
  enabledRef.current = enabled;

  const selectItem = useCallback((index: number) => {
    setFocusedIndex(index);
    const item = itemsRef.current[index];
    if (item) {
      callbacksRef.current.onSelect(item.id);
    }
  }, []);

  // Map item-only index to Virtuoso's flat index (which includes headers).
  // The list structure is: [header?, item+, header?, item+, ...]
  // We need to figure out which Virtuoso index corresponds to item index N.
  // This is done by counting headers that appear before the Nth item.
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
        return offset + 1 + remaining; // +1 for header
      }
      offset += 1 + pinned.length; // header + pinned items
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
          if (focusedIndex >= 0 && focusedIndex < items_.length) {
            cb.onDelete(items_[focusedIndex].id);
            // Move focus to next item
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
          appWindow.hide();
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

  // Reset focus when items change significantly (e.g. filter change)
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
