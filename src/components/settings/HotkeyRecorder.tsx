// SPDX-License-Identifier: GPL-3.0-or-later
import { useState, useEffect, useCallback } from 'react';
import { keyCodeToName } from './SettingsGroup';
import * as api from '../../hooks/useApi';

export function HotkeyRecorder({ hotkey, onUpdateSetting, onError }: {
  hotkey: string;
  onUpdateSetting: (key: string, value: string) => void;
  onError: (msg: string) => void;
}) {
  const [recording, setRecording] = useState(false);

  const handleKey = useCallback(async (e: KeyboardEvent) => {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();

    if (e.key === 'Escape') { setRecording(false); return; }

    const isModifier = ['Control', 'Shift', 'Alt', 'Meta'].includes(e.key);
    if (isModifier) return;

    const keyName = keyCodeToName(e.code);
    if (!keyName) return;

    const parts: string[] = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.shiftKey) parts.push('Shift');
    if (e.altKey) parts.push('Alt');
    if (e.metaKey) parts.push('Super');
    parts.push(keyName);

    const combo = parts.join('+');
    setRecording(false);

    try {
      await api.testHotkeyAvailable(combo);
    } catch (err: unknown) {
      onError(err instanceof Error ? err.message : typeof err === 'string' ? err : '快捷键不可用');
      return;
    }

    try {
      await api.registerHotkey(combo);
      onUpdateSetting('hotkey', combo);
      onError('');
    } catch (err: unknown) {
      onError(err instanceof Error ? err.message : typeof err === 'string' ? err : '注册失败');
    }
  }, [recording, onUpdateSetting, onError]);

  useEffect(() => {
    if (!recording) return;
    window.addEventListener('keydown', handleKey, true);
    return () => window.removeEventListener('keydown', handleKey, true);
  }, [recording, handleKey]);

  const chips = hotkey ? hotkey.split('+') : [];

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
      {chips.length > 0 ? (
        <div className="hotkey-chips">
          {chips.map((c, i) => <span key={i} className="hotkey-chip">{c}</span>)}
        </div>
      ) : (
        <span style={{ fontSize: 11, color: 'var(--text-3)' }}>未设置</span>
      )}
      <button className={`win-btn${recording ? ' recording' : ''}`}
        style={{ height: 26, fontSize: 11, padding: '0 10px' }}
        onClick={() => setRecording(!recording)}>
        {recording ? '按下快捷键...' : '录制'}
      </button>
    </div>
  );
}
