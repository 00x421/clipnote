import { useState, useEffect } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';

const SYSTEM_ICON = '/system-icon.png';
import { getAppIconPath } from '../hooks/useApi';

const cache = new Map<string, string | null>();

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
  const [iconSrc, setIconSrc] = useState<string | null>(() => cache.get(app) ?? null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (cache.has(app)) {
      setIconSrc(cache.get(app)!);
      return;
    }
    getAppIconPath(app).then(path => {
      const url = path ? convertFileSrc(path) : null;
      cache.set(app, url);
      setIconSrc(url);
    });
  }, [app]);

  if (failed || !iconSrc) {
    if (app === 'System') {
      return <img src={SYSTEM_ICON} alt="System" width={size} height={size} style={{ borderRadius: 2, flexShrink: 0, objectFit: 'contain' }} />;
    }
    return (
      <span
        style={{
          width: size, height: size, borderRadius: '50%',
          background: getAppColor(app), flexShrink: 0,
          display: 'inline-flex', alignItems: 'center', justifyContent: 'center',
          color: '#fff', fontWeight: 600, fontSize: size * 0.55,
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
      onError={() => { cache.set(app, null); setFailed(true); }}
    />
  );
}
