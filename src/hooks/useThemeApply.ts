// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect } from 'react';
import { getCurrentWindow, Effect } from '@tauri-apps/api/window';

// Native effects are independent of theme and panel opacity. Serialize style
// changes so a slow probe cannot overwrite a more recent selection.
let applied: string | undefined;
let pending = Promise.resolve();
async function applyEffect(style: string) {
  if (applied === style) return;
  const win = getCurrentWindow();
  const order = style === 'acrylic'
    ? [Effect.Acrylic, Effect.Blur]
    : [Effect.Mica, Effect.Acrylic, Effect.Blur];
  for (const effect of order) {
    try {
      await win.setEffects({ effects: [effect], color: [0, 0, 0, 0] });
      applied = style;
      return;
    } catch { /* try the next supported effect */ }
  }
  applied = undefined;
  try { await win.setEffects({ effects: [] }); } catch { /* no effects supported */ }
}

export function useThemeApply(theme: string, style: string, surfaceOpacity: number, ready = true) {
  useEffect(() => {
    const root = document.documentElement;
    const normalizedStyle = style === 'acrylic' ? 'acrylic' : 'mica';
    root.setAttribute('data-style', normalizedStyle);
    const scale = Math.min(2, Math.max(1, surfaceOpacity / 50));
    root.style.setProperty('--surface-opacity-scale', scale.toString());
    if (theme === 'dark') root.classList.add('dark');
    else if (theme === 'light') root.classList.remove('dark');
    else {
      if (window.matchMedia('(prefers-color-scheme: dark)').matches) root.classList.add('dark');
      else root.classList.remove('dark');
    }

  }, [theme, style, surfaceOpacity]);

  useEffect(() => {
    if (!ready) return;
    pending = pending.then(() => applyEffect(style));
  }, [style, ready]);

  useEffect(() => {
    const media = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => {
      if (theme === 'system') {
        const root = document.documentElement;
        if (media.matches) root.classList.add('dark');
        else root.classList.remove('dark');
      }
    };
    media.addEventListener('change', handler);
    return () => media.removeEventListener('change', handler);
  }, [theme]);
}
