import { useState, useCallback, useMemo, useEffect, useRef } from 'react';
import * as api from '../hooks/useApi';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { Pin, X, Search, Inbox, ChevronsDown, ChevronsUp } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { SnapClipCard } from './snap/SnapClipCard';
import { PRIMARY_FILTERS, MORE_FILTERS, ALL_FILTERS } from './snap/constants';
import { MarqueeInput } from './MarqueeInput';

interface SnapPanelProps {
  items: ClipboardEntry[];
  onCopy: (id: number) => void;
  onPaste: (id: number, panelPinned: boolean) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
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
  const [searchResults, setSearchResults] = useState<ClipboardEntry[] | null>(null);
  const [isSearching, setIsSearching] = useState(false);
  const searchSeqRef = useRef(0);
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const [showMore, setShowMore] = useState(false);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const horizontalListRef = useRef<HTMLDivElement>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);

  // Full-history search: the panel only holds the first page of history, so a
  // client-side filter could never find older entries. Debounce + sequence
  // guard mirror useSearch; results are never paginated further (cap 200).
  useEffect(() => {
    const q = searchQuery.trim();
    if (!q) {
      searchSeqRef.current++;
      setSearchResults(null);
      setIsSearching(false);
      return;
    }
    const seq = ++searchSeqRef.current;
    const timer = setTimeout(async () => {
      setIsSearching(true);
      try {
        // 'text' also covers 'other', but the backend filter is an exact
        // content_type match: passing 'text' here dropped every 'other' row from
        // the results, so a search emptied the chip that showed them a moment
        // before. Leave the type off and let the local filter below extend it.
        const type = activeFilter === 'all' || activeFilter === 'text' ? undefined : activeFilter;
        const data = await api.searchHistory(q, 200, type);
        if (seq === searchSeqRef.current) setSearchResults(data);
      } catch (e) {
        console.error('Snap search failed', e);
        // Do not leave the previous query's rows on screen: they look like the
        // result of what the user just typed.
        if (seq === searchSeqRef.current) setSearchResults([]);
      } finally {
        if (seq === searchSeqRef.current) setIsSearching(false);
      }
    }, 300);
    return () => clearTimeout(timer);
  }, [searchQuery, activeFilter]);
  const filteredItems = useMemo(() => {
    // Server-side results are already filtered by query and content type; only
    // the 'text' chip needs its local extension ('other' counts as text here).
    if (searchResults) {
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
    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      result = result.filter(i =>
        i.content.toLowerCase().includes(q) ||
        i.preview.toLowerCase().includes(q) ||
        i.source_app.toLowerCase().includes(q)
      );
    }
    return result;
  }, [items, activeFilter, searchQuery, searchResults]);

  const pinnedItems = useMemo(() => filteredItems.filter(i => i.is_pinned), [filteredItems]);
  const recentItems = useMemo(() => filteredItems.filter(i => !i.is_pinned), [filteredItems]);

  // While a search is active the list is `searchResults`, which does not follow
  // `items`. Without patching it here, a deleted card stayed on screen and a
  // pinned one kept its old icon and group — pressing Delete again then targeted
  // an id the backend no longer had and raised an error toast.
  const handleDelete = useCallback((id: number) => {
    onDelete(id);
    setSearchResults(prev => prev && prev.filter(i => i.id !== id));
  }, [onDelete]);

  const handleTogglePin = useCallback((id: number, pinned: boolean) => {
    onTogglePin(id, pinned);
    setSearchResults(prev => prev && prev.map(i => (i.id === id ? { ...i, is_pinned: pinned } : i)));
  }, [onTogglePin]);

  const handleMouseLeave = useCallback(() => {
    if (snapPinned) return;
    onCollapse();
  }, [snapPinned, onCollapse]);

  const allItems = useMemo(() => {
    const result: (ClipboardEntry | 'section-pinned' | 'section-recent')[] = [];
    if (pinnedItems.length > 0) {
      result.push('section-pinned');
      result.push(...pinnedItems);
    }
    if (recentItems.length > 0) {
      result.push('section-recent');
      result.push(...recentItems);
    }
    return result;
  }, [pinnedItems, recentItems]);

  const itemToVirtuosoIndex = useMemo(() => {
    const map: number[] = [];
    let vi = 0;
    for (const item of allItems) {
      if (typeof item === 'string') { vi++; continue; }
      map.push(vi);
      vi++;
    }
    return map;
  }, [allItems]);

  const focusedItemId = useMemo(() => {
    if (focusedIndex < 0 || focusedIndex >= filteredItems.length) return null;
    return filteredItems[focusedIndex].id;
  }, [filteredItems, focusedIndex]);

  useEffect(() => {
    if (collapsed) return;
    const prevKey = isHorizontal ? 'ArrowLeft' : 'ArrowUp';
    const nextKey = isHorizontal ? 'ArrowRight' : 'ArrowDown';

    const handleKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement).tagName;

      // Escape is the only way out of the panel, so it has to work even while the
      // search box holds focus. It is handled here and nowhere else: this is the
      // only place that knows whether the panel is pinned.
      if (e.key === 'Escape') {
        e.preventDefault();
        if (snapPinned) onExitSnap();
        else onCollapse();
        return;
      }

      if (tag === 'INPUT' || tag === 'TEXTAREA') return;
      // Alt+1~9: paste the Nth pinned entry of the current view — the same
      // contract as the main window, so the panel is usable without the mouse.
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        const num = parseInt(e.key, 10);
        if (num >= 1 && num <= 9) {
          e.preventDefault();
          const target = filteredItems.filter(i => i.is_pinned)[num - 1];
          if (target) onPaste(target.id, snapPinned);
          return;
        }
      }


      switch (e.key) {
        case nextKey: {
          e.preventDefault();
          const next = Math.min(focusedIndex + 1, filteredItems.length - 1);
          if (next !== focusedIndex) {
            setFocusedIndex(next);
            setSelectedId(filteredItems[next].id);
            if (isHorizontal) {
              document.querySelector<HTMLElement>(`[data-snap-card-id="${filteredItems[next].id}"]`)?.scrollIntoView({ inline: 'center', behavior: 'auto', block: 'nearest' });
            } else {
              const vi = itemToVirtuosoIndex[next];
              if (vi !== undefined) virtuosoRef.current?.scrollIntoView({ index: vi, align: 'center', behavior: 'auto' });
            }
          }
          break;
        }
        case prevKey: {
          e.preventDefault();
          const prev = Math.max(focusedIndex - 1, 0);
          if (prev !== focusedIndex) {
            setFocusedIndex(prev);
            setSelectedId(filteredItems[prev].id);
            if (isHorizontal) {
              document.querySelector<HTMLElement>(`[data-snap-card-id="${filteredItems[prev].id}"]`)?.scrollIntoView({ inline: 'center', behavior: 'auto', block: 'nearest' });
            } else {
              const vi = itemToVirtuosoIndex[prev];
              if (vi !== undefined) virtuosoRef.current?.scrollIntoView({ index: vi, align: 'center', behavior: 'auto' });
            }
          }
          break;
        }
        case 'Enter': {
          e.preventDefault();
          if (focusedIndex >= 0 && focusedIndex < filteredItems.length) {
            onPaste(filteredItems[focusedIndex].id, snapPinned);
          }
          break;
        }
        case 'Delete': {
          e.preventDefault();
          if (focusedIndex >= 0 && focusedIndex < filteredItems.length) {
            handleDelete(filteredItems[focusedIndex].id);
            const nextIdx = Math.min(focusedIndex, filteredItems.length - 2);
            setFocusedIndex(nextIdx >= 0 ? nextIdx : -1);
          }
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
  }, [collapsed, focusedIndex, filteredItems, itemToVirtuosoIndex, snapPinned, onPaste, onDelete, onCollapse, onExitSnap, isHorizontal]);

  useEffect(() => { setFocusedIndex(-1); }, [activeFilter, searchQuery]);

  // Fade, never slide. The panel fills the window exactly, so moving it inside the
  // window exposes a strip of unpainted window on the trailing side — that strip is
  // see-through and still hit-tests. Opacity keeps the geometry fixed, so the surface
  // and the cards appear as one object and no empty frame is ever on screen.
  useEffect(() => {
    if (collapsed) return;
    const el = panelRef.current;
    if (!el) return;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    // `backwards` holds the first keyframe until the animation starts, so even the
    // very first frame is not opaque.
    const anim = el.animate(
      [{ opacity: 0 }, { opacity: 1 }],
      { duration: 120, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', fill: 'backwards' },
    );
    return () => anim.cancel();
  }, [collapsed]);

  useEffect(() => {
    if (!isHorizontal) return;
    const el = horizontalListRef.current;
    if (!el) return;
    const handler = (e: WheelEvent) => {
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        el.scrollLeft += e.deltaY;
        e.preventDefault();
      }
    };
    el.addEventListener('wheel', handler, { passive: false });
    return () => el.removeEventListener('wheel', handler);
  }, [isHorizontal]);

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
      focused={focusedItemId === item.id}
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
        ref={panelRef}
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
              placeholder="搜索…"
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
              <div className="snap-empty-text">没有匹配的记录</div>
            </div>
          ) : (
            <div className="snap-h-list" ref={horizontalListRef}>
              {pinnedItems.map(renderHorizontalCard)}
              {pinnedItems.length > 0 && recentItems.length > 0 && (
                <div className="snap-h-divider" aria-hidden />
              )}
              {recentItems.map(renderHorizontalCard)}
            </div>
          )}
        </div>
      </div>
    );
  }

  return (
    <div
      ref={panelRef}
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
          placeholder="搜索剪贴板内容…"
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
            <div className="snap-empty-text">没有匹配的记录</div>
          </div>
        ) : (
          <Virtuoso
            ref={virtuosoRef}
            data={allItems}
            itemContent={(_, item) => {
              if (item === 'section-pinned') {
                return <div className="snap-section-label">置顶 已固定</div>;
              }
              if (item === 'section-recent') {
                return <div className="snap-section-label">最近</div>;
              }
              return (
                <SnapClipCard
                  key={item.id}
                  item={item}
                  selected={selectedId === item.id}
                  focused={focusedItemId === item.id}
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
