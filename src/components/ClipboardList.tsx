import { useState, useMemo, useEffect, useCallback, useRef, type RefObject, memo } from 'react';
import { Virtuoso, type VirtuosoHandle } from 'react-virtuoso';
import { Pin, Eye, EyeOff, ClipboardCopy, Trash2, ExternalLink, Inbox, Mail, Phone, ChevronDown, Braces, FileText, Camera, Check, Clipboard } from 'lucide-react';
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry, formatSensitivePreview, type MaskOptions } from '../utils/privacyMask';
import { useImageSrc } from '../hooks/useImageCache';
import { formatTime, formatFullTime } from '../utils/format';
import * as api from '../hooks/useApi';
import AppIcon from './AppIcon';
import CodeBlock, { detectLanguage } from './CodeBlock';
import { copyContentAsImage } from '../utils/copyAsImage';
import { groupEntries } from '../utils/groupEntries';
import UrlPreview from './UrlPreview';
import RichTextPreview from './RichTextPreview';

interface ClipboardListProps {
  items: ClipboardEntry[];
  selectedIds: Set<number>;
  focusedIndex?: number;
  virtuosoRef?: RefObject<VirtuosoHandle | null>;
  onSelect: (id: number, e?: React.MouseEvent) => void;
  onContextMenu?: (e: React.MouseEvent, id: number) => void;
  onUpdateTags?: (id: number, tags: string[]) => void;
  onCopy?: (id: number) => void;
  onTogglePin?: (id: number, pinned: boolean) => void;
  onDelete?: (id: number) => void;
  onOpen?: (id: number) => void;
  onDoubleClick?: (id: number) => void;
  endReached?: () => void;
  maskOptions?: MaskOptions;
}


function getAppShort(app: string): string {
  return (app || '未知').substring(0, 10);
}

function isImagePath(content: string): boolean {
  return /\.(png|jpg|jpeg|bmp|webp|gif|svg|tiff?)$/i.test(content);
}

function getTypeLabel(type: string): string {
  switch (type) {
    case 'url': return '链接';
    case 'image': return '图片';
    case 'code': return '代码';
    case 'rich_text': return '富文本';
    case 'color': return '颜色';
    case 'email': return '邮箱';
    case 'phone': return '电话';
    case 'file': return '文件';
    default: return '文本';
  }
}

function formatByteSize(bytes: number): string {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
  return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
}

function ClipPreview({ entry, masked, maskOptions }: { entry: ClipboardEntry; masked: boolean; maskOptions?: MaskOptions }) {
  const imageSrc = useImageSrc(entry.content_type === 'image' ? entry.content : null);
  const isImage = entry.content_type === 'image' && imageSrc;
  const [imgFailed, setImgFailed] = useState(false);

  if (masked && isImage && !imgFailed) {
    return (
      <div className="clip-preview-image" style={{ filter: 'blur(6px)' }}>
        <img src={imageSrc} alt="" loading="lazy" onError={() => setImgFailed(true)} />
      </div>
    );
  }
  if (masked) {
    return <span className="clip-sensitive">{formatSensitivePreview(entry.preview, entry.content_type, maskOptions)}</span>;
  }
  if (isImage && !imgFailed) {
    return (
      <div className="clip-preview-image">
        <img src={imageSrc} alt="" loading="lazy" onError={() => setImgFailed(true)} />
      </div>
    );
  }
  return <>{(entry.content_type === 'url' && entry.link_title) || entry.preview}</>;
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

function ExpandedContent({ entry, detail, masked, maskOptions, onImageLoad, formatted }: {
  entry: ClipboardEntry;
  detail: ClipboardEntry | null;
  masked: boolean;
  maskOptions?: MaskOptions;
  onImageLoad?: (w: number, h: number) => void;
  formatted?: boolean;
}) {
  const isImage = entry.content_type === 'image' || isImagePath(entry.content);
  const imageSrc = useImageSrc(isImage && !entry.content.startsWith('data:') ? entry.content : null);
  const [imgFailed, setImgFailed] = useState(false);

  let content = detail?.content ?? entry.content;
  const htmlContent = detail?.html_content ?? entry.html_content;
  const linkTitle = detail?.link_title ?? entry.link_title;
  const faviconUrl = detail?.favicon_url ?? entry.favicon_url;

  if (formatted && entry.content_type === 'code') {
    try { content = JSON.stringify(JSON.parse(content), null, 2); } catch {}
  }

  const imgSrc = entry.content.startsWith('data:') ? entry.content : (imageSrc || entry.content);

  const handleImgLoad = (e: React.SyntheticEvent<HTMLImageElement>) => {
    const img = e.currentTarget;
    onImageLoad?.(img.naturalWidth, img.naturalHeight);
  };

  if (masked) {
    if (isImage && !imgFailed) {
      return (
        <div className="expanded-image" style={{ filter: 'blur(8px)' }}>
          <img src={imgSrc} alt="" onLoad={handleImgLoad} onError={() => setImgFailed(true)} />
        </div>
      );
    }
    return (
      <div className="expanded-sensitive">
        {formatSensitivePreview(entry.preview, entry.content_type, maskOptions)}
        <span className="expanded-sensitive-chars">({content.length})</span>
      </div>
    );
  }

  if (entry.content_type === 'url') {
    return <UrlPreview url={content} linkTitle={linkTitle} faviconUrl={faviconUrl} />;
  }
  if (isImage && !imgFailed) {
    return (
      <div className="expanded-image">
        <img src={imgSrc} alt="" onLoad={handleImgLoad} onError={() => setImgFailed(true)} />
      </div>
    );
  }
  if (entry.content_type === 'color') {
    return (
      <div style={{ textAlign: 'center' }}>
        <div style={{ width: '100%', height: 60, borderRadius: 'var(--radius)', background: content, border: '1px solid var(--border)', marginBottom: 8 }} />
        <div className="prev-box" style={{ textAlign: 'center', fontFamily: 'var(--font-mono)', fontSize: 13 }}>{content}</div>
      </div>
    );
  }
  if (entry.content_type === 'email') {
    return (
      <div className="prev-box" style={{ textAlign: 'center' }}>
        <a href={`mailto:${content}`} style={{ fontSize: 16, color: 'var(--accent)', display: 'inline-flex', alignItems: 'center', gap: 8 }}>
          <Mail size={16} /> {content}
        </a>
      </div>
    );
  }
  if (entry.content_type === 'phone') {
    return (
      <div className="prev-box" style={{ textAlign: 'center' }}>
        <a href={`tel:${content}`} style={{ fontSize: 16, color: 'var(--accent)', display: 'inline-flex', alignItems: 'center', gap: 8 }}>
          <Phone size={16} /> {content}
        </a>
      </div>
    );
  }
  if (entry.content_type === 'code') {
    return <CodeBlock content={content} />;
  }
  if (entry.content_type === 'rich_text' && htmlContent) {
    return <RichTextPreview html={htmlContent} />;
  }
  return <div className="prev-box">{content}</div>;
}

function isJsonContent(content: string): boolean {
  try { JSON.parse(content); return true; } catch { return false; }
}

function QuickActions({ entry, content, formatted, onToggleFormat, onCopyAsText, onCopyPath }: {
  entry: ClipboardEntry;
  content: string;
  formatted: boolean;
  onToggleFormat: () => void;
  onCopyAsText: () => void;
  onCopyPath?: () => void;
}) {
  const [captured, setCaptured] = useState(false);
  const [pathCopied, setPathCopied] = useState(false);
  const actions: { icon: React.ReactNode; label: string; onClick: () => void }[] = [];

  if (entry.content_type === 'code' && isJsonContent(content)) {
    actions.push({
      icon: <Braces size={11} />,
      label: formatted ? 'Raw' : 'Format',
      onClick: onToggleFormat,
    });
  }

  if (entry.content_type === 'rich_text') {
    actions.push({
      icon: <FileText size={11} />,
      label: 'Copy as Text',
      onClick: onCopyAsText,
    });
  }

  if (onCopyPath) {
    actions.push({
      icon: pathCopied ? <Check size={11} /> : <Clipboard size={11} />,
      label: pathCopied ? 'Copied' : 'Copy Path',
      onClick: () => {
        onCopyPath();
        setPathCopied(true);
        setTimeout(() => setPathCopied(false), 1500);
      },
    });
  }

  const canCopyAsImage = !['url', 'image', 'color', 'email', 'phone', 'rich_text'].includes(entry.content_type);
  if (canCopyAsImage) {
    actions.push({
      icon: captured ? <Check size={11} /> : <Camera size={11} />,
      label: 'Copy as Image',
      onClick: async () => {
        let imgContent = content;
        if (formatted && entry.content_type === 'code') {
          try { imgContent = JSON.stringify(JSON.parse(content), null, 2); } catch {}
        }
        const ok = await copyContentAsImage(imgContent, entry.content_type);
        if (ok) {
          setCaptured(true);
          setTimeout(() => setCaptured(false), 1500);
        }
      },
    });
  }

  if (actions.length === 0) return null;

  return (
    <div className="expanded-actions" onClick={e => e.stopPropagation()}>
      {actions.map(a => (
        <button key={a.label} className="expanded-action-btn" onClick={a.onClick}>
          {a.icon} {a.label}
        </button>
      ))}
    </div>
  );
}

interface ClipItemProps {
  entry: ClipboardEntry;
  isExpanded: boolean;
  isSelected: boolean;
  isFocused: boolean;
  isMasked: boolean;
  isRevealed: boolean;
  showActions: boolean;
  expandedDetail: ClipboardEntry | null;
  formatted: boolean;
  imageDims: { w: number; h: number } | null;
  maskOptions?: MaskOptions;
  onSelect: (id: number, e?: React.MouseEvent) => void;
  onContextMenu?: (e: React.MouseEvent, id: number) => void;
  onUpdateTags?: (id: number, tags: string[]) => void;
  onCopy?: (id: number) => void;
  onTogglePin?: (id: number, pinned: boolean) => void;
  onDelete?: (id: number) => void;
  onOpen?: (id: number) => void;
  onDoubleClick?: (id: number) => void;
  onToggleExpand: () => void;
  onToggleReveal: () => void;
  onImageLoad: (w: number, h: number) => void;
  onToggleFormat: () => void;
  onPrefetch: () => void;
}

const ClipItem = memo(function ClipItem({
  entry, isExpanded, isSelected, isFocused, isMasked, isRevealed, showActions,
  expandedDetail, formatted, imageDims, maskOptions,
  onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onDoubleClick,
  onToggleExpand, onToggleReveal, onImageLoad, onToggleFormat, onPrefetch,
}: ClipItemProps) {
  const [expandOpen, setExpandOpen] = useState(false);

  useEffect(() => {
    if (isExpanded) {
      const raf = requestAnimationFrame(() => setExpandOpen(true));
      return () => cancelAnimationFrame(raf);
    }
    setExpandOpen(false);
  }, [isExpanded]);

  const isImage = entry.content_type === 'image' || isImagePath(entry.content);
  const content = isExpanded ? (expandedDetail?.content ?? entry.content) : entry.content;
  const isTextLike = !isImage && entry.content_type !== 'url' && entry.content_type !== 'email' && entry.content_type !== 'phone';
  const createdAt = entry.created_at || 0;

  const handleDragStart = (e: React.DragEvent) => {
    const text = entry.content || entry.preview;
    e.dataTransfer.setData('text/plain', text);
    e.dataTransfer.effectAllowed = 'copy';
  };

  const handleCopyAsText = () => {
    const html = expandedDetail?.html_content ?? entry.html_content;
    if (html) {
      const div = document.createElement('div');
      div.innerHTML = html;
      navigator.clipboard.writeText(div.textContent || '');
    }
  };

  return (
    <div
      role="button"
      tabIndex={0}
      className={`clip-item ${isSelected ? 'selected' : ''} ${isFocused ? 'keyboard-focused' : ''} ${entry.is_pinned ? 'pinned' : ''} ${isExpanded ? 'expanded' : ''}`}
      draggable={!isExpanded}
      onDragStart={handleDragStart}
      onClick={(e) => onSelect(entry.id, e)}
      onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onSelect(entry.id); } }}
      onDoubleClick={() => onDoubleClick?.(entry.id)}
      onContextMenu={e => onContextMenu?.(e, entry.id)}
      onMouseEnter={onPrefetch}
    >
      <div className="clip-meta-bar">
        <div className="clip-meta-left">
          {entry.is_pinned && <Pin size={10} className="pin-indicator" />}
          <AppIcon app={entry.source_app} size={13} />
          <span className="clip-source">{getAppShort(entry.source_app)}</span>
          <span className="clip-dot">·</span>
          <span className="clip-time">{formatTime(entry.timestamp)}</span>
        </div>
        <div className="clip-acts">
          <button className={`icon-btn expand-btn${isExpanded ? ' active' : ''}`} title={isExpanded ? '收起' : '展开'} onClick={e => { e.stopPropagation(); onToggleExpand(); }}>
            <ChevronDown size={12} style={{ transform: isExpanded ? 'rotate(180deg)' : 'rotate(0deg)', transition: 'transform 0.15s ease' }} />
          </button>
          {isMasked && (
            <button className="icon-btn" title={isRevealed ? '隐藏' : '显示'} onClick={e => { e.stopPropagation(); onToggleReveal(); }}>
              {isRevealed ? <EyeOff size={12} /> : <Eye size={12} />}
            </button>
          )}
          {showActions && <>
            <button className="icon-btn" title="打开" onClick={e => { e.stopPropagation(); onOpen?.(entry.id); }}>
              <ExternalLink size={12} />
            </button>
            <button className="icon-btn" title="复制" onClick={e => { e.stopPropagation(); onCopy?.(entry.id); }}>
              <ClipboardCopy size={12} />
            </button>
            <button className={`icon-btn pin-btn ${entry.is_pinned ? 'active' : ''}`} title={entry.is_pinned ? '取消置顶' : '置顶'} onClick={e => { e.stopPropagation(); onTogglePin?.(entry.id, !entry.is_pinned); }}>
              <Pin size={12} />
            </button>
            <button className="icon-btn" title="删除" onClick={e => { e.stopPropagation(); onDelete?.(entry.id); }}>
              <Trash2 size={12} />
            </button>
          </>}
        </div>
      </div>

      {isExpanded ? (
        <div className={`expanded-section${expandOpen ? ' open' : ''}`}>
          <div className="expanded-inner">
            <div className="expanded-content" key={expandedDetail ? 'loaded' : 'loading'}>
              {expandedDetail ? (
                <ExpandedContent
                  entry={entry}
                  detail={expandedDetail}
                  masked={isMasked && !isRevealed}
                  maskOptions={maskOptions}
                  onImageLoad={onImageLoad}
                  formatted={formatted}
                />
              ) : (
                <div className="expanded-skeleton">
                  <div className="skeleton-line" style={{ width: '60%' }} />
                  <div className="skeleton-line" style={{ width: '80%' }} />
                  <div className="skeleton-line" style={{ width: '40%' }} />
                </div>
              )}
            </div>
            <div className="expanded-meta">
            <span className="expanded-type-pill">{getTypeLabel(entry.content_type)}</span>
            {entry.content_type === 'code' && (() => {
              const lang = detectLanguage(content);
              if (!lang) return null;
              return <>
                <span className="expanded-meta-dot">·</span>
                <span className="expanded-meta-item expanded-meta-lang">{lang}</span>
              </>;
            })()}
            {isImage && imageDims && <>
              <span className="expanded-meta-dot">·</span>
              <span className="expanded-meta-item">{imageDims.w} × {imageDims.h}</span>
            </>}
            {isTextLike && content.includes('\n') && <>
              <span className="expanded-meta-dot">·</span>
              <span className="expanded-meta-item">{content.split('\n').length} 行</span>
            </>}
            {isTextLike && <>
              <span className="expanded-meta-dot">·</span>
              <span className="expanded-meta-item">{formatByteSize(new Blob([content]).size)}</span>
            </>}
            <span className="expanded-meta-dot">·</span>
            <span className="expanded-meta-item">{formatFullTime(createdAt || entry.timestamp)}</span>
            <span className="expanded-meta-dot">·</span>
            <span className="expanded-meta-item">{entry.use_count} 次</span>
            <QuickActions
              entry={entry}
              content={content}
              formatted={formatted}
              onToggleFormat={onToggleFormat}
              onCopyAsText={handleCopyAsText}
              {...(isImage && content && !content.startsWith('data:') ? { onCopyPath: () => { navigator.clipboard.write([new ClipboardItem({ 'text/plain': new Blob([content], { type: 'text/plain' }) })]); } } : {})}
            />
          </div>
          </div>
        </div>
      ) : (
        <div className="clip-preview">
          <ClipPreview
            entry={entry}
            masked={isMasked && !isRevealed}
            maskOptions={maskOptions}
          />
        </div>
      )}
      <TagRow item={entry} onUpdateTags={onUpdateTags} />
    </div>
  );
});

export default function ClipboardList({ items, selectedIds, focusedIndex, virtuosoRef, onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onDoubleClick, endReached, maskOptions }: ClipboardListProps) {
  const [revealedIds, setRevealedIds] = useState<Set<number>>(new Set());
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [expandedDetail, setExpandedDetail] = useState<ClipboardEntry | null>(null);
  const [imageDims, setImageDims] = useState<{ w: number; h: number } | null>(null);
  const [formatted, setFormatted] = useState(false);

  const detailCache = useRef(new Map<number, ClipboardEntry>());

  const prefetchDetail = useCallback((id: number) => {
    if (detailCache.current.has(id)) return;
    api.getClipboardDetail(id).then(d => {
      if (detailCache.current.size > 10) {
        const firstKey = detailCache.current.keys().next().value;
        if (firstKey !== undefined) detailCache.current.delete(firstKey);
      }
      detailCache.current.set(id, d);
    }).catch(() => {});
  }, []);

  useEffect(() => {
    if (expandedId === null) { setExpandedDetail(null); setImageDims(null); setFormatted(false); return; }
    setExpandedDetail(null);
    setImageDims(null);
    setFormatted(false);
    const cached = detailCache.current.get(expandedId);
    if (cached) {
      setExpandedDetail(cached);
      detailCache.current.delete(expandedId);
      return;
    }
    let cancelled = false;
    api.getClipboardDetail(expandedId).then(d => {
      if (!cancelled) setExpandedDetail(d);
    }).catch(e => console.error('加载详情失败:', e));
    return () => { cancelled = true; };
  }, [expandedId]);

  useEffect(() => {
    if (expandedId !== null && !items.some(i => i.id === expandedId)) {
      setExpandedId(null);
    }
  }, [items, expandedId]);

  const toggleReveal = useCallback((id: number) => {
    setRevealedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  }, []);

  const listItems = useMemo(() => groupEntries(items), [items]);

  const focusedItemId = useMemo(() => {
    if (focusedIndex === undefined || focusedIndex < 0) return null;
    let pos = 0;
    for (const li of listItems) {
      if (li.type === 'item') {
        if (pos === focusedIndex) return li.data.id;
        pos++;
      }
    }
    return null;
  }, [listItems, focusedIndex]);

  if (items.length === 0) {
    return (
      <div className="empty-state">
        <Inbox size={36} strokeWidth={1.2} />
        <p>没有匹配的记录</p>
        <span className="empty-sub">试试其他筛选条件</span>
      </div>
    );
  }

  const showActions = selectedIds.size <= 1;

  return (
    <Virtuoso
      ref={virtuosoRef}
      data={listItems}
      endReached={endReached}
      itemContent={(_index, item) => {
        if (item.type === 'header') {
          return <div className="group-hd">{item.label}</div>;
        }
        const entry = item.data;
        const isSensitive = entry.is_sensitive || isSensitiveEntry(entry.tags);
        return (
          <ClipItem
            entry={entry}
            isExpanded={expandedId === entry.id}
            isSelected={selectedIds.has(entry.id)}
            isFocused={focusedItemId === entry.id}
            isMasked={isSensitive}
            isRevealed={revealedIds.has(entry.id)}
            showActions={showActions}
            expandedDetail={expandedId === entry.id ? expandedDetail : null}
            formatted={formatted}
            imageDims={imageDims}
            maskOptions={maskOptions}
            onSelect={onSelect}
            onContextMenu={onContextMenu}
            onUpdateTags={onUpdateTags}
            onCopy={onCopy}
            onTogglePin={onTogglePin}
            onDelete={onDelete}
            onOpen={onOpen}
            onDoubleClick={onDoubleClick}
            onToggleExpand={() => setExpandedId(prev => prev === entry.id ? null : entry.id)}
            onToggleReveal={() => toggleReveal(entry.id)}
            onImageLoad={(w, h) => setImageDims({ w, h })}
            onToggleFormat={() => setFormatted(f => !f)}
            onPrefetch={() => prefetchDetail(entry.id)}
          />
        );
      }}
    />
  );
}
