import { useState, useMemo } from 'react';
import { Copy } from 'lucide-react';
import { getClipboardDetail, setClipboardContent, incrementUseCount } from '../hooks/useApi';
import type { ClipboardEntry } from '../types';

interface TagManagerProps {
  entries: ClipboardEntry[];
  onCopy?: () => void;
}

function tagDotColor(): string {
  return 'var(--accent)';
}

export default function TagManager({ entries, onCopy }: TagManagerProps) {
  const [selectedTag, setSelectedTag] = useState<string | null>(null);

  const tagMap = useMemo(() => {
    const map: Record<string, number> = {};
    entries.forEach(e => e.tags.forEach(tag => { map[tag] = (map[tag] || 0) + 1; }));
    return Object.entries(map).sort((a, b) => b[1] - a[1]);
  }, [entries]);

  const filtered = selectedTag
    ? entries.filter(e => e.tags.includes(selectedTag))
    : [];

  const handleCopy = async (id: number) => {
    try {
      const d = await getClipboardDetail(id);
      await setClipboardContent(d.content);
      incrementUseCount(id).catch(() => {});
      onCopy?.();
    } catch {}
  };

  if (tagMap.length === 0) {
    return (
      <div className="empty-state" style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
        <svg viewBox="0 0 16 16" width={48} height={48} fill="none" stroke="currentColor" strokeWidth="1">
          <path d="M2 2h5l7 7-5 5-7-7V2z" /><circle cx="5" cy="5" r="1" />
        </svg>
        <p style={{ fontSize: 14 }}>暂无标签</p>
        <p style={{ fontSize: 12 }}>在详情面板给剪贴内容添加标签</p>
      </div>
    );
  }

  return (
    <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
      <div style={{ width: 160, borderRight: '1px solid var(--mica-border)', background: 'var(--mica-layer)', display: 'flex', flexDirection: 'column' }}>
        <div style={{ padding: '8px 8px 4px', fontSize: 11, color: 'var(--text-3)', textAlign: 'center' }}>
          {tagMap.length} 个标签
        </div>
        <div style={{ flex: 1, overflowY: 'auto' }}>
          {tagMap.map(([tag, count]) => (
            <div
              key={tag}
              className={`nav-item ${selectedTag === tag ? 'active' : ''}`}
              style={{ fontSize: 13, gap: 8 }}
              onClick={() => setSelectedTag(selectedTag === tag ? null : tag)}
            >
              <span style={{ width: 8, height: 8, borderRadius: '50%', background: tagDotColor(), flexShrink: 0 }} />
              <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{tag}</span>
              <span style={{ fontSize: 11, color: 'var(--text-3)' }}>{count}</span>
            </div>
          ))}
        </div>
      </div>

      <div style={{ flex: 1, overflowY: 'auto', padding: '8px 16px' }}>
        {!selectedTag ? (
          <div className="empty-state">
            <p>选择标签查看相关内容</p>
          </div>
        ) : filtered.length === 0 ? (
          <div className="empty-state">
            <p>该标签下暂无内容</p>
          </div>
        ) : (
          filtered.map(entry => (
            <div key={entry.id} className="clip-card" style={{ marginBottom: 6 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                <span style={{ fontSize: 12, color: 'var(--text-2)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1 }}>
                  {entry.preview}
                </span>
                <div style={{ display: 'flex', gap: 4, opacity: 0, transition: 'opacity 0.12s' }} className="snippet-actions-target">
                  <button className="clip-act-btn" title="复制" onClick={() => handleCopy(entry.id)}>
                    <Copy size={14} />
                  </button>
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 6 }}>
                <span style={{ fontSize: 11, color: 'var(--text-3)' }}>
                  {new Date(entry.timestamp).toLocaleString('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' })}
                </span>
                {entry.tags.map(t => (
                  <span key={t} className="detail-tag">
                    {t}
                  </span>
                ))}
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
