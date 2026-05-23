import { useState, useEffect, useCallback } from 'react';
import { Sun, Moon, Monitor, Sparkles, Gem, ChevronDown } from 'lucide-react';
import type { Settings as SettingsType } from '../types';
import * as api from '../hooks/useApi';

interface SettingsPanelProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap?: () => void;
}

function SettingsGroup({ title, defaultOpen, children }: { title: string; defaultOpen: boolean; children: React.ReactNode }) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="settings-group">
      <div className="settings-group-header" onClick={() => setOpen(!open)}>
        <span>{title}</span>
        <ChevronDown size={14} style={{ transform: open ? 'rotate(0)' : 'rotate(-90deg)', transition: 'transform 0.1s' }} />
      </div>
      {open && <div className="settings-group-body">{children}</div>}
    </div>
  );
}

function keyCodeToName(code: string): string | null {
  if (code.startsWith('Key')) return code.slice(3); // KeyA → A
  if (code.startsWith('Digit')) return code.slice(5); // Digit1 → 1
  if (/^F(\d{1,2})$/.test(code)) return code; // F1-F24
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

function HotkeyRecorder({ hotkey, onUpdateSetting, onError }: {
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

    // Ignore lone modifiers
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
    } catch (err: any) {
      onError(typeof err === 'string' ? err : '快捷键不可用');
      return;
    }

    try {
      await api.registerHotkey(combo);
      onUpdateSetting('hotkey', combo);
      onError(null as any);
    } catch (err: any) {
      onError(typeof err === 'string' ? err : '注册失败');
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

export default function SettingsPanel({ settings, onUpdateSetting, onEnterSnap }: SettingsPanelProps) {
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);

  return (
    <div className="settings-page">
      <SettingsGroup title="外观" defaultOpen={true}>
        <div className="setting-row">
          <div>
            <div className="setting-label">主题</div>
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            {[
              { key: 'light', icon: <Sun size={14} />, label: '浅色' },
              { key: 'dark', icon: <Moon size={14} />, label: '深色' },
              { key: 'system', icon: <Monitor size={14} />, label: '系统' },
            ].map(opt => (
              <button key={opt.key}
                className={`win-btn ${settings.theme === opt.key ? 'accent' : ''}`}
                onClick={() => onUpdateSetting('theme', opt.key)}>
                {opt.icon} {opt.label}
              </button>
            ))}
          </div>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">视觉风格</div>
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            {[
              { key: 'mica', icon: <Gem size={14} />, label: '云母' },
              { key: 'acrylic', icon: <Sparkles size={14} />, label: '毛玻璃' },
            ].map(opt => (
              <button key={opt.key}
                className={`win-btn ${settings.style === opt.key ? 'accent' : ''}`}
                onClick={() => onUpdateSetting('style', opt.key)}>
                {opt.icon} {opt.label}
              </button>
            ))}
          </div>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">面板透明度</div>
            <div className="setting-sublabel">调节面板底板的透明程度</div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input type="range" min="0" max="100" value={settings.surface_opacity}
              style={{ width: 100, accentColor: 'var(--accent)' }}
              onChange={e => onUpdateSetting('surface_opacity', e.target.value)} />
            <span style={{ fontSize: 11, color: 'var(--text-2)', minWidth: 28, textAlign: 'right' }}>
              {settings.surface_opacity}%
            </span>
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup title="通用" defaultOpen={true}>
        <div className="setting-row">
          <div>
            <div className="setting-label">开机自启</div>
          </div>
          <button className={`toggle-switch ${settings.autostart ? 'on' : 'off'}`}
            onClick={() => onUpdateSetting('autostart', settings.autostart ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">全局快捷键</div>
            <div className="setting-sublabel">呼出窗口的快捷键</div>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 4 }}>
            <HotkeyRecorder hotkey={settings.hotkey} onUpdateSetting={onUpdateSetting} onError={setHotkeyError} />
            {hotkeyError && <div className="hotkey-error">{hotkeyError}</div>}
          </div>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">贴靠模式</div>
            <div className="setting-sublabel">切换为屏幕边缘的精简面板（Ctrl+`）</div>
          </div>
          <button className="win-btn accent" onClick={() => onEnterSnap?.()}>
            进入贴靠
          </button>
        </div>
      </SettingsGroup>

      <SettingsGroup title="剪贴板" defaultOpen={false}>
        <div className="setting-row">
          <div>
            <div className="setting-label">自动去重</div>
            <div className="setting-sublabel">相同内容不重复记录</div>
          </div>
          <button className={`toggle-switch ${settings.deduplicate ? 'on' : 'off'}`}
            onClick={() => onUpdateSetting('deduplicate', settings.deduplicate ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">历史保留天数</div>
          </div>
          <select className="win-select" value={settings.retention_days}
            onChange={e => onUpdateSetting('retention_days', e.target.value)}>
            <option value="1">1 天</option>
            <option value="3">3 天</option>
            <option value="7">7 天</option>
            <option value="30">30 天</option>
            <option value="0">永久保留</option>
          </select>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">最大历史条数</div>
          </div>
          <input className="win-input" type="number" style={{ width: 80, textAlign: 'center' }}
            value={settings.max_history} min={100} max={10000}
            onChange={e => onUpdateSetting('max_history', e.target.value)} />
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">顺序粘贴模式</div>
            <div className="setting-sublabel">按 Alt+V 逐条粘贴队列中的条目</div>
          </div>
          <button className={`toggle-switch ${settings.sequential_mode ? 'on' : 'off'}`}
            onClick={() => onUpdateSetting('sequential_mode', settings.sequential_mode ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
      </SettingsGroup>

      <SettingsGroup title="隐私" defaultOpen={false}>
        <div className="setting-row">
          <div>
            <div className="setting-label">隐私遮盖</div>
            <div className="setting-sublabel">自动遮盖含敏感标签的条目内容</div>
          </div>
          <button className={`toggle-switch ${settings.privacy_protection ? 'on' : 'off'}`}
            onClick={() => onUpdateSetting('privacy_protection', settings.privacy_protection ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">前缀可见字符</div>
          </div>
          <input className="win-input" type="number" style={{ width: 60, textAlign: 'center' }}
            value={settings.privacy_prefix_visible ?? 3} min={0} max={10}
            onChange={e => onUpdateSetting('privacy_prefix_visible', e.target.value)} />
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">后缀可见字符</div>
          </div>
          <input className="win-input" type="number" style={{ width: 60, textAlign: 'center' }}
            value={settings.privacy_suffix_visible ?? 3} min={0} max={10}
            onChange={e => onUpdateSetting('privacy_suffix_visible', e.target.value)} />
        </div>
        <div className="setting-row">
          <div>
            <div className="setting-label">遮盖邮箱域名</div>
          </div>
          <button className={`toggle-switch ${settings.privacy_mask_email_domain ? 'on' : 'off'}`}
            onClick={() => onUpdateSetting('privacy_mask_email_domain', settings.privacy_mask_email_domain ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
      </SettingsGroup>
    </div>
  );
}
