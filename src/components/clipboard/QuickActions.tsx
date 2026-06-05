import { useState } from 'react';
import { Braces, FileText, Camera, Check, Clipboard } from 'lucide-react';
import type { ClipboardEntry } from '../../types';
import { copyContentAsImage } from '../../utils/copyAsImage';

function isJsonContent(content: string): boolean {
  try { JSON.parse(content); return true; } catch { return false; }
}

export function QuickActions({ entry, content, formatted, onToggleFormat, onCopyAsText, onCopyPath }: {
  entry: ClipboardEntry;
  content: string;
  formatted: boolean;
  onToggleFormat: () => void;
  onCopyAsText: () => void;
  onCopyPath?: () => void;
}) {
  const [captured, setCaptured] = useState(false);
  const [pathCopied, setPathCopied] = useState(false);
  const actions: { icon: React.ReactNode; label: string; onClick: () => void }[] = [];

  if (entry.content_type === 'code' && isJsonContent(content)) {
    actions.push({
      icon: <Braces size={11} />,
      label: formatted ? 'Raw' : 'Format',
      onClick: onToggleFormat,
    });
  }

  if (entry.content_type === 'rich_text') {
    actions.push({
      icon: <FileText size={11} />,
      label: 'Copy as Text',
      onClick: onCopyAsText,
    });
  }

  if (onCopyPath) {
    actions.push({
      icon: pathCopied ? <Check size={11} /> : <Clipboard size={11} />,
      label: pathCopied ? 'Copied' : 'Copy Path',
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
      label: 'Copy as Image',
      onClick: async () => {
        let imgContent = content;
        if (formatted && entry.content_type === 'code') {
          try { imgContent = JSON.stringify(JSON.parse(content), null, 2); } catch {}
        }
        const ok = await copyContentAsImage(imgContent, entry.content_type);
        if (ok) {
          setCaptured(true);
          setTimeout(() => setCaptured(false), 1500);
        }
      },
    });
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
