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
  items: ClipboardEntry[];
  onCopy: (id: number) => void;
  onPaste: (id: number, panelPinned: boolean, plain?: boolean) => void;
  onTogglePin: (id: number, pinned: boolean) => Promise<void>;
  onDelete: (id: number) => Promise<void>;
  onCollapse: () => void;
  onExitSnap: () => void;
  collapsed: boolean;
  edge: 'right' | 'top';
}

export default function SnapPanel({
  items, onCopy, onPaste, onTogglePin, onDelete,
  onCollapse, onExitSnap, collapsed, edge,
}: SnapPanelProps) {
  // Only the top edge is a horizontal strip now: the bottom edge was dropped
  // because it shares the taskbar, which makes it awkward to press against.
  const isHorizontal = edge === 'top';
  const [searchQuery, setSearchQuery] = useState('');
  const [activeFilter, setActiveFilter] = useState('all');
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [snapPinned, setSnapPinned] = useState(false);
  const [showMore, setShowMore] = useState(false);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const horizontalListRef = useRef<HTMLDivElement>(null);

  // The text chip also includes 'other', so apply it locally.
  const { results: searchResults, isSearching, retrySearch, updateResults } = useSearch({
    searchQuery,
    enabled: true,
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
    if (pinnedItems.some(item => item.id === id) && !window.confirm('删除这条置顶记录？此操作无法撤销。')) return false;
    try {
      await onDelete(id);
    } catch {
      return false;
    }
    updateResults(prev => prev.filter(i => i.id !== id));
    return true;
  }, [onDelete, updateResults, pinnedItems]);

  const handleTogglePin = useCallback(async (id: number, pinned: boolean) => {
    try {
      await onTogglePin(id, pinned);
    } catch {
      return;
    }
    updateResults(prev => prev.map(i => (i.id === id ? { ...i, is_pinned: pinned } : i)));
  }, [onTogglePin, updateResults]);

  const handleMouseLeave = useCallback(() => {
    if (snapPinned) return;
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
  const focusedIndex = selectedId === null ? -1 : ordered.findIndex(item => item.id === selectedId);

  useEffect(() => {
    if (collapsed) return;
    const prevKey = isHorizontal ? 'ArrowLeft' : 'ArrowUp';
    const nextKey = isHorizontal ? 'ArrowRight' : 'ArrowDown';

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return;
      const tag = (e.target as HTMLElement).tagName;

      // Clear an active search before leaving the panel.
      if (e.key === 'Escape') {
        e.preventDefault();
        if (tag === 'INPUT' && searchQuery) setSearchQuery('');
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
      if (tag === 'TEXTAREA' || (tag === 'INPUT' && (!searching ||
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
        case ' ':
        case 'Enter': {
          if (e.key === ' ' && !(e.target instanceof HTMLElement && e.target.hasAttribute('data-snap-card-id'))) return;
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
  }, [collapsed, searchQuery, focusedIndex, ordered, pinnedItems, snapPinned, onPaste, onCopy, handleDelete, onCollapse, onExitSnap, isHorizontal]);

  useEffect(() => { setSelectedId(null); }, [activeFilter, searchQuery]);



  const renderFilters = (compact = false) => (
    <>
      {(compact ? ALL_FILTERS : PRIMARY_FILTERS).map(f => (
        <button
          key={f.id}
          className={`snap-filter-chip${activeFilter === f.id ? ' active' : ''}`}
          onClick={() => { setActiveFilter(f.id); setShowMore(false); }}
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
      key={item.id}
      item={item}
      selected={selectedId === item.id}
      focused={selectedId === item.id}
      panelPinned={snapPinned}
      onSelect={setSelectedId}
      onCopy={onCopy}
      onPaste={onPaste}
      onTogglePin={handleTogglePin}
      onDelete={handleDelete}
      horizontal
    />
  );

  if (isHorizontal) {
    return (
      <div
        className={`snap-panel snap-panel-h${collapsed ? ' snap-collapsed' : ''}`}
        data-edge={edge}
        onMouseLeave={handleMouseLeave}
      >
        <div className="snap-h-toolbar">
          <div className="snap-title-group">
            <span className="snap-title">ClipNote</span>
            <span className="snap-title-count">{isSearching ? '…' : filteredItems.length}</span>
          </div>
          <div className="snap-h-search">
            <Search size={12} className="snap-h-search-icon" />
            <MarqueeInput
              className="snap-search-input snap-h-search-input"
              type="text"
              title={resultHint} aria-label="搜索剪贴板" placeholder="搜索…"
              value={searchQuery}
              onChange={e => setSearchQuery(e.target.value)}
            />
          </div>
          <div className="snap-h-filters">
            {renderFilters(true)}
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

        <div className="snap-h-list-wrap">
          {filteredItems.length === 0 ? (
            <div className="snap-empty">
              <div className="snap-empty-icon"><Inbox size={32} strokeWidth={1.2} /></div>
              <div className="snap-empty-text">{emptyMessage}</div>
            </div>
          ) : (
            <HorizontalStrip listRef={horizontalListRef} items={ordered}
              pinned={pinnedItems.length} renderCard={renderHorizontalCard} />
          )}
        </div>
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
                  key={item.id}
                  item={item}
                  selected={selectedId === item.id}
                  focused={selectedId === item.id}
                  panelPinned={snapPinned}
                  onSelect={setSelectedId}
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
        <span className="snap-footer-stats">共 <strong>{filteredItems.length}</strong> 条</span>
        <div className="snap-footer-hint">
          <kbd>Ctrl</kbd>+<kbd>`</kbd> 切换
        </div>
      </div>
    </div>
  );
}
