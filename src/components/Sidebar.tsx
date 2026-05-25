import { Layers, Bookmark, AlignLeft, Link2, ImageIcon, Film, Music, Palette, Code2, File, MoreHorizontal, FileCode, Folder, Tag, Settings, Mail, Phone, ChevronDown } from 'lucide-react';
import { useAppState } from '../store/AppContext';
import type { TabType, ClipboardEntry } from '../types';
import { useState, useMemo } from 'react';
import AppIcon from './AppIcon';

interface SidebarProps {
  collapsed?: boolean;
  contentTypeFilter: string;
  onContentTypeChange: (type: string) => void;
}

function countByType(entries: ClipboardEntry[], type: string): number {
  if (!type) return entries.length;
  if (type === 'text') return entries.filter(e => e.content_type === 'text' || e.content_type === 'rich_text').length;
  return entries.filter(e => e.content_type === type).length;
}

function countPinned(entries: ClipboardEntry[]): number {
  return entries.filter(e => e.is_pinned).length;
}

function collectApps(entries: ClipboardEntry[]): { app: string; count: number }[] {
  const map: Record<string, number> = {};
  entries.forEach(e => {
    const name = e.source_app || '未知';
    map[name] = (map[name] || 0) + 1;
  });
  return Object.entries(map)
    .map(([app, count]) => ({ app, count }))
    .sort((a, b) => b.count - a.count)
    .slice(0, 8);
}

const commonTypes: { key: string; label: string; icon: React.ReactNode }[] = [
  { key: 'text', label: '文本', icon: <AlignLeft size={16} /> },
  { key: 'url', label: '链接', icon: <Link2 size={16} /> },
  { key: 'image', label: '图片', icon: <ImageIcon size={16} /> },
  { key: 'code', label: '代码', icon: <Code2 size={16} /> },
  { key: 'file', label: '文件', icon: <File size={16} /> },
];

const rareTypes: { key: string; label: string; icon: React.ReactNode }[] = [
  { key: 'video', label: '视频', icon: <Film size={16} /> },
  { key: 'audio', label: '音频', icon: <Music size={16} /> },
  { key: 'color', label: '颜色', icon: <Palette size={16} /> },
  { key: 'email', label: '邮箱', icon: <Mail size={16} /> },
  { key: 'phone', label: '电话', icon: <Phone size={16} /> },
  { key: 'other', label: '其他', icon: <MoreHorizontal size={16} /> },
];

const pageItems: { id: TabType; label: string; icon: React.ReactNode }[] = [
  { id: 'snippets', label: '快捷短语', icon: <FileCode size={16} /> },
  { id: 'files', label: '文件收藏', icon: <Folder size={16} /> },
  { id: 'tags', label: '标签管理', icon: <Tag size={16} /> },
];

export default function Sidebar({ collapsed, contentTypeFilter, onContentTypeChange }: SidebarProps) {
  const { state, dispatch } = useAppState();
  const { clipboardHistory } = state;
  const apps = useMemo(() => collectApps(clipboardHistory), [clipboardHistory]);
  const [moreTypes, setMoreTypes] = useState(false);

  const clearAppFilter = () => dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: '' });

  return (
    <div className={`sidebar${collapsed ? ' collapsed' : ''}`}>
      <div className="sidebar-scroll">
        <div
          className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === '' && state.sourceAppFilter === '' ? 'active' : ''}`}
          onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(''); clearAppFilter(); }}
        >
          <Layers size={16} />
          <span className="lbl">全部</span>
          <span className="cnt">{clipboardHistory.length}</span>
        </div>
        <div
          className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === 'pinned' ? 'active' : ''}`}
          onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange('pinned'); clearAppFilter(); }}
        >
          <Bookmark size={16} />
          <span className="lbl">置顶</span>
          <span className="cnt">{countPinned(clipboardHistory)}</span>
        </div>

        <div className="sb-divider" />

        <div className="sb-label">类型</div>
        {commonTypes.map(item => (
          <div
            key={item.key}
            className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === item.key ? 'active' : ''}`}
            onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); }}
          >
            {item.icon}
            <span className="lbl">{item.label}</span>
            <span className="cnt">{countByType(clipboardHistory, item.key)}</span>
          </div>
        ))}
        <div className="sb-toggle" onClick={() => setMoreTypes(!moreTypes)}>
          <ChevronDown size={12} style={{ transform: moreTypes ? 'rotate(0)' : 'rotate(-90deg)', transition: 'transform 0.1s' }} />
          <span>{moreTypes ? '收起' : '更多类型'}</span>
        </div>
        {moreTypes && rareTypes.map(item => (
          <div
            key={item.key}
            className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === item.key ? 'active' : ''}`}
            onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); }}
          >
            {item.icon}
            <span className="lbl">{item.label}</span>
            <span className="cnt">{countByType(clipboardHistory, item.key)}</span>
          </div>
        ))}

        {apps.length > 0 && (
          <>
            <div className="sb-divider" />
            <div className="sb-label">按应用</div>
            {apps.map(({ app, count }) => (
              <div key={app}
                className={`sb-item ${state.activeTab === 'history' && state.sourceAppFilter === app ? 'active' : ''}`}
                onClick={() => {
                  dispatch({ type: 'SET_TAB', payload: 'history' });
                  onContentTypeChange('');
                  dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: state.sourceAppFilter === app ? '' : app });
                }}
              >
                <AppIcon app={app} size={14} />
                <span className="lbl">{app}</span>
                <span className="cnt">{count}</span>
              </div>
            ))}
          </>
        )}

        <div className="sb-divider" />

        <div className="sb-label">页面</div>
        {pageItems.map(item => {
          const count = item.id === 'snippets'
            ? state.snippets.length
            : item.id === 'files'
              ? state.fileFavorites.length
              : 0;
          return (
            <div
              key={item.id}
              className={`sb-item ${state.activeTab === item.id ? 'active' : ''}`}
              onClick={() => dispatch({ type: 'SET_TAB', payload: item.id })}
            >
              {item.icon}
              <span className="lbl">{item.label}</span>
              {count > 0 && <span className="cnt">{count}</span>}
            </div>
          );
        })}
      </div>

      <div style={{ padding: '4px 0', borderTop: '1px solid var(--border)' }}>
        <div className={`sb-item ${state.activeTab === 'settings' ? 'active' : ''}`} onClick={() => dispatch({ type: 'SET_TAB', payload: 'settings' })}>
          <Settings size={16} />
          <span className="lbl">设置</span>
        </div>
      </div>
    </div>
  );
}
