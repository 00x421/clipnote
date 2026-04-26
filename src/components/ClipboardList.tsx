import { useState } from 'react';
import type { ClipboardEntry } from '../types';
import AppIcon from './AppIcon';

interface ClipboardListProps {
  items: ClipboardEntry[];
  selectedId?: number;
  onSelect: (id: number) => void;
  onContextMenu?: (e: React.MouseEvent, id: number) => void;
  onUpdateTags?: (id: number, tags: string[]) => void;
  onCopy?: (content: string, contentType: string) => void;
  onTogglePin?: (id: number, pinned: boolean) => void;
  onDelete?: (id: number) => void;
  onDoubleClick?: (content: string, contentType: string) => void;
}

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
  if (item.content_type === 'image') {
    return (
      <img
        className="thumb-img"
        src={item.content.startsWith('data:') ? item.content : item.content}
        alt=""
      />
    );
  }

  const icons: Record<string, string> = {
    url: '🔗',
    video: '🎬',
    audio: '🎵',
    color: '🎨',
    code: '⟨⟩',
    file: '📁',
    other: '···',
  };

  return <span>{icons[item.content_type] || '📄'}</span>;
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

export default function ClipboardList({ items, selectedId, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onDoubleClick }: ClipboardListProps) {
  if (items.length === 0) {
    return (
      <div className="empty-state">
        <svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
        <p>没有找到匹配的记录</p>
      </div>
    );
  }

  const pinned = items.filter(i => i.is_pinned);
  const unpinned = items.filter(i => !i.is_pinned);
  const now = Date.now();
  const today = unpinned.filter(i => now - i.timestamp < 86400000);
  const older = unpinned.filter(i => now - i.timestamp >= 86400000);

  const renderGroup = (label: string, groupItems: ClipboardEntry[]) => {
    if (groupItems.length === 0) return null;
    return (
      <>
        <div className="group-hd">{label}</div>
        {groupItems.map((item, idx) => (
          <div
            key={item.id}
            className={`clip-item ${selectedId === item.id ? 'selected' : ''} ${item.is_pinned ? 'pinned' : ''}`}
            onClick={() => onSelect(item.id)}
            onDoubleClick={() => onDoubleClick?.(item.content, item.content_type)}
            onContextMenu={e => onContextMenu?.(e, item.id)}
            style={{ animationDelay: `${idx * 0.02}s` }}
          >
            <div className="thumb"><TypeThumb item={item} /></div>
            <div className="info">
              <div className="clip-top">
                <span className="clip-name">{item.preview}</span>
                <div className="clip-acts">
                  <button className="act-btn" title="复制" onClick={e => { e.stopPropagation(); onCopy?.(item.content, item.content_type); }}>
                    <svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
                  </button>
                  <button className={`act-btn ${item.is_pinned ? 'active' : ''}`} title={item.is_pinned ? '取消置顶' : '置顶'} onClick={e => { e.stopPropagation(); onTogglePin?.(item.id, !item.is_pinned); }}>
                    <svg viewBox="0 0 24 24"><path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" /></svg>
                  </button>
                  <button className="act-btn" title="删除" onClick={e => { e.stopPropagation(); onDelete?.(item.id); }}>
                    <svg viewBox="0 0 24 24"><polyline points="3 6 5 6 21 6" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" /></svg>
                  </button>
                </div>
              </div>
              <div className="clip-meta">
                <AppIcon app={item.source_app} size={10} />
                <span>{getAppShort(item.source_app)}</span>
                <span>·</span>
                <span>{formatTime(item.timestamp)}</span>
                {item.is_pinned && <span className="pin-badge">📌</span>}
              </div>
              <TagRow item={item} onUpdateTags={onUpdateTags} />
            </div>
          </div>
        ))}
      </>
    );
  };

  return (
    <div className="list-wrap">
      {renderGroup('置顶', pinned)}
      {renderGroup('今天', today)}
      {renderGroup('更早', older)}
    </div>
  );
}
