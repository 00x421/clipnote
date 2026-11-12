import { useState, useCallback, useMemo, useEffect, useRef } from 'react';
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
  edge: 'right' | 'bottom' | 'top';
}

export default function SnapPanel({
  items, onCopy, onPaste, onTogglePin, onDelete,
  onCollapse, onExitSnap, collapsed, edge,
}: SnapPanelProps) {
  const isHorizontal = edge === 'bottom' || edge === 'top';
  const [searchQuery, setSearchQuery] = useState('');
  const [activeFilter, setActiveFilter] = useState('all');
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [snapPinned, setSnapPinned] = useState(false);
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const [showMore, setShowMore] = useState(false);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const horizontalListRef = useRef<HTMLDivElement>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);

  const filteredItems = useMemo(() => {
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
  }, [items, activeFilter, searchQuery]);

  const pinnedItems = useMemo(() => filteredItems.filter(i => i.is_pinned), [filteredItems]);
  const recentItems = useMemo(() => filteredItems.filter(i => !i.is_pinned), [filteredItems]);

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
            onDelete(filteredItems[focusedIndex].id);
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
            <span className="snap-title-count">{filteredItems.length}</span>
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
              {filteredItems.map(item => (
                <SnapClipCard
                  key={item.id}
                  item={item}
                  selected={selectedId === item.id}
                  focused={focusedItemId === item.id}
                  panelPinned={snapPinned}
                  onSelect={setSelectedId}
                  onCopy={onCopy}
                  onPaste={onPaste}
                  onTogglePin={onTogglePin}
                  onDelete={onDelete}
                  horizontal
                />
              ))}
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
          <span className="snap-title-count">{filteredItems.length}</span>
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
                  onTogglePin={onTogglePin}
                  onDelete={onDelete}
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
