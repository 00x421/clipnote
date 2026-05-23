import { useState, useMemo, type RefObject } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { Pin, Eye, EyeOff, ClipboardCopy, Star, Trash2, ExternalLink, ClipboardList as ClipboardListIcon } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry, formatSensitivePreview, type MaskOptions } from '../utils/privacyMask';
import { useImageSrc } from '../hooks/useImageCache';
import AppIcon from './AppIcon';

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

type ListItem =
  | { type: 'header'; label: string }
  | { type: 'item'; data: ClipboardEntry };

import { formatTime } from '../utils/format';

function getAppShort(app: string): string {
  return (app || '未知').substring(0, 10);
}

function ClipPreview({ entry, masked, maskOptions }: { entry: ClipboardEntry; masked: boolean; maskOptions?: MaskOptions }) {
  const imageSrc = useImageSrc(entry.content_type === 'image' ? entry.content : null);
  const isImage = entry.content_type === 'image' && imageSrc;

  if (masked && isImage) {
    return (
      <div className="clip-preview-image" style={{ filter: 'blur(6px)' }}>
        <img src={imageSrc} alt="" loading="lazy" />
      </div>
    );
  }
  if (masked) {
    return <span className="clip-sensitive">{formatSensitivePreview(entry.preview, entry.content_type, maskOptions)}</span>;
  }
  if (isImage) {
    return (
      <div className="clip-preview-image">
        <img src={imageSrc} alt="" loading="lazy" />
      </div>
    );
  }
  return <>{(entry.content_type === 'url' && entry.link_title) || entry.preview}</>;
}

function TagRow({ item, onUpdateTags }: { item: ClipboardEntry; onUpdateTags?: (id: number, tags: string[]) => void }) {
  const [adding, setAdding] = useState(false);
  const [input, setInput] = useState('');

  const handleAdd = () => {
    const tag = input.trim();
    if (!tag || item.tags.includes(tag)) return;
    onUpdateTags?.(item.id, [...item.tags, tag]);
    setInput('');
    setAdding(false);
  };

  const handleRemove = (tag: string) => {
    onUpdateTags?.(item.id, item.tags.filter(t => t !== tag));
  };

  if (item.tags.length === 0 && !adding) return null;

  return (
    <div className="tag-row" onClick={e => e.stopPropagation()}>
      {item.tags.map(tag => (
        <span key={tag} className="inline-tag">
          {tag}
          {onUpdateTags && <span className="inline-tag-x" onClick={() => handleRemove(tag)}>×</span>}
        </span>
      ))}
      {adding ? (
        <input
          className="inline-tag-input"
          value={input}
          onChange={e => setInput(e.target.value)}
          onKeyDown={e => { if (e.key === 'Enter') handleAdd(); if (e.key === 'Escape') { setAdding(false); setInput(''); } }}
          onBlur={() => { if (input.trim()) handleAdd(); else setAdding(false); }}
          autoFocus
          placeholder="标签"
        />
      ) : onUpdateTags ? (
        <span className="inline-tag-add" onClick={() => setAdding(true)}>+</span>
      ) : null}
    </div>
  );
}

export default function ClipboardList({ items, selectedIds, focusedIndex, virtuosoRef, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onDoubleClick, endReached, maskOptions }: ClipboardListProps) {
  const [revealedIds, setRevealedIds] = useState<Set<number>>(new Set());

  const toggleReveal = (id: number) => {
    setRevealedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  };

  const listItems: ListItem[] = useMemo(() => {
    const result: ListItem[] = [];
    const pinned = items.filter(i => i.is_pinned);
    const unpinned = items.filter(i => !i.is_pinned);
    const now = Date.now();
    const today = unpinned.filter(i => now - i.timestamp < 86400000);
    const older = unpinned.filter(i => now - i.timestamp >= 86400000);

    if (pinned.length > 0) {
      result.push({ type: 'header', label: '置顶' });
      pinned.forEach(i => result.push({ type: 'item', data: i }));
    }
    if (today.length > 0) {
      result.push({ type: 'header', label: '今天' });
      today.forEach(i => result.push({ type: 'item', data: i }));
    }
    if (older.length > 0) {
      result.push({ type: 'header', label: '更早' });
      older.forEach(i => result.push({ type: 'item', data: i }));
    }
    return result;
  }, [items]);

  const handleDragStart = (e: React.DragEvent, item: ClipboardEntry) => {
    const text = item.content || item.preview;
    e.dataTransfer.setData('text/plain', text);
    e.dataTransfer.effectAllowed = 'copy';
  };

  if (items.length === 0) {
    return (
      <div className="empty-state">
        <ClipboardListIcon size={36} strokeWidth={1.2} />
        <p>没有匹配的记录</p>
        <span className="empty-sub">试试其他筛选条件</span>
      </div>
    );
  }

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
        const isFocused = focusedIndex !== undefined && focusedIndex >= 0
          ? (() => {
              // Find the item's position in the flat items array
              let pos = 0;
              for (const li of listItems) {
                if (li.type === 'item') {
                  if (li.data.id === entry.id) break;
                  pos++;
                }
              }
              return pos === focusedIndex;
            })()
          : false;
        return (
          <div
            className={`clip-item ${selectedIds.has(entry.id) ? 'selected' : ''} ${isFocused ? 'keyboard-focused' : ''} ${entry.is_pinned ? 'pinned' : ''}`}
            draggable
            onDragStart={e => handleDragStart(e, entry)}
            onClick={(e) => onSelect(entry.id, e)}
            onDoubleClick={() => onDoubleClick?.(entry.id)}
            onContextMenu={e => onContextMenu?.(e, entry.id)}
          >
            <div className="clip-meta-bar">
              <div className="clip-meta-left">
                {entry.is_pinned && <Pin size={10} className="pin-indicator" />}
                <AppIcon app={entry.source_app} size={13} />
                <span className="clip-source">{getAppShort(entry.source_app)}</span>
                <span className="clip-dot">·</span>
                <span className="clip-time">{formatTime(entry.timestamp)}</span>
              </div>
              <div className="clip-acts">
                {(entry.is_sensitive || isSensitiveEntry(entry.tags)) && (
                  <button className="icon-btn" title={revealedIds.has(entry.id) ? '隐藏' : '显示'} onClick={e => { e.stopPropagation(); toggleReveal(entry.id); }}>
                    {revealedIds.has(entry.id) ? <EyeOff size={12} /> : <Eye size={12} />}
                  </button>
                )}
                {selectedIds.size <= 1 && <>
                  <button className="icon-btn" title="打开" onClick={e => { e.stopPropagation(); onOpen?.(entry.id); }}>
                    <ExternalLink size={12} />
                  </button>
                  <button className="icon-btn" title="复制" onClick={e => { e.stopPropagation(); onCopy?.(entry.id); }}>
                    <ClipboardCopy size={12} />
                  </button>
                  <button className={`icon-btn pin-btn ${entry.is_pinned ? 'active' : ''}`} title={entry.is_pinned ? '取消置顶' : '置顶'} onClick={e => { e.stopPropagation(); onTogglePin?.(entry.id, !entry.is_pinned); }}>
                    <Star size={12} />
                  </button>
                  <button className="icon-btn" title="删除" onClick={e => { e.stopPropagation(); onDelete?.(entry.id); }}>
                    <Trash2 size={12} />
                  </button>
                </>}
              </div>
            </div>
            <div className="clip-preview">
              <ClipPreview
                entry={entry}
                masked={!!((entry.is_sensitive || isSensitiveEntry(entry.tags)) && !revealedIds.has(entry.id))}
                maskOptions={maskOptions}
              />
            </div>
            <TagRow item={entry} onUpdateTags={onUpdateTags} />
          </div>
        );
      }}
    />
  );
}
