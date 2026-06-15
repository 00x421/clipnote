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

export function TagRow({ item, onUpdateTags }: { item: ClipboardEntry; onUpdateTags?: (id: number, tags: string[]) => void }) {
  const [, setTick] = useState(0);
  const [adding, setAdding] = useState(false);
  const [input, setInput] = useState('');

  useEffect(() => {
    if (!cacheLoaded) loadColors();
    const fn = () => setTick(t => t + 1);
    subscribers.add(fn);
    return () => { subscribers.delete(fn); };
  }, []);

  const handleAdd = () => {
    const tag = input.trim();
    if (!tag || item.tags.includes(tag)) return;
    onUpdateTags?.(item.id, [...item.tags, tag]);
    setInput('');
    setAdding(false);
  };

  const handleRemove = (tag: string) => {
    onUpdateTags?.(item.id, item.tags.filter(t => t !== tag));
  };

  const readOnly = !onUpdateTags;
  if (item.tags.length === 0 && readOnly) return null;

  return (
    <div className="tag-row" onClick={e => e.stopPropagation()}>
      {item.tags.map(tag => (
        <span key={tag} className="inline-tag" style={tagStyle(tag)}>
          {tag}
          {onUpdateTags && <span className="inline-tag-x" onClick={() => handleRemove(tag)}>×</span>}
        </span>
      ))}
      {adding ? (
        <input
          className="inline-tag-input"
          value={input}
          onChange={e => setInput(e.target.value)}
          onKeyDown={e => { if (e.key === 'Enter') handleAdd(); if (e.key === 'Escape') { setAdding(false); setInput(''); } }}
          onBlur={() => { if (input.trim()) handleAdd(); else setAdding(false); }}
          autoFocus
          placeholder="标签"
        />
      ) : onUpdateTags ? (
        <span className="inline-tag-add" onClick={() => setAdding(true)}>+ 标签</span>
      ) : null}
    </div>
  );
}
