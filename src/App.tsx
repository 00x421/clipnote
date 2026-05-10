import { useEffect, useState, useCallback, useRef, useMemo } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ClipboardList from './components/ClipboardList';
import DetailPanel from './components/DetailPanel';
import SnippetList from './components/SnippetList';
import FileList from './components/FileList';
import TagManager from './components/TagManager';
import SettingsPanel from './components/SettingsPanel';
import SnapPanel from './components/SnapPanel';
import SnapPill from './components/SnapPill';
import * as api from './hooks/useApi';
import { useClipboardEvents } from './hooks/useClipboardEvents';
import { useThemeApply } from './hooks/useThemeApply';
import { useHistoryFetch } from './hooks/useHistoryFetch';
import { useSearch } from './hooks/useSearch';
import { useKeyboardNavigation } from './hooks/useKeyboardNavigation';
import { useSnapShortcut } from './hooks/useSnapShortcut';
import type { ClipboardDetail, ClipboardEntry } from './types';

const appWindow = getCurrentWindow();

function AppContent() {
  const { state, dispatch } = useAppState();
  const [selectedId, setSelectedId] = useState<number | undefined>();
  const [showSettings, setShowSettings] = useState(false);
  const [contentTypeFilter, setContentTypeFilter] = useState('');
  const [toastText, setToastText] = useState('');
  const [toastVisible, setToastVisible] = useState(false);
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; itemId: number } | null>(null);
  const [windowPinned, setWindowPinned] = useState(false);
  const [snapPinned, setSnapPinned] = useState(false);
  const [detail, setDetail] = useState<ClipboardDetail | null>(null);
  const detailLoadingRef = useRef<number | null>(null);

  useThemeApply(state.settings.theme, state.settings.style, state.settings.surface_opacity);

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

  const showToast = useCallback((text: string) => {
    setToastText(text);
    setToastVisible(true);
    setTimeout(() => setToastVisible(false), 1800);
  }, []);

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
    } catch {}
  }, [dispatch]);

  useClipboardEvents({ onNewEntry: handleNewEntry, onLinkMetadataUpdated: handleLinkMetadataUpdated });

  // ── Snap mode ───────────────────────────────
  const windowMode = state.windowMode;

  const enterSnap = useCallback(async () => {
    if (windowPinned) { setWindowPinned(false); await api.setWindowPinned(false); }
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
    await api.snapEnter();
  }, [dispatch, windowPinned]);

  const collapseToPill = useCallback(async () => {
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'pill' });
    await api.snapCollapse();
  }, [dispatch]);

  const expandFromPill = useCallback(async () => {
    dispatch({ type: 'SET_WINDOW_MODE', payload: 'snap' });
    await api.snapEnter();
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

  const snapCopy = useCallback(async (id: number) => {
    try {
      const d = await api.getClipboardDetail(id);
      if (d.content_type === 'image') await api.setClipboardImage(d.content);
      else await api.setClipboardContent(d.content);
      api.incrementUseCount(id).catch(() => {});
      showToast('已复制');
      api.playSound().catch(() => {});
    } catch {}
  }, [showToast]);

  const snapPaste = useCallback(async (id: number) => {
    try {
      const d = await api.getClipboardDetail(id);
      await api.pasteContent(d.content, d.content_type, false);
      api.incrementUseCount(id).catch(() => {});
      api.playSound().catch(() => {});
    } catch {}
  }, []);

  useEffect(() => {
    if (!selectedId) {
      setDetail(null);
      return;
    }
    let cancelled = false;
    detailLoadingRef.current = selectedId;
    api.getClipboardDetail(selectedId).then(d => {
      if (!cancelled && detailLoadingRef.current === selectedId) {
        setDetail(d);
      }
    }).catch(() => {});
    return () => { cancelled = true; };
  }, [selectedId]);

  const handleDeleteClipboard = async (id: number) => {
    const list = filteredHistory;
    const idx = list.findIndex(e => e.id === id);
    await api.deleteClipboard(id);
    dispatch({ type: 'DELETE_CLIPBOARD_ENTRY', payload: id });
    if (selectedId === id) {
      setDetail(null);
      const remaining = list.filter(e => e.id !== id);
      if (remaining.length > 0 && idx >= 0) {
        const nextIdx = Math.min(idx, remaining.length - 1);
        setSelectedId(remaining[nextIdx].id);
      } else {
        setSelectedId(undefined);
      }
    }
  };

  const handleTogglePin = async (id: number, pinned: boolean) => {
    await api.togglePin(id, pinned);
    dispatch({
      type: 'SET_CLIPBOARD_HISTORY',
      payload: state.clipboardHistory.map(e => e.id === id ? { ...e, is_pinned: pinned } : e),
    });
  };

  const handleUpdateSetting = async (key: string, value: string) => {
    await api.setSetting(key, value);
    const settings = await api.getSettings();
    dispatch({ type: 'SET_SETTINGS', payload: settings });
  };

  const hasActiveFilter = !!(state.searchQuery.trim() || contentTypeFilter || state.sourceAppFilter);

  const { results: searchResults } = useSearch({
    searchQuery: state.searchQuery,
    contentType: contentTypeFilter === 'pinned' ? '' : contentTypeFilter,
    sourceApp: state.sourceAppFilter,
    enabled: !!state.searchQuery.trim() && state.activeTab === 'history',
  });

  const filteredHistory = useMemo(() => {
    if (!hasActiveFilter) return state.clipboardHistory;

    if (state.searchQuery.trim()) {
      return contentTypeFilter === 'pinned'
        ? searchResults.filter(i => i.is_pinned)
        : searchResults;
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
    return result;
  }, [hasActiveFilter, state.clipboardHistory, state.searchQuery, contentTypeFilter, state.sourceAppFilter, searchResults]);

  const handleContextMenu = (e: React.MouseEvent, itemId: number) => {
    e.preventDefault();
    setSelectedId(itemId);
    setCtxMenu({ x: e.clientX, y: e.clientY, itemId });
  };

  const closeContextMenu = () => setCtxMenu(null);

  const isPinned = ctxMenu ? (state.clipboardHistory.find(e => e.id === ctxMenu.itemId)?.is_pinned ?? false) : false;

  const searchInputRef = useRef<HTMLInputElement>(null);

  const { focusedIndex, virtuosoRef } = useKeyboardNavigation({
    items: filteredHistory,
    onSelect: setSelectedId,
    onCopy: async (id) => {
      try {
        const d = await api.getClipboardDetail(id);
        if (d.content_type === 'image') {
          await api.setClipboardImage(d.content);
        } else {
          await api.setClipboardContent(d.content);
        }
        api.incrementUseCount(id).catch(() => {});
        showToast('已复制');
        api.playSound().catch(() => {});
      } catch {}
    },
    onPaste: async (id) => {
      try {
        const d = await api.getClipboardDetail(id);
        await api.pasteContent(d.content, d.content_type, windowPinned);
        api.incrementUseCount(id).catch(() => {});
        api.playSound().catch(() => {});
      } catch {}
    },
    onDelete: handleDeleteClipboard,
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
            selectedId={selectedId}
            focusedIndex={focusedIndex}
            virtuosoRef={virtuosoRef}
            onSelect={setSelectedId}
            onContextMenu={handleContextMenu}
            privacyProtection={state.settings.privacy_protection}
            maskOptions={{ prefixVisible: state.settings.privacy_prefix_visible, suffixVisible: state.settings.privacy_suffix_visible, maskEmailDomain: state.settings.privacy_mask_email_domain }}
            onUpdateTags={async (id, tags) => {
              await api.updateTags(id, tags);
              dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: await api.getHistory(100, 0) });
            }}
            onCopy={async (id) => {
              try {
                const d = await api.getClipboardDetail(id);
                if (d.content_type === 'image') {
                  await api.setClipboardImage(d.content);
                } else {
                  await api.setClipboardContent(d.content);
                }
                 api.incrementUseCount(id).catch(() => {});
                 showToast('已复制');
                 api.playSound().catch(() => {});
               } catch {}
             }}
             onTogglePin={handleTogglePin}
             onDelete={handleDeleteClipboard}
             onDoubleClick={async (id) => {
               try {
                 const d = await api.getClipboardDetail(id);
                 await api.pasteContent(d.content, d.content_type, windowPinned);
                 api.incrementUseCount(id).catch(() => {});
                 api.playSound().catch(() => {});
               } catch {}
            }}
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
        return <TagManager entries={state.clipboardHistory} onCopy={() => showToast('已复制到剪贴板')} />;
      default:
        return null;
    }
  };

  const filterLabel = contentTypeFilter === 'pinned' ? '置顶'
    : contentTypeFilter === 'text' ? '文本'
    : contentTypeFilter === 'url' ? '链接'
    : contentTypeFilter === 'image' ? '图片'
    : contentTypeFilter === 'video' ? '视频'
    : contentTypeFilter === 'audio' ? '音频'
    : contentTypeFilter === 'color' ? '颜色'
    : contentTypeFilter === 'code' ? '代码'
    : contentTypeFilter === 'file' ? '文件'
    : contentTypeFilter === 'other' ? '其他'
    : '全部';

  // Snap mode renders (must be after handleDeleteClipboard/handleTogglePin)
  if (windowMode === 'pill') {
    return (
      <div className="snap-pill-root">
        <SnapPill count={state.clipboardHistory.length} onExpand={expandFromPill} />
      </div>
    );
  }

  if (windowMode === 'snap') {
    return (
      <div className="snap-root">
        <SnapPanel
          items={state.clipboardHistory}
          onCopy={snapCopy}
          onPaste={snapPaste}
          onTogglePin={handleTogglePin}
          onDelete={handleDeleteClipboard}
          onCollapse={collapseToPill}
          onExitSnap={exitSnap}
          snapPinned={snapPinned}
          onToggleSnapPin={() => setSnapPinned(p => !p)}
          privacyProtection={state.settings.privacy_protection}
          maskOptions={{ prefixVisible: state.settings.privacy_prefix_visible, suffixVisible: state.settings.privacy_suffix_visible, maskEmailDomain: state.settings.privacy_mask_email_domain }}
        />
      </div>
    );
  }

  return (
    <div className="app-window">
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
          <div className="tb-icon">
            <svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
          </div>
          <div className="tb-title">
            <span>{filterLabel}</span>
            <strong>{filteredHistory.length} 条记录</strong>
          </div>
        </div>
        <div className="tb-center" />
        <div className="tb-right">
          <button className={`tb-btn ${windowPinned ? 'active' : ''}`} title={windowPinned ? '取消置顶' : '置顶窗口'} onClick={togglePinWindow}>
            <svg viewBox="0 0 12 12"><path d="M3 1h6M6 1v9M4 10h4" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" /></svg>
          </button>
          <button className="tb-btn" title="设置" onClick={() => setShowSettings(true)}>
            <svg viewBox="0 0 12 12"><circle cx="6" cy="6" r="2" stroke="currentColor" strokeWidth="1.2" fill="none" /><path d="M10.5 7.5a.83.83 0 0 0 .17.91l.03.03a1 1 0 0 1-1.41 1.41l-.03-.03a.83.83 0 0 0-.91-.17.83.83 0 0 0-.5.76V10.5a1 1 0 0 1-2 0v-.06a.83.83 0 0 0-.54-.76.83.83 0 0 0-.91.17l-.03.03a1 1 0 0 1-1.41-1.41l.03-.03A.83.83 0 0 0 2.34 7.5a.83.83 0 0 0-.76-.5H1.5a1 1 0 0 1 0-2h.06a.83.83 0 0 0 .76-.54.83.83 0 0 0-.17-.91l-.03-.03a1 1 0 0 1 1.41-1.41l.03.03a.83.83 0 0 0 .91.17H4.5a.83.83 0 0 0 .5-.76V1.5a1 1 0 0 1 2 0v.06a.83.83 0 0 0 .54.76.83.83 0 0 0 .91-.17l.03-.03a1 1 0 0 1 1.41 1.41l-.03.03a.83.83 0 0 0-.17.91v0a.83.83 0 0 0 .76.54h.06a1 1 0 0 1 0 2h-.06a.83.83 0 0 0-.76.54z" stroke="currentColor" strokeWidth="0.8" fill="none" /></svg>
          </button>
          <button className="tb-btn" title="最小化" onClick={() => appWindow.minimize()}>
            <svg viewBox="0 0 12 12"><line x1="2" y1="6" x2="10" y2="6" /></svg>
          </button>
          <button className="tb-btn" title="最大化" onClick={() => appWindow.toggleMaximize()}>
            <svg viewBox="0 0 12 12"><rect x="2" y="2" width="8" height="8" rx="1" /></svg>
          </button>
          <button className="tb-btn close" title="关闭" onClick={() => appWindow.hide()}>
            <svg viewBox="0 0 12 12"><line x1="3" y1="3" x2="9" y2="9" /><line x1="9" y1="3" x2="3" y2="9" /></svg>
          </button>
        </div>
      </div>

      {/* Main Three-Column Layout */}
      <div className="main-body">
        <Sidebar
          onSettingsClick={() => setShowSettings(true)}
          contentTypeFilter={contentTypeFilter}
          onContentTypeChange={setContentTypeFilter}
        />

        <div className="content-pane">
          <div className="content-header">
            <button className="del-btn" title="删除选中" onClick={() => {
              if (selectedId) handleDeleteClipboard(selectedId);
            }}>
              <svg viewBox="0 0 24 24"><polyline points="3 6 5 6 21 6" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" /></svg>
            </button>
            <div className="search-box">
              <svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8" /><line x1="21" y1="21" x2="16.65" y2="16.65" /></svg>
              <input
                type="text"
                ref={searchInputRef}
                placeholder="搜索剪贴板历史..."
                value={state.searchQuery}
                onChange={e => dispatch({ type: 'SET_SEARCH_QUERY', payload: e.target.value })}
              />
            </div>
          </div>

          {state.isLoading ? (
            <div className="loading-skeleton">
              {Array.from({ length: 8 }).map((_, i) => (
                <div key={i} className="skeleton-item" style={{ animationDelay: `${i * 0.06}s` }}>
                  <div className="skeleton-thumb" />
                  <div className="skeleton-lines">
                    <div className="skeleton-line" style={{ width: '60%' }} />
                    <div className="skeleton-line short" style={{ width: '40%' }} />
                  </div>
                </div>
              ))}
            </div>
          ) : (
            renderContent()
          )}
        </div>

        {state.activeTab === 'history' && (
          <DetailPanel
            item={detail}
            onDelete={handleDeleteClipboard}
            onTogglePin={handleTogglePin}
            privacyProtection={state.settings.privacy_protection}
            onUpdateTags={async (id, tags) => {
              await api.updateTags(id, tags);
              dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: await api.getHistory(100, 0) });
            }}
          />
        )}
      </div>

      {/* Context Menu */}
      {ctxMenu && (
        <>
          <div className="ctx-overlay" onClick={closeContextMenu} />
          <div className="ctx-menu" style={{ left: ctxMenu.x, top: ctxMenu.y }}>
            <div className="ctx-item" onClick={async () => {
              try {
                const d = await api.getClipboardDetail(ctxMenu.itemId);
                if (d.content_type === 'image') {
                  await api.setClipboardImage(d.content);
                } else {
                  await api.setClipboardContent(d.content);
                }
                showToast('已复制');
                api.playSound().catch(() => {});
              } catch {}
              closeContextMenu();
            }}>
              <span className="ci">📋</span> 复制
              <span className="ck">C</span>
            </div>
            <div className="ctx-div" />
            <div className="ctx-item" onClick={() => {
              handleTogglePin(ctxMenu.itemId, !isPinned);
              showToast(isPinned ? '已取消置顶' : '已置顶');
              closeContextMenu();
            }}>
              <span className="ci">📌</span> {isPinned ? '取消置顶' : '置顶'}
              <span className="ck">T</span>
            </div>
            <div className="ctx-div" />
            <div className="ctx-item danger" onClick={() => {
              handleDeleteClipboard(ctxMenu.itemId);
              closeContextMenu();
            }}>
              <span className="ci">🗑️</span> 删除
              <span className="ck">D</span>
            </div>
          </div>
        </>
      )}

      <SettingsPanel
        settings={state.settings}
        isOpen={showSettings}
        onClose={() => setShowSettings(false)}
        onUpdateSetting={handleUpdateSetting}
        onEnterSnap={enterSnap}
      />

      <div className={`toast ${toastVisible ? 'show' : ''}`}>
        <svg viewBox="0 0 24 24"><polyline points="3 8 7 12 13 4" /></svg>
        <span>{toastText}</span>
      </div>
    </div>
  );
}

export default function App() {
  return (
    <AppProvider>
      <AppContent />
    </AppProvider>
  );
}
