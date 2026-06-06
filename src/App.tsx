import { AppProvider, useAppState } from './store/AppContext';
import Sidebar from './components/Sidebar';
import ErrorBoundary from './components/ErrorBoundary';
import SnapPanel from './components/SnapPanel';
import TitleBar from './components/TitleBar';
import ContentRouter from './components/ContentRouter';
import ContextMenu from './components/ContextOverlay';
import ToastMessage from './components/ToastMessage';
import { useAppLogic } from './hooks/useAppLogic';

function AppContent() {
  const {
    state, selectedIds, contentTypeFilter, setContentTypeFilter,
    filteredHistory, bgImageUrl,
    windowMode, enterSnap, collapseToPill, expandFromPill, exitSnap,
    sidebarCollapsed, setSidebarCollapsed, sidebarManualRef,
    titleCompact, windowPinned, togglePinWindow,
    actions,
    handleSelect, handleContextMenu, closeContextMenu,
    handleDeleteClipboard, handleDeleteSelected,
    handleSnapPaste, handleUpdateSetting,
    clearSelection,
    ctxMenu, isPinned,
    toastText, toastVisible, showToast,
    focusedIndex, virtuosoRef, searchInputRef,
    loadMore, hasActiveFilter,
  } = useAppLogic();

  const { dispatch } = useAppState();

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
          clearSelection();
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
