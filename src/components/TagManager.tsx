import { useState, useMemo } from 'react';
import { Copy, Tag } from 'lucide-react';
import { getClipboardDetail, setClipboardContent, incrementUseCount } from '../hooks/useApi';
import type { ClipboardEntry } from '../types';

interface TagManagerProps {
  entries: ClipboardEntry[];
  onCopy?: () => void;
  onError?: (msg: string) => void;
}

export default function TagManager({ entries, onCopy, onError }: TagManagerProps) {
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
      incrementUseCount(id).catch(e => console.warn('incrementUseCount:', e));
      onCopy?.();
    } catch (e) {
      console.error('TagManager copy failed:', e);
      onError?.('复制失败');
    }
  };

  if (tagMap.length === 0) {
    return (
      <div className="empty-state tag-empty-center">
        <Tag size={36} strokeWidth={1.2} />
        <p className="tag-empty-title">暂无标签</p>
        <span className="empty-sub">在剪贴板条目中添加标签后会自动出现在这里</span>
      </div>
    );
  }

  return (
    <div className="tag-manager">
      <div className="tag-sidebar">
        <div className="tag-sidebar-count">{tagMap.length} 个标签</div>
        <div className="tag-sidebar-list">
          {tagMap.map(([tag, count]) => (
            <div
              key={tag}
              className={`tag-sidebar-item${selectedTag === tag ? ' active' : ''}`}
              onClick={() => setSelectedTag(selectedTag === tag ? null : tag)}
            >
              <span className="tag-dot" />
              <span className="tag-label">{tag}</span>
              <span className="tag-count">{count}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="tag-content">
        {!selectedTag ? (
          <div className="empty-state">
            <Tag size={36} strokeWidth={1.2} />
            <p>选择标签查看相关内容</p>
          </div>
        ) : filtered.length === 0 ? (
          <div className="empty-state">
            <Tag size={36} strokeWidth={1.2} />
            <p>该标签下暂无内容</p>
          </div>
        ) : (
          filtered.map(entry => (
            <div key={entry.id} className="clip-card tag-entry">
              <div className="tag-entry-row">
                <span className="tag-entry-preview">{entry.preview}</span>
                <div className="tag-entry-actions snippet-actions-target">
                  <button className="clip-act-btn" title="复制" onClick={() => handleCopy(entry.id)}>
                    <Copy size={14} />
                  </button>
                </div>
              </div>
              <div className="tag-entry-meta">
                <span className="tag-entry-time">
                  {new Date(entry.timestamp).toLocaleString('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' })}
                </span>
                {entry.tags.map(t => (
                  <span key={t} className="detail-tag">{t}</span>
                ))}
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
