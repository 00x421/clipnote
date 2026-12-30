// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect } from 'react';
import * as api from '../../hooks/useApi';
import type { ClipboardEntry } from '../../types';

let cachedColors: Record<string, string> = {};
let cacheLoaded = false;
const subscribers = new Set<() => void>();

async function loadColors() {
  try {
    cachedColors = await api.getTagColors();
    cacheLoaded = true;
    subscribers.forEach(fn => fn());
  } catch (e) {
    console.error('load tag colors failed:', e);
  }
}

export function refreshTagColors() {
  loadColors();
}

function tagStyle(tag: string): React.CSSProperties | undefined {
  const color = cachedColors[tag];
  if (!color) return undefined;
  return { background: color, color: '#fff' };
}

interface TagRowProps {
  item: ClipboardEntry;
  adding: boolean;
  onClose: () => void;
  onUpdateTags?: (id: number, tags: string[]) => void;
}

export function TagRow({ item, adding, onClose, onUpdateTags }: TagRowProps) {
  const [, setTick] = useState(0);
  const [input, setInput] = useState('');

  useEffect(() => {
    if (!cacheLoaded) loadColors();
    const fn = () => setTick(t => t + 1);
    subscribers.add(fn);
    return () => { subscribers.delete(fn); };
  }, []);

  const finish = (save: boolean) => {
    const tag = input.trim();
    if (save && tag && !item.tags.includes(tag)) {
      onUpdateTags?.(item.id, [...item.tags, tag]);
    }
    setInput('');
    onClose();
  };

  const handleRemove = (tag: string) => {
    onUpdateTags?.(item.id, item.tags.filter(t => t !== tag));
  };

  const readOnly = !onUpdateTags;
  if (item.tags.length === 0 && readOnly) return null;

  return (
    <div className="tag-row" onClick={e => e.stopPropagation()} onKeyDown={e => e.stopPropagation()}>
      {item.tags.map(tag => (
        <span key={tag} className="inline-tag" style={tagStyle(tag)}>
          {tag}
          {onUpdateTags && <button className="inline-tag-x" aria-label={`移除标签 ${tag}`} onClick={() => handleRemove(tag)}>×</button>}
        </span>
      ))}
      {adding ? (
        <input
          className="inline-tag-input"
          value={input}
          onChange={e => setInput(e.target.value)}
          onKeyDown={e => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === 'Enter' || e.key === 'Escape') {
              e.preventDefault();
              finish(e.key === 'Enter');
            }
          }}
          onBlur={() => finish(true)}
          aria-label="标签名称"
          autoFocus
          placeholder="输入标签，回车添加"
        />
      ) : null}
    </div>
  );
}
