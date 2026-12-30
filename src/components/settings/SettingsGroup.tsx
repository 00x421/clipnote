// SPDX-License-Identifier: GPL-3.0-or-later
import { ChevronDown } from 'lucide-react';

export function SettingsGroup({ title, icon, open, onToggle, children }: { title: string; icon: React.ReactNode; open: boolean; onToggle: () => void; children: React.ReactNode }) {
  return (
    <div className="settings-group">
      <button type="button" aria-expanded={open} className="settings-group-header" onClick={onToggle}>
        <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className="settings-group-icon">{icon}</span>
          {title}
        </span>
        <ChevronDown size={14} style={{ transform: open ? 'rotate(0)' : 'rotate(-90deg)', transition: 'transform 0.15s var(--ease-out, ease)' }} />
      </button>
      <div inert={!open} className={`settings-group-collapse${open ? ' open' : ''}`}>
        <div className="settings-group-body">
          <div className="settings-group-card">{children}</div>
        </div>
      </div>
    </div>
  );
}

export function keyCodeToName(code: string): string | null {
  if (code.startsWith('Key')) return code.slice(3);
  if (code.startsWith('Digit')) return code.slice(5);
  if (/^F(\d{1,2})$/.test(code)) return code;
  const map: Record<string, string> = {
    Space: 'Space', Enter: 'Enter', Tab: 'Tab', Backquote: '`',
    Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']',
    Backslash: '\\', Semicolon: ';', Quote: "'", Comma: ',',
    Period: '.', Slash: '/', NumpadAdd: '+', NumpadSubtract: '-',
    NumpadMultiply: '*', NumpadDivide: '/', ArrowUp: 'Up', ArrowDown: 'Down',
    ArrowLeft: 'Left', ArrowRight: 'Right', Home: 'Home', End: 'End',
    PageUp: 'PageUp', PageDown: 'PageDown', Insert: 'Insert', Delete: 'Delete',
    CapsLock: 'CapsLock', ScrollLock: 'ScrollLock', Pause: 'Pause',
    PrintScreen: 'PrintScreen', NumLock: 'NumLock',
    Numpad1: 'Numpad1', Numpad2: 'Numpad2', Numpad3: 'Numpad3', Numpad4: 'Numpad4',
    Numpad5: 'Numpad5', Numpad6: 'Numpad6', Numpad7: 'Numpad7', Numpad8: 'Numpad8',
    Numpad9: 'Numpad9', Numpad0: 'Numpad0', NumpadDecimal: 'Numpad.',
    NumpadEnter: 'NumpadEnter',
  };
  return map[code] || null;
}

export async function listenProgress(
  onProgress: (p: number) => void,
  onDone: () => void,
): Promise<() => void> {
  const { listen } = await import('@tauri-apps/api/event');
  return listen<number>('data-migration-progress', (e) => {
    onProgress(e.payload);
    if (e.payload >= 100) onDone();
  });
}
