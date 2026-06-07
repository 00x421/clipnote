import { describe, it, expect } from 'vitest';
import { groupEntries, getVirtuosoIndex } from '../groupEntries';
import type { ClipboardEntry } from '../../types';

const now = Date.now();
const HOUR = 3600000;
const DAY = 86400000;

const makeEntry = (id: number, overrides: Partial<ClipboardEntry> = {}): ClipboardEntry => ({
  id,
  content: `item-${id}`,
  content_type: 'text',
  source_app: 'test',
  preview: `item-${id}`,
  timestamp: now,
  content_hash: 0,
  is_pinned: false,
  is_sensitive: false,
  tags: [],
  use_count: 0,
  ...overrides,
});

describe('groupEntries', () => {
  it('returns empty array for empty input', () => {
    expect(groupEntries([])).toEqual([]);
  });

  it('groups into 置顶/今天/更早 sections', () => {
    const pinned = makeEntry(1, { is_pinned: true });
    const today = makeEntry(2, { timestamp: now - HOUR });
    const older = makeEntry(3, { timestamp: now - DAY - HOUR });

    const result = groupEntries([older, today, pinned]);
    const labels = result.filter(r => r.type === 'header').map(r => (r as { type: 'header'; label: string }).label);
    expect(labels).toEqual(['置顶', '今天', '更早']);
  });

  it('omits sections with no items', () => {
    const result = groupEntries([makeEntry(1, { timestamp: now })]);
    const labels = result.filter(r => r.type === 'header').map(r => (r as { type: 'header'; label: string }).label);
    expect(labels).toEqual(['今天']);
  });

  it('uses custom sort order when provided (置顶/其他)', () => {
    const pinned = makeEntry(1, { is_pinned: true });
    const unpinned = makeEntry(2);
    const order = new Map([[1, 0]]);

    const result = groupEntries([unpinned, pinned], order);
    const labels = result.filter(r => r.type === 'header').map(r => (r as { type: 'header'; label: string }).label);
    expect(labels).toEqual(['置顶', '其他']);
  });

  it('places pinned items before unpinned', () => {
    const pinned = makeEntry(1, { is_pinned: true });
    const unpinned = makeEntry(2);
    const result = groupEntries([unpinned, pinned]);

    const firstItem = result.find(r => r.type === 'item') as { type: 'item'; data: ClipboardEntry };
    expect(firstItem.data.is_pinned).toBe(true);
  });
});

describe('getVirtuosoIndex', () => {
  it('returns correct index with headers', () => {
    const pinned = makeEntry(1, { is_pinned: true });
    const today = makeEntry(2, { timestamp: now });
    const result = getVirtuosoIndex([pinned, today], 1); // second actual item
    // Layout: [header:置顶, item:1, header:今天, item:2]
    expect(result).toBe(3);
  });

  it('returns 0 when item not found', () => {
    expect(getVirtuosoIndex([], 0)).toBe(0);
  });
});
