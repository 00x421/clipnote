// SPDX-License-Identifier: GPL-3.0-or-later
export function getAppShort(app: string): string {
  return (app || '未知').substring(0, 10);
}

export function isImagePath(content: string): boolean {
  // Anchored to end-of-string. Multi-file content (`content_type === 'files'`)
  // is excluded at the call site via `content_type !== 'files'`, so this regex
  // only runs on single-path strings. Do NOT add the `m` flag — it would make
  // the regex match end-of-any-line and misclassify multi-line text/code
  // entries whose middle line happens to end in an image extension.
  return /\.(png|jpg|jpeg|bmp|webp|gif|svg|tiff?)$/i.test(content);
}

export function splitFilePaths(content: string): string[] {
  return content.split('\n').map(s => s.trim()).filter(Boolean);
}

export function basename(path: string): string {
  const norm = path.replace(/\\/g, '/');
  const idx = norm.lastIndexOf('/');
  return idx >= 0 ? norm.slice(idx + 1) : path;
}

export function getTypeLabel(type: string): string {
  switch (type) {
    case 'url': return '链接';
    case 'image': return '图片';
    case 'code': return '代码';
    case 'rich_text': return '富文本';
    case 'color': return '颜色';
    case 'email': return '邮箱';
    case 'phone': return '电话';
    case 'audio': return '音频';
    case 'video': return '视频';
    case 'file': return '文件';
    case 'files': return '多文件';
    default: return '文本';
  }
}

export function formatByteSize(bytes: number): string {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
  return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
}

const encoder = new TextEncoder();
export function byteSize(str: string): number {
  return encoder.encode(str).length;
}
