import { useState, useRef, useCallback, useMemo } from 'react';
import { Virtuoso } from 'react-virtuoso';
import type { ClipboardEntry } from '../types';
import { useImageSrc } from '../hooks/useImageCache';
import AppIcon from './AppIcon';
import UrlPreview from './UrlPreview';
import { isSensitiveEntry, formatSensitivePreview, type MaskOptions } from '../utils/privacyMask';
import * as api from '../hooks/useApi';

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

const TYPE_LABELS: Record<string, string> = {
  text: '文本',
  url: '链接',
  image: '图片',
  code: '代码',
  video: '视频',
  audio: '音频',
  color: '颜色',
  file: '文件',
  email: '邮件',
  phone: '电话',
  rich_text: '富文本',
  other: '其他',
};

const FILTERS = [
  { id: 'all', label: '全部' },
  { id: 'text', label: '文本' },
  { id: 'url', label: '链接' },
  { id: 'image', label: '图片' },
  { id: 'code', label: '代码' },
  { id: 'file', label: '文件' },
];

interface SnapPanelProps {
  items: ClipboardEntry[];
  onCopy: (id: number) => void;
  onPaste: (id: number) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  onCollapse: () => void;
  onExitSnap: () => void;
  snapPinned: boolean;
  onToggleSnapPin: () => void;
  privacyProtection?: boolean;
  maskOptions?: MaskOptions;
}

export default function SnapPanel({
  items,
  onCopy,
  onPaste,
  onTogglePin,
  onDelete,
  onCollapse,
  onExitSnap,
  snapPinned,
  onToggleSnapPin,
  privacyProtection,
  maskOptions,
}: SnapPanelProps) {
  const [searchQuery, setSearchQuery] = useState('');
  const [activeFilter, setActiveFilter] = useState('all');
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const autoHideTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const filteredItems = useMemo(() => {
    let result = items;
    if (activeFilter !== 'all') {
      result = result.filter(i => {
        if (activeFilter === 'text') return i.content_type === 'text' || i.content_type === 'other';
        if (activeFilter === 'code') return i.content_type === 'code';
        if (activeFilter === 'url') return i.content_type === 'url';
        if (activeFilter === 'image') return i.content_type === 'image';
        if (activeFilter === 'file') return i.content_type === 'file';
        return true;
      });
    }
    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      result = result.filter(i =>
        i.content.toLowerCase().includes(q) ||
        i.preview.toLowerCase().includes(q) ||
        i.source_app.toLowerCase().includes(q)
      );
    }
    return result;
  }, [items, activeFilter, searchQuery]);

  const pinnedItems = useMemo(() => filteredItems.filter(i => i.is_pinned), [filteredItems]);
  const recentItems = useMemo(() => filteredItems.filter(i => !i.is_pinned), [filteredItems]);

  const handleMouseLeave = useCallback(() => {
    if (snapPinned) return;
    autoHideTimer.current = setTimeout(onCollapse, 800);
  }, [snapPinned, onCollapse]);

  const handleMouseEnter = useCallback(() => {
    if (autoHideTimer.current) {
      clearTimeout(autoHideTimer.current);
      autoHideTimer.current = null;
    }
  }, []);

  const allItems = useMemo(() => {
    const result: (ClipboardEntry | 'section-pinned' | 'section-recent')[] = [];
    if (pinnedItems.length > 0) {
      result.push('section-pinned');
      result.push(...pinnedItems);
    }
    if (recentItems.length > 0) {
      result.push('section-recent');
      result.push(...recentItems);
    }
    return result;
  }, [pinnedItems, recentItems]);

  return (
    <div
      className="snap-panel"
      onMouseLeave={handleMouseLeave}
      onMouseEnter={handleMouseEnter}
    >
      {/* Header */}
      <div className="snap-header">
        <div className="snap-title-group">
          <div className="snap-title-dot" />
          <span className="snap-title">剪贴板</span>
          <span className="snap-title-count">{filteredItems.length}</span>
        </div>
        <div className="snap-controls">
          <button
            className={`snap-ctrl-btn${snapPinned ? ' active' : ''}`}
            onClick={onToggleSnapPin}
            title={snapPinned ? '取消固定' : '固定面板'}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill={snapPinned ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M12 17v5" /><path d="M9 11l-4 4h14l-4-4" /><path d="M15 3.5L9.5 9 15 11l-2.5 2.5" />
            </svg>
          </button>
          <button className="snap-ctrl-btn" onClick={onCollapse} title="收起">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="11 17 6 12 11 7" /><polyline points="18 17 13 12 18 7" />
            </svg>
          </button>
          <button className="snap-ctrl-btn" onClick={onExitSnap} title="退出贴靠模式">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <rect x="3" y="3" width="18" height="18" rx="2" /><line x1="9" y1="3" x2="9" y2="21" />
            </svg>
          </button>
        </div>
      </div>

      {/* Search */}
      <div className="snap-search">
        <svg className="snap-search-icon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <circle cx="11" cy="11" r="8" /><line x1="21" y1="21" x2="16.65" y2="16.65" />
        </svg>
        <input
          className="snap-search-input"
          type="text"
          placeholder="搜索剪贴板内容…"
          value={searchQuery}
          onChange={e => setSearchQuery(e.target.value)}
        />
      </div>

      {/* Filters */}
      <div className="snap-filters">
        {FILTERS.map(f => (
          <button
            key={f.id}
            className={`snap-filter-chip${activeFilter === f.id ? ' active' : ''}`}
            onClick={() => setActiveFilter(f.id)}
          >
            {f.label}
          </button>
        ))}
      </div>

      {/* Clip List */}
      <div className="snap-clip-list">
        {filteredItems.length === 0 ? (
          <div className="snap-empty">
            <div className="snap-empty-icon">📋</div>
            <div className="snap-empty-text">没有匹配的记录</div>
          </div>
        ) : (
          <Virtuoso
            data={allItems}
            itemContent={(_, item) => {
              if (item === 'section-pinned') {
                return <div className="snap-section-label">📌 已固定</div>;
              }
              if (item === 'section-recent') {
                return <div className="snap-section-label">🕐 最近</div>;
              }
              return (
                <SnapClipCard
                  key={item.id}
                  item={item}
                  selected={selectedId === item.id}
                  onSelect={setSelectedId}
                  onCopy={onCopy}
                  onPaste={onPaste}
                  onTogglePin={onTogglePin}
                  onDelete={onDelete}
                  privacyProtection={privacyProtection}
                  maskOptions={maskOptions}
                />
              );
            }}
          />
        )}
      </div>

      {/* Footer */}
      <div className="snap-footer">
        <span className="snap-footer-stats">共 <strong>{filteredItems.length}</strong> 条</span>
        <div className="snap-footer-hint">
          <kbd>Ctrl</kbd>+<kbd>`</kbd> 切换
        </div>
      </div>
    </div>
  );
}

function SnapClipCard({
  item,
  selected,
  onSelect,
  onCopy,
  onPaste,
  onTogglePin,
  onDelete,
  privacyProtection,
  maskOptions,
}: {
  item: ClipboardEntry;
  selected: boolean;
  onSelect: (id: number) => void;
  onCopy: (id: number) => void;
  onPaste: (id: number) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  privacyProtection?: boolean;
  maskOptions?: MaskOptions;
}) {
  const imageSrc = useImageSrc(item.content_type === 'image' ? item.content : null);
  const isImage = item.content_type === 'image' && imageSrc;
  const isCode = item.content_type === 'code';
  const isUrl = item.content_type === 'url';
  const isRichText = item.content_type === 'rich_text';
  const isFile = item.content_type === 'file';
  const isColor = item.content_type === 'color';
  const charCount = item.content.length;
  const isSensitive = item.is_sensitive || isSensitiveEntry(item.tags);
  const shouldMask = privacyProtection && isSensitive;

  const [showRich, setShowRich] = useState(false);
  const [showUrlPreview, setShowUrlPreview] = useState(false);
  const [revealed, setRevealed] = useState(false);

  // Masked text when not revealed
  const maskedText = formatSensitivePreview(item.preview || item.content, item.content_type, maskOptions);
  // Real text when revealed
  const realText = item.preview || item.content;
  const displayText = (shouldMask && !revealed) ? maskedText : realText;

  const handleOpen = useCallback(() => {
    if (isUrl) {
      api.openContent(item.content, 'url').catch(() => {});
    } else if (isFile) {
      const path = item.content.split('\n')[0].trim();
      api.openContent(path, 'file').catch(() => {});
    } else {
      api.openContent(item.content, item.content_type).catch(() => {});
    }
  }, [item.content, item.content_type, isUrl, isFile]);

  const urlTitle = (shouldMask && !revealed) ? maskedText : ((item.link_title && isUrl) ? item.link_title : realText);

  const renderContent = () => {
    // Image
    if (isImage && !(shouldMask && !revealed)) {
      return (
        <div className="snap-card-image">
          <img src={imageSrc} alt="" />
        </div>
      );
    }

    // Color
    if (isColor && !(shouldMask && !revealed)) {
      return (
        <div className="snap-card-color">
          <span className="snap-color-swatch" style={{ background: item.content }} />
          <span className="snap-color-value">{displayText}</span>
        </div>
      );
    }

    // Rich text — toggle between text preview and rendered HTML
    if (isRichText && !(shouldMask && !revealed)) {
      return (
        <div className="snap-card-content-toggle">
          {showRich && item.html_content ? (
            <div className="snap-card-rich" dangerouslySetInnerHTML={{ __html: item.html_content }} />
          ) : (
            <div className="snap-card-text">{displayText}</div>
          )}
          <button
            className="snap-toggle-btn"
            title={showRich ? '显示源码' : '渲染预览'}
            onClick={e => { e.stopPropagation(); setShowRich(r => !r); }}
          >
            {showRich ? (
              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="16 18 22 12 16 6" /><polyline points="8 6 2 12 8 18" />
              </svg>
            ) : (
              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M12 20h9" /><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z" />
              </svg>
            )}
          </button>
        </div>
      );
    }

    // URL — text + optional preview
    if (isUrl) {
      return (
        <div className="snap-card-url-wrap">
          <div className="snap-card-url">
            {item.favicon_url && !(shouldMask && !revealed) && (
              <img className="snap-url-favicon" src={item.favicon_url} alt=""
                onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />
            )}
            <div className="snap-url-info">
              <span className="snap-url-title">{urlTitle}</span>
            </div>
          </div>
          {showUrlPreview && !(shouldMask && !revealed) && (
            <UrlPreview url={item.content} linkTitle={item.link_title} faviconUrl={item.favicon_url} webPreview={showUrlPreview} />
          )}
          <button
            className="snap-toggle-btn"
            title={showUrlPreview ? '收起预览' : '链接预览'}
            onClick={e => { e.stopPropagation(); setShowUrlPreview(p => !p); }}
          >
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
            </svg>
          </button>
        </div>
      );
    }

    // Generic text / code / masked content
    return (
      <div className="snap-card-content-toggle">
        <div className={`snap-card-text${isCode ? ' code' : ''}`}>{displayText}</div>
        {shouldMask && (
          <button
            className="snap-toggle-btn"
            title={revealed ? '隐藏内容' : '显示内容'}
            onClick={e => { e.stopPropagation(); setRevealed(r => !r); }}
          >
            {revealed ? (
              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" /><line x1="1" y1="1" x2="23" y2="23" />
              </svg>
            ) : (
              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" /><circle cx="12" cy="12" r="3" />
              </svg>
            )}
          </button>
        )}
      </div>
    );
  };

  return (
    <div
      className={`snap-card${selected ? ' selected' : ''}${showUrlPreview ? ' expanded' : ''}`}
      onClick={() => onSelect(item.id)}
      onDoubleClick={() => onPaste(item.id)}
    >
      {/* Top meta bar — source + actions */}
      <div className="snap-card-meta">
        <div className="snap-card-meta-left">
          <AppIcon app={item.source_app || '未知'} size={14} />
          <span className="snap-card-source">{(item.source_app || '未知').substring(0, 20)}</span>
        </div>
        <div className="snap-card-actions">
          <button className="snap-card-btn" title="打开" onClick={e => { e.stopPropagation(); handleOpen(); }}>
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /><polyline points="15 3 21 3 21 9" /><line x1="10" y1="14" x2="21" y2="3" />
            </svg>
          </button>
          <button className="snap-card-btn" title="复制" onClick={e => { e.stopPropagation(); onCopy(item.id); }}>
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
            </svg>
          </button>
          <button className={`snap-card-btn${item.is_pinned ? ' pinned' : ''}`} title={item.is_pinned ? '取消固定' : '固定'}
            onClick={e => { e.stopPropagation(); onTogglePin(item.id, !item.is_pinned); }}>
            <svg width="12" height="12" viewBox="0 0 24 24" fill={item.is_pinned ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M12 17v5" /><path d="M9 11l-4 4h14l-4-4" /><path d="M15 3.5L9.5 9 15 11l-2.5 2.5" />
            </svg>
          </button>
          <button className="snap-card-btn snap-card-btn-delete" title="删除" onClick={e => { e.stopPropagation(); onDelete(item.id); }}>
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round">
              <line x1="18" y1="6" x2="6" y2="18" /><line x1="6" y1="6" x2="18" y2="18" />
            </svg>
          </button>
        </div>
      </div>

      {renderContent()}

      {/* Bottom meta — type + size + time */}
      <div className="snap-card-footer">
        <span className="snap-card-type" data-type={item.content_type}>
          {TYPE_LABELS[item.content_type] || TYPE_LABELS.other}
        </span>
        {charCount > 0 && (
          <span className="snap-card-size">
            {charCount > 9999 ? `${(charCount / 1000).toFixed(1)}k` : charCount}
            {isCode ? ' 行' : ' 字'}
          </span>
        )}
        <span className="snap-meta-dot" />
        <span>{formatTime(item.timestamp)}</span>
      </div>
    </div>
  );
}
