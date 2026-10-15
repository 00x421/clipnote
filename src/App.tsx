import { useCallback } from 'react';
import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ErrorBoundary from './components/ErrorBoundary';
import SnapPanel from './components/SnapPanel';
import TitleBar from './components/TitleBar';
import ContentRouter from './components/ContentRouter';
import ContextMenu from './components/ContextOverlay';
import ToastMessage from './components/ToastMessage';
import { useDataLayer } from './hooks/useDataLayer';
import { useHistoryView } from './hooks/useHistoryView';
import { useClipboardActions } from './hooks/useClipboardActions';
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
  const { text: toastText, visible: toastVisible, show: showToast } = useToast();

  useGlobalError(showToast);
  useSnapHotkeyStatus(showToast);
  const { loadMore } = useDataLayer();

  const { bgImageUrl, updateSetting: handleUpdateSetting } = useSettingsManager({
    settings: state.settings,
    dispatch,
  });

  const actions = useClipboardActions({ dispatch, showToast, windowPinned });

  const history = useHistoryView({ actions, windowPinned });

  const { windowMode, enterSnap, collapseToPill, exitSnap } = useSnapMode({
    windowPinned, setWindowPinned, dispatch,
  });

  const handleSnapPaste = useCallback(async (id: number, panelPinned: boolean) => {
    await actions.snapPaste(id, panelPinned);
    if (!panelPinned) collapseToPill();
  }, [actions, collapseToPill]);

  // Sync clipboard history ref for actions
  // (useCallback wrapper to avoid adding history as dependency of actions)
  const syncRef = useCallback((h: typeof state.clipboardHistory) => actions.syncHistory(h), [actions]);
  syncRef(state.clipboardHistory);

  if (windowMode === 'pill' || windowMode === 'snap') {
    return (
      <div className="snap-root">
        <SnapPanel
          items={state.clipboardHistory}
          onCopy={actions.copyItem}
          onPaste={handleSnapPaste}
          onTogglePin={actions.togglePin}
          onDelete={history.handleDeleteClipboard}
          onCollapse={collapseToPill}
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
        <Sidebar collapsed={sidebarCollapsed} />

        <div className="content-pane" onClick={(e) => {
          if ((e.target as HTMLElement).closest('.clip-item, .content-header, .search-box, button')) return;
          history.clearSelection();
        }} onScroll={() => { if (history.ctxMenu) history.closeContextMenu(); }}>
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
                filteredHistory: history.filteredHistory,
                selectedIds: history.selectedIds,
                focusedIndex: history.focusedIndex,
                virtuosoRef: history.virtuosoRef,
                onSelect: history.handleSelect,
                onContextMenu: history.handleContextMenu,
                maskOptions: { prefixVisible: state.settings.privacy_prefix_visible, suffixVisible: state.settings.privacy_suffix_visible },
                onUpdateTags: actions.updateTags,
                onCopy: actions.copyItem,
                onTogglePin: actions.togglePin,
                onDelete: history.handleDeleteClipboard,
                onOpen: actions.openItem,
                onPastePlain: actions.pasteItemPlain,
                onDoubleClick: actions.pasteItem,
                loadMore,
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
              showToast={showToast}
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
          onCopy={async () => { await actions.copyItem(history.ctxMenu!.itemId); history.closeContextMenu(); }}
          onTogglePin={() => {
            actions.togglePin(history.ctxMenu!.itemId, !history.isPinned);
            showToast(history.isPinned ? '已取消置顶' : '已置顶');
            history.closeContextMenu();
          }}
          onDelete={() => {
            if (history.selectedIds.size > 1) history.handleDeleteSelected();
            else history.handleDeleteClipboard(history.ctxMenu!.itemId);
            history.closeContextMenu();
          }}
          onClose={history.closeContextMenu}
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
