import { Search, Trash2 } from 'lucide-react';
import type { TabType, ClipboardEntry, SnippetGroup, Snippet, FileGroup, FileFavorite, Settings } from '../types';
import ClipboardList from './ClipboardList';
import SnippetList from './SnippetList';
import FileList from './FileList';
import TagManager from './TagManager';
import SettingsPanel from './SettingsPanel';
import * as api from '../hooks/useApi';

interface ContentRouterProps {
  activeTab: TabType;
  // History tab
  filteredHistory: ClipboardEntry[];
  selectedIds: Set<number>;
  focusedIndex: number;
  virtuosoRef: React.RefObject<any>;
  onSelect: (id: number, e?: React.MouseEvent) => void;
  onContextMenu: (e: React.MouseEvent, id: number) => void;
  maskOptions: { prefixVisible: number; suffixVisible: number; maskEmailDomain: boolean };
  onUpdateTags: (id: number, tags: string[]) => void;
  onCopy: (id: number) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  onOpen: (id: number) => void;
  onDoubleClick: (id: number) => void;
  endReached?: () => void;
  loadMore?: () => void;
  hasActiveFilter: boolean;
  // Search
  searchQuery: string;
  onSearchChange: (query: string) => void;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  // Delete selected
  selectedCount: number;
  onDeleteSelected: () => void;
  // Snippets
  snippetGroups: SnippetGroup[];
  snippets: Snippet[];
  dispatch: React.Dispatch<any>;
  // Files
  fileGroups: FileGroup[];
  fileFavorites: FileFavorite[];
  // Tags
  clipboardHistory: ClipboardEntry[];
  showToast: (msg: string) => void;
  // Settings
  settings: Settings;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap: () => void;
}

export default function ContentRouter(props: ContentRouterProps) {
  const {
    activeTab, filteredHistory, selectedIds, focusedIndex, virtuosoRef,
    onSelect, onContextMenu, maskOptions, onUpdateTags, onCopy, onTogglePin,
    onDelete, onOpen, onDoubleClick, loadMore, hasActiveFilter,
    searchQuery, onSearchChange, searchInputRef,
    selectedCount, onDeleteSelected,
    snippetGroups, snippets, dispatch,
    fileGroups, fileFavorites,
    clipboardHistory, showToast,
    settings, onUpdateSetting, onEnterSnap,
  } = props;

  return (
    <>
      {activeTab === 'history' && <div className="content-header">
        <div className="search-box" role="search">
          <Search size={14} />
          <input
            type="text"
            ref={searchInputRef}
            placeholder="搜索剪贴板..."
            value={searchQuery}
            onChange={e => onSearchChange(e.target.value)}
          />
        </div>
        <button className="del-btn" title="删除选中" onClick={onDeleteSelected} style={{ position: 'relative' }}>
          <Trash2 size={14} />
          {selectedCount > 1 && <span className="del-count">{selectedCount}</span>}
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
            items={filteredHistory}
            selectedIds={selectedIds}
            focusedIndex={focusedIndex}
            virtuosoRef={virtuosoRef}
            onSelect={onSelect}
            onContextMenu={onContextMenu}
            maskOptions={maskOptions}
            onUpdateTags={onUpdateTags}
            onCopy={onCopy}
            onTogglePin={onTogglePin}
            onDelete={onDelete}
            onOpen={onOpen}
            onDoubleClick={onDoubleClick}
            endReached={hasActiveFilter ? undefined : loadMore}
          />
        );
      case 'snippets':
        return (
          <SnippetList
            groups={snippetGroups}
            snippets={snippets}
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
            groups={fileGroups}
            files={fileFavorites}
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
        return <TagManager entries={clipboardHistory} onCopy={() => showToast('已复制到剪贴板')} onError={showToast} />;
      case 'settings':
        return (
          <SettingsPanel
            settings={settings}
            onUpdateSetting={onUpdateSetting}
            onEnterSnap={onEnterSnap}
          />
        );
      default:
        return null;
    }
  }
}
