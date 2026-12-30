// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from 'react';
import { Mail, Phone } from 'lucide-react';
import type { ClipboardEntry } from '../../types';
import { formatSensitivePreview, type MaskOptions } from '../../utils/privacyMask';
import { useImageSource } from '../../hooks/useImageCache';
import CodeBlock from '../CodeBlock';
import UrlPreview from '../UrlPreview';
import RichTextPreview from '../RichTextPreview';
import { FileListExpanded } from './FileListExpanded';
import { isImagePath, splitFilePaths } from './helpers';

export function ExpandedContent({ entry, detail, masked, maskOptions, onImageLoad, formatted }: {
  entry: ClipboardEntry;
  detail: ClipboardEntry | null;
  masked: boolean;
  maskOptions?: MaskOptions;
  onImageLoad?: (w: number, h: number) => void;
  formatted?: boolean;
}) {
  const isImage = entry.content_type !== 'files'
    && (entry.content_type === 'image' || isImagePath(entry.content));
  const image = useImageSource(entry, isImage && !masked, true);
  const [imgFailed, setImgFailed] = useState(false);

  let content = detail?.content ?? entry.content;
  const htmlContent = detail?.html_content ?? entry.html_content;
  const linkTitle = detail?.link_title ?? entry.link_title;
  const faviconUrl = detail?.favicon_url ?? entry.favicon_url;

  if (formatted && entry.content_type === 'code') {
    try { content = JSON.stringify(JSON.parse(content), null, 2); } catch {}
  }

  const imgSrc = image?.src;

  const handleImgLoad = (e: React.SyntheticEvent<HTMLImageElement>) => {
    const img = e.currentTarget;
    onImageLoad?.(image?.width ?? img.naturalWidth, image?.height ?? img.naturalHeight);
  };

  if (masked) {
    return (
      <div className="expanded-sensitive">
        {formatSensitivePreview(entry.preview, entry.content_type, maskOptions)}
        <span className="expanded-sensitive-chars">({content.length})</span>
      </div>
    );
  }

  if (entry.content_type === 'files') {
    return <FileListExpanded paths={splitFilePaths(content)} />;
  }
  if (entry.content_type === 'url') {
    return <UrlPreview url={content} linkTitle={linkTitle} faviconUrl={faviconUrl} />;
  }
  if (isImage && !imgSrc) return <div className="expanded-image preview-loading" />;
  if (isImage && !imgFailed) {
    const richContent = detail?.rich_content ?? entry.rich_content;
    return (
      <div className="expanded-image">
        <img decoding="async" src={imgSrc} alt="" onLoad={handleImgLoad} onError={() => setImgFailed(true)} />
        {richContent && (
          <div className="expanded-ocr-text">
            <div className="ocr-label">识别文字</div>
            <div className="ocr-content">{richContent}</div>
          </div>
        )}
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
