// SPDX-License-Identifier: GPL-3.0-or-later
import { GroupedTop, LayoutSwitch, readGrouped } from './snap/GroupedTop';
import { nativeDragging } from '../utils/nativeDrag';
import { confirmDelete } from '../utils/confirmDelete';
import { useImageViewer, viewerOpen } from '../hooks/useImageViewer';
import { focusSearch, resultAction, resultHint } from '../utils/resultAction';
import { HorizontalStrip, centerCard } from './snap/HorizontalStrip';
import { useState, useCallback, useMemo, useEffect, useRef } from 'react';
import { useSearch } from '../hooks/useSearch';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { Pin, X, Search, Inbox, ChevronsDown, ChevronsUp } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { SnapClipCard } from './snap/SnapClipCard';
import { PRIMARY_FILTERS, MORE_FILTERS, ALL_FILTERS } from './snap/constants';
import { MarqueeInput } from './MarqueeInput';

interface SnapPanelProps {
  memory?: { query: string; filter: string; selected: number | null; left: number; index: number };
  items: ClipboardEntry[];
  onCopy: (id: number) => void;
  onPaste: (id: number, panelPinned: boolean, plain?: boolean) => void;
  onTogglePin: (id: number, pinned: boolean) => Promise<void>;
  onDelete: (rows: ClipboardEntry[], silent: boolean) => Promise<number[]>;
  onCollapse: () => void;
  onExitSnap: () => void;
  collapsed: boolean;
  edge: 'right' | 'top';
}

export default function SnapPanel({
  memory, items, onCopy, onPaste, onTogglePin, onDelete,
  onCollapse, onExitSnap, collapsed, edge,
}: SnapPanelProps) {
  // Only the top edge is a horizontal strip now: the bottom edge was dropped
  // because it shares the taskbar, which makes it awkward to press against.
  const isHorizontal = edge === 'top';
  const [grouped, setGrouped] = useState(readGrouped);
  const [groupId, setGroupId] = useState<number | null>(null);
  const showingSnippets = isHorizontal && grouped && groupId !== null;
  const [searchQuery, setSearchQuery] = useState(memory?.query ?? '');
  const [activeFilter, setActiveFilter] = useState(memory?.filter ?? 'all');
  const [selectedId, setSelectedId] = useState<number | null>(memory?.selected ?? null);
  const [snapPinned, setSnapPinned] = useState(false);
  const [showMore, setShowMore] = useState(false);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const horizontalListRef = useRef<HTMLDivElement>(null);

  // The text chip also includes 'other', so apply it locally.
  const { results: searchResults, isSearching, retrySearch, updateResults } = useSearch({
    searchQuery,
    enabled: !showingSnippets,
    contentType: activeFilter === 'all' || activeFilter === 'text' ? '' : activeFilter,
    sourceApp: '',
  });
  const filteredItems = useMemo(() => {
    // Server-side results are already filtered by query and content type; only
    // the 'text' chip needs its local extension ('other' counts as text here).
    if (searchQuery.trim()) {
      return activeFilter === 'text'
        ? searchResults.filter(i => i.content_type === 'text' || i.content_type === 'other')
        : searchResults;
    }
    let result = items;
    if (activeFilter !== 'all') {
      result = result.filter(i => {
        if (activeFilter === 'text') return i.content_type === 'text' || i.content_type === 'other';
        return i.content_type === activeFilter;
      });
    }
    return result;
  }, [items, activeFilter, searchQuery, searchResults]);

  const emptyMessage = isSearching ? '正在搜索…' : retrySearch
    ? <button className="search-retry" onClick={retrySearch}>搜索失败，点击重试</button>
    : searchQuery.trim() || activeFilter !== 'all' ? '没有匹配的记录' : '还没有剪贴板记录';

  const pinnedItems = useMemo(() => filteredItems.filter(i => i.is_pinned), [filteredItems]);
  const recentItems = useMemo(() => filteredItems.filter(i => !i.is_pinned), [filteredItems]);

  // While a search is active the list is `searchResults`, which does not follow
  // `items`. Without patching it here, a deleted card stayed on screen and a
  // pinned one kept its old icon and group — pressing Delete again then targeted
  // an id the backend no longer had and raised an error toast.
  const handleDelete = useCallback(async (id: number) => {
    const row = filteredItems.find(item => item.id === id);
    if (!row || !confirmDelete([row]) || !(await onDelete([row], true)).length) return false;
    updateResults(prev => prev.filter(i => i.id !== id));
    return true;
  }, [onDelete, updateResults, filteredItems]);

  const handleTogglePin = useCallback(async (id: number, pinned: boolean) => {
    try {
      await onTogglePin(id, pinned);
    } catch {
      return;
    }
    updateResults(prev => prev.map(i => (i.id === id ? { ...i, is_pinned: pinned } : i)));
  }, [onTogglePin, updateResults]);

  const handleMouseLeave = useCallback(() => {
    if (snapPinned || nativeDragging() || viewerOpen() || document.querySelector('.grouped-top [role="dialog"]')) return;
    onCollapse();
  }, [snapPinned, onCollapse]);

  const allItems = useMemo(() => {
    const result: (ClipboardEntry | 'section-pinned' | 'section-recent')[] = [];
    if (isHorizontal) return result;
    if (pinnedItems.length > 0) {
      result.push('section-pinned');
      result.push(...pinnedItems);
    }
    if (recentItems.length > 0) {
      result.push('section-recent');
      result.push(...recentItems);
    }
    return result;
  }, [isHorizontal, pinnedItems, recentItems]);

  // Keyboard order must match both rendered sections, even when a search
  // returns interleaved pins. Keep the target by id across inserts and re-pins.
  const ordered = useMemo(() => [...pinnedItems, ...recentItems], [pinnedItems, recentItems]);
  const previewImage = useImageViewer(ordered, selectedId, !collapsed && !showingSnippets);
  const focusedIndex = selectedId === null ? -1 : ordered.findIndex(item => item.id === selectedId);

  useEffect(() => {
    if (collapsed || showingSnippets) return;
    const prevKey = isHorizontal ? 'ArrowLeft' : 'ArrowUp';
    const nextKey = isHorizontal ? 'ArrowRight' : 'ArrowDown';

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing || document.querySelector('.group-editor-shade')) return;
      const tag = (e.target as HTMLElement).tagName;

      // Clear an active search before leaving the panel.
      if (e.key === 'Escape') {
        e.preventDefault();
        if (e.repeat) return;
        if (searchQuery) setSearchQuery('');
        else if (activeFilter !== 'all') setActiveFilter('all');
        else if (snapPinned) onExitSnap();
        else onCollapse();
        return;
      }

      const inSearch = (e.target as HTMLElement).matches?.('input.snap-search-input');
      if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && e.key.toLowerCase() === 'f'
        && tag !== 'TEXTAREA' && (tag !== 'INPUT' || inSearch)) {
        e.preventDefault();
        focusSearch(document.querySelector<HTMLInputElement>('.snap-search-input'));
        return;
      }
      const searching = inSearch && !!searchQuery.trim();
      if (tag === 'SELECT' || tag === 'TEXTAREA' || (tag === 'INPUT' && (!searching ||
        !['ArrowUp', 'ArrowDown', 'Enter'].includes(e.key)))) return;
      if (searching && e.key !== 'Enter' && (e.altKey || e.shiftKey || e.ctrlKey || e.metaKey)) return;
      if (tag === 'BUTTON' && ['Enter', ' ', 'Delete'].includes(e.key)) return;
      // Alt+1~9: paste the Nth pinned entry of the current view — the same
      // contract as the main window, so the panel is usable without the mouse.
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        const num = parseInt(e.key, 10);
        if (num >= 1 && num <= 9) {
          e.preventDefault();
          const target = pinnedItems[num - 1];
          if (target) onPaste(target.id, snapPinned);
          return;
        }
      }


      const key = searching && isHorizontal
        ? (e.key === 'ArrowUp' ? prevKey : e.key === 'ArrowDown' ? nextKey : e.key)
        : e.key;
      switch (key) {
        case nextKey:
        case prevKey: {
          if (!ordered.length) return;
          e.preventDefault();
          const delta = key === nextKey ? 1 : -1;
          const next = searching && focusedIndex < 0 && delta < 0 ? ordered.length - 1 : Math.max(0, Math.min(focusedIndex + delta, ordered.length - 1));
          if (next === focusedIndex) break;
          const id = ordered[next].id;
          if (tag === 'BUTTON') (e.target as HTMLElement).blur();
          setSelectedId(id);
          if (isHorizontal) {
            if (horizontalListRef.current) centerCard(horizontalListRef.current, next, pinnedItems.length);
          } else {
            const headers = pinnedItems.length > 0 && next >= pinnedItems.length ? 2 : 1;
            virtuosoRef.current?.scrollIntoView({ index: next + headers, align: 'center' });
          }
          break;
        }
        case 'Enter': {
          const item = ordered[focusedIndex < 0 && searching ? 0 : focusedIndex];
          if (!item || e.repeat) return;
          e.preventDefault();
          const action = resultAction(e, item.content_type);
          if (action === 'copy') onCopy(item.id);
          if (action === 'plain') onPaste(item.id, snapPinned, true);
          if (action === 'paste') onPaste(item.id, snapPinned);
          break;
        }
        case 'Delete': {
          if (focusedIndex < 0 || e.repeat) return;
          e.preventDefault();
          const id = ordered[focusedIndex].id;
          const next = ordered[focusedIndex + 1]?.id ?? ordered[focusedIndex - 1]?.id ?? null;
          void handleDelete(id).then(deleted => {
            if (deleted) setSelectedId(current => current === id ? next : current);
          });
          break;
        }
        case '/': {
          if (!e.ctrlKey && !e.altKey && !e.shiftKey) {
            e.preventDefault();
            document.querySelector<HTMLInputElement>('.snap-search-input')?.focus();
          }
          break;
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [collapsed, showingSnippets, activeFilter, searchQuery, focusedIndex, ordered, pinnedItems, snapPinned, onPaste, onCopy, handleDelete, onCollapse, onExitSnap, isHorizontal]);

  useEffect(() => {
    const paste = (event: Event) => {
      // A viewer opened from the snap panel posts its paste here even if the
      // panel was collapsed to the pill in the meantime.
      onPaste((event as CustomEvent<number>).detail, snapPinned);
    };
    window.addEventListener('preview-paste', paste);
    return () => window.removeEventListener('preview-paste', paste);
  }, [onPaste, snapPinned]);

  const previous = useRef({ searchQuery, activeFilter });
  useEffect(() => {
    if (memory) Object.assign(memory, { query: searchQuery, filter: activeFilter, selected: selectedId });
    if (previous.current.searchQuery === searchQuery && previous.current.activeFilter === activeFilter) return;
    previous.current = { searchQuery, activeFilter };
    setSelectedId(null);
    if (memory) { memory.left = 0; memory.index = 0; }
    if (horizontalListRef.current) horizontalListRef.current.scrollLeft = 0;
    virtuosoRef.current?.scrollToIndex(0);
  }, [activeFilter, searchQuery, selectedId, memory]);

  useEffect(() => {
    const reset = () => {
      setSearchQuery('');
      setActiveFilter('all');
      setSelectedId(null);
      if (memory) { memory.left = 0; memory.index = 0; }
      if (horizontalListRef.current) horizontalListRef.current.scrollLeft = 0;
      virtuosoRef.current?.scrollToIndex(0);
    };
    window.addEventListener('snap-pasted', reset);
    return () => window.removeEventListener('snap-pasted', reset);
  }, [memory]);

  const clearSearch = searchQuery && <button className="snap-search-clear" title="清空搜索"
    onClick={() => setSearchQuery('')}><X size={13} /></button>;



  const renderFilters = (compact = false) => (
    <>
      {(compact ? ALL_FILTERS : PRIMARY_FILTERS).map(f => (
        <button
          key={f.id}
          className={`snap-filter-chip${activeFilter === f.id ? ' active' : ''}`}
          onClick={() => { setActiveFilter(f.id); if (f.id === 'all') setSearchQuery(''); setShowMore(false); }}
        >
          {f.label}
        </button>
      ))}
      {!compact && (
        <button
          className={`snap-filter-chip more${showMore ? ' active' : ''}`}
          onClick={() => setShowMore(v => !v)}
        >
          {showMore ? <ChevronsUp size={12} /> : <ChevronsDown size={12} />}
          更多
        </button>
      )}
    </>
  );

  // Horizontal panels share the vertical panel's pinned/recent split: pinned
  // entries never reorder with recency, so mixing them into one strip hid them.
  const renderHorizontalCard = (item: ClipboardEntry) => (
    <SnapClipCard
      key={String(item.id) + (collapsed ? '-hidden' : '')}
      item={item}
      selected={selectedId === item.id}
      focused={selectedId === item.id}
      panelPinned={snapPinned}
      onSelect={setSelectedId}
      onPreviewImage={previewImage}
      onCopy={onCopy}
      onPaste={onPaste}
      onTogglePin={handleTogglePin}
      onDelete={handleDelete}
      horizontal
    />
  );

  if (isHorizontal) {
    const controls = (
          <div className="snap-controls">
            <LayoutSwitch grouped={grouped} change={setGrouped} />
            <button
              className={`snap-ctrl-btn${snapPinned ? ' active' : ''}`}
              onClick={() => setSnapPinned(p => !p)}
              title={snapPinned ? '取消固定' : '固定面板'}
            >
              <Pin size={14} fill={snapPinned ? 'currentColor' : 'none'} />
            </button>
            <button className="snap-ctrl-btn" onClick={onExitSnap} title="退出贴靠模式">
              <X size={14} />
            </button>
          </div>
    );
    const search = (
          <div className="snap-h-search">
            <Search size={12} className="snap-h-search-icon" />
            <MarqueeInput
              className="snap-search-input snap-h-search-input"
              type="text"
              title={resultHint} aria-label="搜索剪贴板" placeholder="搜索…"
              value={searchQuery}
              onChange={e => setSearchQuery(e.target.value)}
            />
            {clearSearch}
          </div>
    );
    const history = (
        <div className="snap-h-list-wrap">
          {filteredItems.length === 0 ? (
            <div className="snap-empty">
              <div className="snap-empty-icon"><Inbox size={32} strokeWidth={1.2} /></div>
              <div className="snap-empty-text">{emptyMessage}</div>
            </div>
          ) : (
            <HorizontalStrip memory={memory} listRef={horizontalListRef} items={ordered}
              pinned={pinnedItems.length} renderCard={renderHorizontalCard} />
          )}
        </div>
    );
    return (
      <div className={['snap-panel', 'snap-panel-h', grouped && 'grouped-top', collapsed && 'snap-collapsed'].filter(Boolean).join(' ')}
        data-edge={edge} onMouseLeave={handleMouseLeave}>
        {grouped ? (
          <GroupedTop groupId={groupId} selectGroup={setGroupId} controls={controls}
            collapsed={collapsed} pinned={snapPinned} collapse={onCollapse} exit={onExitSnap}
            search={search} filter={activeFilter} setFilter={setActiveFilter}>
            {history}
          </GroupedTop>
        ) : <>
        <div className="snap-h-toolbar">
          <div className="snap-title-group">
            <span className="snap-title">ClipNote</span>
            <span className="snap-title-count">{isSearching ? '…' : filteredItems.length}</span>
          </div>
          {search}
          <div className="snap-h-filters">
            {renderFilters(true)}
          </div>
          {controls}
        </div>
        {history}
        </>}
      </div>
    );
  }

  return (
    <div
      className={`snap-panel${collapsed ? ' snap-collapsed' : ''}`}
      data-edge={edge}
      onMouseLeave={handleMouseLeave}
    >
      <div className="snap-header">
        <div className="snap-title-group">
          <span className="snap-title">ClipNote</span>
          <span className="snap-title-count">{isSearching ? '…' : filteredItems.length}</span>
        </div>
        <div className="snap-controls">
          <button
            className={`snap-ctrl-btn${snapPinned ? ' active' : ''}`}
            onClick={() => setSnapPinned(p => !p)}
            title={snapPinned ? '取消固定' : '固定面板'}
          >
            <Pin size={14} fill={snapPinned ? 'currentColor' : 'none'} />
          </button>
          <button className="snap-ctrl-btn" onClick={onExitSnap} title="退出贴靠模式">
            <X size={14} />
          </button>
        </div>
      </div>

      <div className="snap-search">
        <Search className="snap-search-icon" size={14} />
        <MarqueeInput
          className="snap-search-input"
          type="text"
          title={resultHint} aria-label="搜索剪贴板" placeholder="搜索剪贴板内容…"
          value={searchQuery}
          onChange={e => setSearchQuery(e.target.value)}
        />
        {clearSearch}
      </div>

      <div className="snap-filters">
        {renderFilters()}
      </div>
      {showMore && (
        <div className="snap-filters more-filters">
          {MORE_FILTERS.map(f => (
            <button
              key={f.id}
              className={`snap-filter-chip${activeFilter === f.id ? ' active' : ''}`}
              onClick={() => { setActiveFilter(f.id); }}
            >
              {f.label}
            </button>
          ))}
        </div>
      )}

      <div className="snap-clip-list">
        {filteredItems.length === 0 ? (
          <div className="snap-empty">
            <div className="snap-empty-icon"><Inbox size={48} strokeWidth={1.2} /></div>
            <div className="snap-empty-text">{emptyMessage}</div>
          </div>
        ) : (
          <Virtuoso
            ref={virtuosoRef}
            initialTopMostItemIndex={Math.min(memory?.index ?? 0, allItems.length - 1)}
            rangeChanged={({ startIndex }) => { if (memory && !collapsed) memory.index = startIndex; }}
            data={allItems}
            computeItemKey={(_, item) => typeof item === 'string' ? item : item.id}
            itemContent={(_, item) => {
              if (item === 'section-pinned') {
                return <div className="snap-section-label">置顶</div>;
              }
              if (item === 'section-recent') {
                return <div className="snap-section-label">最近</div>;
              }
              return (
                <SnapClipCard
                  key={String(item.id) + (collapsed ? '-hidden' : '')}
                  item={item}
                  selected={selectedId === item.id}
                  focused={selectedId === item.id}
                  panelPinned={snapPinned}
                  onSelect={setSelectedId}
                  onPreviewImage={previewImage}
                  onCopy={onCopy}
                  onPaste={onPaste}
                  onTogglePin={handleTogglePin}
                  onDelete={handleDelete}
                />
              );
            }}
          />
        )}
      </div>

      <div className="snap-footer">
        <span className="snap-footer-stats">共 {filteredItems.length} 条</span>
        <div className="snap-footer-hint">
          <kbd>Ctrl</kbd>+<kbd>`</kbd> 切换
        </div>
      </div>
    </div>
  );
}
