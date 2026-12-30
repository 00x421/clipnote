// SPDX-License-Identifier: GPL-3.0-or-later
import { dragOut, draggableType, fileGesture } from '../../utils/nativeDrag';
import { resultAction } from '../../utils/resultAction';
import { useState, memo } from 'react';
import { Tag, Pin, Eye, EyeOff, ClipboardCopy, Trash2, ExternalLink, Maximize2, ChevronDown } from 'lucide-react';
import { startDrag } from '@crabnebula/tauri-plugin-drag';
import type { ClipboardEntry } from '../../types';
import type { MaskOptions } from '../../utils/privacyMask';
import * as api from '../../hooks/useApi';
import AppIcon from '../AppIcon';
import { detectLanguage } from '../CodeBlock';
import { ClipPreview } from './ClipPreview';
import { ExpandedContent } from './ExpandedContent';
import { QuickActions } from './QuickActions';
import { TagRow } from './TagRow';
import { getAppShort, isImagePath, getTypeLabel, formatByteSize, byteSize } from './helpers';
import { formatTime, formatFullTime } from '../../utils/format';

export interface ClipItemProps {
  entry: ClipboardEntry;
  dragIds?: (id: number) => number[];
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
  onPastePlain?: (id: number) => void;
  onDoubleClick?: (id: number) => void;
  // Row-scoped callbacks take the entry id so ClipboardList can pass stable
  // references — inline closures here would defeat React.memo on every render.
  onPreviewImage: (id: number) => void;
  onToggleExpand: (id: number) => void;
  onToggleReveal: (id: number) => void;
  onImageLoad: (w: number, h: number) => void;
  onToggleFormat: () => void;
  onPrefetch: (id: number) => void;
  onUpdateEntry?: (entry: ClipboardEntry) => void;
}

export const ClipItem = memo(function ClipItem({
  entry, dragIds, isExpanded, isSelected, isFocused, isMasked, isRevealed, showActions,
  expandedDetail, formatted, imageDims, maskOptions,
  onSelect, onContextMenu, onUpdateTags, onCopy, onTogglePin, onDelete, onOpen, onPastePlain, onDoubleClick,
  onPreviewImage, onToggleExpand, onToggleReveal, onImageLoad, onToggleFormat, onPrefetch, onUpdateEntry,
}: ClipItemProps) {
  const [editingId, setEditingId] = useState<number | null>(null);
  const addingTag = editingId === entry.id;

  const isImage = entry.content_type !== 'files'
    && (entry.content_type === 'image' || isImagePath(entry.content));
  const content = isExpanded ? (expandedDetail?.content ?? entry.content) : entry.content;
  const isTextLike = !isImage && entry.content_type !== 'url' && entry.content_type !== 'email' && entry.content_type !== 'phone' && entry.content_type !== 'files';
  const createdAt = entry.created_at || 0;

  const handleCopyAsText = () => {
    const html = expandedDetail?.html_content ?? entry.html_content;
    if (html) {
      const div = document.createElement('div');
      div.innerHTML = html;
      navigator.clipboard.writeText(div.textContent || '');
    }
  };

  const handleAnchorDragStart = async (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const entryData = expandedDetail ?? entry;
    const { content_type, content } = entryData;

    try {
      if (isMasked && !isRevealed) return;
      if (draggableType(content_type)) return dragOut(dragIds?.(entry.id) ?? [entry.id]);

      // Text-like types: write to temp file and drag
      const ext = content_type === 'code' ? 'txt' : content_type === 'rich_text' ? 'html' : 'txt';
      const path = await api.prepareDragFile(content, ext);
      await startDrag({ item: [path], icon: path });
    } catch (err) {
      console.warn('Native drag failed:', err);
    }
  };

  return (
    <div
      role="button"
      data-preview-id={entry.id}
      data-revealed={isRevealed}
      tabIndex={0}
      className={`clip-item ${isSelected ? 'selected' : ''} ${isFocused ? 'keyboard-focused' : ''} ${entry.is_pinned ? 'pinned' : ''} ${isExpanded ? 'expanded' : ''}`}
      onClick={(e) => onSelect(entry.id, e)}
      onKeyDown={e => {
        if (e.target !== e.currentTarget || e.nativeEvent.isComposing) return;
        if (e.key === 'Enter') {
          e.preventDefault();
          e.stopPropagation();
          if (e.repeat) return;
          const action = resultAction(e, entry.content_type);
          if (action === 'copy') onCopy?.(entry.id);
          if (action === 'plain') onPastePlain?.(entry.id);
          if (action === 'paste') onDoubleClick?.(entry.id);
        }
      }}
      onDoubleClick={e => { if (!(e.target as Element).closest('button, input, .tag-row')) onDoubleClick?.(entry.id); }}
      onContextMenu={e => onContextMenu?.(e, entry.id)}
      onMouseEnter={() => onPrefetch(entry.id)}
    >
      <div className="clip-meta-bar">
        <div className="clip-meta-left">
          {entry.is_pinned && <Pin size={12} className="pin-indicator" />}
          <span className="drag-anchor" draggable="true" onDragStart={handleAnchorDragStart} title="拖拽到其他应用">
            <AppIcon app={entry.source_app} size={13} />
            <span className="clip-source">{getAppShort(entry.source_app)}</span>
          </span>
          <span className="clip-dot">·</span>
          <span className="clip-time">{formatTime(entry.timestamp)}</span>
        </div>
        <div className="clip-acts" onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') e.stopPropagation(); }}>
          <button aria-expanded={isExpanded} className={`icon-btn expand-btn${isExpanded ? ' active' : ''}`}
            disabled={entry.content_type === 'image' && isMasked && !isRevealed}
            title={isExpanded ? '收起' : entry.content_type === 'image' ? '展开图片' : '展开'}
            onClick={e => { e.stopPropagation(); onToggleExpand(entry.id); }}>
            <ChevronDown size={12} style={{ transform: isExpanded ? 'rotate(180deg)' : 'rotate(0deg)', transition: 'transform 0.15s ease' }} />
          </button>
          {entry.content_type === 'image' && (!isMasked || isRevealed) && (
            <button className="icon-btn" title="预览大图" onClick={e => {
              e.stopPropagation();
              onPreviewImage(entry.id);
            }}>
              <Maximize2 size={12} />
            </button>
          )}
          {isMasked && (
            <button className="icon-btn" title={isRevealed ? '隐藏' : '显示'} onClick={e => { e.stopPropagation(); onToggleReveal(entry.id); }}>
              {isRevealed ? <EyeOff size={12} /> : <Eye size={12} />}
            </button>
          )}
          {onUpdateTags && (
            <button className="icon-btn" title="添加标签" onClick={e => { e.stopPropagation(); setEditingId(entry.id); }}>
              <Tag size={14} />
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
            <button className="icon-btn danger" title="删除" onClick={e => { e.stopPropagation(); onDelete?.(entry.id); }}>
              <Trash2 size={12} />
            </button>
          </>}
        </div>
      </div>

      {isExpanded ? (
        <div className="expanded-section">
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
              <span className="expanded-meta-item">{formatByteSize(byteSize(content))}</span>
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
              onUpdateEntry={onUpdateEntry}
              onPastePlain={onPastePlain ? () => onPastePlain(entry.id) : undefined}
              {...(isImage && content && !content.startsWith('data:') ? { onCopyPath: () => { navigator.clipboard.write([new ClipboardItem({ 'text/plain': new Blob([content], { type: 'text/plain' }) })]); } } : {})}
            />
          </div>
          </div>
        </div>
      ) : (
        <div className="clip-preview" onPointerDown={e => {
          if (draggableType(entry.content_type) && (!isMasked || isRevealed)) fileGesture(e, () => dragIds?.(entry.id) ?? [entry.id]);
        }}>
          <ClipPreview
            entry={entry}
            masked={isMasked && !isRevealed}
            maskOptions={maskOptions}
          />
        </div>
      )}
      {(entry.tags.length > 0 || addingTag) && (
        <TagRow key={entry.id} item={entry} adding={addingTag} onClose={() => setEditingId(null)} onUpdateTags={onUpdateTags} />
      )}
    </div>
  );
});
