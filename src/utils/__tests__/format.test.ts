// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, it, expect } from 'vitest';
import { formatTime, formatFullTime } from '../format';

describe('formatTime', () => {
  const now = Date.now();

  it('returns 刚刚 for <1 minute', () => {
    expect(formatTime(now)).toBe('刚刚');
    expect(formatTime(now - 30000)).toBe('刚刚');
  });

  it('returns N分钟前 for <1 hour', () => {
    expect(formatTime(now - 60000)).toBe('1分钟前');
    expect(formatTime(now - 5 * 60000)).toBe('5分钟前');
    expect(formatTime(now - 59 * 60000)).toBe('59分钟前');
  });

  it('returns N小时前 for <24 hours', () => {
    expect(formatTime(now - 3600000)).toBe('1小时前');
    expect(formatTime(now - 5 * 3600000)).toBe('5小时前');
    expect(formatTime(now - 23 * 3600000)).toBe('23小时前');
  });

  it('returns N天前 for <7 days', () => {
    expect(formatTime(now - 86400000)).toBe('1天前');
    expect(formatTime(now - 3 * 86400000)).toBe('3天前');
    expect(formatTime(now - 6 * 86400000)).toBe('6天前');
  });

  it('returns M/D for ≥7 days', () => {
    const d = new Date(now - 10 * 86400000);
    const result = formatTime(d.getTime());
    expect(result).toMatch(/^\d+\/\d+$/);
  });
});

describe('formatFullTime', () => {
  it('produces a zh-CN formatted date string', () => {
    const ts = new Date(2026, 0, 15, 10, 30).getTime(); // 2026-01-15 10:30
    const result = formatFullTime(ts);
    expect(result).toMatch(/^2026\/01\/15/);
    expect(result).toMatch(/10:30/);
  });
});
