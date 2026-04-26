import { useEffect, useState, useCallback } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ClipboardList from './components/ClipboardList';
import DetailPanel from './components/DetailPanel';
import SnippetList from './components/SnippetList';
import FileList from './components/FileList';
import TagManager from './components/TagManager';
import SettingsPanel from './components/SettingsPanel';
import * as api from './hooks/useApi';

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
        const [history, groups, snippets, fileGroups, fileFavorites, settings] = await Promise.all([
          api.getHistory(100, 0),
          api.getSnippetGroups(),
          api.getSnippets(),
          api.getFileGroups(),
          api.getFileFavorites(),
          api.getSettings(),
        ]);
        dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: history });
        dispatch({ type: 'SET_SNIPPET_GROUPS', payload: groups });
        dispatch({ type: 'SET_SNIPPETS', payload: snippets });
        dispatch({ type: 'SET_FILE_GROUPS', payload: fileGroups });
        dispatch({ type: 'SET_FILE_FAVORITES', payload: fileFavorites });
        dispatch({ type: 'SET_SETTINGS', payload: settings });
        applyTheme(settings.theme, settings.style, settings.surface_opacity);
      } catch (error) {
        console.error('Failed to load data:', error);
      }
    };
    loadData();
  }, [dispatch]);

  useEffect(() => {
    const unlisten = listen<{ content: string; content_type: string; source_app: string; preview: string }>(
      'clipboard-change', async (event) => {
        try {
          await api.addClipboard(event.payload.content, event.payload.content_type, event.payload.source_app, event.payload.preview);
          const history = await api.getHistory(100, 0);
          dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: history });
        } catch (error) {
          console.error('Failed to save clipboard:', error);
        }
      }
    );
    return () => { unlisten.then(fn => fn()); };
  }, [dispatch]);

  const applyTheme = (theme: string, style: string, surfaceOpacity: number = 50) => {
    const root = document.documentElement;
    const normalizedStyle = style === 'acrylic' ? 'acrylic' : 'mica';
    root.setAttribute('data-style', normalizedStyle);
    const scale = Math.min(2, Math.max(0, surfaceOpacity / 50));
    root.style.setProperty('--surface-opacity-scale', scale.toString());
    if (theme === 'dark') root.classList.add('dark');
    else if (theme === 'light') root.classList.remove('dark');
    else {
      if (window.matchMedia('(prefers-color-scheme: dark)').matches) root.classList.add('dark');
      else root.classList.remove('dark');
    }
  };

  // Re-apply dark class when OS theme changes (only when theme=system)
  useEffect(() => {
    const media = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => {
      if (state.settings.theme === 'system') {
        const root = document.documentElement;
        if (media.matches) root.classList.add('dark');
        else root.classList.remove('dark');
      }
    };
    media.addEventListener('change', handler);
    return () => media.removeEventListener('change', handler);
  }, [state.settings.theme]);

  const handleDeleteClipboard = async (id: number) => {
    const list = filteredHistory;
    const idx = list.findIndex(e => e.id === id);
    await api.deleteClipboard(id);
    dispatch({ type: 'DELETE_CLIPBOARD_ENTRY', payload: id });
    if (selectedId === id) {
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
    const history = await api.getHistory(100, 0);
    dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: history });
  };

  const handleUpdateSetting = async (key: string, value: string) => {
    await api.setSetting(key, value);
    const settings = await api.getSettings();
    dispatch({ type: 'SET_SETTINGS', payload: settings });
    applyTheme(settings.theme, settings.style, settings.surface_opacity);
  };

  const filteredHistory = state.clipboardHistory.filter(item => {
    const q = state.searchQuery.trim().toLowerCase();
    const matchesSearch = !q ||
      item.content.toLowerCase().includes(q) ||
      item.preview.toLowerCase().includes(q) ||
      item.tags.some(t => t.toLowerCase().includes(q));
    const matchesType = contentTypeFilter === 'pinned'
      ? item.is_pinned
      : !contentTypeFilter || item.content_type === contentTypeFilter;
    const matchesApp = !state.sourceAppFilter || (item.source_app || '未知') === state.sourceAppFilter;
    return matchesSearch && matchesType && matchesApp;
  });

  const selectedItem = selectedId ? state.clipboardHistory.find(e => e.id === selectedId) : null;

  const handleContextMenu = (e: React.MouseEvent, itemId: number) => {
    e.preventDefault();
    setSelectedId(itemId);
    setCtxMenu({ x: e.clientX, y: e.clientY, itemId });
  };

  const closeContextMenu = () => setCtxMenu(null);

  const isPinned = ctxMenu ? (state.clipboardHistory.find(e => e.id === ctxMenu.itemId)?.is_pinned ?? false) : false;

  const renderContent = () => {
    switch (state.activeTab) {
      case 'history':
        return (
          <ClipboardList
            items={filteredHistory}
            selectedId={selectedId}
            onSelect={setSelectedId}
            onContextMenu={handleContextMenu}
            onUpdateTags={async (id, tags) => {
              await api.updateTags(id, tags);
              dispatch({ type: 'SET_CLIPBOARD_HISTORY', payload: await api.getHistory(100, 0) });
            }}
            onCopy={async (content, contentType) => {
              if (contentType === 'image' && content.startsWith('data:')) {
                await api.setClipboardImage(content);
              } else {
                await api.setClipboardContent(content);
              }
              showToast('已复制');
            }}
            onTogglePin={handleTogglePin}
            onDelete={handleDeleteClipboard}
            onDoubleClick={async (content, contentType) => {
              await api.pasteContent(content, contentType, windowPinned);
            }}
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
                placeholder="搜索剪贴板历史..."
                value={state.searchQuery}
                onChange={e => dispatch({ type: 'SET_SEARCH_QUERY', payload: e.target.value })}
              />
            </div>
          </div>

          {renderContent()}
        </div>

        {state.activeTab === 'history' && (
          <DetailPanel
            item={selectedItem ?? null}
            onDelete={handleDeleteClipboard}
            onTogglePin={handleTogglePin}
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
              const item = state.clipboardHistory.find(e => e.id === ctxMenu.itemId);
              if (item) {
                if (item.content_type === 'image' && item.content.startsWith('data:')) {
                  await api.setClipboardImage(item.content);
                } else {
                  await api.setClipboardContent(item.content);
                }
                showToast('已复制');
              }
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
