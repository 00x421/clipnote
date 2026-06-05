import { useState, useMemo, useEffect, useCallback, useRef, type RefObject } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { Inbox } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry, type MaskOptions } from '../utils/privacyMask';
import { groupEntries } from '../utils/groupEntries';
import { ClipItem } from './clipboard/ClipItem';
import * as api from '../hooks/useApi';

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
  onDoubleClick?: (id: number) => void;
  endReached?: () => void;
  maskOptions?: MaskOptions;
}

export default function ClipboardList({ items, selectedIds, focusedIndex, virtuosoRef, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onDoubleClick, endReached, maskOptions }: ClipboardListProps) {
  const [revealedIds, setRevealedIds] = useState<Set<number>>(new Set());
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [expandedDetail, setExpandedDetail] = useState<ClipboardEntry | null>(null);
  const [imageDims, setImageDims] = useState<{ w: number; h: number } | null>(null);
  const [formatted, setFormatted] = useState(false);

  const detailCache = useRef(new Map<number, ClipboardEntry>());

  const prefetchDetail = useCallback((id: number) => {
    if (detailCache.current.has(id)) return;
    api.getClipboardDetail(id).then(d => {
      if (detailCache.current.size > 10) {
        const firstKey = detailCache.current.keys().next().value;
        if (firstKey !== undefined) detailCache.current.delete(firstKey);
      }
      detailCache.current.set(id, d);
    }).catch(() => {});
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

  const toggleReveal = useCallback((id: number) => {
    setRevealedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  }, []);

  const listItems = useMemo(() => groupEntries(items), [items]);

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

  return (
    <Virtuoso
      ref={virtuosoRef}
      data={listItems}
      endReached={endReached}
      itemContent={(_index, item) => {
        if (item.type === 'header') {
          return <div className="group-hd">{item.label}</div>;
        }
        const entry = item.data;
        const isSensitive = entry.is_sensitive || isSensitiveEntry(entry.tags);
        return (
          <ClipItem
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
            onDoubleClick={onDoubleClick}
            onToggleExpand={() => setExpandedId(prev => prev === entry.id ? null : entry.id)}
            onToggleReveal={() => toggleReveal(entry.id)}
            onImageLoad={(w, h) => setImageDims({ w, h })}
            onToggleFormat={() => setFormatted(f => !f)}
            onPrefetch={() => prefetchDetail(entry.id)}
          />
        );
      }}
    />
  );
}
