// SPDX-License-Identifier: GPL-3.0-or-later
import { draggableType, fileGesture } from '../../utils/nativeDrag';
import { SearchExcerpt } from '../clipboard/SearchExcerpt';
import { useState, useCallback, useMemo, memo } from 'react';
import { Pin, Code2, ExternalLink, Eye, EyeOff, ClipboardCopy, Trash2, Link, Maximize2, ChevronDown, ChevronUp } from 'lucide-react';
import type { ClipboardEntry } from '../../types';
import { useImageSource } from '../../hooks/useImageCache';
import AppIcon from '../AppIcon';
import UrlPreview from '../UrlPreview';
import { isSensitiveEntry, formatSensitivePreview } from '../../utils/privacyMask';
import { buildSandboxedSrcDoc } from '../../utils/repairHtml';
import * as api from '../../hooks/useApi';
import { formatTime } from '../../utils/format';
import { TYPE_LABELS } from './constants';

export const SnapClipCard = memo(function SnapClipCard({
  item,
  selected,
  focused,
  panelPinned,
  onSelect,
  onPreviewImage,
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
  onPreviewImage: (id: number) => void;
  onSelect: (id: number) => void;
  onCopy: (id: number) => void;
  onPaste: (id: number, panelPinned: boolean) => void;
  onTogglePin: (id: number, pinned: boolean) => void;
  onDelete: (id: number) => void;
  horizontal?: boolean;
}) {
  const isImage = item.content_type === 'image';
  const isCode = item.content_type === 'code';
  const isUrl = item.content_type === 'url';
  const isRichText = item.content_type === 'rich_text';
  const isFile = item.content_type === 'file';
  const isFiles = item.content_type === 'files';
  const isColor = item.content_type === 'color';
  const isSensitive = item.is_sensitive || isSensitiveEntry(item.tags);
  const shouldMask = isSensitive;

  const [showRich, setShowRich] = useState(false);
  const [showUrlPreview, setShowUrlPreview] = useState(false);
  const [revealed, setRevealed] = useState(false);
  const [imgExpanded, setImgExpanded] = useState(false);
  const [imgFailed, setImgFailed] = useState(false);

  const showExcerpt = !imgExpanded && !shouldMask && !showRich && !showUrlPreview
    && item.searchPattern?.test(item.preview);
  const imageSrc = useImageSource(item, isImage && !showExcerpt && (!shouldMask || revealed), imgExpanded)?.src;
  const maskedText = shouldMask && !revealed ? formatSensitivePreview(item.preview || item.content, item.content_type) : '';
  const realText = item.preview || item.content;
  const displayText = (shouldMask && !revealed) ? maskedText : realText;

  // Untrusted rich text MUST stay inside a sandboxed iframe (opaque origin) —
  // regex sanitization alone is bypassable (e.g. entity-encoded javascript:),
  // so never render it into the main document.
  const richSrcDoc = useMemo(
    () => (showRich && item.html_content ? buildSandboxedSrcDoc(item.html_content) : ''),
    [showRich, item.html_content]
  );

  const handleOpen = useCallback(() => {
    if (isUrl) {
      api.openContent(item.content, 'url').catch(e => console.error('打开链接失败:', e));
    } else if (isFiles) {
      api.openContent(item.content, 'files').catch(e => console.error('打开文件失败:', e));
    } else if (isFile) {
      const path = item.content.split('\n')[0].trim();
      api.openContent(path, 'file').catch(e => console.error('打开文件失败:', e));
    } else {
      api.openContent(item.content, item.content_type).catch(e => console.error('打开内容失败:', e));
    }
  }, [item.content, item.content_type, isUrl, isFile, isFiles]);

  const urlTitle = (shouldMask && !revealed) ? maskedText : ((item.link_title && isUrl) ? item.link_title : realText);

  const renderContent = () => {
    if (showExcerpt) {
      return <div className="snap-card-text"><SearchExcerpt entry={item} /></div>;
    }
    if (isImage && !(shouldMask && !revealed) && !imgFailed) {
      return (
        <div className={imgExpanded ? 'snap-card-image expanded' : 'snap-card-image'}>
          {imageSrc && <img loading="lazy" decoding="async" src={imageSrc} alt="" onError={() => setImgFailed(true)} />}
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
            <iframe
              className="snap-card-rich-frame"
              srcDoc={richSrcDoc}
              sandbox="allow-scripts"
              title="富文本预览"
            />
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
              <img loading="lazy" decoding="async" className="snap-url-favicon" src={item.favicon_url} alt=""
                onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />
            )}
            <div className="snap-url-info">
              <span className="snap-url-title" title={urlTitle}>{urlTitle}</span>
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
      data-preview-id={item.id}
      data-revealed={revealed}
      className={`snap-card${horizontal ? ' snap-card-h' : ''}${selected ? ' selected' : ''}${focused ? ' keyboard-focused' : ''}`}
      onClick={() => onSelect(item.id)}
      onFocus={e => { if (e.target === e.currentTarget) onSelect(item.id); }}
      onDoubleClick={e => { if (!(e.target as HTMLElement).closest('button')) onPaste(item.id, panelPinned); }}
    >
      <div className="snap-card-meta">
        <div className="snap-card-meta-left">
          {item.is_pinned && <Pin size={12} aria-label="置顶" className="snap-pin-marker" />}
          <AppIcon app={item.source_app || '未知'} size={14} />
          <span className="snap-card-source">{(item.source_app || '未知').substring(0, 20)}</span>
        </div>
        <div className="snap-card-actions">
          {isImage && !imgFailed && !(shouldMask && !revealed) && (
            <>
              <button className="snap-card-btn" aria-expanded={imgExpanded}
                title={imgExpanded ? '收起图片' : '展开图片'}
                onClick={e => { e.stopPropagation(); setImgExpanded(value => !value); }}>
                {imgExpanded ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
              </button>
              <button className="snap-card-btn" title="预览大图"
                onClick={e => { e.stopPropagation(); onPreviewImage(item.id); }}>
                <Maximize2 size={13} />
              </button>
            </>
          )}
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

      <div className="snap-card-body" onPointerDown={e => {
        if (draggableType(item.content_type) && (!shouldMask || revealed)) fileGesture(e, () => [item.id]);
      }}>
        {renderContent()}
      </div>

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
