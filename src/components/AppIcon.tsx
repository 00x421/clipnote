// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';

const SYSTEM_ICON = '/system-icon.png';
import { getAppIconPath } from '../hooks/useApi';

const cache = new Map<string, string | null>();
const pending = new Map<string, Promise<string | null>>();

function remember(app: string, src: string | null) {
  cache.set(app, src);
  if (cache.size > 128) cache.delete(cache.keys().next().value!);
}

function loadIcon(app: string) {
  const existing = pending.get(app);
  if (existing) return existing;
  const request = getAppIconPath(app).then(path => {
    const src = path ? convertFileSrc(path) : null;
    remember(app, src);
    return src;
  }).finally(() => pending.delete(app));
  pending.set(app, request);
  return request;
}

function getAppColor(app: string): string {
  const colors: Record<string, string> = {
    'chrome': '#4285f4', 'msedge': '#0078d4', 'firefox': '#ff7139',
    'Code': '#007acc', 'WeChat': '#07c160', 'explorer': '#dcb67a',
    'WindowsTerminal': '#4ec9b0', 'cmd': '#4ec9b0', 'Telegram': '#29b6f6',
    'Discord': '#5865f2', 'notepad': '#6b7280', 'EXCEL': '#217346',
    'WINWORD': '#2b579a', 'POWERPNT': '#d24726', 'System': '#6366f1',
  };
  if (colors[app]) return colors[app];
  let hash = 0;
  for (let i = 0; i < app.length; i++) hash = app.charCodeAt(i) + ((hash << 5) - hash);
  const hue = ((hash % 360) + 360) % 360;
  return `hsl(${hue}, 55%, 50%)`;
}

export default function AppIcon({ app, size = 20 }: { app: string; size?: number }) {
  const [result, setResult] = useState(() => ({ app, url: cache.get(app) }));
  const iconSrc = result.app === app ? result.url : cache.get(app);

  useEffect(() => {
    if (iconSrc !== undefined) return;
    let active = true;
    loadIcon(app).then(url => {
      if (active) setResult({ app, url });
    }).catch(() => { /* useApi reports failures; keep the fallback icon */ });
    return () => { active = false; };
  }, [app, iconSrc]);

  if (!iconSrc) {
    if (app === 'System') {
      return <img src={SYSTEM_ICON} alt="System" width={size} height={size} style={{ borderRadius: 2, flexShrink: 0, objectFit: 'contain' }} />;
    }
    return (
      <span
        style={{
          width: size, height: size, borderRadius: '50%',
          background: getAppColor(app), flexShrink: 0,
          display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
          color: '#fff', fontWeight: 400, fontSize: size * 0.55,
          lineHeight: '1', fontFamily: 'var(--font)',
        }}
      >
        {app.charAt(0).toUpperCase()}
      </span>
    );
  }

  return (
    <img
      src={iconSrc}
      alt={app}
      width={size}
      height={size}
      style={{ borderRadius: 3, flexShrink: 0, objectFit: 'contain' }}
      onError={() => { remember(app, null); setResult({ app, url: null }); }}
    />
  );
}
