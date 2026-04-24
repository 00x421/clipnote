import type { ClipboardEntry } from '../types';
import AppIcon from './AppIcon';

interface ClipboardListProps {
  items: ClipboardEntry[];
  selectedId?: number;
  onSelect: (id: number) => void;
  onContextMenu?: (e: React.MouseEvent, id: number) => void;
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

export default function ClipboardList({ items, selectedId, onSelect, onContextMenu }: ClipboardListProps) {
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
            onContextMenu={e => onContextMenu?.(e, item.id)}
            style={{ animationDelay: `${idx * 0.02}s` }}
          >
            <div className="thumb"><TypeThumb item={item} /></div>
            <div className="info">
              <div className="clip-name">{item.preview}</div>
              <div className="clip-meta">
                <AppIcon app={item.source_app} size={10} />
                <span>{getAppShort(item.source_app)}</span>
                <span>·</span>
                <span>{formatTime(item.timestamp)}</span>
              </div>
            </div>
            {item.is_pinned && <span className="pin-badge">📌</span>}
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
