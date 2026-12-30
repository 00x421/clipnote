// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, it, expect } from 'vitest';
import { getAppShort, isImagePath, getTypeLabel, formatByteSize, byteSize } from '../helpers';

describe('getAppShort', () => {
  it('returns first 10 chars of app name', () => {
    expect(getAppShort('Visual Studio Code')).toBe('Visual Stu');
  });

  it('returns full name if ≤10 chars', () => {
    expect(getAppShort('Chrome')).toBe('Chrome');
  });

  it('returns 未知 for empty string', () => {
    expect(getAppShort('')).toBe('未知');
  });
});

describe('isImagePath', () => {
  it('matches common image extensions', () => {
    expect(isImagePath('photo.png')).toBe(true);
    expect(isImagePath('photo.jpg')).toBe(true);
    expect(isImagePath('photo.JPEG')).toBe(true);
    expect(isImagePath('photo.webp')).toBe(true);
    expect(isImagePath('photo.svg')).toBe(true);
  });

  it('rejects non-image extensions', () => {
    expect(isImagePath('doc.pdf')).toBe(false);
    expect(isImagePath('script.js')).toBe(false);
  });

  it('rejects no extension', () => {
    expect(isImagePath('justtext')).toBe(false);
  });
});

describe('getTypeLabel', () => {
  it('maps known types to Chinese labels', () => {
    expect(getTypeLabel('url')).toBe('链接');
    expect(getTypeLabel('image')).toBe('图片');
    expect(getTypeLabel('code')).toBe('代码');
    expect(getTypeLabel('rich_text')).toBe('富文本');
    expect(getTypeLabel('color')).toBe('颜色');
    expect(getTypeLabel('file')).toBe('文件');
  });

  it('defaults to 文本 for unknown types', () => {
    expect(getTypeLabel('unknown')).toBe('文本');
    expect(getTypeLabel('text')).toBe('文本');
  });
});

describe('formatByteSize', () => {
  it('formats bytes', () => {
    expect(formatByteSize(0)).toBe('0 B');
    expect(formatByteSize(512)).toBe('512 B');
  });

  it('formats kilobytes', () => {
    expect(formatByteSize(1024)).toBe('1.0 KB');
    expect(formatByteSize(1536)).toBe('1.5 KB');
  });

  it('formats megabytes', () => {
    expect(formatByteSize(1048576)).toBe('1.0 MB');
    expect(formatByteSize(1572864)).toBe('1.5 MB');
  });
});

describe('byteSize', () => {
  it('counts ASCII bytes correctly', () => {
    expect(byteSize('hello')).toBe(5);
    expect(byteSize('')).toBe(0);
  });

  it('counts multi-byte characters', () => {
    // Chinese characters are 3 bytes each in UTF-8
    expect(byteSize('你好')).toBe(6);
  });

  it('counts emoji bytes', () => {
    // Most emoji are 4 bytes in UTF-8
    expect(byteSize('😀')).toBe(4);
  });

  it('handles mixed content', () => {
    // "hi你好" = 2 (ASCII) + 6 (Chinese) = 8
    expect(byteSize('hi你好')).toBe(8);
  });
});
