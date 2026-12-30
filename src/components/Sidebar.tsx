// SPDX-License-Identifier: GPL-3.0-or-later
import { ClipboardList, Pin, AlignLeft, Link2, ImageIcon, Film, Music, Palette, Code2, File, Files, MoreHorizontal, MessageSquare, Folder, Tag, Trash2, Settings, Mail, Phone, ChevronDown } from 'lucide-react';
import { useAppState } from '../store/AppContext';
import type { TabType } from '../types';
import { useState, useEffect } from 'react';
import { historyCounts, type HistoryCount } from '../hooks/useApi';
import AppIcon from './AppIcon';

interface SidebarProps {
  collapsed?: boolean;
}

export function summarizeHistory(groups: HistoryCount[]) {
  const byType: Record<string, number> = Object.create(null);
  const sources = new Map<string, number>();
  let total = 0;
  let pinned = 0;
  for (const [type, app, count, pins] of groups) {
    const key = type === 'rich_text' ? 'text' : type;
    byType[key] = (byType[key] ?? 0) + count;
    sources.set(app, (sources.get(app) ?? 0) + count);
    total += count;
    pinned += pins;
  }
  const apps = [...sources].map(([app, count]) => ({ app, count }))
    .sort((a, b) => b.count - a.count).slice(0, 8);
  return { total, pinned, byType, apps };
}

const commonTypes: { key: string; label: string; icon: React.ReactNode }[] = [
  { key: 'text', label: '文本', icon: <AlignLeft size={16} /> },
  { key: 'url', label: '链接', icon: <Link2 size={16} /> },
  { key: 'image', label: '图片', icon: <ImageIcon size={16} /> },
  { key: 'code', label: '代码', icon: <Code2 size={16} /> },
  { key: 'file', label: '文件', icon: <File size={16} /> },
];

const rareTypes: { key: string; label: string; icon: React.ReactNode }[] = [
  { key: 'files', label: '多文件', icon: <Files size={16} /> },
  { key: 'video', label: '视频', icon: <Film size={16} /> },
  { key: 'audio', label: '音频', icon: <Music size={16} /> },
  { key: 'color', label: '颜色', icon: <Palette size={16} /> },
  { key: 'email', label: '邮箱', icon: <Mail size={16} /> },
  { key: 'phone', label: '电话', icon: <Phone size={16} /> },
  { key: 'other', label: '其他', icon: <MoreHorizontal size={16} /> },
];

const pageItems: { id: TabType; label: string; icon: React.ReactNode }[] = [
  { id: 'snippets', label: '快捷短语', icon: <MessageSquare size={16} /> },
  { id: 'files', label: '文件收藏', icon: <Folder size={16} /> },
  { id: 'tags', label: '标签管理', icon: <Tag size={16} /> },
];

const handleKeyDown = (e: React.KeyboardEvent, handler: () => void) => {
  if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); handler(); }
};

export default function Sidebar({ collapsed }: SidebarProps) {
  const { state, dispatch } = useAppState();
  const contentTypeFilter = state.contentTypeFilter;
  const onContentTypeChange = (type: string) => dispatch({ type: 'SET_CONTENT_TYPE_FILTER', payload: type });
  const [counts, setCounts] = useState<ReturnType<typeof summarizeHistory>>();
  const apps = counts?.apps ?? [];
  useEffect(() => {
    if (state.isLoading) return;
    let stale = false;
    const timer = setTimeout(() => {
      historyCounts().then(groups => {
        if (!stale) setCounts(summarizeHistory(groups));
      }).catch(() => { if (!stale) setCounts(undefined); });
    }, 120);
    return () => { stale = true; clearTimeout(timer); };
  }, [state.isLoading, state.historyRevision]);
  const [moreTypes, setMoreTypes] = useState(false);

  const clearAppFilter = () => dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: '' });
  const openHistory = () => {
    if (state.activeTab === 'history') {
      onContentTypeChange('');
      clearAppFilter();
      dispatch({ type: 'SET_SEARCH_QUERY', payload: '' });
    }
    dispatch({ type: 'SET_TAB', payload: 'history' });
  };


  return (
    <div inert={collapsed} className={`sidebar${collapsed ? ' collapsed' : ''}`}>
      <div className="sidebar-scroll">
        <div
          role="button"
          tabIndex={0}
          aria-pressed={state.activeTab === 'history' && contentTypeFilter === '' && state.sourceAppFilter === ''}
          className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === '' && state.sourceAppFilter === '' ? 'active' : ''}`}
          onClick={openHistory}
          onKeyDown={e => handleKeyDown(e, openHistory)}
        >
          <ClipboardList size={16} />
          <span className="lbl">{state.activeTab === 'history' ? '全部' : '返回历史'}</span>
          <span className="cnt">{counts?.total ?? '…'}</span>
        </div>
        <div
          role="button"
          tabIndex={0}
          aria-pressed={state.activeTab === 'history' && contentTypeFilter === 'pinned'}
          className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === 'pinned' ? 'active' : ''}`}
          onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange('pinned'); clearAppFilter(); }}
          onKeyDown={e => handleKeyDown(e, () => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange('pinned'); clearAppFilter(); })}
        >
          <Pin size={16} />
          <span className="lbl">置顶</span>
          <span className="cnt">{counts?.pinned ?? '…'}</span>
        </div>

        {pageItems.map(item => {
          const count = item.id === 'snippets'
            ? state.snippets.length
            : item.id === 'files'
              ? state.fileFavorites.length
              : 0;
          return (
            <div
              key={item.id}
              role="button"
              tabIndex={0}
              aria-pressed={state.activeTab === item.id}
              className={`sb-item ${state.activeTab === item.id ? 'active' : ''}`}
              onClick={() => dispatch({ type: 'SET_TAB', payload: item.id })}
              onKeyDown={e => handleKeyDown(e, () => dispatch({ type: 'SET_TAB', payload: item.id }))}
            >
              {item.icon}
              <span className="lbl">{item.label}</span>
              {count > 0 && <span className="cnt">{count}</span>}
            </div>
          );
        })}
        <div className="sb-divider" />

        <div className="sb-label">类型</div>
        {commonTypes.map(item => (
          <div
            key={item.key}
            role="button"
            tabIndex={0}
            aria-pressed={state.activeTab === 'history' && contentTypeFilter === item.key}
            className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === item.key ? 'active' : ''}`}
            onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); }}
            onKeyDown={e => handleKeyDown(e, () => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); })}
          >
            {item.icon}
            <span className="lbl">{item.label}</span>
            <span className="cnt">{counts ? counts.byType[item.key] ?? 0 : '…'}</span>
          </div>
        ))}
        <div className="sb-toggle" role="button" tabIndex={0} onClick={() => setMoreTypes(!moreTypes)} onKeyDown={e => handleKeyDown(e, () => setMoreTypes(!moreTypes))}>
          <ChevronDown size={12} style={{ transform: moreTypes ? 'rotate(0)' : 'rotate(-90deg)', transition: 'transform 0.1s' }} />
          <span>{moreTypes ? '收起' : '更多类型'}</span>
        </div>
        {moreTypes && rareTypes.map(item => (
          <div
            key={item.key}
            role="button"
            tabIndex={0}
            aria-pressed={state.activeTab === 'history' && contentTypeFilter === item.key}
            className={`sb-item ${state.activeTab === 'history' && contentTypeFilter === item.key ? 'active' : ''}`}
            onClick={() => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); }}
            onKeyDown={e => handleKeyDown(e, () => { dispatch({ type: 'SET_TAB', payload: 'history' }); onContentTypeChange(item.key); clearAppFilter(); })}
          >
            {item.icon}
            <span className="lbl">{item.label}</span>
            <span className="cnt">{counts ? counts.byType[item.key] ?? 0 : '…'}</span>
          </div>
        ))}

        {apps.length > 0 && (
          <>
            <div className="sb-divider" />
            <div className="sb-label">按应用</div>
            {apps.map(({ app, count }) => (
              <div key={app}
                role="button"
                tabIndex={0}
                aria-pressed={state.activeTab === 'history' && state.sourceAppFilter === app}
                className={`sb-item ${state.activeTab === 'history' && state.sourceAppFilter === app ? 'active' : ''}`}
                onClick={() => {
                  dispatch({ type: 'SET_TAB', payload: 'history' });
                  onContentTypeChange('');
                  dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: state.sourceAppFilter === app ? '' : app });
                }}
                onKeyDown={e => handleKeyDown(e, () => {
                  dispatch({ type: 'SET_TAB', payload: 'history' });
                  onContentTypeChange('');
                  dispatch({ type: 'SET_SOURCE_APP_FILTER', payload: state.sourceAppFilter === app ? '' : app });
                })}
              >
                <AppIcon app={app} size={14} />
                <span className="lbl">{app}</span>
                <span className="cnt">{count}</span>
              </div>
            ))}
          </>
        )}


      </div>

      <div style={{ padding: '4px 0', borderTop: '1px solid var(--border)' }}>
        <div role="button" tabIndex={0} aria-pressed={state.activeTab === 'trash'} className={`sb-item ${state.activeTab === 'trash' ? 'active' : ''}`} onClick={() => dispatch({ type: 'SET_TAB', payload: 'trash' })} onKeyDown={e => handleKeyDown(e, () => dispatch({ type: 'SET_TAB', payload: 'trash' }))}>
          <Trash2 size={16} />
          <span className="lbl">回收站</span>
        </div>
        <div role="button" tabIndex={0} aria-pressed={state.activeTab === 'settings'} className={`sb-item ${state.activeTab === 'settings' ? 'active' : ''}`} onClick={() => dispatch({ type: 'SET_TAB', payload: 'settings' })} onKeyDown={e => handleKeyDown(e, () => dispatch({ type: 'SET_TAB', payload: 'settings' }))}>
          <Settings size={16} />
          <span className="lbl">设置</span>
        </div>
      </div>
    </div>
  );
}
