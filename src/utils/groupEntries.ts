// SPDX-License-Identifier: GPL-3.0-or-later
import type { ClipboardEntry } from '../types';
import { applyCustomSort } from './customSort';

export type SectionItem =
  | { type: 'header'; label: string }
  | { type: 'item'; data: ClipboardEntry };

export function groupEntries(items: ClipboardEntry[], customSortOrder?: Map<number, number>): SectionItem[] {
  const result: SectionItem[] = [];
  const pinned = items.filter(i => i.is_pinned);
  const unpinned = items.filter(i => !i.is_pinned);

  const hasCustomSort = customSortOrder && customSortOrder.size > 0;

  if (hasCustomSort) {
    const sortedPinned = applyCustomSort(pinned, customSortOrder!);
    const sortedUnpinned = applyCustomSort(unpinned, customSortOrder!);

    if (sortedPinned.length > 0) {
      result.push({ type: 'header', label: '置顶' });
      sortedPinned.forEach(i => result.push({ type: 'item', data: i }));
    }
    if (sortedUnpinned.length > 0) {
      result.push({ type: 'header', label: '其他' });
      sortedUnpinned.forEach(i => result.push({ type: 'item', data: i }));
    }
    return result;
  }

  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const today = unpinned.filter(i => i.timestamp >= todayStart);
  const older = unpinned.filter(i => i.timestamp < todayStart);

  if (pinned.length > 0) {
    result.push({ type: 'header', label: '置顶' });
    pinned.forEach(i => result.push({ type: 'item', data: i }));
  }
  if (today.length > 0) {
    result.push({ type: 'header', label: '今天' });
    today.forEach(i => result.push({ type: 'item', data: i }));
  }
  if (older.length > 0) {
    result.push({ type: 'header', label: '更早' });
    older.forEach(i => result.push({ type: 'item', data: i }));
  }
  return result;
}

export function getVirtuosoIndex(items: ClipboardEntry[], itemIndex: number, customSortOrder?: Map<number, number>): number {
  const sections = groupEntries(items, customSortOrder);
  let seen = 0;
  for (let vi = 0; vi < sections.length; vi++) {
    if (sections[vi].type === 'item') {
      if (seen === itemIndex) return vi;
      seen++;
    }
  }
  return 0;
}
