import { useEffect, useState, useCallback, useRef, useMemo } from 'react';
import { useAppState } from '../store/AppContext';
import * as api from './useApi';
import { useClipboardEvents } from './useClipboardEvents';
import { useThemeApply } from './useThemeApply';
import { useHistoryFetch } from './useHistoryFetch';
import { useSearch } from './useSearch';
import { useKeyboardNavigation } from './useKeyboardNavigation';
import { useToast } from './useToast';
import { useClipboardActions } from './useClipboardActions';
import { useWindowManager } from './useWindowManager';
import { useSnapMode } from './useSnapMode';
import { useContextMenu } from './useContextMenu';
import { useGlobalError } from './useGlobalError';
import { useSettingsManager } from './useSettingsManager';
import type { ClipboardEntry } from '../types';

export function useAppLogic() {
  const { state, dispatch } = useAppState();
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [contentTypeFilter, setContentTypeFilter] = useState('');
  const {
    sidebarCollapsed, setSidebarCollapsed, sidebarManualRef,
    titleCompact, windowPinned, setWindowPinned, togglePinWindow,
  } = useWindowManager();
  const { text: toastText, visible: toastVisible, show: showToast } = useToast();

  const { bgImageUrl, updateSetting: handleUpdateSetting } = useSettingsManager({
    settings: state.settings,
    dispatch,
  });

  useThemeApply(state.settings.theme, state.settings.style, state.settings.surface_opacity);
  useGlobalError(showToast);

  // Data loading
  const setHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const appendHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'APPEND_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const { fetchHistory, loadMore } = useHistoryFetch({ setHistory, appendHistory, pageSize: 50 });

  useEffect(() => {
    const loadData = async () => {
      try {
        const [groups, snippets, fileGroups, fileFavorites, settings] = await Promise.all([
          api.getSnippetGroups(),
          api.getSnippets(),
          api.getFileGroups(),
          api.getFileFavorites(),
          api.getSettings(),
          fetchHistory(true),
        ]);
        dispatch({ type: 'SET_SNIPPET_GROUPS', payload: groups });
        dispatch({ type: 'SET_SNIPPETS', payload: snippets });
        dispatch({ type: 'SET_FILE_GROUPS', payload: fileGroups });
        dispatch({ type: 'SET_FILE_FAVORITES', payload: fileFavorites });
        dispatch({ type: 'SET_SETTINGS', payload: settings });
        api.cleanupExpired(settings.retention_days).catch(e => console.warn('cleanup expired:', e));
      } catch (error) {
        console.error('Failed to load data:', error);
      } finally {
        dispatch({ type: 'SET_LOADING', payload: false });
      }
    };
    loadData();
  }, [dispatch, fetchHistory]);

  // Clipboard events
  const handleNewEntry = useCallback((entry: ClipboardEntry) => {
    dispatch({ type: 'ADD_CLIPBOARD_ENTRY', payload: entry });
  }, [dispatch]);

  const handleLinkMetadataUpdated = useCallback(async (id: number) => {
    try {
      const entries = await api.getHistory(100, 0);
      const updated = entries.find(e => e.id === id);
      if (updated) {
        dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: updated });
      }
    } catch (e) { console.warn('Failed to refresh link metadata:', e); }
  }, [dispatch]);

  useClipboardEvents({ onNewEntry: handleNewEntry, onLinkMetadataUpdated: handleLinkMetadataUpdated });

  // Selection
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

  // Snap mode
  const { windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap } = useSnapMode({
    windowPinned, setWindowPinned, dispatch,
  });

  // Clipboard actions
  const actions = useClipboardActions({ dispatch, showToast, windowPinned });

  useEffect(() => {
    actions.syncHistory(state.clipboardHistory);
  }, [state.clipboardHistory, actions]);

  const handleDeleteSelected = useCallback(async () => {
    const ids = [...selectedIds];
    if (ids.length === 0) return;
    await actions.deleteSelected(ids);
    setSelectedIds(new Set());
  }, [selectedIds, actions]);

  // Search & filter
  const hasActiveFilter = !!(state.searchQuery.trim() || contentTypeFilter || state.sourceAppFilter);

  const { results: searchResults } = useSearch({
    searchQuery: state.searchQuery,
    contentType: contentTypeFilter === 'pinned' ? '' : contentTypeFilter,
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
      const base = contentTypeFilter === 'pinned'
        ? searchResults.filter(i => i.is_pinned)
        : searchResults;
      return sortPinnedFirst(base);
    }

    let result = state.clipboardHistory;
    if (contentTypeFilter === 'pinned') {
      result = result.filter(i => i.is_pinned);
    } else if (contentTypeFilter) {
      if (contentTypeFilter === 'text') {
        result = result.filter(i => i.content_type === 'text' || i.content_type === 'rich_text');
      } else {
        result = result.filter(i => i.content_type === contentTypeFilter);
      }
    }
    if (state.sourceAppFilter) {
      result = result.filter(i => i.source_app === state.sourceAppFilter);
    }
    return sortPinnedFirst(result);
  }, [hasActiveFilter, state.clipboardHistory, state.searchQuery, contentTypeFilter, state.sourceAppFilter, searchResults]);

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

  // Context menu
  const { ctxMenu, openContextMenu: handleContextMenu, closeContextMenu, isPinned } = useContextMenu({
    selectedIds, setSelectedIds,
  });

  // Keyboard navigation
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

  const handleSnapPaste = useCallback(async (id: number, panelPinned: boolean) => {
    await actions.snapPaste(id, panelPinned);
    if (!panelPinned) collapseToPill();
  }, [actions, collapseToPill]);

  return {
    // State
    state,
    selectedIds,
    contentTypeFilter,
    setContentTypeFilter,
    filteredHistory,
    bgImageUrl,
    // Window
    windowMode,
    enterSnap,
    collapseToPill,
    expandFromPill,
    exitSnap,
    sidebarCollapsed,
    setSidebarCollapsed,
    sidebarManualRef,
    titleCompact,
    windowPinned,
    togglePinWindow,
    // Actions
    actions,
    handleSelect,
    handleContextMenu,
    closeContextMenu,
    handleDeleteClipboard,
    handleDeleteSelected,
    handleSnapPaste,
    handleUpdateSetting,
    clearSelection: useCallback(() => setSelectedIds(new Set()), []),
    // Context menu
    ctxMenu,
    isPinned,
    // Toast
    toastText,
    toastVisible,
    showToast,
    // Keyboard
    focusedIndex,
    virtuosoRef,
    searchInputRef,
    // Data
    loadMore,
    hasActiveFilter,
  };
}
