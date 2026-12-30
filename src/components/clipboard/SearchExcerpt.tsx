// SPDX-License-Identifier: GPL-3.0-or-later
import type { ClipboardEntry } from '../../types';

export function SearchExcerpt({ entry }: { entry: ClipboardEntry }) {
  if (!entry.searchPattern || entry.is_sensitive) return null;
  const parts = entry.preview.split(entry.searchPattern);
  if (parts.length === 1) return null;
  return <>{entry.content_type === 'image' && '图片文字 · '}{parts.map((part, i) =>
    i % 2 ? <mark className="search-hit" key={i}>{part}</mark> : part)}</>;
}
