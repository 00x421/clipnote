// SPDX-License-Identifier: GPL-3.0-or-later
import { SearchExcerpt } from './SearchExcerpt';
import { useState } from 'react';
import type { ClipboardEntry } from '../../types';
import { formatSensitivePreview, type MaskOptions } from '../../utils/privacyMask';
import { useImageSource } from '../../hooks/useImageCache';

export function ClipPreview({ entry, masked, maskOptions }: { entry: ClipboardEntry; masked: boolean; maskOptions?: MaskOptions }) {
  const showExcerpt = !masked && !entry.is_sensitive && entry.searchPattern?.test(entry.preview);
  const imageSrc = useImageSource(entry, !showExcerpt && entry.content_type === 'image' && !masked)?.src;
  const isImage = entry.content_type === 'image' && imageSrc;
  const [imgFailed, setImgFailed] = useState(false);

  if (masked) {
    return <span className="clip-sensitive">{formatSensitivePreview(entry.preview, entry.content_type, maskOptions)}</span>;
  }
  if (showExcerpt) return <SearchExcerpt entry={entry} />;
  if (entry.content_type === 'image' && !imageSrc) return <div className="clip-preview-image preview-loading" />;
  if (isImage && !imgFailed) {
    return (
      <div className="clip-preview-image">
        <img decoding="async" src={imageSrc} alt="" loading="lazy" onError={() => setImgFailed(true)} />
        {entry.rich_content && <span className="ocr-badge">T</span>}
      </div>
    );
  }
  return <>{(entry.content_type === 'url' && entry.link_title) || entry.preview}</>;
}
