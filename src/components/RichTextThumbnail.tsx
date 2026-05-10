import { useMemo } from 'react';
import { generateSvgSnapshot, svgToDataUrl } from '../utils/richTextSnapshot';

interface RichTextThumbnailProps {
  html: string;
}

export default function RichTextThumbnail({ html }: RichTextThumbnailProps) {
  const src = useMemo(() => {
    try {
      const svg = generateSvgSnapshot(html, 280, 60);
      return svgToDataUrl(svg);
    } catch {
      return null;
    }
  }, [html]);

  if (!src) {
    return (
      <span style={{
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        width: 28,
        height: 28,
        fontSize: 10,
        fontWeight: 700,
        color: 'var(--accent, #2f6fed)',
        background: 'var(--surface-hover)',
        borderRadius: 4,
      }}>
        RT
      </span>
    );
  }

  return (
    <img
      src={src}
      alt="Rich text preview"
      style={{
        width: 56,
        height: 28,
        objectFit: 'cover',
        borderRadius: 4,
        border: '1px solid var(--border)',
      }}
    />
  );
}
