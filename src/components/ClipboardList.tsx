// SPDX-License-Identifier: GPL-3.0-or-later
import { draggableType } from '../utils/nativeDrag';
import { useImageViewer } from '../hooks/useImageViewer';
import { useState, useMemo, useEffect, useCallback, useRef, type RefObject } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { DndContext, closestCenter, PointerSensor, useSensor, useSensors, type DragEndEvent } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { Inbox } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry, type MaskOptions } from '../utils/privacyMask';
import { groupEntries, type SectionItem } from '../utils/groupEntries';
import { createDetailLoader } from './clipboard/detailLoader';
import { SortableClipItem } from './clipboard/SortableClipItem';
import * as api from '../hooks/useApi';

function rowKey(_index: number, row: SectionItem) {
  return row.type === 'header' ? row.label : row.data.id;
}

// Custom sensor that skips activation when pointer starts on .drag-anchor
class AnchorSkipPointerSensor extends PointerSensor {
  static activators = PointerSensor.activators.map(a => ({
    ...a,
    handler: (event: React.PointerEvent, options: Parameters<typeof a.handler>[1]) => {
      const target = event.nativeEvent.target as HTMLElement;
      if (target.closest('.drag-anchor')) return false;
      return a.handler(event, options);
    },
  }));
}

interface ClipboardListProps {
  position?: { id: number; index: number };
  items: ClipboardEntry[];
  isSearching: boolean;
  retrySearch?: () => void;
  hasActiveFilter: boolean;
  selectedIds: Set<number>;
  focusedIndex?: number;
  virtuosoRef?: RefObject<VirtuosoHandle | null>;
  onSelect: (id: number, e?: React.MouseEvent) => void;
  onContextMenu?: (e: React.MouseEvent, id: number) => void;
  onUpdateTags?: (id: number, tags: string[]) => void;
  onCopy?: (id: number) => void;
  onTogglePin?: (id: number, pinned: boolean) => void;
  onDelete?: (id: number) => void;
  onOpen?: (id: number) => void;
  onPastePlain?: (id: number) => void;
  onDoubleClick?: (id: number) => void;
  endReached?: () => void;
  maskOptions?: MaskOptions;
  onUpdateEntry?: (entry: ClipboardEntry) => void;
}

export default function ClipboardList({ position: savedPosition, items, isSearching, retrySearch, hasActiveFilter, selectedIds, focusedIndex, virtuosoRef, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onPastePlain, onDoubleClick, endReached, maskOptions, onUpdateEntry }: ClipboardListProps) {
  const localPosition = useRef({ id: 0, index: 0 });
  const position = savedPosition ?? localPosition.current;
  const [revealedIds, setRevealedIds] = useState<Set<number>>(new Set());
  useEffect(() => {
    const mask = () => setRevealedIds(new Set());
    window.addEventListener('history-hidden', mask);
    return () => window.removeEventListener('history-hidden', mask);
  }, []);

  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [expandedDetail, setExpandedDetail] = useState<ClipboardEntry | null>(null);
  const [imageDims, setImageDims] = useState<{ w: number; h: number } | null>(null);
  const [formatted, setFormatted] = useState(false);
  const [customSortOrder, setCustomSortOrder] = useState<Map<number, number>>(new Map());

  const loadDetail = useMemo(() => createDetailLoader(api.getClipboardDetail), []);

  const sensors = useSensors(
    useSensor(AnchorSkipPointerSensor, {
      activationConstraint: { distance: 5 },
    }),
  );

  const prefetchDetail = useCallback((id: number) => {
    void loadDetail(id, false);
  }, [loadDetail]);

  useEffect(() => {
    if (expandedId === null) { setExpandedDetail(null); setImageDims(null); setFormatted(false); return; }
    setExpandedDetail(null);
    setImageDims(null);
    setFormatted(false);
    let cancelled = false;
    loadDetail(expandedId).then(d => {
      if (!cancelled) setExpandedDetail(d);
    }).catch(e => console.error('加载详情失败:', e));
    return () => { cancelled = true; };
  }, [expandedId, loadDetail]);

  useEffect(() => {
    if (expandedId !== null && !items.some(i => i.id === expandedId)) {
      setExpandedId(null);
    }
  }, [items, expandedId]);

  useEffect(() => {
    if (customSortOrder.size === 0) return;
    const currentIds = new Set(items.map(i => i.id));
    setCustomSortOrder(prev => {
      let changed = false;
      for (const key of prev.keys()) {
        if (!currentIds.has(key)) { changed = true; break; }
      }
      if (!changed) return prev;
      const next = new Map<number, number>();
      for (const [k, v] of prev) {
        if (currentIds.has(k)) next.set(k, v);
      }
      return next;
    });
  }, [items]);

  const toggleReveal = useCallback((id: number) => {
    setRevealedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  }, []);

  const previewImage = useImageViewer(items, selectedIds.size === 1 ? [...selectedIds][0] : null);
  const toggleExpand = useCallback((id: number) => {
    setExpandedId(prev => prev === id ? null : id);
  }, []);

  const toggleFormat = useCallback(() => setFormatted(f => !f), []);

  const handleImageLoad = useCallback((w: number, h: number) => setImageDims({ w, h }), []);

  // Keep a ref so handleUpdateEntry stays referentially stable even when the
  // expanded row changes.
  const expandedIdRef = useRef<number | null>(null);
  expandedIdRef.current = expandedId;

  const handleUpdateEntry = useCallback((updated: ClipboardEntry) => {
    if (expandedIdRef.current === updated.id) setExpandedDetail(updated);
    onUpdateEntry?.(updated);
  }, [onUpdateEntry]);

  const listItems = useMemo(() => groupEntries(items, customSortOrder), [items, customSortOrder]);
  const [arrivals, setArrivals] = useState(0);
  const previous = useRef({ position, items });
  useEffect(() => {
    const old = previous.current;
    previous.current = { position, items };
    if (old.position !== position) {
      setArrivals(0);
      virtuosoRef?.current?.scrollToIndex(0);
      return;
    }
    // Anchor on the first item at or below the visible top; a range can start
    // on a group header.
    const anchor = listItems.slice(position.index).find(row => row.type === 'item');
    if (!anchor || !old.items.length || !items.length || isSearching) return;
    const previousFirst = old.items.find(row => !row.is_pinned);
    const added = previousFirst ? items.filter(row => !row.is_pinned).findIndex(row => row.id === previousFirst.id) : 0;
    if (added <= 0) return;
    const index = listItems.findIndex(row => row.type === 'item' && row.data.id === anchor.data.id);
    if (index >= 0) {
      virtuosoRef?.current?.scrollToIndex({ index, align: 'start' });
      setArrivals(n => n + added);
    }
  }, [items, listItems, position, isSearching, virtuosoRef]);
  const initialIndex = (() => {
    const found = position.id ? listItems.findIndex(row => row.type === 'item' && row.data.id === position.id) : -1;
    return found >= 0 ? found : Math.min(position.index, Math.max(0, listItems.length - 1));
  })();


  const sortableIds = useMemo(
    () => listItems.filter(li => li.type === 'item').map(li => li.data.id),
    [listItems],
  );

  const focusedItemId = sortableIds[focusedIndex ?? -1];

  function handleDragEnd(event: DragEndEvent) {
    const { active, over } = event;
    if (!over || active.id === over.id) return;

    const activeId = active.id as number;
    const overId = over.id as number;

    const activeItem = items.find(i => i.id === activeId);
    const overItem = items.find(i => i.id === overId);
    if (!activeItem || !overItem) return;

    if (activeItem.is_pinned !== overItem.is_pinned) return;

    const zoneItems = listItems
      .filter((li): li is typeof li & { type: 'item' } => li.type === 'item' && li.data.is_pinned === activeItem.is_pinned)
      .map(li => li.data);

    const activeIndex = zoneItems.findIndex(i => i.id === activeId);
    const overIndex = zoneItems.findIndex(i => i.id === overId);
    if (activeIndex === -1 || overIndex === -1) return;

    const reordered = [...zoneItems];
    reordered.splice(activeIndex, 1);
    reordered.splice(overIndex, 0, zoneItems[activeIndex]);

    setCustomSortOrder(prev => {
      const next = new Map(prev);
      reordered.forEach((item, idx) => {
        next.set(item.id, idx);
      });
      return next;
    });
  }

  const showActions = selectedIds.size <= 1;

  const dragState = useRef({ items, selectedIds, revealedIds });
  dragState.current = { items, selectedIds, revealedIds };
  const dragIds = useCallback((id: number) => {
    const current = dragState.current;
    if (!current.selectedIds.has(id)) return [id];
    return current.items.filter(row => current.selectedIds.has(row.id) && draggableType(row.content_type)
      && (!(row.is_sensitive || isSensitiveEntry(row.tags)) || current.revealedIds.has(row.id))).map(row => row.id);
  }, []);

  // Stable itemContent: an inline arrow here would be a new reference on every
  // render, forcing Virtuoso to re-invoke it for every visible row and
  // defeating memo on SortableClipItem. Row-scoped callbacks now take the
  // entry id, so every handler below is a stable reference.
  const renderItem = useCallback((_index: number, item: SectionItem) => {
    if (item.type === 'header') {
      return <div className="group-hd">{item.label}</div>;
    }
    const entry = item.data;
    const isSensitive = entry.is_sensitive || isSensitiveEntry(entry.tags);
    return (
      <SortableClipItem
        key={entry.id}
        entry={entry}
        dragIds={dragIds}
        isExpanded={expandedId === entry.id}
        isSelected={selectedIds.has(entry.id)}
        isFocused={focusedItemId === entry.id}
        isMasked={isSensitive}
        isRevealed={revealedIds.has(entry.id)}
        showActions={showActions}
        expandedDetail={expandedId === entry.id && expandedDetail?.id === entry.id ? expandedDetail : null}
        formatted={expandedId === entry.id && formatted}
        imageDims={expandedId === entry.id ? imageDims : null}
        maskOptions={maskOptions}
        onSelect={onSelect}
        onContextMenu={onContextMenu}
        onUpdateTags={onUpdateTags}
        onPreviewImage={previewImage}
        onCopy={onCopy}
        onTogglePin={onTogglePin}
        onDelete={onDelete}
        onOpen={onOpen}
        onPastePlain={onPastePlain}
        onDoubleClick={onDoubleClick}
        onToggleExpand={toggleExpand}
        onToggleReveal={toggleReveal}
        onImageLoad={handleImageLoad}
        onToggleFormat={toggleFormat}
        onPrefetch={prefetchDetail}
        onUpdateEntry={handleUpdateEntry}
      />
    );
  }, [
    expandedId, selectedIds, focusedItemId, revealedIds, showActions, expandedDetail,
    formatted, imageDims, maskOptions,
    onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen,
    onPastePlain, onDoubleClick,
    previewImage, toggleExpand, toggleReveal, handleImageLoad, toggleFormat, prefetchDetail, handleUpdateEntry,
  ]);

  if (isSearching) return <div className="empty-state" role="status">正在搜索…</div>;

  if (items.length === 0) {
    return (
      <div className="empty-state">
        <Inbox size={36} strokeWidth={1.2} />
        {retrySearch ? (
          <button className="search-retry" onClick={retrySearch}>搜索失败，点击重试</button>
        ) : (
          <>
            <p>{hasActiveFilter ? '没有匹配的记录' : '还没有剪贴板记录'}</p>
            <span className="empty-sub">{hasActiveFilter ? '试试其他关键词或筛选条件' : '复制文字或图片后，在这里查看历史'}</span>
          </>
        )}
      </div>
    );
  }

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCenter}
      onDragEnd={handleDragEnd}
    >
      <SortableContext items={sortableIds} strategy={verticalListSortingStrategy}>
        {arrivals > 0 && <button className="new-arrivals win-btn" onClick={() => {
          setArrivals(0);
          virtuosoRef?.current?.scrollToIndex(0);
        }}>↑ {arrivals} 条新记录</button>}
        <Virtuoso
          initialTopMostItemIndex={initialIndex}
          rangeChanged={({ startIndex }) => {
            position.index = startIndex;
            const anchor = listItems.slice(startIndex).find(row => row.type === 'item');
            position.id = anchor ? anchor.data.id : 0;
            if (!startIndex) setArrivals(0);
          }}
          ref={virtuosoRef}
          data={listItems}
          computeItemKey={rowKey}
          endReached={endReached}
          itemContent={renderItem}
        />
      </SortableContext>
    </DndContext>
  );
}
