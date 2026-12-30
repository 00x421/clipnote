// SPDX-License-Identifier: GPL-3.0-or-later
export const TYPE_LABELS: Record<string, string> = {
  text: '文本',
  url: '链接',
  image: '图片',
  code: '代码',
  video: '视频',
  audio: '音频',
  color: '颜色',
  file: '文件',
  files: '多文件',
  email: '邮件',
  phone: '电话',
  rich_text: '富文本',
  other: '其他',
};

export const PRIMARY_FILTERS = [
  { id: 'all', label: '全部' },
  { id: 'text', label: '文本' },
  { id: 'url', label: '链接' },
  { id: 'image', label: '图片' },
];

export const MORE_FILTERS = [
  { id: 'code', label: '代码' },
  { id: 'file', label: '文件' },
  { id: 'files', label: '多文件' },
  { id: 'video', label: '视频' },
  { id: 'audio', label: '音频' },
  { id: 'color', label: '颜色' },
  { id: 'email', label: '邮件' },
  { id: 'phone', label: '电话' },
  { id: 'rich_text', label: '富文本' },
];

export const ALL_FILTERS = [...PRIMARY_FILTERS, ...MORE_FILTERS];
