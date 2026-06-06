export function getAppShort(app: string): string {
  return (app || '未知').substring(0, 10);
}

export function isImagePath(content: string): boolean {
  return /\.(png|jpg|jpeg|bmp|webp|gif|svg|tiff?)$/i.test(content);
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
    case 'file': return '文件';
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
