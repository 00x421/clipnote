// SPDX-License-Identifier: GPL-3.0-or-later
import type { ClipboardEntry } from '../types';
import { isSensitiveEntry } from './privacyMask';

export function confirmDelete(rows: ClipboardEntry[]) {
  const privateRows = rows.filter(row => row.is_sensitive || isSensitiveEntry(row.tags));
  const pinned = rows.filter(row => row.is_pinned);
  const warning = [
    pinned.length ? '包含 ' + pinned.length + ' 条置顶记录。' : '',
    privateRows.length ? privateRows.length + ' 条敏感记录将永久删除，无法恢复。' : '',
  ].join('');
  if (warning && !window.confirm('删除 ' + rows.length + ' 条记录？' + warning)) return false;
  return true;
}
