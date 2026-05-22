import { useEffect } from 'react';
import { getCurrentWindow, Effect } from '@tauri-apps/api/window';

export function useThemeApply(theme: string, style: string, surfaceOpacity: number) {
  useEffect(() => {
    const root = document.documentElement;
    const normalizedStyle = style === 'acrylic' ? 'acrylic' : 'mica';
    root.setAttribute('data-style', normalizedStyle);
    const scale = Math.min(2, Math.max(0, surfaceOpacity / 50));
    root.style.setProperty('--surface-opacity-scale', scale.toString());
    if (theme === 'dark') root.classList.add('dark');
    else if (theme === 'light') root.classList.remove('dark');
    else {
      if (window.matchMedia('(prefers-color-scheme: dark)').matches) root.classList.add('dark');
      else root.classList.remove('dark');
    }

    // Apply native window effects (real Windows 11 Mica/Acrylic)
    try {
      const win = getCurrentWindow();
      win.setEffects({
        effects: [normalizedStyle === 'acrylic' ? Effect.Acrylic : Effect.Mica]
      }).catch(() => {});
    } catch {}
  }, [theme, style, surfaceOpacity]);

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
