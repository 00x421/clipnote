// SPDX-License-Identifier: GPL-3.0-or-later
import { getTypeLabel } from './clipboard/helpers';
import { TrashPanel } from './TrashPanel';
import { resultHint } from '../utils/resultAction';
import { lazy, Suspense, useCallback } from 'react';
import { Search, Trash2, X } from 'lucide-react';
import type { TabType, ClipboardEntry, SnippetGroup, Snippet, FileGroup, FileFavorite, Settings } from '../types';
import type { AppAction } from '../store/AppContext';
import type { MaskOptions } from '../utils/privacyMask';
import ClipboardList from './ClipboardList';
import { MarqueeInput } from './MarqueeInput';
import * as api from '../hooks/useApi';

const SnippetList = lazy(() => import('./SnippetList'));
const FileList = lazy(() => import('./FileList'));
const TagManager = lazy(() => import('./TagManager'));
const SettingsPanel = lazy(() => import('./SettingsPanel'));

interface HistoryTabProps {
  position: { id: number; index: number };
  typeFilter: string;
  sourceFilter: string;
  filteredHistory: ClipboardEntry[];
  isSearching: boolean;
  retrySearch?: () => void;
  selectedIds: Set<number>;
  focusedIndex: number;
  virtuosoRef: React.RefObject<any>;
  onSelect: (id: number, e?: React.MouseEvent) => void;
  onContextMenu: (e: React.MouseEvent, id: number) => void;
  maskOptions: MaskOptions;
  onUpdateTags: (id: number, tags: string[]) => void;
  onCopy: (id: number) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  onOpen: (id: number) => void;
  onPastePlain?: (id: number) => void;
  onDoubleClick: (id: number) => void;
  loadMore?: () => void;
  hasActiveFilter: boolean;
  searchQuery: string;
  onSearchChange: (query: string) => void;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  selectedCount: number;
  onDeleteSelected: () => void;
}

interface ContentRouterProps {
  activeTab: TabType;
  historyProps: HistoryTabProps;
  // Shared state from AppContext
  snippetGroups: SnippetGroup[];
  snippets: Snippet[];
  fileGroups: FileGroup[];
  fileFavorites: FileFavorite[];
  clipboardHistory: ClipboardEntry[];
  settings: Settings;
  dispatch: React.Dispatch<AppAction>;
  showError: (msg: string) => void;
  showToast: (msg: string) => void;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap: () => void;
}

export default function ContentRouter({
  activeTab, historyProps,
  snippetGroups, snippets, fileGroups, fileFavorites,
  clipboardHistory, settings, dispatch, showToast, showError,
  onUpdateSetting, onEnterSnap,
}: ContentRouterProps) {
  const updateEntry = useCallback((entry: ClipboardEntry) => {
    dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: entry });
  }, [dispatch]);
  const refreshSnippetGroups = useCallback(
    () => api.getSnippetGroups().then(d => dispatch({ type: 'SET_SNIPPET_GROUPS', payload: d })),
    [dispatch],
  );
  const refreshSnippets = useCallback(
    () => api.getSnippets().then(d => dispatch({ type: 'SET_SNIPPETS', payload: d })),
    [dispatch],
  );
  const refreshFileGroups = useCallback(
    () => api.getFileGroups().then(d => dispatch({ type: 'SET_FILE_GROUPS', payload: d })),
    [dispatch],
  );
  const refreshFileFavorites = useCallback(
    () => api.getFileFavorites().then(d => dispatch({ type: 'SET_FILE_FAVORITES', payload: d })),
    [dispatch],
  );

  return (
    <>
      {activeTab === 'history' && <div className="content-header">
        <div className="search-box" role="search">
          <Search size={14} />
          <MarqueeInput
            type="text"
            ref={historyProps.searchInputRef}
            aria-label="搜索剪贴板"
            className="history-search-input"
            title={resultHint}
            placeholder="搜索剪贴板 · 空格分词"
            value={historyProps.searchQuery}
            onChange={e => historyProps.onSearchChange(e.target.value)}
          />
          {historyProps.searchQuery && (
            <button className="search-clear" aria-label="清空搜索" title="清空搜索（Esc）" onClick={() => {
              historyProps.onSearchChange('');
              historyProps.searchInputRef.current?.focus();
            }}><X size={14} /></button>
          )}
        </div>
        <button disabled={!historyProps.selectedCount} className="del-btn" title="删除选中" onClick={historyProps.onDeleteSelected} style={{ position: 'relative' }}>
          <Trash2 size={14} />
          {historyProps.selectedCount > 1 && <span className="del-count">{historyProps.selectedCount}</span>}
        </button>
      </div>}
      {activeTab === 'history' && (historyProps.typeFilter || historyProps.sourceFilter) &&
        <div className="active-criteria">
          {historyProps.typeFilter && <button onClick={() => dispatch({ type: 'SET_CONTENT_TYPE_FILTER', payload: '' })}>
            {historyProps.typeFilter === 'pinned' ? '置顶' : getTypeLabel(historyProps.typeFilter)} <X size={11} />
          </button>}
          {historyProps.sourceFilter && <button onClick={() => dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: '' })}>
            {historyProps.sourceFilter} <X size={11} />
          </button>}
          <button onClick={() => {
            dispatch({ type: 'SET_CONTENT_TYPE_FILTER', payload: '' });
            dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: '' });
            historyProps.onSearchChange('');
          }}>清除全部</button>
        </div>}
      <div className="tab-content" key={activeTab}>
        <Suspense fallback={<div className="empty-state" role="status">正在加载…</div>}>
          {renderTab()}
        </Suspense>
      </div>
    </>
  );

  function renderTab() {
    switch (activeTab) {
      case 'history':
        return (
          <ClipboardList
            position={historyProps.position}
            items={historyProps.filteredHistory}
            isSearching={historyProps.isSearching}
            retrySearch={historyProps.retrySearch}
            hasActiveFilter={historyProps.hasActiveFilter}
            selectedIds={historyProps.selectedIds}
            focusedIndex={historyProps.focusedIndex}
            virtuosoRef={historyProps.virtuosoRef}
            onSelect={historyProps.onSelect}
            onContextMenu={historyProps.onContextMenu}
            maskOptions={historyProps.maskOptions}
            onUpdateTags={historyProps.onUpdateTags}
            onCopy={historyProps.onCopy}
            onTogglePin={historyProps.onTogglePin}
            onDelete={historyProps.onDelete}
            onOpen={historyProps.onOpen}
            onPastePlain={historyProps.onPastePlain}
            onDoubleClick={historyProps.onDoubleClick}
            endReached={historyProps.loadMore}
            onUpdateEntry={updateEntry}
          />
        );
      case 'snippets':
        return (
          <SnippetList
            groups={snippetGroups}
            snippets={snippets}
            onCreateGroup={async (name) => { await api.createSnippetGroup(name); await refreshSnippetGroups().catch(ignoreRefreshError); }}
            onDeleteGroup={async id => {
              const group = snippetGroups.find(g => g.id === id);
              const count = snippets.filter(item => item.group_id === id).length;
              if (!group || !window.confirm(`删除分组「${group.name}」及其中的 ${count} 条短语？此操作无法撤销。`)) return;
              await api.deleteSnippetGroup(id);
              await Promise.all([refreshSnippetGroups(), refreshSnippets()]);
              showToast('已删除短语分组');
            }}
            onRenameGroup={async (id, name) => { await api.renameSnippetGroup(id, name); await refreshSnippetGroups(); }}
            onReorderGroups={async (ids) => { await api.reorderSnippetGroups(ids); await refreshSnippetGroups(); }}
            onCreateSnippet={async (groupId, content, title) => { await api.createSnippet(groupId, content, title); await refreshSnippets().catch(ignoreRefreshError); }}
            onUpdateSnippet={async (id, content, title) => { await api.updateSnippet(id, content, title); await refreshSnippets().catch(ignoreRefreshError); }}
            onDeleteSnippet={async id => {
              if (!window.confirm('删除这条短语？此操作无法撤销。')) return;
              await api.deleteSnippet(id);
              await refreshSnippets();
              showToast('已删除短语');
            }}
            onCopy={() => showToast('已复制到剪贴板')}
          />
        );
      case 'files':
        return (
          <FileList
            groups={fileGroups}
            files={fileFavorites}
            onCreateGroup={async (name) => { await api.createFileGroup(name); await refreshFileGroups().catch(ignoreRefreshError); }}
            onDeleteGroup={async id => {
              const group = fileGroups.find(g => g.id === id);
              const count = fileFavorites.filter(item => item.group_id === id).length;
              if (!group || !window.confirm(`移除分组「${group.name}」及其中的 ${count} 项收藏？磁盘上的文件和文件夹会保留。`)) return;
              await api.deleteFileGroup(id);
              await Promise.all([refreshFileGroups(), refreshFileFavorites()]);
              showToast('已移除收藏分组');
            }}
            onRenameGroup={async (id, name) => { await api.renameFileGroup(id, name); await refreshFileGroups(); }}
            onReorderGroups={async (ids) => { await api.reorderFileGroups(ids); await refreshFileGroups(); }}
            onAddFile={async (groupId, path, n, isFolder) => { await api.addFileFavorite(groupId, path, n, isFolder); await refreshFileFavorites(); }}
            onRemoveFile={async (id) => { await api.removeFileFavorite(id); await refreshFileFavorites(); showToast('已移除收藏，原文件保留'); }}
            onReorderFiles={async (ids) => { await api.reorderFileFavorites(ids); await refreshFileFavorites(); }}
            onError={showError}
          />
        );
      case 'tags':
        return <TagManager entries={clipboardHistory} onCopy={() => showToast('已复制到剪贴板')} onError={showError} onToast={showToast} />;
      case 'trash':
        return <TrashPanel />;
      case 'settings':
        return <SettingsPanel settings={settings} onUpdateSetting={onUpdateSetting} onEnterSnap={onEnterSnap} />;
      default:
        return null;
    }
  }
}

// useApi already reports read failures. Retrying a successful write can create duplicates.
function ignoreRefreshError() {}
