// SPDX-License-Identifier: GPL-3.0-or-later
import type { ClipboardEntry } from '../types';

export function applyCustomSort(
  items: ClipboardEntry[],
  sortOrder: Map<number, number>,
): ClipboardEntry[] {
  if (sortOrder.size === 0) return items;

  const sorted = [...items];
  sorted.sort((a, b) => {
    const posA = sortOrder.get(a.id);
    const posB = sortOrder.get(b.id);
    if (posA !== undefined && posB !== undefined) return posA - posB;
    if (posA !== undefined) return -1;
    if (posB !== undefined) return 1;
    return 0;
  });
  return sorted;
}
