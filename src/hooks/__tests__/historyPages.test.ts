// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useFilteredHistory } from '../useHistoryFetch';
import { getHistory } from '../useApi';
import type { ClipboardEntry } from '../../types';
import { summarizeHistory } from '../../components/Sidebar';

vi.mock('../useApi', () => ({ getHistory: vi.fn() }));
vi.mock('../../components/AppIcon', () => ({ default: () => null }));

let root: ReturnType<typeof createRoot>;
let view: ReturnType<typeof useFilteredHistory>;
const rows = Array.from({ length: 123 }, (_, i) => ({ id: i + 1 } as ClipboardEntry));
function Filter({ type, revision }: { type: string; revision: number }) {
  view = useFilteredHistory(type, '', !!type, revision);
  return null;
}
const render = (type: string, revision = 0) =>
  act(async () => root.render(createElement(Filter, { type, revision })));

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  root = createRoot(document.createElement('div'));
  vi.mocked(getHistory).mockImplementation(async (limit = 51, offset = 0) => rows.slice(offset, offset + limit));
});
afterEach(() => {
  act(() => root.unmount());
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});

it('counts the full library and combines rich text with plain text', () => {
  const counts = summarizeHistory([
    ['text', 'A', 101, 2], ['rich_text', 'B', 90, 3], ['image', 'A', 57, 1],
  ]);
  expect(counts.total).toBe(248);
  expect(counts.pinned).toBe(6);
  expect(counts.byType.text).toBe(191);
  expect(counts.apps[0]).toEqual({ app: 'A', count: 158 });
});

it('pages filtered history past 50 and keeps the next unseen record after deletion', async () => {
  await render('text');
  expect(view.rows).toHaveLength(50);
  await act(() => view.loadMore());
  expect(view.rows).toHaveLength(100);
  const remaining = rows.slice(1);
  vi.mocked(getHistory).mockImplementation(async (limit = 51, offset = 0) => remaining.slice(offset, offset + limit));
  await render('text', 1);
  await act(() => view.loadMore());
  expect(view.rows).toEqual(remaining);
  await act(() => view.loadMore());
  expect(getHistory).toHaveBeenCalledTimes(4);
});

it('ignores late pages from the previous category and leaves All independent', async () => {
  let resolve!: (items: ClipboardEntry[]) => void;
  vi.mocked(getHistory).mockReturnValueOnce(new Promise(done => { resolve = done; }));
  await render('image');
  await render('pinned');
  expect(getHistory).toHaveBeenLastCalledWith(51, 0, undefined, undefined, true);
  await act(async () => resolve([]));
  expect(view.rows).toHaveLength(50);
  await render('');
  expect(view.rows).toHaveLength(0);
  expect(getHistory).toHaveBeenCalledTimes(2);
});
