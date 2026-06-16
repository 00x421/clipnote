import { useEffect, useMemo, useRef, useState } from 'react';
import { Ban, Plus, X, Search } from 'lucide-react';
import * as api from '../../hooks/useApi';

interface Props {
  value: string;
  onUpdateSetting: (key: string, value: string) => void;
}

export function ExcludedAppsRow({ value, onUpdateSetting }: Props) {
  const [input, setInput] = useState('');
  const [open, setOpen] = useState(false);
  const [apps, setApps] = useState<api.InstalledApp[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  const excluded: string[] = useMemo(() => {
    try { return JSON.parse(value || '[]'); } catch { return []; }
  }, [value]);

  // Lazy-load installed apps when the picker is first opened.
  useEffect(() => {
    if (!open || loaded) return;
    setLoading(true);
    api.listInstalledApps()
      .then(list => { setApps(list); setLoaded(true); })
      .catch(() => { setApps([]); setLoaded(true); })
      .finally(() => setLoading(false));
  }, [open, loaded]);

  // Close on outside click.
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', onDown);
    return () => document.removeEventListener('mousedown', onDown);
  }, [open]);

  const filtered = useMemo(() => {
    const q = input.trim().toLowerCase();
    const excludedLower = new Set(excluded.map(s => s.toLowerCase()));
    const base = apps.filter(a => !excludedLower.has(a.exe_name.toLowerCase()));
    if (!q) return base.slice(0, 50);
    return base.filter(a => a.exe_name.toLowerCase().includes(q) || a.name.toLowerCase().includes(q)).slice(0, 50);
  }, [apps, input, excluded]);

  const addApp = (exe_name: string) => {
    if (excluded.includes(exe_name)) return;
    if (excluded.length >= 200) return;
    onUpdateSetting('excluded_apps', JSON.stringify([...excluded, exe_name]));
    setInput('');
  };

  const removeApp = (exe_name: string) => {
    onUpdateSetting('excluded_apps', JSON.stringify(excluded.filter(a => a !== exe_name)));
  };

  const addManual = () => {
    const trimmed = input.trim();
    if (!trimmed) return;
    addApp(trimmed);
  };

  return (
    <div className="setting-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 8 }} ref={wrapRef}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <span className="setting-row-icon"><Ban size={14} /></span>
        <div>
          <div className="setting-label">排除应用</div>
          <div className="setting-sublabel">这些应用复制的内容不会被记录（如密码管理器、银行 App）</div>
        </div>
      </div>
      {excluded.length > 0 && (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, paddingLeft: 28 }}>
          {excluded.map(name => (
            <span key={name} className="tag-chip" style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 11, padding: '2px 8px', borderRadius: 4, background: 'var(--surface-hover)', color: 'var(--text-2)' }}>
              <code style={{ fontSize: 11 }}>{name}</code>
              <button style={{ background: 'none', border: 'none', cursor: 'pointer', color: 'var(--text-3)', padding: 0, lineHeight: 1 }} onClick={() => removeApp(name)}><X size={10} /></button>
            </span>
          ))}
        </div>
      )}
      <div style={{ display: 'flex', gap: 6, paddingLeft: 28, position: 'relative' }}>
        <div style={{ position: 'relative', flex: 1 }}>
          <Search size={12} style={{ position: 'absolute', left: 8, top: '50%', transform: 'translateY(-50%)', color: 'var(--text-3)', pointerEvents: 'none' }} />
          <input
            type="text"
            value={input}
            onChange={e => { setInput(e.target.value); setOpen(true); }}
            onFocus={() => setOpen(true)}
            onKeyDown={e => { if (e.key === 'Enter') { if (filtered.length > 0) addApp(filtered[0].exe_name); else addManual(); } }}
            placeholder="搜索已安装应用，或直接输入 exe 名"
            className="win-input"
            style={{ width: '100%', fontSize: 12, padding: '4px 8px 4px 26px', borderRadius: 4 }}
          />
          {open && (
            <div style={{
              position: 'absolute', top: '100%', left: 0, right: 0, marginTop: 4,
              maxHeight: 240, overflowY: 'auto',
              background: 'var(--surface)', border: '1px solid var(--border)',
              borderRadius: 6, zIndex: 50, boxShadow: 'var(--shadow-md, 0 4px 12px rgba(0,0,0,0.15))',
            }}>
              {loading && <div style={{ padding: '8px 12px', fontSize: 11, color: 'var(--text-3)' }}>加载中...</div>}
              {!loading && filtered.length === 0 && (
                <div style={{ padding: '8px 12px', fontSize: 11, color: 'var(--text-3)' }}>
                  {input.trim() ? `未找到，按回车添加 "${input.trim()}"` : '暂无可用应用'}
                </div>
              )}
              {!loading && filtered.map(app => (
                <button
                  key={app.exe_path ?? app.exe_name}
                  type="button"
                  onClick={() => addApp(app.exe_name)}
                  style={{
                    display: 'block', width: '100%', textAlign: 'left',
                    padding: '6px 12px', fontSize: 12,
                    background: 'transparent', border: 'none', cursor: 'pointer',
                    color: 'var(--text-1)',
                  }}
                  onMouseEnter={e => { (e.currentTarget as HTMLButtonElement).style.background = 'var(--surface-hover)'; }}
                  onMouseLeave={e => { (e.currentTarget as HTMLButtonElement).style.background = 'transparent'; }}
                >
                  <span style={{ fontWeight: 500 }}>{app.exe_name}</span>
                  {app.exe_path && <span style={{ color: 'var(--text-3)', fontSize: 10, marginLeft: 8 }}>{truncatePath(app.exe_path)}</span>}
                </button>
              ))}
            </div>
          )}
        </div>
        <button className="win-btn" onClick={addManual} disabled={!input.trim()}><Plus size={12} /></button>
      </div>
    </div>
  );
}

function truncatePath(p: string): string {
  if (p.length <= 60) return p;
  const idx = p.lastIndexOf('\\');
  if (idx < 0) return p.slice(-60);
  return '…\\' + p.slice(idx + 1);
}
