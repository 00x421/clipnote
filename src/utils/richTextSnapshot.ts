// SPDX-License-Identifier: GPL-3.0-or-later
import { repairHtml, sanitizeHtml } from './repairHtml';

const MAX_CACHE = 100;
const snapshotCache = new Map<string, string>();

export function generateSvgSnapshot(
  html: string,
  width = 280,
  height = 160,
): string {
  const key = `${html.length}:${html.charCodeAt(0)}:${html.charCodeAt(html.length - 1)}`;

  if (snapshotCache.has(key)) {
    return snapshotCache.get(key)!;
  }

  const clean = sanitizeHtml(repairHtml(html));

  // Build SVG with foreignObject embedding
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <foreignObject width="100%" height="100%">
    <div xmlns="http://www.w3.org/1999/xhtml" style="font-family:system-ui,-apple-system,sans-serif;font-size:12px;line-height:1.4;padding:6px;overflow:hidden;word-break:break-word;color:#222;background:#fff;">
      ${clean}
    </div>
  </foreignObject>
</svg>`;

  // Manage cache size
  if (snapshotCache.size >= MAX_CACHE) {
    const firstKey = snapshotCache.keys().next().value;
    if (firstKey !== undefined) {
      snapshotCache.delete(firstKey);
    }
  }
  snapshotCache.set(key, svg);

  return svg;
}

export function svgToDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
