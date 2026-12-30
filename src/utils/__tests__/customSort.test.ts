// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, it, expect } from 'vitest';
import { applyCustomSort } from '../customSort';
import type { ClipboardEntry } from '../../types';

const makeEntry = (id: number): ClipboardEntry => ({
  id,
  content: `item-${id}`,
  content_type: 'text',
  source_app: 'test',
  preview: `item-${id}`,
  timestamp: Date.now(),
  content_hash: 0,
  is_pinned: false,
  is_sensitive: false,
  tags: [],
  use_count: 0,
});

describe('applyCustomSort', () => {
  it('returns original array when sortOrder is empty', () => {
    const items = [makeEntry(1), makeEntry(2), makeEntry(3)];
    const result = applyCustomSort(items, new Map());
    expect(result.map(e => e.id)).toEqual([1, 2, 3]);
  });

  it('sorts items by custom order', () => {
    const items = [makeEntry(1), makeEntry(2), makeEntry(3)];
    const order = new Map([[1, 2], [2, 0], [3, 1]]); // 2→3→1
    const result = applyCustomSort(items, order);
    expect(result.map(e => e.id)).toEqual([2, 3, 1]);
  });

  it('items not in sortOrder come after sorted ones, in original order', () => {
    const items = [makeEntry(1), makeEntry(2), makeEntry(3), makeEntry(4)];
    const order = new Map([[3, 0], [1, 1]]); // 3→1, then 2,4 stay
    const result = applyCustomSort(items, order);
    expect(result.map(e => e.id)).toEqual([3, 1, 2, 4]);
  });

  it('does not mutate original array', () => {
    const items = [makeEntry(1), makeEntry(2), makeEntry(3)];
    const order = new Map([[3, 0], [1, 1], [2, 2]]);
    const result = applyCustomSort(items, order);
    expect(items.map(e => e.id)).toEqual([1, 2, 3]); // original unchanged
    expect(result.map(e => e.id)).toEqual([3, 1, 2]);
  });

  it('handles single item', () => {
    const items = [makeEntry(1)];
    const order = new Map([[1, 0]]);
    const result = applyCustomSort(items, order);
    expect(result.map(e => e.id)).toEqual([1]);
  });
});
