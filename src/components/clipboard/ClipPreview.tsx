import { useState } from 'react';
import type { ClipboardEntry } from '../../types';
import { formatSensitivePreview, type MaskOptions } from '../../utils/privacyMask';
import { useImageSrc } from '../../hooks/useImageCache';

export function ClipPreview({ entry, masked, maskOptions }: { entry: ClipboardEntry; masked: boolean; maskOptions?: MaskOptions }) {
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
        {entry.rich_content && <span className="ocr-badge">T</span>}
      </div>
    );
  }
  return <>{(entry.content_type === 'url' && entry.link_title) || entry.preview}</>;
}
