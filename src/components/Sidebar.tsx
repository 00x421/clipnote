import { useAppState } from '../store/AppContext';
import type { TabType, ClipboardEntry } from '../types';
import AppIcon from './AppIcon';

interface SidebarProps {
  onSettingsClick: () => void;
  contentTypeFilter: string;
  onContentTypeChange: (type: string) => void;
}

function countByType(entries: ClipboardEntry[], type: string): number {
  if (!type) return entries.length;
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

const typeItems: { key: string; label: string }[] = [
  { key: 'text', label: '文本' },
  { key: 'url', label: '链接' },
  { key: 'image', label: '图片' },
  { key: 'video', label: '视频' },
  { key: 'audio', label: '音频' },
  { key: 'color', label: '颜色' },
  { key: 'code', label: '代码' },
  { key: 'file', label: '文件' },
  { key: 'other', label: '其他' },
];

const pageItems: { id: TabType; label: string }[] = [
  { id: 'snippets', label: '快捷短语' },
  { id: 'files', label: '文件收藏' },
  { id: 'tags', label: '标签管理' },
];

export default function Sidebar({ onSettingsClick, contentTypeFilter, onContentTypeChange }: SidebarProps) {
  const { state, dispatch } = useAppState();
  const { clipboardHistory } = state;
  const apps = collectApps(clipboardHistory);

  const clearAppFilter = () => dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: '' });

  return (
    <div className="sidebar">
      <div className="sidebar-scroll">
        <div
          className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === '' && state.sourceAppFilter === '' ? 'active' : ''}`}
          onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(''); clearAppFilter(); }}
        >
          <svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
          <span className="lbl">全部</span>
          <span className="cnt">{clipboardHistory.length}</span>
        </div>
        <div
          className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === 'pinned' ? 'active' : ''}`}
          onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange('pinned'); clearAppFilter(); }}
        >
          <svg viewBox="0 0 24 24"><path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z" /></svg>
          <span className="lbl">置顶</span>
          <span className="cnt">{countPinned(clipboardHistory)}</span>
        </div>

        <div className="sb-divider" />

        <div className="sb-label">类型</div>
        {typeItems.map(item => (
          <div
            key={item.key}
            className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === item.key ? 'active' : ''}`}
            onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); }}
          >
            {item.key === 'text' && <svg viewBox="0 0 24 24"><polyline points="4 7 4 4 20 4 20 7" /><line x1="9" y1="20" x2="15" y2="20" /><line x1="12" y1="4" x2="12" y2="20" /></svg>}
            {item.key === 'url' && <svg viewBox="0 0 24 24"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" /></svg>}
            {item.key === 'image' && <svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="2" /><circle cx="8.5" cy="8.5" r="1.5" /><polyline points="21 15 16 10 5 21" /></svg>}
            {item.key === 'video' && <svg viewBox="0 0 24 24"><polygon points="5 3 19 12 5 21 5 3" /></svg>}
            {item.key === 'audio' && <svg viewBox="0 0 24 24"><path d="M9 18V5l12-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="18" cy="16" r="3" /></svg>}
            {item.key === 'color' && <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" /><circle cx="12" cy="12" r="4" /></svg>}
            {item.key === 'code' && <svg viewBox="0 0 24 24"><polyline points="16 18 22 12 16 6" /><polyline points="8 6 2 12 8 18" /></svg>}
            {item.key === 'file' && <svg viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" /></svg>}
            {item.key === 'other' && <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" /><circle cx="5" cy="12" r="1" /></svg>}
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
        {(() => {
          const pageIcons: Record<string, React.ReactNode> = {
            snippets: <svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" /><polyline points="14 2 14 8 20 8" /><line x1="8" y1="13" x2="16" y2="13" /><line x1="8" y1="17" x2="13" y2="17" /></svg>,
            files: <svg viewBox="0 0 24 24"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" /></svg>,
            tags: <svg viewBox="0 0 24 24"><path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z" /><line x1="7" y1="7" x2="7.01" y2="7" /></svg>,
          };
          return pageItems.map(item => {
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
                {pageIcons[item.id]}
                <span className="lbl">{item.label}</span>
                {count > 0 && <span className="cnt">{count}</span>}
              </div>
            );
          });
        })()}
      </div>

      <div style={{ padding: '4px 0', borderTop: '1px solid var(--border)' }}>
        <div className="sb-item" onClick={onSettingsClick}>
          <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" /></svg>
          <span className="lbl">设置</span>
        </div>
      </div>
    </div>
  );
}
