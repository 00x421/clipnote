import type { ClipboardEntry } from '../types';

interface TagManagerProps {
  entries: ClipboardEntry[];
}

export default function TagManager({ entries }: TagManagerProps) {
  const tagCounts = entries.reduce((acc, entry) => {
    entry.tags.forEach(tag => { acc[tag] = (acc[tag] || 0) + 1; });
    return acc;
  }, {} as Record<string, number>);

  const sortedTags = Object.entries(tagCounts).sort((a, b) => b[1] - a[1]);

  if (sortedTags.length === 0) {
    return (
      <div className="empty-state">
        <svg viewBox="0 0 16 16" width={48} height={48} fill="none" stroke="currentColor" strokeWidth="1">
          <path d="M2 2h5l7 7-5 5-7-7V2z" /><circle cx="5" cy="5" r="1" />
        </svg>
        <p style={{ fontSize: 14 }}>暂无标签</p>
        <p style={{ fontSize: 12 }}>给剪贴内容添加标签方便分类</p>
      </div>
    );
  }

  return (
    <div style={{ padding: '0 24px 16px', overflowY: 'auto', flex: 1 }}>
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, padding: '8px 0' }}>
        {sortedTags.map(([tag, count]) => (
          <div key={tag} className="clip-card" style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '10px 16px', marginBottom: 0 }}>
            <span className="detail-tag" style={{ margin: 0 }}>{tag}</span>
            <span style={{ fontSize: 11, color: 'var(--mica-text-tertiary)' }}>{count} 条</span>
          </div>
        ))}
      </div>
    </div>
  );
}
