// SPDX-License-Identifier: GPL-3.0-or-later
import { confirmDelete } from '../utils/confirmDelete';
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
  deleteSelected: (rows: ClipboardEntry[]) => Promise<number[]>;
  togglePin: (id: number, pinned: boolean) => Promise<void>;
  updateTags: (id: number, tags: string[]) => Promise<void>;
  openItem: (id: number) => Promise<void>;
}

interface UseHistoryViewParams {
  actions: ClipboardActions;
  windowPinned: boolean;
}

export function useHistoryView({ actions, windowPinned }: UseHistoryViewParams) {
  const { state, dispatch } = useAppState();
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());

  const position = useMemo(() => ({ id: 0, index: 0 }),
    [state.searchQuery, state.contentTypeFilter, state.sourceAppFilter]);

  useEffect(() => {
    const forget = () => setSelectedIds(prev => prev.size > 1 ? new Set() : prev);
    if (state.activeTab !== 'history' || state.windowMode !== 'normal') forget();
    window.addEventListener('history-hidden', forget);
    return () => window.removeEventListener('history-hidden', forget);
  }, [state.activeTab, state.windowMode]);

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
    if (!confirmDelete([list[idx]]) || !(await actions.deleteSelected([list[idx]])).length) return false;
    updateResults(rows => rows.filter(row => row.id !== id));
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
    const selected = filteredHistory.filter(item => selectedIds.has(item.id));
    if (!selected.length) return;
    if (selected.length === 1) {
      await handleDeleteClipboard(selected[0].id);
      return;
    }
    if (!confirmDelete(selected)) return;
    const removed = new Set(await actions.deleteSelected(selected));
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
    onEscapeFilter: () => {
      if (state.searchQuery) dispatch({ type: 'SET_SEARCH_QUERY', payload: '' });
      else if (state.contentTypeFilter || state.sourceAppFilter) {
        dispatch({ type: 'SET_CONTENT_TYPE_FILTER', payload: '' });
        dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: '' });
      } else return false;
      return true;
    },
    windowPinned,
    enabled: !ctxMenu && state.activeTab === 'history' && state.windowMode === 'normal',
  });

  return {
    position,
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
