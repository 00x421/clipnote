import { useState, useMemo, useEffect, useCallback, useRef, type RefObject } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { DndContext, closestCenter, PointerSensor, useSensor, useSensors, type DragEndEvent } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { Inbox } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry, type MaskOptions } from '../utils/privacyMask';
import { groupEntries, type SectionItem } from '../utils/groupEntries';
import { SortableClipItem } from './clipboard/SortableClipItem';
import * as api from '../hooks/useApi';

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
  items: ClipboardEntry[];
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

export default function ClipboardList({ items, selectedIds, focusedIndex, virtuosoRef, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onPastePlain, onDoubleClick, endReached, maskOptions, onUpdateEntry }: ClipboardListProps) {
  const [revealedIds, setRevealedIds] = useState<Set<number>>(new Set());
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [expandedDetail, setExpandedDetail] = useState<ClipboardEntry | null>(null);
  const [imageDims, setImageDims] = useState<{ w: number; h: number } | null>(null);
  const [formatted, setFormatted] = useState(false);
  const [customSortOrder, setCustomSortOrder] = useState<Map<number, number>>(new Map());

  const detailCache = useRef(new Map<number, ClipboardEntry>());

  const sensors = useSensors(
    useSensor(AnchorSkipPointerSensor, {
      activationConstraint: { distance: 5 },
    }),
  );

  const prefetchDetail = useCallback((id: number) => {
    if (detailCache.current.has(id)) return;
    api.getClipboardDetail(id).then(d => {
      if (detailCache.current.size > 10) {
        const firstKey = detailCache.current.keys().next().value;
        if (firstKey !== undefined) detailCache.current.delete(firstKey);
      }
      detailCache.current.set(id, d);
    }).catch(e => console.warn('prefetch detail:', e));
  }, []);

  useEffect(() => {
    if (expandedId === null) { setExpandedDetail(null); setImageDims(null); setFormatted(false); return; }
    setExpandedDetail(null);
    setImageDims(null);
    setFormatted(false);
    const cached = detailCache.current.get(expandedId);
    if (cached) {
      setExpandedDetail(cached);
      detailCache.current.delete(expandedId);
      return;
    }
    let cancelled = false;
    api.getClipboardDetail(expandedId).then(d => {
      if (!cancelled) setExpandedDetail(d);
    }).catch(e => console.error('加载详情失败:', e));
    return () => { cancelled = true; };
  }, [expandedId]);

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

  const sortableIds = useMemo(
    () => listItems.filter(li => li.type === 'item').map(li => li.data.id),
    [listItems],
  );

  const focusedItemId = useMemo(() => {
    if (focusedIndex === undefined || focusedIndex < 0) return null;
    let pos = 0;
    for (const li of listItems) {
      if (li.type === 'item') {
        if (pos === focusedIndex) return li.data.id;
        pos++;
      }
    }
    return null;
  }, [listItems, focusedIndex]);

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

  if (items.length === 0) {
    return (
      <div className="empty-state">
        <Inbox size={36} strokeWidth={1.2} />
        <p>没有匹配的记录</p>
        <span className="empty-sub">试试其他筛选条件</span>
      </div>
    );
  }

  const showActions = selectedIds.size <= 1;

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
        isExpanded={expandedId === entry.id}
        isSelected={selectedIds.has(entry.id)}
        isFocused={focusedItemId === entry.id}
        isMasked={isSensitive}
        isRevealed={revealedIds.has(entry.id)}
        showActions={showActions}
        expandedDetail={expandedId === entry.id ? expandedDetail : null}
        formatted={formatted}
        imageDims={imageDims}
        maskOptions={maskOptions}
        onSelect={onSelect}
        onContextMenu={onContextMenu}
        onUpdateTags={onUpdateTags}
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
    toggleExpand, toggleReveal, handleImageLoad, toggleFormat, prefetchDetail, handleUpdateEntry,
  ]);

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCenter}
      onDragEnd={handleDragEnd}
    >
      <SortableContext items={sortableIds} strategy={verticalListSortingStrategy}>
        <Virtuoso
          ref={virtuosoRef}
          data={listItems}
          endReached={endReached}
          itemContent={renderItem}
        />
      </SortableContext>
    </DndContext>
  );
}
