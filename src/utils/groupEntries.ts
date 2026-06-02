import type { ClipboardEntry } from '../types';

export type SectionItem =
  | { type: 'header'; label: string }
  | { type: 'item'; data: ClipboardEntry };

export function groupEntries(items: ClipboardEntry[]): SectionItem[] {
  const result: SectionItem[] = [];
  const pinned = items.filter(i => i.is_pinned);
  const unpinned = items.filter(i => !i.is_pinned);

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

export function getVirtuosoIndex(items: ClipboardEntry[], itemIndex: number): number {
  const sections = groupEntries(items);
  let seen = 0;
  for (let vi = 0; vi < sections.length; vi++) {
    if (sections[vi].type === 'item') {
      if (seen === itemIndex) return vi;
      seen++;
    }
  }
  return 0;
}
