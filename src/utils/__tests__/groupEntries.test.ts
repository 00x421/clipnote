// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { groupEntries, getVirtuosoIndex } from '../groupEntries';
import type { ClipboardEntry } from '../../types';

// A fixed clock, deliberately mid-day.
//
// The "today" fixtures are derived by subtracting an hour from `now`, so with a
// live clock that timestamp lands on *yesterday* whenever the suite runs between
// 00:00 and 01:00 — the 置顶/今天/更早 expectation then fails for a reason that
// has nothing to do with the code under test.
const FIXED_NOW = new Date(2026, 5, 15, 14, 0, 0).getTime();
const HOUR = 3600000;
const DAY = 86400000;

beforeEach(() => {
  vi.useFakeTimers({ now: FIXED_NOW });
});

afterEach(() => {
  vi.useRealTimers();
});

const makeEntry = (id: number, overrides: Partial<ClipboardEntry> = {}): ClipboardEntry => ({
  id,
  content: `item-${id}`,
  content_type: 'text',
  source_app: 'test',
  preview: `item-${id}`,
  timestamp: FIXED_NOW,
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
    const today = makeEntry(2, { timestamp: FIXED_NOW - HOUR });
    const older = makeEntry(3, { timestamp: FIXED_NOW - DAY - HOUR });

    const result = groupEntries([older, today, pinned]);
    const labels = result.filter(r => r.type === 'header').map(r => (r as { type: 'header'; label: string }).label);
    expect(labels).toEqual(['置顶', '今天', '更早']);
  });

  it('treats midnight as the boundary, not 24 hours back', () => {
    // Right after local midnight: an entry from two hours ago belongs to 更早 even
    // though it is well inside the last 24 hours.
    vi.setSystemTime(new Date(2026, 5, 15, 0, 30, 0));
    const justAfterMidnight = makeEntry(1, { timestamp: new Date(2026, 5, 15, 0, 5, 0).getTime() });
    const lastNight = makeEntry(2, { timestamp: new Date(2026, 5, 14, 22, 20, 0).getTime() });

    const labels = groupEntries([lastNight, justAfterMidnight])
      .filter(r => r.type === 'header')
      .map(r => (r as { type: 'header'; label: string }).label);
    expect(labels).toEqual(['今天', '更早']);
  });

  it('omits sections with no items', () => {
    const result = groupEntries([makeEntry(1, { timestamp: FIXED_NOW })]);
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
    const today = makeEntry(2, { timestamp: FIXED_NOW });
    const result = getVirtuosoIndex([pinned, today], 1); // second actual item
    // Layout: [header:置顶, item:1, header:今天, item:2]
    expect(result).toBe(3);
  });

  it('returns 0 when item not found', () => {
    expect(getVirtuosoIndex([], 0)).toBe(0);
  });
});
