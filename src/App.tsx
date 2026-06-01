import { useEffect, useState, useCallback, useRef, useMemo } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Pin, Settings, Minus, Maximize2, X, ClipboardCopy, Lock, Unlock, Trash2, Check, Search, PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ClipboardList from './components/ClipboardList';
import SnippetList from './components/SnippetList';
import FileList from './components/FileList';
import TagManager from './components/TagManager';
import SettingsPanel from './components/SettingsPanel';
import ErrorBoundary from './components/ErrorBoundary';
import SnapPanel from './components/SnapPanel';
import * as api from './hooks/useApi';
import { useClipboardEvents } from './hooks/useClipboardEvents';
import { useThemeApply } from './hooks/useThemeApply';
import { useHistoryFetch } from './hooks/useHistoryFetch';
import { useSearch } from './hooks/useSearch';
import { useKeyboardNavigation } from './hooks/useKeyboardNavigation';
import { useSnapShortcut } from './hooks/useSnapShortcut';
import { useToast } from './hooks/useToast';
import { useClipboardActions } from './hooks/useClipboardActions';
import type { ClipboardEntry } from './types';

const appWindow = getCurrentWindow();

function AppContent() {
  const { state, dispatch } = useAppState();
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [contentTypeFilter, setContentTypeFilter] = useState('');
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; itemId: number } | null>(null);
  const [windowPinned, setWindowPinned] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const sidebarManualRef = useRef(false);
  const [titleCompact, setTitleCompact] = useState(false);
  const { text: toastText, visible: toastVisible, show: showToast } = useToast();
  const [shown, setShown] = useState(false);
  const settingsTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingSettingsRef = useRef<Record<string, string>>({});

  useThemeApply(state.settings.theme, state.settings.style, state.settings.surface_opacity);

  useEffect(() => {
    const initSize = async () => {
      try {
        const factor = await appWindow.scaleFactor();
        const size = await appWindow.outerSize();
        const w = size.width / factor;
        setTitleCompact(w <= 600);
        if (w <= 520) setSidebarCollapsed(true);
      } catch (e) { console.warn('Failed to get window size:', e); }
    };
    initSize();
    const unlisten = appWindow.onResized(({ payload: size }) => {
      const w = size.width;
      if (w <= 520) {
        if (!sidebarManualRef.current) setSidebarCollapsed(true);
      } else {
        sidebarManualRef.current = false;
        setSidebarCollapsed(false);
      }
      setTitleCompact(w <= 600);
    });
    return () => { unlisten.then(fn => fn()); };
  }, []);

  useEffect(() => {
    if (shown) return;
    let cancelled = false;
    requestAnimationFrame(() => {
      if (cancelled) return;
      requestAnimationFrame(() => {
        if (cancelled) return;
        appWindow.show();
        setShown(true);
      });
    });
    return () => { cancelled = true; };
  }, [shown]);

  const setHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const appendHistory = useCallback((items: ClipboardEntry[]) => {
    dispatch({ type: 'APPEND_CLIPBOARD_HISTORY', payload: items });
  }, [dispatch]);

  const { fetchHistory, loadMore } = useHistoryFetch({
    setHistory,
    appendHistory,
    pageSize: 50,
  });

  const togglePinWindow = useCallback(async () => {
    const next = !windowPinned;
    setWindowPinned(next);
    await api.setWindowPinned(next);
  }, [windowPinned]);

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

  // ── Snap mode ───────────────────────────────
  const windowMode = state.windowMode;

  const enterSnap = useCallback(async () => {
    if (windowPinned) { setWindowPinned(false); await api.setWindowPinned(false); }
    await api.snapEnter();
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
  }, [dispatch, windowPinned]);

  const collapseToPill = useCallback(async () => {
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'pill' });
    await api.snapCollapse();
  }, [dispatch]);

  const expandFromPill = useCallback(async () => {
    await api.snapEnter();
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
  }, [dispatch]);

  const exitSnap = useCallback(async () => {
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'normal' });
    await api.snapRestore();
  }, [dispatch]);

  useSnapShortcut(useCallback(() => {
    if (windowMode === 'normal') enterSnap();
    else if (windowMode === 'snap') collapseToPill();
    else expandFromPill();
  }, [windowMode, enterSnap, collapseToPill, expandFromPill]));

  useEffect(() => {
    if (windowMode !== 'snap') return;
    const handler = (e: KeyboardEvent) => {
      if (e.key === 'Escape') collapseToPill();
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [windowMode, collapseToPill]);

  const actions = useClipboardActions({ dispatch, showToast, windowPinned });

  useEffect(() => {
    actions.syncHistory(state.clipboardHistory);
  }, [state.clipboardHistory, actions]);

  const handleDeleteClipboard = async (id: number) => {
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
  };

  const handleDeleteSelected = useCallback(async () => {
    const ids = [...selectedIds];
    if (ids.length === 0) return;
    await actions.deleteSelected(ids);
    setSelectedIds(new Set());
  }, [selectedIds, actions]);

  const handleUpdateSetting = (key: string, value: string) => {
    dispatch({ type: 'SET_SETTING', payload: { key, value } });
    pendingSettingsRef.current[key] = value;
    if (settingsTimerRef.current) clearTimeout(settingsTimerRef.current);
    settingsTimerRef.current = setTimeout(() => {
      const pending = { ...pendingSettingsRef.current };
      pendingSettingsRef.current = {};
      Object.entries(pending).forEach(([k, v]) => api.setSetting(k, v));
    }, 200);
  };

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

  const handleContextMenu = (e: React.MouseEvent, itemId: number) => {
    e.preventDefault();
    if (!selectedIds.has(itemId)) {
      setSelectedIds(new Set([itemId]));
    }
    const menuWidth = 230;
    const menuHeight = 200;
    let x = e.clientX;
    let y = e.clientY;
    if (x + menuWidth > window.innerWidth) x = window.innerWidth - menuWidth - 8;
    if (y + menuHeight > window.innerHeight) y = window.innerHeight - menuHeight - 8;
    setCtxMenu({ x, y, itemId });
  };

  const closeContextMenu = () => setCtxMenu(null);

  useEffect(() => {
    if (!ctxMenu) return;
    const handler = (e: KeyboardEvent) => { if (e.key === 'Escape') closeContextMenu(); };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [ctxMenu]);

  const isPinned = ctxMenu ? (state.clipboardHistory.find(e => e.id === ctxMenu.itemId)?.is_pinned ?? false) : false;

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

  const renderContent = () => {
    switch (state.activeTab) {
      case 'history':
        return (
          <ClipboardList
            items={filteredHistory}
            selectedIds={selectedIds}
            focusedIndex={focusedIndex}
            virtuosoRef={virtuosoRef}
            onSelect={handleSelect}
            onContextMenu={handleContextMenu}
            maskOptions={{ prefixVisible: state.settings.privacy_prefix_visible, suffixVisible: state.settings.privacy_suffix_visible, maskEmailDomain: state.settings.privacy_mask_email_domain }}
            onUpdateTags={actions.updateTags}
            onCopy={actions.copyItem}
            onTogglePin={actions.togglePin}
            onDelete={handleDeleteClipboard}
            onOpen={actions.openItem}
            onDoubleClick={actions.pasteItem}
            endReached={hasActiveFilter ? undefined : loadMore}
          />
        );
      case 'snippets':
        return (
          <SnippetList
            groups={state.snippetGroups}
            snippets={state.snippets}
            onCreateGroup={async (name) => {
              await api.createSnippetGroup(name);
              dispatch({ type: 'SET_SNIPPET_GROUPS', payload: await api.getSnippetGroups() });
            }}
            onDeleteGroup={async (id) => {
              await api.deleteSnippetGroup(id);
              dispatch({ type: 'SET_SNIPPET_GROUPS', payload: await api.getSnippetGroups() });
              dispatch({ type: 'SET_SNIPPETS', payload: await api.getSnippets() });
            }}
            onRenameGroup={async (id, name) => {
              await api.renameSnippetGroup(id, name);
              dispatch({ type: 'SET_SNIPPET_GROUPS', payload: await api.getSnippetGroups() });
            }}
            onCreateSnippet={async (groupId, content, title) => {
              await api.createSnippet(groupId, content, title);
              dispatch({ type: 'SET_SNIPPETS', payload: await api.getSnippets() });
            }}
            onDeleteSnippet={async (id) => {
              await api.deleteSnippet(id);
              dispatch({ type: 'SET_SNIPPETS', payload: await api.getSnippets() });
            }}
            onCopy={() => showToast('已复制到剪贴板')}
          />
        );
      case 'files':
        return (
          <FileList
            groups={state.fileGroups}
            files={state.fileFavorites}
            onCreateGroup={async (name) => {
              await api.createFileGroup(name);
              dispatch({ type: 'SET_FILE_GROUPS', payload: await api.getFileGroups() });
            }}
            onDeleteGroup={async (id) => {
              await api.deleteFileGroup(id);
              dispatch({ type: 'SET_FILE_GROUPS', payload: await api.getFileGroups() });
              dispatch({ type: 'SET_FILE_FAVORITES', payload: await api.getFileFavorites() });
            }}
            onRenameGroup={async (id, name) => {
              await api.renameFileGroup(id, name);
              dispatch({ type: 'SET_FILE_GROUPS', payload: await api.getFileGroups() });
            }}
            onAddFile={async (groupId, path, name, isFolder) => {
              await api.addFileFavorite(groupId, path, name, isFolder);
              dispatch({ type: 'SET_FILE_FAVORITES', payload: await api.getFileFavorites() });
            }}
            onRemoveFile={async (id) => {
              await api.removeFileFavorite(id);
              dispatch({ type: 'SET_FILE_FAVORITES', payload: await api.getFileFavorites() });
            }}
          />
        );
      case 'tags':
        return <TagManager entries={state.clipboardHistory} onCopy={() => showToast('已复制到剪贴板')} onError={showToast} />;
      case 'settings':
        return (
          <SettingsPanel
            settings={state.settings}
            onUpdateSetting={handleUpdateSetting}
            onEnterSnap={enterSnap}
          />
        );
      default:
        return null;
    }
  };

  // Snap mode renders (must be after handleDeleteClipboard/handleTogglePin)
  if (windowMode === 'pill' || windowMode === 'snap') {
    return (
      <div className="snap-root">
        <SnapPanel
          items={state.clipboardHistory}
          onCopy={actions.snapCopy}
          onPaste={actions.snapPaste}
          onTogglePin={actions.togglePin}
          onDelete={handleDeleteClipboard}
          onCollapse={collapseToPill}
          onExpand={expandFromPill}
          onExitSnap={exitSnap}
          collapsed={windowMode === 'pill'}
          maskOptions={{ prefixVisible: state.settings.privacy_prefix_visible, suffixVisible: state.settings.privacy_suffix_visible, maskEmailDomain: state.settings.privacy_mask_email_domain }}
        />
      </div>
    );
  }

  return (
    <div className={`app-window${windowPinned ? ' pinned' : ''}`}>
      {/* Titlebar */}
      <div className="titlebar" onMouseDown={e => {
        if ((e.target as HTMLElement).closest('.tb-right')) return;
        if (e.detail > 1) return;
        e.preventDefault();
        appWindow.startDragging();
      }} onDoubleClick={e => {
        if ((e.target as HTMLElement).closest('.tb-right')) return;
        appWindow.toggleMaximize();
      }}>
        <div className="tb-left">
          <div className="tb-title">
            <span>{titleCompact ? 'ClipNote' : 'ClipNote 剪记'}</span>
          </div>
        </div>
        <div className="tb-center" />
        <div className="tb-right">
          <button className={`tb-btn ${sidebarCollapsed ? '' : 'active'}`} title={sidebarCollapsed ? '显示侧边栏' : '隐藏侧边栏'} onClick={() => { sidebarManualRef.current = true; setSidebarCollapsed(prev => !prev); }}>
            {sidebarCollapsed ? <PanelLeftOpen size={10} /> : <PanelLeftClose size={10} />}
          </button>
          <button className={`tb-btn ${windowPinned ? 'active' : ''}`} title={windowPinned ? '取消置顶' : '置顶窗口'} onClick={togglePinWindow}>
            {windowPinned ? <Lock size={10} /> : <Unlock size={10} />}
          </button>
          <button className={`tb-btn ${state.activeTab === 'settings' ? 'active' : ''}`} title="设置" onClick={() => dispatch({ type: 'SET_TAB', payload: state.activeTab === 'settings' ? 'history' : 'settings' })}>
            <Settings size={10} />
          </button>
          <button className="tb-btn" title="最小化" onClick={() => appWindow.minimize()}>
            <Minus size={10} />
          </button>
          <button className="tb-btn" title="最大化" onClick={() => appWindow.toggleMaximize()}>
            <Maximize2 size={10} />
          </button>
          <button className="tb-btn close" title="关闭" onClick={() => appWindow.hide()}>
            <X size={10} />
          </button>
        </div>
      </div>

      {/* Main Three-Column Layout */}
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
          {state.activeTab === 'history' && <div className="content-header">
            <div className="search-box">
              <Search size={14} />
              <input
                type="text"
                ref={searchInputRef}
                placeholder="搜索剪贴板..."
                value={state.searchQuery}
                onChange={e => dispatch({ type: 'SET_SEARCH_QUERY', payload: e.target.value })}
              />
            </div>
            <button className="del-btn" title="删除选中" onClick={handleDeleteSelected} style={{ position: 'relative' }}>
              <Trash2 size={14} />
              {selectedIds.size > 1 && <span className="del-count">{selectedIds.size}</span>}
            </button>
          </div>}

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
            <div className="tab-content" key={state.activeTab}>
              {renderContent()}
            </div>
          )}
        </div>
      </div>

      {/* Context Menu */}
      {ctxMenu && (
        <>
          <div className="ctx-overlay" onClick={closeContextMenu} />
          <div className="ctx-menu" style={{ left: ctxMenu.x, top: ctxMenu.y }}>
            {selectedIds.size <= 1 && <>
              <div className="ctx-item" onClick={async () => {
                await actions.copyItem(ctxMenu.itemId);
                closeContextMenu();
              }}>
                <ClipboardCopy size={14} className="ctx-icon" /> <span>复制</span>
              </div>
              <div className="ctx-div" />
              <div className="ctx-item" onClick={() => {
                actions.togglePin(ctxMenu.itemId, !isPinned);
                showToast(isPinned ? '已取消置顶' : '已置顶');
                closeContextMenu();
              }}>
                <Pin size={14} className="ctx-icon" /> <span>{isPinned ? '取消置顶' : '置顶'}</span>
              </div>
              <div className="ctx-div" />
            </>}
            <div className="ctx-item danger" onClick={() => {
              if (selectedIds.size > 1) {
                handleDeleteSelected();
              } else {
                handleDeleteClipboard(ctxMenu.itemId);
              }
              closeContextMenu();
            }}>
              <Trash2 size={14} className="ctx-icon" /> <span>{selectedIds.size > 1 ? `删除 ${selectedIds.size} 条` : '删除'}</span>
            </div>
          </div>
        </>
      )}

      <div className={`toast ${toastVisible ? 'show' : ''}`}>
        <Check size={14} />
        <span>{toastText}</span>
      </div>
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
