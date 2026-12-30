// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from 'vitest';
import { formatBytes } from '../formatBytes';

describe('formatBytes', () => {
  it('formats the sizes the storage panel shows', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1400)).toBe('1.4 KB');
    expect(formatBytes(140_000)).toBe('137 KB');
    expect(formatBytes(7_718_000)).toBe('7.4 MB');
    expect(formatBytes(19_300_000)).toBe('18.4 MB');
    expect(formatBytes(2_500_000_000)).toBe('2.33 GB');
  });

  it('clamps missing or negative input to zero', () => {
    expect(formatBytes(-5)).toBe('0 B');
    expect(formatBytes(Number.NaN)).toBe('0 B');
  });
});
