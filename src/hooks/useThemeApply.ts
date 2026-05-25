import { useEffect } from 'react';
import { getCurrentWindow, Effect } from '@tauri-apps/api/window';

async function probeEffects(): Promise<'mica' | 'acrylic' | 'blur' | 'none'> {
  const win = getCurrentWindow();
  try {
    // Try Mica first (Win11 only)
    await win.setEffects({ effects: [Effect.Mica], color: [0, 0, 0, 0] });
    // If it succeeded without error, Mica is supported
    return 'mica';
  } catch { /* Mica not supported */ }
  try {
    await win.setEffects({ effects: [Effect.Acrylic], color: [0, 0, 0, 0] });
    return 'acrylic';
  } catch { /* Acrylic not supported */ }
  try {
    await win.setEffects({ effects: [Effect.Blur], color: [0, 0, 0, 0] });
    return 'blur';
  } catch { /* Blur not supported */ }
  return 'none';
}

let supportedEffect: 'mica' | 'acrylic' | 'blur' | 'none' | null = null;

export function useThemeApply(theme: string, style: string, surfaceOpacity: number) {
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

    // Apply native window effects
    (async () => {
      const win = getCurrentWindow();
      if (supportedEffect === null) {
        supportedEffect = await probeEffects();
      }

      if (supportedEffect === 'none') {
        try { await win.setEffects({ effects: [] }); } catch { /* no effects supported */ }
        return;
      }

      let effect: Effect;
      if (normalizedStyle === 'acrylic') {
        effect = Effect.Acrylic;
      } else {
        // Mica style: use Mica if available, else fall back
        effect = supportedEffect === 'mica' ? Effect.Mica
          : supportedEffect === 'blur' ? Effect.Blur
          : Effect.Acrylic;
      }

      try {
        await win.setEffects({ effects: [effect], color: [0, 0, 0, 0] });
      } catch { /* effect apply failed */ }
    })();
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
