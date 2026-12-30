// SPDX-License-Identifier: GPL-3.0-or-later
import { useMemo } from 'react';
import { generateSvgSnapshot, svgToDataUrl } from '../utils/richTextSnapshot';

interface RichTextThumbnailProps {
  html: string;
}

export default function RichTextThumbnail({ html }: RichTextThumbnailProps) {
  // The snapshot is rendered as an <img src="data:image/svg+xml,...">, so the
  // embedded foreignObject is decoded as an image and never becomes an active
  // document: scripts and event handlers cannot run. Do NOT switch this to an
  // inline SVG or dangerouslySetInnerHTML — that would turn untrusted clipboard
  // HTML into a live DOM subtree and reintroduce XSS.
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
        fontWeight: 400,
        color: 'var(--accent)',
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
