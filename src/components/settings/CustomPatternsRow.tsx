// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useMemo, useCallback } from 'react';
import { ShieldCheck, Plus, X } from 'lucide-react';

export function CustomPatternsRow({ patterns, onUpdateSetting }: { patterns: string; onUpdateSetting: (key: string, value: string) => void }) {
  const [input, setInput] = useState('');
  const [error, setError] = useState('');

  const parsed: string[] = useMemo(() => {
    try { return JSON.parse(patterns || '[]'); } catch { return []; }
  }, [patterns]);

  const addPattern = useCallback(() => {
    const trimmed = input.trim();
    if (!trimmed) return;
    try { new RegExp(trimmed); } catch { setError('无效正则表达式'); return; }
    if (parsed.includes(trimmed)) { setError('规则已存在'); return; }
    if (parsed.length >= 20) { setError('最多 20 条规则'); return; }
    setError('');
    onUpdateSetting('custom_sensitive_patterns', JSON.stringify([...parsed, trimmed]));
    setInput('');
  }, [input, parsed, onUpdateSetting]);

  const removePattern = useCallback((idx: number) => {
    const next = parsed.filter((_, i) => i !== idx);
    onUpdateSetting('custom_sensitive_patterns', JSON.stringify(next));
  }, [parsed, onUpdateSetting]);

  return (
    <div className="setting-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 8 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <span className="setting-row-icon"><ShieldCheck size={14} /></span>
        <div>
          <div className="setting-label">自定义敏感规则</div>
          <div className="setting-sublabel">正则表达式匹配的内容会被标记为敏感</div>
        </div>
      </div>
      {parsed.length > 0 && (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, paddingLeft: 28 }}>
          {parsed.map((p, i) => (
            <span key={i} className="tag-chip" style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 11, padding: '2px 8px', borderRadius: 4, background: 'var(--surface-hover)', color: 'var(--text-2)' }}>
              <code style={{ fontSize: 11 }}>{p}</code>
              <button style={{ background: 'none', border: 'none', cursor: 'pointer', color: 'var(--text-3)', padding: 0, lineHeight: 1 }} onClick={() => removePattern(i)}><X size={10} /></button>
            </span>
          ))}
        </div>
      )}
      <div style={{ display: 'flex', gap: 6, paddingLeft: 28 }}>
        <input
          type="text"
          value={input}
          onChange={e => { setInput(e.target.value); setError(''); }}
          onKeyDown={e => { if (e.key === 'Enter') addPattern(); }}
          placeholder="输入正则表达式，如 \d{4}-\d{4}-\d{4}"
          className="win-input"
          style={{ flex: 1, fontSize: 12, padding: '4px 8px', borderRadius: 4 }}
        />
        <button className="win-btn" onClick={addPattern} disabled={!input.trim()}><Plus size={12} /></button>
      </div>
      {error && <div style={{ paddingLeft: 28, fontSize: 11, color: 'var(--error, #e55)' }}>{error}</div>}
    </div>
  );
}
