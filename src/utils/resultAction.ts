// SPDX-License-Identifier: GPL-3.0-or-later
export const resultHint = '空格分词，双引号查短语 · ↑↓ 选择 · Enter 粘贴 · Ctrl+Enter 复制 · Shift+Enter 纯文本粘贴';

export function resultAction(e: Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>, contentType: string) {
  if (e.altKey || e.metaKey || (e.ctrlKey && e.shiftKey)) return;
  if (e.shiftKey && ['image', 'files', 'file'].includes(contentType)) return;
  return e.ctrlKey ? 'copy' : e.shiftKey ? 'plain' : 'paste';
}

export function focusSearch(input: HTMLInputElement | null) {
  input?.focus();
  input?.select();
}
