import { useState, useMemo, type RefObject } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { Image, Link2, Video, Music, Palette, Code2, File, Mail, Phone, FileText, MoreHorizontal, Pin, Eye, EyeOff, ClipboardCopy, Star, Trash2, ClipboardList as ClipboardListIcon } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import AppIcon from './AppIcon';
import { useImageSrc } from '../hooks/useImageCache';
import { isSensitiveEntry, formatSensitivePreview, type MaskOptions } from '../utils/privacyMask';
import RichTextThumbnail from './RichTextThumbnail';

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
  onDoubleClick?: (id: number) => void;
  endReached?: () => void;
  privacyProtection?: boolean;
  maskOptions?: MaskOptions;
}

type ListItem =
  | { type: 'header'; label: string }
  | { type: 'item'; data: ClipboardEntry };

function formatTime(ts: number): string {
  const diff = Date.now() - ts;
  const min = Math.floor(diff / 60000);
  const hr = Math.floor(diff / 3600000);
  const day = Math.floor(diff / 86400000);
  if (min < 1) return '刚刚';
  if (min < 60) return `${min}分钟前`;
  if (hr < 24) return `${hr}小时前`;
  if (day < 7) return `${day}天前`;
  const d = new Date(ts);
  return `${d.getMonth() + 1}/${d.getDate()}`;
}

function TypeThumb({ item }: { item: ClipboardEntry }) {
  const imageSrc = useImageSrc(item.content_type === 'image' ? item.content : null);

  if (item.content_type === 'image' && imageSrc) {
    return <img src={imageSrc} alt="" style={{ width: 28, height: 28, objectFit: 'cover', borderRadius: 4 }} />;
  }

  if (item.content_type === 'url' && item.favicon_url) {
    return (
      <img
        src={item.favicon_url}
        alt=""
        style={{ width: 16, height: 16, objectFit: 'contain', borderRadius: 2 }}
        onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }}
      />
    );
  }

  if (item.content_type === 'color') {
    return (
      <span style={{
        display: 'inline-block',
        width: 20, height: 20,
        borderRadius: '50%',
        background: item.content || item.preview,
        border: '2px solid var(--border)',
      }} />
    );
  }

  if (item.content_type === 'rich_text' && item.html_content) {
    return <RichTextThumbnail html={item.html_content} />;
  }

  const icons: Record<string, React.ReactNode> = {
    image: <Image size={16} />,
    url: <Link2 size={16} />,
    video: <Video size={16} />,
    audio: <Music size={16} />,
    color: <Palette size={16} />,
    code: <Code2 size={16} />,
    file: <File size={16} />,
    email: <Mail size={16} />,
    phone: <Phone size={16} />,
    rich_text: <FileText size={16} />,
    other: <MoreHorizontal size={16} />,
  };

  return <>{icons[item.content_type] || <FileText size={16} />}</>;
}

function getAppShort(app: string): string {
  return (app || '未知').substring(0, 10);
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

export default function ClipboardList({ items, selectedIds, focusedIndex, virtuosoRef, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onDoubleClick, endReached, privacyProtection, maskOptions }: ClipboardListProps) {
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
        <ClipboardListIcon size={48} strokeWidth={1.2} />
        <p>没有找到匹配的记录</p>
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
            <div className="thumb"><TypeThumb item={entry} /></div>
            <div className="info">
              <div className="clip-top">
                <span className="clip-name">
                  {privacyProtection && (entry.is_sensitive || isSensitiveEntry(entry.tags)) && !revealedIds.has(entry.id)
                    ? formatSensitivePreview(entry.preview, entry.content_type, maskOptions)
                    : (entry.content_type === 'url' && entry.link_title) || entry.preview}
                </span>
                {selectedIds.size <= 1 && <div className="clip-acts">
                  <button className="act-btn" title="复制" onClick={e => { e.stopPropagation(); onCopy?.(entry.id); }}>
                    <ClipboardCopy size={14} />
                  </button>
                  <button className={`act-btn ${entry.is_pinned ? 'active' : ''}`} title={entry.is_pinned ? '取消置顶' : '置顶'} onClick={e => { e.stopPropagation(); onTogglePin?.(entry.id, !entry.is_pinned); }}>
                    <Star size={14} />
                  </button>
                  <button className="act-btn" title="删除" onClick={e => { e.stopPropagation(); onDelete?.(entry.id); }}>
                    <Trash2 size={14} />
                  </button>
                </div>}
              </div>
              <div className="clip-meta">
                <AppIcon app={entry.source_app} size={10} />
                <span>{getAppShort(entry.source_app)}</span>
                <span>·</span>
                <span>{formatTime(entry.timestamp)}</span>
                {entry.is_pinned && <span className="pin-badge"><Pin size={10} /></span>}
                {privacyProtection && (entry.is_sensitive || isSensitiveEntry(entry.tags)) && (
                  <span
                    className="reveal-btn"
                    style={{ cursor: 'pointer', fontSize: 10, opacity: 0.6, marginLeft: 4 }}
                    onClick={e => { e.stopPropagation(); toggleReveal(entry.id); }}
                    title={revealedIds.has(entry.id) ? '隐藏' : '显示'}
                  >
                    {revealedIds.has(entry.id) ? <EyeOff size={10} /> : <Eye size={10} />}
                  </span>
                )}
              </div>
              <TagRow item={entry} onUpdateTags={onUpdateTags} />
            </div>
          </div>
        );
      }}
    />
  );
}
