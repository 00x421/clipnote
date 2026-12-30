// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, it, vi } from 'vitest';
import type { ClipboardEntry } from '../../../types';
import { createDetailLoader } from '../detailLoader';

const entry = (id: number) => ({ id } as ClipboardEntry);

it('shares a pending prefetch and consumes it only once', async () => {
  const fetch = vi.fn(async (id: number) => entry(id));
  const load = createDetailLoader(fetch);
  const pending = load(4, false);
  expect(load(4)).toBe(pending);
  expect(load(4)).toBe(pending);
  await pending;
  await load(4);
  expect(fetch).toHaveBeenCalledTimes(2);
});

it('retries after failure and bounds unused prefetches', async () => {
  const fetch = vi.fn(async (id: number) => entry(id)).mockRejectedValueOnce(new Error('failed'));
  const load = createDetailLoader(fetch);
  await expect(load(1, false)).rejects.toThrow('failed');
  for (let i = 1; i <= 11; i++) await load(i, false);
  await load(11);
  expect(fetch).toHaveBeenCalledTimes(12);
  await load(1);
  expect(fetch).toHaveBeenCalledTimes(13);
});
