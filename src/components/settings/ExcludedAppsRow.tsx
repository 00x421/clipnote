// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useMemo, useRef, useState } from 'react';
import { Ban, Plus, X, Search } from 'lucide-react';
import { convertFileSrc } from '@tauri-apps/api/core';
import * as api from '../../hooks/useApi';
import { MarqueeInput } from '../MarqueeInput';

interface Props {
  value: string;
  onUpdateSetting: (key: string, value: string) => void;
}

const PLACEHOLDER_TEXT = '搜索应用、输入 exe 名、或粘贴完整路径';

const ICON_COLORS: Record<string, string> = {
  chrome: '#4285f4', msedge: '#0078d4', firefox: '#ff7139',
  Code: '#007acc', WeChat: '#07c160', explorer: '#dcb67a',
  WindowsTerminal: '#4ec9b0', cmd: '#4ec9b0', Telegram: '#29b6f6',
  Discord: '#5865f2', notepad: '#6b7280', EXCEL: '#217346',
  WINWORD: '#2b579a', POWERPNT: '#d24726', System: '#6366f1',
};

function colorFor(app: string): string {
  if (ICON_COLORS[app]) return ICON_COLORS[app];
  let hash = 0;
  for (let i = 0; i < app.length; i++) hash = app.charCodeAt(i) + ((hash << 5) - hash);
  const hue = ((hash % 360) + 360) % 360;
  return `hsl(${hue}, 55%, 50%)`;
}

export function ExcludedAppsRow({ value, onUpdateSetting }: Props) {
  const [input, setInput] = useState('');
  const [open, setOpen] = useState(false);
  const [apps, setApps] = useState<api.InstalledApp[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  // exe_name -> icon URL (null = queried, no icon available)
  const [iconMap, setIconMap] = useState<Map<string, string | null>>(new Map());
  const dropdownRef = useRef<HTMLDivElement>(null);
  const inputWrapRef = useRef<HTMLDivElement>(null);
  const chipsRef = useRef<HTMLDivElement>(null);
  const reqSeq = useRef(0);

  const excluded: string[] = useMemo(() => {
    try { return JSON.parse(value || '[]'); } catch { return []; }
  }, [value]);

  useEffect(() => {
    if (!open || loaded) return;
    setLoading(true);
    api.listInstalledApps()
      .then(list => { setApps(list); setLoaded(true); })
      .catch(() => { setApps([]); setLoaded(true); })
      .finally(() => setLoading(false));
  }, [open, loaded]);

  // Close when clicking anywhere outside the dropdown list, the search
  // input, and the already-excluded chips row. Clicks on any of those
  // (selecting apps, retyping, removing a chip) keep the dropdown open.
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (dropdownRef.current?.contains(t)) return;
      if (inputWrapRef.current?.contains(t)) return;
      if (chipsRef.current?.contains(t)) return;
      setOpen(false);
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

  // Lazily resolve icons for visible items AND for already-excluded chips.
  // Skips apps we've already queried and apps without an exe_path.
  useEffect(() => {
    if (!loaded) return;
    // exe_path lookup keyed by exact exe_name (installed apps only).
    const exePathByName = new Map<string, string>();
    for (const a of apps) {
      if (a.exe_path && !exePathByName.has(a.exe_name)) exePathByName.set(a.exe_name, a.exe_path);
    }
    const pending: { app_name: string; exe_path: string }[] = [];
    for (const a of filtered) {
      if (a.exe_path && !iconMap.has(a.exe_name)) pending.push({ app_name: a.exe_name, exe_path: a.exe_path });
    }
    for (const name of excluded) {
      if (iconMap.has(name)) continue;
      const p = exePathByName.get(name);
      if (p) pending.push({ app_name: name, exe_path: p });
    }
    if (pending.length === 0) return;
    const seq = ++reqSeq.current;
    api.getAppIconPaths(pending)
      .then(paths => {
        if (seq !== reqSeq.current) return; // stale
        setIconMap(prev => {
          const next = new Map(prev);
          pending.forEach((it, i) => next.set(it.app_name, paths[i] ? convertFileSrc(paths[i]!) : null));
          return next;
        });
      })
      .catch(() => { /* keep fallback letters */ });
  }, [filtered, loaded, iconMap, apps, excluded]);

  const addApp = (exe_name: string) => {
    if (excluded.includes(exe_name)) return;
    if (excluded.length >= 200) return;
    onUpdateSetting('excluded_apps', JSON.stringify([...excluded, exe_name]));
    setInput('');
  };

  const removeApp = (exe_name: string) => {
    onUpdateSetting('excluded_apps', JSON.stringify(excluded.filter(a => a !== exe_name)));
  };

  // Accept three input shapes:
  //   1. Full Windows path: "C:\\Users\\...\\Antigravity.exe"
  //   2. Exe filename with extension: "Antigravity.exe"
  //   3. Bare stem: "Antigravity"
  // Backend stores source_app as the file_stem (no extension), so we always
  // reduce to the stem. When the user gave a full path, we also fire icon
  // extraction from that path so the chip can render the real icon even if
  // the app isn't in the installed-apps list.
  const resolveNameAndPath = (raw: string): { name: string; path: string | null } => {
    const trimmed = raw.trim();
    const looksLikePath = /^[A-Za-z]:[\\/]/.test(trimmed) || trimmed.includes('\\') || trimmed.includes('/');
    if (looksLikePath) {
      const normalized = trimmed.replace(/\//g, '\\');
      const filename = normalized.split('\\').filter(Boolean).pop() ?? trimmed;
      const stem = filename.replace(/\.[^.]+$/, '');
      return { name: stem || trimmed, path: trimmed };
    }
    const stem = trimmed.replace(/\.exe$/i, '');
    return { name: stem, path: null };
  };

  const addManual = () => {
    const trimmed = input.trim();
    if (!trimmed) return;
    const { name, path } = resolveNameAndPath(trimmed);
    if (excluded.includes(name)) { setInput(''); return; }
    if (excluded.length >= 200) return;
    onUpdateSetting('excluded_apps', JSON.stringify([...excluded, name]));
    setInput('');
    if (path) {
      api.getAppIconPaths([{ app_name: name, exe_path: path }])
        .then(paths => {
          setIconMap(prev => {
            const n = new Map(prev);
            n.set(name, paths[0] ? convertFileSrc(paths[0]!) : null);
            return n;
          });
        })
        .catch(() => {
          setIconMap(prev => {
            const n = new Map(prev);
            n.set(name, null);
            return n;
          });
        });
    }
  };

  return (
    <div className="setting-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 8 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <span className="setting-row-icon"><Ban size={14} /></span>
        <div>
          <div className="setting-label">排除应用</div>
          <div className="setting-sublabel">这些应用复制的内容不会被记录（如密码管理器、银行 App）</div>
        </div>
      </div>
      {excluded.length > 0 && (
        <div ref={chipsRef} style={{ display: 'flex', flexWrap: 'wrap', gap: 4, paddingLeft: 28 }}>
          {excluded.map(name => {
            const iconUrl = iconMap.get(name);
            return (
              <span key={name} className="tag-chip" style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 11, padding: '2px 8px', borderRadius: 4, background: 'var(--surface-hover)', color: 'var(--text-2)' }}>
                {iconUrl && (
                  <img
                    src={iconUrl}
                    alt=""
                    width={12}
                    height={12}
                    style={{ borderRadius: 2, flexShrink: 0, objectFit: 'contain' }}
                    onError={() => setIconMap(prev => { const n = new Map(prev); n.set(name, null); return n; })}
                  />
                )}
                <code style={{ fontSize: 11 }}>{name}</code>
                <button style={{ background: 'none', border: 'none', cursor: 'pointer', color: 'var(--text-3)', padding: 0, lineHeight: 1 }} onClick={() => removeApp(name)}><X size={10} /></button>
              </span>
            );
          })}
        </div>
      )}
      <div style={{ display: 'flex', gap: 6, paddingLeft: 28 }}>
        <div style={{ position: 'relative', flex: 1 }} ref={inputWrapRef}>
          <Search size={12} style={{ position: 'absolute', left: 8, top: '50%', transform: 'translateY(-50%)', color: 'var(--text-3)', pointerEvents: 'none', zIndex: 1 }} />
          <MarqueeInput
            type="text"
            value={input}
            onChange={e => { setInput(e.target.value); setOpen(true); }}
            onFocus={() => setOpen(true)}
            onKeyDown={e => { if (e.key === 'Enter') { if (filtered.length > 0) addApp(filtered[0].exe_name); else addManual(); } }}
            className="win-input"
            placeholder={PLACEHOLDER_TEXT}
            style={{ width: '100%', fontSize: 12, padding: '4px 8px 4px 26px', borderRadius: 4 }}
          />
        </div>
        <button className="win-btn" onClick={addManual} disabled={!input.trim()}><Plus size={12} /></button>
      </div>
      {open && (
        <div ref={dropdownRef} style={{
          marginLeft: 28,
          maxHeight: 300, overflowY: 'auto',
          background: 'var(--surface)', border: '1px solid var(--border)',
          borderRadius: 6,
        }}>
          {loading && <div style={{ padding: '8px 12px', fontSize: 11, color: 'var(--text-3)' }}>加载中...</div>}
          {!loading && filtered.length === 0 && (
            <div style={{ padding: '8px 12px', fontSize: 11, color: 'var(--text-3)' }}>
              {input.trim()
                ? `未找到匹配，按回车添加 "${resolveNameAndPath(input).name}"`
                : '暂无可用应用'}
            </div>
          )}
          {!loading && filtered.map(app => {
            const iconUrl = iconMap.get(app.exe_name);
            const showFallback = iconUrl === null || iconUrl === undefined;
            return (
              <button
                key={app.exe_path ?? app.exe_name}
                type="button"
                title={app.exe_path || app.exe_name}
                onClick={() => addApp(app.exe_name)}
                style={{
                  display: 'flex', flexDirection: 'row', alignItems: 'center', gap: 10,
                  width: '100%', textAlign: 'left',
                  padding: '8px 12px',
                  background: 'transparent', border: 'none', cursor: 'pointer',
                  color: 'var(--text-1)',
                }}
                onMouseEnter={e => { (e.currentTarget as HTMLButtonElement).style.background = 'var(--surface-hover)'; }}
                onMouseLeave={e => { (e.currentTarget as HTMLButtonElement).style.background = 'transparent'; }}
              >
                {iconUrl && !showFallback ? (
                  <img
                    src={iconUrl}
                    alt=""
                    width={20}
                    height={20}
                    style={{ borderRadius: 3, flexShrink: 0, objectFit: 'contain' }}
                    onError={() => setIconMap(prev => { const n = new Map(prev); n.set(app.exe_name, null); return n; })}
                  />
                ) : (
                  <span
                    style={{
                      width: 20, height: 20, borderRadius: '50%',
                      background: colorFor(app.exe_name), flexShrink: 0,
                      display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
                      color: '#fff', fontWeight: 400, fontSize: 11,
                      lineHeight: '1', fontFamily: 'var(--font)',
                    }}
                  >
                    {app.exe_name.charAt(0).toUpperCase()}
                  </span>
                )}
                <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column' }}>
                  <span style={{ fontSize: 12, lineHeight: 1.3 }}>{app.exe_name}</span>
                  {app.exe_path && (
                    <span style={{
                      color: 'var(--text-3)', fontSize: 10, marginTop: 2,
                      whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis',
                    }}>
                      {app.exe_path}
                    </span>
                  )}
                </div>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
