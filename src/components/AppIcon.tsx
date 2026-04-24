import { useState, useEffect } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { getAppIconPath } from '../hooks/useApi';

const cache = new Map<string, string | null>();

function getAppColor(app: string): string {
  const colors: Record<string, string> = {
    'chrome': '#4285f4', 'msedge': '#0078d4', 'firefox': '#ff7139',
    'Code': '#007acc', 'WeChat': '#07c160', 'explorer': '#dcb67a',
    'WindowsTerminal': '#4ec9b0', 'cmd': '#4ec9b0', 'Telegram': '#29b6f6',
    'Discord': '#5865f2', 'notepad': '#6b7280', 'EXCEL': '#217346',
    'WINWORD': '#2b579a', 'POWERPNT': '#d24726',
  };
  return colors[app] || '#999';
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
    return (
      <span
        style={{
          width: size, height: size, borderRadius: 3,
          background: getAppColor(app), flexShrink: 0,
          display: 'inline-block',
        }}
      />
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
