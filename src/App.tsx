// SPDX-License-Identifier: GPL-3.0-or-later
import { canPreview } from './hooks/useImageViewer';
import { pinPicture } from './hooks/useApi';
import { usePreviewLifecycle } from './hooks/useImageCache';
import { useCallback, useMemo, useEffect, useRef } from 'react';
import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ErrorBoundary from './components/ErrorBoundary';
import SnapPanel from './components/SnapPanel';
import TitleBar from './components/TitleBar';
import ContentRouter from './components/ContentRouter';
import ContextMenu from './components/ContextOverlay';
import ToastMessage from './components/ToastMessage';
import { DeleteUndo } from './components/DeleteUndo';
import { useDataLayer } from './hooks/useDataLayer';
import { useHistoryView } from './hooks/useHistoryView';
import { useClipboardActions, fireAndForget } from './hooks/useClipboardActions';
import { useWindowManager } from './hooks/useWindowManager';
import { useSnapMode } from './hooks/useSnapMode';
import { useSettingsManager } from './hooks/useSettingsManager';
import { useToast } from './hooks/useToast';
import { useGlobalError } from './hooks/useGlobalError';
import { useSnapHotkeyStatus } from './hooks/useSnapHotkeyStatus';

function AppContent() {
  const { state, dispatch } = useAppState();
  const { sidebarCollapsed, setSidebarCollapsed, sidebarManualRef,
    titleCompact, windowPinned, setWindowPinned, togglePinWindow } = useWindowManager();
  const { text: toastText, visible: toastVisible, show: showToast, error, showError } = useToast();

  useGlobalError(showError);
  useSnapHotkeyStatus(showError);
  const { loadMore, libraryStatus, retryLibrary } = useDataLayer();
  const { privacy_prefix_visible, privacy_suffix_visible } = state.settings;
  const maskOptions = useMemo(() => ({
    prefixVisible: privacy_prefix_visible,
    suffixVisible: privacy_suffix_visible,
  }), [privacy_prefix_visible, privacy_suffix_visible]);

  const { bgImageUrl, updateSetting: handleUpdateSetting } = useSettingsManager({
    settings: state.settings,
    dispatch,
  });

  const actions = useClipboardActions({ dispatch, showToast, windowPinned });

  const history = useHistoryView({ actions, windowPinned });

  const { windowMode, enterSnap, collapseToPill, exitSnap } = useSnapMode({
    windowPinned, setWindowPinned, dispatch,
  });

  const snapMemory = useRef({ query: '', filter: 'all', selected: null as number | null, left: 0, index: 0 });
  const handleSnapPaste = useCallback(async (id: number, panelPinned: boolean, plain = false) => {
    // snapPaste resolves to whether the paste landed; leave the panel open when it did not.
    if (await actions.snapPaste(id, panelPinned, plain)) {
      window.dispatchEvent(new Event('snap-pasted'));
      if (!panelPinned) collapseToPill();
    }
  }, [actions, collapseToPill]);

  useEffect(() => {
    const paste = (event: Event) => {
      const id = (event as CustomEvent<number>).detail;
      if (windowMode === 'normal') void actions.pasteItem(id).catch(() => {});
    };
    window.addEventListener('preview-paste', paste);
    return () => window.removeEventListener('preview-paste', paste);
  }, [windowMode, actions]);

  // Sync clipboard history ref for actions
  // (useCallback wrapper to avoid adding history as dependency of actions)
  const syncRef = useCallback((h: typeof state.clipboardHistory) => actions.syncHistory(h), [actions]);
  // Search excerpts belong only to the results view.
  syncRef(state.clipboardHistory);

  usePreviewLifecycle(windowMode);

  if (windowMode === 'pill' || windowMode === 'snap') {
    return (
      <div className="snap-root">
        <SnapPanel
          memory={snapMemory.current}
          items={state.clipboardHistory}
          onCopy={fireAndForget(actions.copyItem)}
          onPaste={handleSnapPaste}
          onTogglePin={actions.togglePin}
          onDelete={actions.deleteSelected}
          onCollapse={collapseToPill}
          onExitSnap={exitSnap}
          collapsed={windowMode === 'pill'}
          edge={state.settings.snap_edge as 'right' | 'top'}
        />
        <ToastMessage text={toastText} visible={toastVisible} error={error} />
      </div>
    );
  }

  return (
    <div className={`app-window${windowPinned ? ' pinned' : ''}`} data-has-bg={bgImageUrl ? 'true' : undefined}>
      {state.activeTab === 'history' && <DeleteUndo />}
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
        <Sidebar collapsed={sidebarCollapsed} />

        <div className="content-pane" onClick={(e) => {
          if ((e.target as HTMLElement).closest('.clip-item, .content-header, .search-box, button')) return;
          history.clearSelection();
        }} onScroll={() => { if (history.ctxMenu) history.closeContextMenu(); }}>
          {libraryStatus === 'error' ? (
            <div className="empty-state">
              <button className="search-retry" onClick={retryLibrary}>加载失败，点击重试</button>
            </div>
          ) : state.isLoading || libraryStatus === 'loading' ? (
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
                position: history.position,
                typeFilter: state.contentTypeFilter,
                sourceFilter: state.sourceAppFilter,
                filteredHistory: history.filteredHistory,
                isSearching: history.isSearching,
                retrySearch: history.retrySearch,
                selectedIds: history.selectedIds,
                focusedIndex: history.focusedIndex,
                virtuosoRef: history.virtuosoRef,
                onSelect: history.handleSelect,
                onContextMenu: history.handleContextMenu,
                maskOptions,
                onUpdateTags: fireAndForget(actions.updateTags),
                onCopy: fireAndForget(actions.copyItem),
                onTogglePin: history.handleTogglePin,
                onDelete: history.handleDeleteClipboard,
                onOpen: fireAndForget(actions.openItem),
                onPastePlain: fireAndForget(actions.pasteItemPlain),
                onDoubleClick: fireAndForget(actions.pasteItem),
                loadMore: history.hasActiveFilter ? history.filteredLoadMore : loadMore,
                hasActiveFilter: history.hasActiveFilter,
                searchQuery: state.searchQuery,
                onSearchChange: (q) => dispatch({ type: 'SET_SEARCH_QUERY', payload: q }),
                searchInputRef: history.searchInputRef,
                selectedCount: history.selectedIds.size,
                onDeleteSelected: history.handleDeleteSelected,
              }}
              snippetGroups={state.snippetGroups}
              snippets={state.snippets}
              fileGroups={state.fileGroups}
              fileFavorites={state.fileFavorites}
              clipboardHistory={state.clipboardHistory}
              settings={state.settings}
              dispatch={dispatch}
              showToast={showToast} showError={showError}
              onUpdateSetting={handleUpdateSetting}
              onEnterSnap={enterSnap}
            />
          )}
        </div>
      </div>

      {history.ctxMenu && (
        <ContextMenu
          x={history.ctxMenu.x}
          y={history.ctxMenu.y}
          selectedCount={history.selectedIds.size}
          isPinned={history.isPinned}
          onDesktopPin={history.filteredHistory.some(item => item.id === history.ctxMenu?.itemId &&
            item.content_type === 'image' && canPreview(item)) ? () => {
            history.closeContextMenu();
            void pinPicture(history.ctxMenu!.itemId).catch(() => {});
          } : undefined}
          onCopy={() => {
            history.closeContextMenu();
            void actions.copyItem(history.ctxMenu!.itemId).catch(() => { /* useApi reports errors */ });
          }}
          onTogglePin={() => {
            history.closeContextMenu();
            void history.handleTogglePin(history.ctxMenu!.itemId, !history.isPinned);
          }}
          onDelete={() => {
            if (history.selectedIds.size > 1) history.handleDeleteSelected();
            else history.handleDeleteClipboard(history.ctxMenu!.itemId);
            history.closeContextMenu();
          }}
          onClose={history.closeContextMenu}
        />
      )}

      <ToastMessage text={toastText} visible={toastVisible} error={error} />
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
