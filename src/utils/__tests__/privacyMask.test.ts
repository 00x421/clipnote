import { describe, it, expect } from 'vitest';
import {
  formatSensitivePreview,
  isSensitiveEntry,
  DEFAULT_MASK_OPTIONS,
  type MaskOptions,
} from '../privacyMask';

// maskMiddleChars is not exported, so we test it through formatSensitivePreview
// with contentType='text' which delegates to it directly.

describe('formatSensitivePreview', () => {
  const opt = DEFAULT_MASK_OPTIONS; // prefixVisible: 3, suffixVisible: 3

  it('masks short strings (≤4 chars) entirely', () => {
    expect(formatSensitivePreview('abc', 'text', opt)).toBe('...');
    expect(formatSensitivePreview('abcd', 'text', opt)).toBe('...');
  });

  it('preserves prefix and suffix for normal strings', () => {
    // "abcdefghij" → prefix 3 + "..." + suffix 3
    expect(formatSensitivePreview('abcdefghij', 'text', opt)).toBe('abc...hij');
  });

  it('scales down when prefix+suffix exceeds available chars', () => {
    // "abcde" (5 chars), MIN_MASKED_CHARS=4, available=1
    // prefixVisible=3, suffixVisible=3, totalRequested=6 > available=1
    // prefix = floor(1*3/6) = 0, suffix = min(3, 1-0) = 1
    expect(formatSensitivePreview('abcde', 'text', opt)).toBe('...e');
  });

  it('handles URL type — preserves protocol', () => {
    const result = formatSensitivePreview('https://example.com/path', 'url', opt);
    expect(result).toMatch(/^https:\/\//);
    expect(result).toContain('...');
  });

  it('handles email type — masks local part, keeps domain', () => {
    const result = formatSensitivePreview('user@example.com', 'text', opt);
    expect(result).toContain('@example.com');
    expect(result).toContain('...');
  });

  it('handles email with maskEmailDomain=true', () => {
    const optWithDomain: MaskOptions = { ...opt, maskEmailDomain: true };
    const result = formatSensitivePreview('user@example.com', 'text', optWithDomain);
    expect(result).toContain('...');
    expect(result).toContain('@');
  });

  it('returns empty string for empty content', () => {
    expect(formatSensitivePreview('', 'text', opt)).toBe('');
  });

  it('handles long content', () => {
    const long = 'a'.repeat(100);
    const result = formatSensitivePreview(long, 'text', opt);
    expect(result).toMatch(/^aaa\.\.\.aaa$/);
  });
});

describe('isSensitiveEntry', () => {
  it('detects English "sensitive" tag', () => {
    expect(isSensitiveEntry(['sensitive'])).toBe(true);
  });

  it('detects Chinese "密码" tag', () => {
    expect(isSensitiveEntry(['密码'])).toBe(true);
  });

  it('detects "password" tag', () => {
    expect(isSensitiveEntry(['password'])).toBe(true);
  });

  it('is case-insensitive', () => {
    expect(isSensitiveEntry(['SENSITIVE'])).toBe(true);
    expect(isSensitiveEntry(['Password'])).toBe(true);
  });

  it('returns false for non-sensitive tags', () => {
    expect(isSensitiveEntry(['code', 'url'])).toBe(false);
  });

  it('returns false for empty tags', () => {
    expect(isSensitiveEntry([])).toBe(false);
  });
});
