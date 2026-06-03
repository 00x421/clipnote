import { useState, useCallback, useMemo, useEffect, useRef, memo } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import {
  Pin,
  X,
  Search,
  Code2,
  ExternalLink,
  Eye,
  EyeOff,
  ClipboardCopy,
  Trash2,
  Inbox,
  Link,
  ChevronsDown,
  ChevronsUp,
} from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { useImageSrc } from '../hooks/useImageCache';
import AppIcon from './AppIcon';
import UrlPreview from './UrlPreview';
import { isSensitiveEntry, formatSensitivePreview } from '../utils/privacyMask';
import { sanitizeHtml } from '../utils/repairHtml';
import * as api from '../hooks/useApi';

import { formatTime } from '../utils/format';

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

const PRIMARY_FILTERS = [
  { id: 'all', label: '全部' },
  { id: 'text', label: '文本' },
  { id: 'url', label: '链接' },
  { id: 'image', label: '图片' },
];

const MORE_FILTERS = [
  { id: 'code', label: '代码' },
  { id: 'file', label: '文件' },
  { id: 'video', label: '视频' },
  { id: 'audio', label: '音频' },
  { id: 'color', label: '颜色' },
  { id: 'email', label: '邮件' },
  { id: 'phone', label: '电话' },
  { id: 'rich_text', label: '富文本' },
];

const ALL_FILTERS = [...PRIMARY_FILTERS, ...MORE_FILTERS];

interface SnapPanelProps {
  items: ClipboardEntry[];
  onCopy: (id: number) => void;
  onPaste: (id: number, panelPinned: boolean) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  onCollapse: () => void;
  onExpand: () => void;
  onExitSnap: () => void;
  collapsed: boolean;
  edge: 'right' | 'bottom' | 'top';
}

export default function SnapPanel({
  items,
  onCopy,
  onPaste,
  onTogglePin,
  onDelete,
  onCollapse,
  onExpand,
  onExitSnap,
  collapsed,
  edge,
}: SnapPanelProps) {
  const isHorizontal = edge === 'bottom' || edge === 'top';
  const [searchQuery, setSearchQuery] = useState('');
  const [activeFilter, setActiveFilter] = useState('all');
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [snapPinned, setSnapPinned] = useState(false);
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const [showMore, setShowMore] = useState(false);
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const horizontalListRef = useRef<HTMLDivElement>(null);

  const filteredItems = useMemo(() => {
    let result = items;
    if (activeFilter !== 'all') {
      result = result.filter(i => {
        if (activeFilter === 'text') return i.content_type === 'text' || i.content_type === 'other';
        return i.content_type === activeFilter;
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
    onCollapse();
  }, [snapPinned, onCollapse]);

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

  // Map filteredItems index → Virtuoso allItems index (skipping section headers)
  const itemToVirtuosoIndex = useMemo(() => {
    const map: number[] = [];
    let vi = 0;
    for (const item of allItems) {
      if (typeof item === 'string') { vi++; continue; }
      map.push(vi);
      vi++;
    }
    return map;
  }, [allItems]);

  const focusedItemId = useMemo(() => {
    if (focusedIndex < 0 || focusedIndex >= filteredItems.length) return null;
    return filteredItems[focusedIndex].id;
  }, [filteredItems, focusedIndex]);

  // Keyboard navigation
  useEffect(() => {
    if (collapsed) return;
    const prevKey = isHorizontal ? 'ArrowLeft' : 'ArrowUp';
    const nextKey = isHorizontal ? 'ArrowRight' : 'ArrowDown';

    const handleKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement).tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA') return;

      switch (e.key) {
        case nextKey: {
          e.preventDefault();
          const next = Math.min(focusedIndex + 1, filteredItems.length - 1);
          if (next !== focusedIndex) {
            setFocusedIndex(next);
            setSelectedId(filteredItems[next].id);
            if (isHorizontal) {
              document.querySelector<HTMLElement>(`[data-snap-card-id="${filteredItems[next].id}"]`)?.scrollIntoView({ inline: 'center', behavior: 'auto', block: 'nearest' });
            } else {
              const vi = itemToVirtuosoIndex[next];
              if (vi !== undefined) virtuosoRef.current?.scrollIntoView({ index: vi, align: 'center', behavior: 'auto' });
            }
          }
          break;
        }
        case prevKey: {
          e.preventDefault();
          const prev = Math.max(focusedIndex - 1, 0);
          if (prev !== focusedIndex) {
            setFocusedIndex(prev);
            setSelectedId(filteredItems[prev].id);
            if (isHorizontal) {
              document.querySelector<HTMLElement>(`[data-snap-card-id="${filteredItems[prev].id}"]`)?.scrollIntoView({ inline: 'center', behavior: 'auto', block: 'nearest' });
            } else {
              const vi = itemToVirtuosoIndex[prev];
              if (vi !== undefined) virtuosoRef.current?.scrollIntoView({ index: vi, align: 'center', behavior: 'auto' });
            }
          }
          break;
        }
        case 'Enter': {
          e.preventDefault();
          if (focusedIndex >= 0 && focusedIndex < filteredItems.length) {
            onPaste(filteredItems[focusedIndex].id, snapPinned);
          }
          break;
        }
        case 'Delete': {
          e.preventDefault();
          if (focusedIndex >= 0 && focusedIndex < filteredItems.length) {
            onDelete(filteredItems[focusedIndex].id);
            const nextIdx = Math.min(focusedIndex, filteredItems.length - 2);
            setFocusedIndex(nextIdx >= 0 ? nextIdx : -1);
          }
          break;
        }
        case 'Escape': {
          e.preventDefault();
          if (snapPinned) {
            onExitSnap();
          } else {
            onCollapse();
          }
          break;
        }
        case '/': {
          if (!e.ctrlKey && !e.altKey && !e.shiftKey) {
            e.preventDefault();
            const input = document.querySelector<HTMLInputElement>('.snap-search-input');
            input?.focus();
          }
          break;
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [collapsed, focusedIndex, filteredItems, itemToVirtuosoIndex, snapPinned, onPaste, onDelete, onCollapse, onExitSnap, isHorizontal]);

  // Reset focus when filter/search changes
  useEffect(() => { setFocusedIndex(-1); }, [activeFilter, searchQuery]);

  // Horizontal mode: translate vertical wheel to horizontal scroll
  useEffect(() => {
    if (!isHorizontal) return;
    const el = horizontalListRef.current;
    if (!el) return;
    const handler = (e: WheelEvent) => {
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        el.scrollLeft += e.deltaY;
        e.preventDefault();
      }
    };
    el.addEventListener('wheel', handler, { passive: false });
    return () => el.removeEventListener('wheel', handler);
  }, [isHorizontal]);

  const handleRootMouseEnter = useCallback(() => {
    if (collapsed) {
      onExpand();
    }
  }, [collapsed, onExpand]);

  // ── Render: Filter chips (shared between vertical and horizontal) ──
  const renderFilters = (compact = false) => (
    <>
      {(compact ? ALL_FILTERS : PRIMARY_FILTERS).map(f => (
        <button
          key={f.id}
          className={`snap-filter-chip${activeFilter === f.id ? ' active' : ''}`}
          onClick={() => { setActiveFilter(f.id); setShowMore(false); }}
        >
          {f.label}
        </button>
      ))}
      {!compact && (
        <button
          className={`snap-filter-chip more${showMore ? ' active' : ''}`}
          onClick={() => setShowMore(v => !v)}
        >
          {showMore ? <ChevronsUp size={12} /> : <ChevronsDown size={12} />}
          更多
        </button>
      )}
    </>
  );

  // ── Horizontal layout (bottom/top) ──
  if (isHorizontal) {
    return (
      <div
        className={`snap-panel snap-panel-h${collapsed ? ' snap-collapsed' : ''}`}
        data-edge={edge}
        onMouseLeave={handleMouseLeave}
        onMouseEnter={handleRootMouseEnter}
      >
        {/* Compact toolbar */}
        <div className="snap-h-toolbar">
          <div className="snap-title-group">
            <div className="snap-title-dot" />
            <span className="snap-title">ClipNote</span>
            <span className="snap-title-count">{filteredItems.length}</span>
          </div>
          <div className="snap-h-search">
            <Search size={12} className="snap-h-search-icon" />
            <input
              className="snap-search-input snap-h-search-input"
              type="text"
              placeholder="搜索…"
              value={searchQuery}
              onChange={e => setSearchQuery(e.target.value)}
            />
          </div>
          <div className="snap-h-filters">
            {renderFilters(true)}
          </div>
          <div className="snap-controls">
            <button
              className={`snap-ctrl-btn${snapPinned ? ' active' : ''}`}
              onClick={() => setSnapPinned(p => !p)}
              title={snapPinned ? '取消固定' : '固定面板'}
            >
              <Pin size={14} fill={snapPinned ? 'currentColor' : 'none'} />
            </button>
            <button className="snap-ctrl-btn" onClick={onExitSnap} title="退出贴靠模式">
              <X size={14} />
            </button>
          </div>
        </div>

        {/* Horizontal card list */}
        <div className="snap-h-list-wrap">
          {filteredItems.length === 0 ? (
            <div className="snap-empty">
              <div className="snap-empty-icon"><Inbox size={32} strokeWidth={1.2} /></div>
              <div className="snap-empty-text">没有匹配的记录</div>
            </div>
          ) : (
            <div className="snap-h-list" ref={horizontalListRef}>
              {filteredItems.map(item => (
                <SnapClipCard
                  key={item.id}
                  item={item}
                  selected={selectedId === item.id}
                  focused={focusedItemId === item.id}
                  panelPinned={snapPinned}
                  onSelect={setSelectedId}
                  onCopy={onCopy}
                  onPaste={onPaste}
                  onTogglePin={onTogglePin}
                  onDelete={onDelete}
                  horizontal
                />
              ))}
            </div>
          )}
        </div>
      </div>
    );
  }

  // ── Vertical layout (right edge, original) ──
  return (
    <div
      className={`snap-panel${collapsed ? ' snap-collapsed' : ''}`}
      data-edge="right"
      onMouseLeave={handleMouseLeave}
      onMouseEnter={handleRootMouseEnter}
    >
      {/* Header */}
      <div className="snap-header">
        <div className="snap-title-group">
          <div className="snap-title-dot" />
          <span className="snap-title">ClipNote</span>
          <span className="snap-title-count">{filteredItems.length}</span>
        </div>
        <div className="snap-controls">
          <button
            className={`snap-ctrl-btn${snapPinned ? ' active' : ''}`}
            onClick={() => setSnapPinned(p => !p)}
            title={snapPinned ? '取消固定' : '固定面板'}
          >
            <Pin size={14} fill={snapPinned ? 'currentColor' : 'none'} />
          </button>
          <button className="snap-ctrl-btn" onClick={onExitSnap} title="退出贴靠模式">
            <X size={14} />
          </button>
        </div>
      </div>

      {/* Search */}
      <div className="snap-search">
        <Search className="snap-search-icon" size={14} />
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
        {renderFilters()}
      </div>
      {showMore && (
        <div className="snap-filters more-filters">
          {MORE_FILTERS.map(f => (
            <button
              key={f.id}
              className={`snap-filter-chip${activeFilter === f.id ? ' active' : ''}`}
              onClick={() => { setActiveFilter(f.id); }}
            >
              {f.label}
            </button>
          ))}
        </div>
      )}

      {/* Clip List */}
      <div className="snap-clip-list">
        {filteredItems.length === 0 ? (
          <div className="snap-empty">
            <div className="snap-empty-icon"><Inbox size={48} strokeWidth={1.2} /></div>
            <div className="snap-empty-text">没有匹配的记录</div>
          </div>
        ) : (
          <Virtuoso
            ref={virtuosoRef}
            data={allItems}
            itemContent={(_, item) => {
              if (item === 'section-pinned') {
                return <div className="snap-section-label">置顶 已固定</div>;
              }
              if (item === 'section-recent') {
                return <div className="snap-section-label">最近</div>;
              }
              return (
                <SnapClipCard
                  key={item.id}
                  item={item}
                  selected={selectedId === item.id}
                  focused={focusedItemId === item.id}
                  panelPinned={snapPinned}
                  onSelect={setSelectedId}
                  onCopy={onCopy}
                  onPaste={onPaste}
                  onTogglePin={onTogglePin}
                  onDelete={onDelete}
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

const SnapClipCard = memo(function SnapClipCard({
  item,
  selected,
  focused,
  panelPinned,
  onSelect,
  onCopy,
  onPaste,
  onTogglePin,
  onDelete,
  horizontal = false,
}: {
  item: ClipboardEntry;
  selected: boolean;
  focused: boolean;
  panelPinned: boolean;
  onSelect: (id: number) => void;
  onCopy: (id: number) => void;
  onPaste: (id: number, panelPinned: boolean) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  horizontal?: boolean;
}) {
  const imageSrc = useImageSrc(item.content_type === 'image' ? item.content : null);
  const isImage = item.content_type === 'image' && imageSrc;
  const isCode = item.content_type === 'code';
  const isUrl = item.content_type === 'url';
  const isRichText = item.content_type === 'rich_text';
  const isFile = item.content_type === 'file';
  const isColor = item.content_type === 'color';
  const isSensitive = item.is_sensitive || isSensitiveEntry(item.tags);
  const shouldMask = isSensitive;

  const [showRich, setShowRich] = useState(false);
  const [showUrlPreview, setShowUrlPreview] = useState(false);
  const [revealed, setRevealed] = useState(false);
  const [imgFailed, setImgFailed] = useState(false);

  const maskedText = formatSensitivePreview(item.preview || item.content, item.content_type);
  const realText = item.preview || item.content;
  const displayText = (shouldMask && !revealed) ? maskedText : realText;

  const handleOpen = useCallback(() => {
    if (isUrl) {
      api.openContent(item.content, 'url').catch(e => console.error('打开链接失败:', e));
    } else if (isFile) {
      const path = item.content.split('\n')[0].trim();
      api.openContent(path, 'file').catch(e => console.error('打开文件失败:', e));
    } else {
      api.openContent(item.content, item.content_type).catch(e => console.error('打开内容失败:', e));
    }
  }, [item.content, item.content_type, isUrl, isFile]);

  const urlTitle = (shouldMask && !revealed) ? maskedText : ((item.link_title && isUrl) ? item.link_title : realText);

  const renderContent = () => {
    if (isImage && !(shouldMask && !revealed) && !imgFailed) {
      return (
        <div className="snap-card-image">
          <img src={imageSrc} alt="" onError={() => setImgFailed(true)} />
        </div>
      );
    }

    if (isColor && !(shouldMask && !revealed)) {
      return (
        <div className="snap-card-color">
          <span className="snap-color-swatch" style={{ background: item.content }} />
          <span className="snap-color-value">{displayText}</span>
        </div>
      );
    }

    if (isRichText && !(shouldMask && !revealed)) {
      return (
        <div className="snap-card-content-toggle">
          {showRich && item.html_content ? (
            <div className="snap-card-rich" dangerouslySetInnerHTML={{ __html: sanitizeHtml(item.html_content) }} />
          ) : (
            <div className="snap-card-text">{displayText}</div>
          )}
          <button
            className="snap-toggle-btn"
            title={showRich ? '显示源码' : '渲染预览'}
            onClick={e => { e.stopPropagation(); setShowRich(r => !r); }}
          >
            {showRich ? <Code2 size={13} /> : <Eye size={13} />}
          </button>
        </div>
      );
    }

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
            <Link size={13} />
          </button>
        </div>
      );
    }

    return (
      <div className="snap-card-content-toggle">
        <div className={`snap-card-text${isCode ? ' code' : ''}`}>{displayText}</div>
        {shouldMask && (
          <button
            className="snap-toggle-btn"
            title={revealed ? '隐藏内容' : '显示内容'}
            onClick={e => { e.stopPropagation(); setRevealed(r => !r); }}
          >
            {revealed ? <EyeOff size={13} /> : <Eye size={13} />}
          </button>
        )}
      </div>
    );
  };

  return (
    <div
      role="button"
      tabIndex={0}
      data-snap-card-id={item.id}
      className={`snap-card${horizontal ? ' snap-card-h' : ''}${selected ? ' selected' : ''}${focused ? ' keyboard-focused' : ''}`}
      onClick={() => onSelect(item.id)}
      onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onPaste(item.id, panelPinned); } }}
      onDoubleClick={() => onPaste(item.id, panelPinned)}
    >
      <div className="snap-card-meta">
        <div className="snap-card-meta-left">
          <AppIcon app={item.source_app || '未知'} size={14} />
          <span className="snap-card-source">{(item.source_app || '未知').substring(0, 20)}</span>
        </div>
        <div className="snap-card-actions">
          <button className="snap-card-btn" title="打开" onClick={e => { e.stopPropagation(); handleOpen(); }}>
            <ExternalLink size={13} />
          </button>
          <button className="snap-card-btn" title="复制" onClick={e => { e.stopPropagation(); onCopy(item.id); }}>
            <ClipboardCopy size={13} />
          </button>
          <button className={`snap-card-btn${item.is_pinned ? ' pinned' : ''}`} title={item.is_pinned ? '取消固定' : '固定'}
            onClick={e => { e.stopPropagation(); onTogglePin(item.id, !item.is_pinned); }}>
            <Pin size={13} fill={item.is_pinned ? 'currentColor' : 'none'} />
          </button>
          <button className="snap-card-btn snap-card-btn-delete" title="删除" onClick={e => { e.stopPropagation(); onDelete(item.id); }}>
            <Trash2 size={13} />
          </button>
        </div>
      </div>

      {renderContent()}

      <div className="snap-card-footer">
        <span className="snap-card-type" data-type={item.content_type}>
          {TYPE_LABELS[item.content_type] || TYPE_LABELS.other}
        </span>
        <span className="snap-meta-dot" />
        <span>{formatTime(item.timestamp)}</span>
      </div>
    </div>
  );
});
