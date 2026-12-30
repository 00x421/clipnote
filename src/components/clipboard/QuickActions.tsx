// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from 'react';
import { Braces, FileText, Camera, Check, Clipboard, Type, Copy, ClipboardPaste } from 'lucide-react';
import type { ClipboardEntry } from '../../types';
import * as api from '../../hooks/useApi';

function isJsonContent(content: string): boolean {
  try { JSON.parse(content); return true; } catch { return false; }
}

export function QuickActions({ entry, content, formatted, onToggleFormat, onCopyAsText, onPastePlain, onCopyPath, onUpdateEntry }: {
  entry: ClipboardEntry;
  content: string;
  formatted: boolean;
  onToggleFormat: () => void;
  onCopyAsText: () => void;
  onPastePlain?: () => void;
  onCopyPath?: () => void;
  onUpdateEntry?: (updated: ClipboardEntry) => void;
}) {
  const [captured, setCaptured] = useState(false);
  const [pathCopied, setPathCopied] = useState(false);
  const [ocrLoading, setOcrLoading] = useState(false);
  const [textCopied, setTextCopied] = useState(false);
  const actions: { icon: React.ReactNode; label: string; onClick: () => void }[] = [];

  if (entry.content_type === 'code' && isJsonContent(content)) {
    actions.push({
      icon: <Braces size={11} />,
      label: formatted ? '原文' : '格式化',
      onClick: onToggleFormat,
    });
  }

  if (entry.content_type === 'rich_text') {
    actions.push({
      icon: <FileText size={11} />,
      label: '复制纯文本',
      onClick: onCopyAsText,
    });
    if (onPastePlain) {
      actions.push({
        icon: <ClipboardPaste size={11} />,
        label: '粘贴纯文本',
        onClick: onPastePlain,
      });
    }
  }

  if (onCopyPath) {
    actions.push({
      icon: pathCopied ? <Check size={11} /> : <Clipboard size={11} />,
      label: pathCopied ? '已复制' : '复制路径',
      onClick: () => {
        onCopyPath();
        setPathCopied(true);
        setTimeout(() => setPathCopied(false), 1500);
      },
    });
  }

  const canCopyAsImage = !['url', 'image', 'color', 'email', 'phone', 'rich_text'].includes(entry.content_type);
  if (canCopyAsImage) {
    actions.push({
      icon: captured ? <Check size={11} /> : <Camera size={11} />,
      label: '复制为图片',
      onClick: async () => {
        let imgContent = content;
        if (formatted && entry.content_type === 'code') {
          try { imgContent = JSON.stringify(JSON.parse(content), null, 2); } catch {}
        }
        try {
          const { copyContentAsImage } = await import('../../utils/copyAsImage');
          if (!await copyContentAsImage(imgContent, entry.content_type)) throw new Error();

          setCaptured(true);
          setTimeout(() => setCaptured(false), 1500);
        } catch {
          window.dispatchEvent(new CustomEvent('app-error', { detail: '复制为图片失败，请重试' }));
        }
      },
    });
  }

  // OCR actions for image entries
  if (entry.content_type === 'image') {
    if (!entry.rich_content) {
      actions.push({
        icon: <Type size={11} />,
        label: ocrLoading ? '识别中...' : '识别文字',
        onClick: async () => {
          if (ocrLoading) return;
          setOcrLoading(true);
          try {
            const text = await api.ocrExtractText(entry.id);
            if (text && onUpdateEntry) {
              onUpdateEntry({ ...entry, rich_content: text });
            }
          } finally {
            setOcrLoading(false);
          }
        },
      });
    } else {
      actions.push({
        icon: textCopied ? <Check size={11} /> : <Copy size={11} />,
        label: textCopied ? '已复制' : '复制文字',
        onClick: async () => {
          await api.setClipboardContent(entry.rich_content!);
          setTextCopied(true);
          setTimeout(() => setTextCopied(false), 1500);
        },
      });
    }
  }

  if (actions.length === 0) return null;

  return (
    <div className="expanded-actions" onClick={e => e.stopPropagation()}>
      {actions.map(a => (
        <button key={a.label} className="expanded-action-btn" onClick={a.onClick}>
          {a.icon} {a.label}
        </button>
      ))}
    </div>
  );
}
