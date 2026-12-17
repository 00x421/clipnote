import { focusSearch } from '../utils/resultAction';
import { useFilteredHistory } from './useHistoryFetch';
import { useState, useEffect, useCallback, useRef, useMemo } from 'react';
import { useAppState } from '../store/AppContext';
import { useSearch } from './useSearch';
import { useKeyboardNavigation } from './useKeyboardNavigation';
import { useContextMenu } from './useContextMenu';
import { fireAndForget } from './useClipboardActions';
import type { ClipboardEntry } from '../types';

interface ClipboardActions {
  copyItem: (id: number) => Promise<void>;
  pasteItemPlain?: (id: number) => Promise<void>;
  pasteItem: (id: number) => Promise<void>;
  deleteItem: (id: number) => Promise<void>;
  deleteSelected: (ids: number[]) => Promise<number[]>;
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

  // Never let Delete act on a selection hidden by a new search.
  useEffect(() => {
    setSelectedIds(prev => prev.size ? new Set<number>() : prev);
  }, [state.searchQuery, state.contentTypeFilter, state.sourceAppFilter]);

  const hasActiveFilter = !!(state.searchQuery.trim() || state.contentTypeFilter || state.sourceAppFilter);

  const { results: searchResults, updateResults, isSearching, retrySearch } = useSearch({
    searchQuery: state.searchQuery,
    contentType: state.contentTypeFilter === 'pinned' ? '' : state.contentTypeFilter,
    sourceApp: state.sourceAppFilter,
    enabled: !!state.searchQuery.trim() && state.activeTab === 'history' && state.windowMode === 'normal',
  });

  const browsingFilter = hasActiveFilter && !state.searchQuery.trim()
    && state.activeTab === 'history' && state.windowMode === 'normal';
  const filtered = useFilteredHistory(state.contentTypeFilter, state.sourceAppFilter, browsingFilter, state.historyRevision);

  const filteredHistory = useMemo(() => {
    if (state.activeTab !== 'history' || state.windowMode !== 'normal') return [];
    const sortPinnedFirst = (items: ClipboardEntry[]) =>
      [...items].sort((a, b) => {
        if (a.is_pinned !== b.is_pinned) return a.is_pinned ? -1 : 1;
        return b.timestamp - a.timestamp || b.id - a.id;
      });

    if (!hasActiveFilter) return sortPinnedFirst(state.clipboardHistory);

    if (state.searchQuery.trim()) {
      const base = state.contentTypeFilter === 'pinned'
        ? searchResults.filter(i => i.is_pinned)
        : searchResults;
      return sortPinnedFirst(base);
    }

    return filtered.rows;
  }, [state.activeTab, state.windowMode, hasActiveFilter, state.clipboardHistory, state.searchQuery, state.contentTypeFilter, state.sourceAppFilter, searchResults, filtered.rows]);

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

  const handleTogglePin = useCallback(async (id: number, pinned: boolean) => {
    try {
      await actions.togglePin(id, pinned);
      updateResults(rows => rows.map(row => row.id === id ? { ...row, is_pinned: pinned } : row));
    } catch { /* useApi reports errors */ }
  }, [actions, updateResults]);

  const handleDeleteClipboard = useCallback(async (id: number) => {
    const list = filteredHistory;
    const idx = list.findIndex(e => e.id === id);
    if (idx < 0) return false;
    if (list[idx].is_pinned && !window.confirm('删除这条置顶记录？此操作无法撤销。')) return false;
    try {
      await actions.deleteItem(id);
      updateResults(rows => rows.filter(row => row.id !== id));
    } catch {
      return false; // useApi reports the error
    }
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
    return true;
  }, [filteredHistory, actions, updateResults]);

  const handleDeleteSelected = useCallback(async () => {
    const ids = filteredHistory.filter(item => selectedIds.has(item.id)).map(item => item.id);
    if (ids.length === 0) return;
    if (ids.length === 1) {
      await handleDeleteClipboard(ids[0]);
      return;
    }
    const pinned = filteredHistory.filter(item => selectedIds.has(item.id) && item.is_pinned).length;
    const warning = pinned ? '其中包含 ' + pinned + ' 条置顶记录。' : '';
    if (!window.confirm('删除选中的 ' + ids.length + ' 条记录？' + warning + '此操作无法撤销。')) return;
    const removed = new Set(await actions.deleteSelected(ids));
    updateResults(rows => rows.filter(row => !removed.has(row.id)));
    setSelectedIds(prev => new Set([...prev].filter(id => !removed.has(id))));
  }, [selectedIds, actions, filteredHistory, handleDeleteClipboard, updateResults]);

  const { ctxMenu, openContextMenu: handleContextMenu, closeContextMenu } = useContextMenu({
    selectedIds, setSelectedIds,
  });

  const searchInputRef = useRef<HTMLInputElement>(null);

  const { focusedIndex, virtuosoRef } = useKeyboardNavigation({
    items: filteredHistory,
    onSelect: (id) => handleSelect(id),
    selectedIds,
    onCopy: fireAndForget(actions.copyItem),
    onPaste: fireAndForget(actions.pasteItem),
    onPastePlain: actions.pasteItemPlain ? fireAndForget(actions.pasteItemPlain) : undefined,
    onDelete: handleDeleteClipboard,
    onDeleteSelected: handleDeleteSelected,
    onSelectAll: useCallback(() => setSelectedIds(new Set(filteredHistory.map(e => e.id))), [filteredHistory]),
    onClearSelection: useCallback(() => setSelectedIds(new Set()), []),
    onFocusSearch: () => focusSearch(searchInputRef.current),
    windowPinned,
    enabled: !ctxMenu && state.activeTab === 'history' && state.windowMode === 'normal',
  });

  return {
    filteredHistory,
    isSearching: browsingFilter ? filtered.loading : isSearching,
    retrySearch: browsingFilter ? filtered.retry : retrySearch,
    filteredLoadMore: browsingFilter ? filtered.loadMore : undefined,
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
    handleTogglePin,
    isPinned: ctxMenu ? !!filteredHistory.find(item => item.id === ctxMenu.itemId)?.is_pinned : false,
  };
}
