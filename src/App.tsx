import { useEffect, useState, useCallback, useRef, useMemo } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ErrorBoundary from './components/ErrorBoundary';
import SnapPanel from './components/SnapPanel';
import TitleBar from './components/TitleBar';
import ContentRouter from './components/ContentRouter';
import ContextMenu from './components/ContextOverlay';
import ToastMessage from './components/ToastMessage';
import * as api from './hooks/useApi';
import { useClipboardEvents } from './hooks/useClipboardEvents';
import { useThemeApply } from './hooks/useThemeApply';
import { useHistoryFetch } from './hooks/useHistoryFetch';
import { useSearch } from './hooks/useSearch';
import { useKeyboardNavigation } from './hooks/useKeyboardNavigation';
import { useToast } from './hooks/useToast';
import { useClipboardActions } from './hooks/useClipboardActions';
import { useWindowManager } from './hooks/useWindowManager';
import { useSnapMode } from './hooks/useSnapMode';
import { useContextMenu } from './hooks/useContextMenu';
import { useGlobalError } from './hooks/useGlobalError';
import type { ClipboardEntry } from './types';

function AppContent() {
  const { state, dispatch } = useAppState();
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [contentTypeFilter, setContentTypeFilter] = useState('');
  const {
    sidebarCollapsed, setSidebarCollapsed, sidebarManualRef,
    titleCompact, windowPinned, setWindowPinned, togglePinWindow,
  } = useWindowManager();
  const { text: toastText, visible: toastVisible, show: showToast } = useToast();
  const [bgImageUrl, setBgImageUrl] = useState('');

  useThemeApply(state.settings.theme, state.settings.style, state.settings.surface_opacity);

  useEffect(() => {
    if (!state.settings.background_image) {
      setBgImageUrl('');
      return;
    }
    api.getBackgroundImagePath().then(path => {
      setBgImageUrl(path ? convertFileSrc(path) : '');
    }).catch(() => setBgImageUrl(''));
  }, [state.settings.background_image]);
  useGlobalError(showToast);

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
        api.cleanupExpired(settings.retention_days).catch(() => {});
      } catch (error) {
        console.error('Failed to load data:', error);
      } finally {
        dispatch({ type: 'SET_LOADING', payload: false });
      }
    };
    loadData();
  }, [dispatch, fetchHistory]);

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

  const { windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap } = useSnapMode({
    windowPinned, setWindowPinned, dispatch,
  });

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

  const settingsTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingSettingsRef = useRef<Record<string, string>>({});

  const handleUpdateSetting = useCallback((key: string, value: string) => {
    dispatch({ type: 'SET_SETTING', payload: { key, value } });
    pendingSettingsRef.current[key] = value;
    if (settingsTimerRef.current) clearTimeout(settingsTimerRef.current);
    settingsTimerRef.current = setTimeout(() => {
      const pending = { ...pendingSettingsRef.current };
      pendingSettingsRef.current = {};
      Object.entries(pending).forEach(([k, v]) => api.setSetting(k, v).catch(e => console.error(`Failed to persist setting ${k}:`, e)));
    }, 200);
  }, [dispatch]);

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

  const handleSnapPaste = useCallback(async (id: number, panelPinned: boolean) => {
    await actions.snapPaste(id, panelPinned);
    if (!panelPinned) collapseToPill();
  }, [actions, collapseToPill]);

  // Snap mode renders
  if (windowMode === 'pill' || windowMode === 'snap') {
    return (
      <div className="snap-root">
        <SnapPanel
          items={state.clipboardHistory}
          onCopy={actions.copyItem}
          onPaste={handleSnapPaste}
          onTogglePin={actions.togglePin}
          onDelete={handleDeleteClipboard}
          onCollapse={collapseToPill}
          onExpand={expandFromPill}
          onExitSnap={exitSnap}
          collapsed={windowMode === 'pill'}
          edge={state.settings.snap_edge as 'right' | 'bottom' | 'top'}
        />
      </div>
    );
  }

  return (
    <div className={`app-window${windowPinned ? ' pinned' : ''}`} data-has-bg={bgImageUrl ? 'true' : undefined}>
      {bgImageUrl && (
        <div className="bg-layer" style={{
          backgroundImage: `url(${bgImageUrl})`,
          opacity: state.settings.background_opacity / 100,
        }} />
      )}
      <TitleBar
        sidebarCollapsed={sidebarCollapsed}
        onToggleSidebar={() => { sidebarManualRef.current = true; setSidebarCollapsed(prev => !prev); }}
        windowPinned={windowPinned}
        onTogglePin={togglePinWindow}
        activeTab={state.activeTab}
        onTabChange={(tab) => dispatch({ type: 'SET_TAB', payload: tab })}
        titleCompact={titleCompact}
      />

      <div className="main-body">
        <Sidebar
          collapsed={sidebarCollapsed}
          contentTypeFilter={contentTypeFilter}
          onContentTypeChange={setContentTypeFilter}
        />

        <div className="content-pane" onClick={(e) => {
          if ((e.target as HTMLElement).closest('.clip-item, .content-header, .search-box, button')) return;
          setSelectedIds(new Set());
        }} onScroll={() => { if (ctxMenu) closeContextMenu(); }}>
          {state.isLoading ? (
            <div className="loading-skeleton">
              {Array.from({ length: 6 }).map((_, i) => (
                <div key={i} className="skeleton-item skeleton-pulse" style={{ animationDelay: `${i * 0.08}s` }}>
                  <div className="skeleton-meta">
                    <div className="skeleton-meta-dot" />
                    <div className="skeleton-meta-line" />
                  </div>
                  <div className="skeleton-preview" style={{ width: `${75 + (i % 3) * 10}%` }} />
                  <div className="skeleton-preview" />
                </div>
              ))}
            </div>
          ) : (
            <ContentRouter
              activeTab={state.activeTab}
              historyProps={{
                filteredHistory,
                selectedIds,
                focusedIndex,
                virtuosoRef,
                onSelect: handleSelect,
                onContextMenu: handleContextMenu,
                maskOptions: { prefixVisible: state.settings.privacy_prefix_visible, suffixVisible: state.settings.privacy_suffix_visible, maskEmailDomain: state.settings.privacy_mask_email_domain },
                onUpdateTags: actions.updateTags,
                onCopy: actions.copyItem,
                onTogglePin: actions.togglePin,
                onDelete: handleDeleteClipboard,
                onOpen: actions.openItem,
                onDoubleClick: actions.pasteItem,
                loadMore,
                hasActiveFilter,
                searchQuery: state.searchQuery,
                onSearchChange: (q) => dispatch({ type: 'SET_SEARCH_QUERY', payload: q }),
                searchInputRef,
                selectedCount: selectedIds.size,
                onDeleteSelected: handleDeleteSelected,
              }}
              snippetGroups={state.snippetGroups}
              snippets={state.snippets}
              fileGroups={state.fileGroups}
              fileFavorites={state.fileFavorites}
              clipboardHistory={state.clipboardHistory}
              settings={state.settings}
              dispatch={dispatch}
              showToast={showToast}
              onUpdateSetting={handleUpdateSetting}
              onEnterSnap={enterSnap}
            />
          )}
        </div>
      </div>

      {ctxMenu && (
        <ContextMenu
          x={ctxMenu.x}
          y={ctxMenu.y}
          selectedCount={selectedIds.size}
          isPinned={isPinned}
          onCopy={async () => { await actions.copyItem(ctxMenu.itemId); closeContextMenu(); }}
          onTogglePin={() => {
            actions.togglePin(ctxMenu.itemId, !isPinned);
            showToast(isPinned ? '已取消置顶' : '已置顶');
            closeContextMenu();
          }}
          onDelete={() => {
            if (selectedIds.size > 1) handleDeleteSelected();
            else handleDeleteClipboard(ctxMenu.itemId);
            closeContextMenu();
          }}
          onClose={closeContextMenu}
        />
      )}

      <ToastMessage text={toastText} visible={toastVisible} />
    </div>
  );
}

export default function App() {
  return (
    <AppProvider>
      <ErrorBoundary>
        <AppContent />
      </ErrorBoundary>
    </AppProvider>
  );
}
