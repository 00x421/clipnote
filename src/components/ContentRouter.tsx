import { useCallback } from 'react';
import { Search, Trash2 } from 'lucide-react';
import type { TabType, ClipboardEntry, SnippetGroup, Snippet, FileGroup, FileFavorite, Settings } from '../types';
import type { AppAction } from '../store/AppContext';
import type { MaskOptions } from '../utils/privacyMask';
import ClipboardList from './ClipboardList';
import SnippetList from './SnippetList';
import FileList from './FileList';
import TagManager from './TagManager';
import SettingsPanel from './SettingsPanel';
import { MarqueeInput } from './MarqueeInput';
import * as api from '../hooks/useApi';

interface HistoryTabProps {
  filteredHistory: ClipboardEntry[];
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
  showToast: (msg: string) => void;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap: () => void;
}

export default function ContentRouter({
  activeTab, historyProps,
  snippetGroups, snippets, fileGroups, fileFavorites,
  clipboardHistory, settings, dispatch, showToast,
  onUpdateSetting, onEnterSnap,
}: ContentRouterProps) {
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
            placeholder="搜索剪贴板..."
            value={historyProps.searchQuery}
            onChange={e => historyProps.onSearchChange(e.target.value)}
          />
        </div>
        <button className="del-btn" title="删除选中" onClick={historyProps.onDeleteSelected} style={{ position: 'relative' }}>
          <Trash2 size={14} />
          {historyProps.selectedCount > 1 && <span className="del-count">{historyProps.selectedCount}</span>}
        </button>
      </div>}
      <div className="tab-content" key={activeTab}>
        {renderTab()}
      </div>
    </>
  );

  function renderTab() {
    switch (activeTab) {
      case 'history':
        return (
          <ClipboardList
            items={historyProps.filteredHistory}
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
            endReached={historyProps.hasActiveFilter ? undefined : historyProps.loadMore}
            onUpdateEntry={(entry) => dispatch({ type: 'UPDATE_CLIPBOARD_ENTRY', payload: entry })}
          />
        );
      case 'snippets':
        return (
          <SnippetList
            groups={snippetGroups}
            snippets={snippets}
            onCreateGroup={async (name) => { await api.createSnippetGroup(name); await refreshSnippetGroups(); }}
            onDeleteGroup={async (id) => { await api.deleteSnippetGroup(id); await refreshSnippetGroups(); await refreshSnippets(); }}
            onRenameGroup={async (id, name) => { await api.renameSnippetGroup(id, name); await refreshSnippetGroups(); }}
            onReorderGroups={async (ids) => { await api.reorderSnippetGroups(ids); await refreshSnippetGroups(); }}
            onCreateSnippet={async (groupId, content, title) => { await api.createSnippet(groupId, content, title); await refreshSnippets(); }}
            onUpdateSnippet={async (id, content, title) => { await api.updateSnippet(id, content, title); await refreshSnippets(); }}
            onDeleteSnippet={async (id) => { await api.deleteSnippet(id); await refreshSnippets(); }}
            onCopy={() => showToast('已复制到剪贴板')}
          />
        );
      case 'files':
        return (
          <FileList
            groups={fileGroups}
            files={fileFavorites}
            onCreateGroup={async (name) => { await api.createFileGroup(name); await refreshFileGroups(); }}
            onDeleteGroup={async (id) => { await api.deleteFileGroup(id); await refreshFileGroups(); await refreshFileFavorites(); }}
            onRenameGroup={async (id, name) => { await api.renameFileGroup(id, name); await refreshFileGroups(); }}
            onReorderGroups={async (ids) => { await api.reorderFileGroups(ids); await refreshFileGroups(); }}
            onAddFile={async (groupId, path, n, isFolder) => { await api.addFileFavorite(groupId, path, n, isFolder); await refreshFileFavorites(); }}
            onRemoveFile={async (id) => { await api.removeFileFavorite(id); await refreshFileFavorites(); }}
            onReorderFiles={async (ids) => { await api.reorderFileFavorites(ids); await refreshFileFavorites(); }}
            onError={showToast}
          />
        );
      case 'tags':
        return <TagManager entries={clipboardHistory} onCopy={() => showToast('已复制到剪贴板')} onError={showToast} />;
      case 'settings':
        return <SettingsPanel settings={settings} onUpdateSetting={onUpdateSetting} onEnterSnap={onEnterSnap} />;
      default:
        return null;
    }
  }
}
