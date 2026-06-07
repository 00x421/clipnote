import { useState, useCallback, useRef, useMemo } from 'react';
import { useAppState } from '../store/AppContext';
import { useSearch } from './useSearch';
import { useKeyboardNavigation } from './useKeyboardNavigation';
import { useContextMenu } from './useContextMenu';
import type { ClipboardEntry } from '../types';

interface ClipboardActions {
  copyItem: (id: number) => Promise<void>;
  pasteItem: (id: number) => Promise<void>;
  deleteItem: (id: number) => Promise<void>;
  deleteSelected: (ids: number[]) => Promise<void>;
  togglePin: (id: number, pinned: boolean) => Promise<void>;
  updateTags: (id: number, tags: string[]) => Promise<void>;
  openItem: (id: number) => Promise<void>;
}

interface UseHistoryViewParams {
  actions: ClipboardActions;
  windowPinned: boolean;
}

export function useHistoryView({ actions, windowPinned }: UseHistoryViewParams) {
  const { state } = useAppState();
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());

  const hasActiveFilter = !!(state.searchQuery.trim() || state.contentTypeFilter || state.sourceAppFilter);

  const { results: searchResults } = useSearch({
    searchQuery: state.searchQuery,
    contentType: state.contentTypeFilter === 'pinned' ? '' : state.contentTypeFilter,
    sourceApp: state.sourceAppFilter,
    enabled: !!state.searchQuery.trim() && state.activeTab === 'history',
  });

  const filteredHistory = useMemo(() => {
    const sortPinnedFirst = (items: ClipboardEntry[]) =>
      [...items].sort((a, b) => {
        if (a.is_pinned !== b.is_pinned) return a.is_pinned ? -1 : 1;
        return b.timestamp - a.timestamp;
      });

    if (!hasActiveFilter) return sortPinnedFirst(state.clipboardHistory);

    if (state.searchQuery.trim()) {
      const base = state.contentTypeFilter === 'pinned'
        ? searchResults.filter(i => i.is_pinned)
        : searchResults;
      return sortPinnedFirst(base);
    }

    let result = state.clipboardHistory;
    if (state.contentTypeFilter === 'pinned') {
      result = result.filter(i => i.is_pinned);
    } else if (state.contentTypeFilter) {
      if (state.contentTypeFilter === 'text') {
        result = result.filter(i => i.content_type === 'text' || i.content_type === 'rich_text');
      } else {
        result = result.filter(i => i.content_type === state.contentTypeFilter);
      }
    }
    if (state.sourceAppFilter) {
      result = result.filter(i => i.source_app === state.sourceAppFilter);
    }
    return sortPinnedFirst(result);
  }, [hasActiveFilter, state.clipboardHistory, state.searchQuery, state.contentTypeFilter, state.sourceAppFilter, searchResults]);

  const handleSelect = useCallback((id: number, e?: React.MouseEvent) => {
    if (e?.ctrlKey || e?.metaKey) {
      setSelectedIds(prev => {
        const next = new Set(prev);
        if (next.has(id)) next.delete(id);
        else next.add(id);
        return next;
      });
    } else {
      setSelectedIds(prev => {
        if (prev.size === 1 && prev.has(id)) return new Set<number>();
        return new Set([id]);
      });
    }
  }, []);

  const handleDeleteClipboard = useCallback(async (id: number) => {
    const list = filteredHistory;
    const idx = list.findIndex(e => e.id === id);
    await actions.deleteItem(id);
    setSelectedIds(prev => {
      const next = new Set(prev);
      next.delete(id);
      if (next.size === 0) {
        const remaining = list.filter(e => e.id !== id);
        if (remaining.length > 0 && idx >= 0) {
          return new Set([remaining[Math.min(idx, remaining.length - 1)].id]);
        }
      }
      return next;
    });
  }, [filteredHistory, actions]);

  const handleDeleteSelected = useCallback(async () => {
    const ids = [...selectedIds];
    if (ids.length === 0) return;
    await actions.deleteSelected(ids);
    setSelectedIds(new Set());
  }, [selectedIds, actions]);

  const { ctxMenu, openContextMenu: handleContextMenu, closeContextMenu, isPinned } = useContextMenu({
    selectedIds, setSelectedIds,
  });

  const searchInputRef = useRef<HTMLInputElement>(null);

  const { focusedIndex, virtuosoRef } = useKeyboardNavigation({
    items: filteredHistory,
    onSelect: (id) => handleSelect(id),
    selectedIds,
    onCopy: actions.copyItem,
    onPaste: actions.pasteItem,
    onDelete: handleDeleteClipboard,
    onDeleteSelected: handleDeleteSelected,
    onSelectAll: useCallback(() => setSelectedIds(new Set(filteredHistory.map(e => e.id))), [filteredHistory]),
    onClearSelection: useCallback(() => setSelectedIds(new Set()), []),
    onFocusSearch: () => searchInputRef.current?.focus(),
    windowPinned,
    enabled: state.activeTab === 'history',
  });

  return {
    filteredHistory,
    selectedIds,
    focusedIndex,
    virtuosoRef,
    searchInputRef,
    hasActiveFilter,
    handleSelect,
    handleContextMenu,
    closeContextMenu,
    handleDeleteClipboard,
    handleDeleteSelected,
    clearSelection: useCallback(() => setSelectedIds(new Set()), []),
    ctxMenu,
    isPinned,
  };
}
