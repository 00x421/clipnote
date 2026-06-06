import { useState, useEffect, useCallback, useMemo } from 'react';
import { Sun, Moon, Monitor, Sparkles, Gem, ChevronDown, Palette, Settings, ClipboardList, Shield, RotateCw, Power, Keyboard, Copy, Timer, Hash, ListOrdered, ShieldCheck, Eye, Mail, Radio, Database, FolderOpen, Pencil, Plus, X, Image, Trash2 } from 'lucide-react';
import type { Settings as SettingsType } from '../types';
import * as api from '../hooks/useApi';

interface SettingsPanelProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap?: () => void;
}

function SettingsGroup({ title, icon, defaultOpen, children }: { title: string; icon: React.ReactNode; defaultOpen: boolean; children: React.ReactNode }) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="settings-group">
      <div className="settings-group-header" onClick={() => setOpen(!open)}>
        <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className="settings-group-icon">{icon}</span>
          {title}
        </span>
        <ChevronDown size={14} style={{ transform: open ? 'rotate(0)' : 'rotate(-90deg)', transition: 'transform 0.15s var(--ease-out, ease)' }} />
      </div>
      <div className={`settings-group-collapse${open ? ' open' : ''}`}>
        <div className="settings-group-body">
          <div className="settings-group-card">{children}</div>
        </div>
      </div>
    </div>
  );
}

function keyCodeToName(code: string): string | null {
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

const retentionOptions = [
  { value: '1', label: '1天' },
  { value: '3', label: '3天' },
  { value: '7', label: '7天' },
  { value: '30', label: '30天' },
  { value: '0', label: '永久' },
];

function CustomPatternsRow({ patterns, onUpdateSetting }: { patterns: string; onUpdateSetting: (key: string, value: string) => void }) {
  const [input, setInput] = useState('');
  const [error, setError] = useState('');

  const parsed: string[] = useMemo(() => {
    try { return JSON.parse(patterns || '[]'); } catch { return []; }
  }, [patterns]);

  const addPattern = useCallback(() => {
    const trimmed = input.trim();
    if (!trimmed) return;
    try { new RegExp(trimmed); } catch { setError('无效正则表达式'); return; }
    if (parsed.includes(trimmed)) { setError('规则已存在'); return; }
    if (parsed.length >= 20) { setError('最多 20 条规则'); return; }
    setError('');
    onUpdateSetting('custom_sensitive_patterns', JSON.stringify([...parsed, trimmed]));
    setInput('');
  }, [input, parsed, onUpdateSetting]);

  const removePattern = useCallback((idx: number) => {
    const next = parsed.filter((_, i) => i !== idx);
    onUpdateSetting('custom_sensitive_patterns', JSON.stringify(next));
  }, [parsed, onUpdateSetting]);

  return (
    <div className="setting-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 8 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <span className="setting-row-icon"><ShieldCheck size={14} /></span>
        <div>
          <div className="setting-label">自定义敏感规则</div>
          <div className="setting-sublabel">正则表达式匹配的内容会被标记为敏感</div>
        </div>
      </div>
      {parsed.length > 0 && (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, paddingLeft: 28 }}>
          {parsed.map((p, i) => (
            <span key={i} className="tag-chip" style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 11, padding: '2px 8px', borderRadius: 4, background: 'var(--surface-hover)', color: 'var(--text-2)' }}>
              <code style={{ fontSize: 11 }}>{p}</code>
              <button style={{ background: 'none', border: 'none', cursor: 'pointer', color: 'var(--text-3)', padding: 0, lineHeight: 1 }} onClick={() => removePattern(i)}><X size={10} /></button>
            </span>
          ))}
        </div>
      )}
      <div style={{ display: 'flex', gap: 6, paddingLeft: 28 }}>
        <input
          type="text"
          value={input}
          onChange={e => { setInput(e.target.value); setError(''); }}
          onKeyDown={e => { if (e.key === 'Enter') addPattern(); }}
          placeholder="输入正则表达式，如 \d{4}-\d{4}-\d{4}"
          className="win-input"
          style={{ flex: 1, fontSize: 12, padding: '4px 8px', borderRadius: 4 }}
        />
        <button className="win-btn" onClick={addPattern} disabled={!input.trim()}><Plus size={12} /></button>
      </div>
      {error && <div style={{ paddingLeft: 28, fontSize: 11, color: 'var(--error, #e55)' }}>{error}</div>}
    </div>
  );
}

async function listenProgress(
  onProgress: (p: number) => void,
  onDone: () => void,
): Promise<() => void> {
  const { listen } = await import('@tauri-apps/api/event');
  return listen<number>('data-migration-progress', (e) => {
    onProgress(e.payload);
    if (e.payload >= 100) onDone();
  });
}

export default function SettingsPanel({ settings, onUpdateSetting, onEnterSnap }: SettingsPanelProps) {
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);
  const [dataPath, setDataPath] = useState<string>('');
  const [migrating, setMigrating] = useState(false);
  const [migrationProgress, setMigrationProgress] = useState(0);

  useEffect(() => {
    api.getDataPath().then(setDataPath).catch(() => setDataPath('未知'));
  }, []);

  useEffect(() => {
    if (!migrating) return;
    const unlisten = listenProgress(setMigrationProgress, () => {
      setMigrating(false);
      setMigrationProgress(100);
      api.getDataPath().then(setDataPath);
    });
    return () => { unlisten.then(fn => fn()); };
  }, [migrating]);

  const handleChangePath = useCallback(async () => {
    try {
      const newPath = await api.pickDataFolder();
      if (!newPath || newPath === dataPath) return;
      const confirmed = window.confirm(`确定将数据迁移到以下路径吗？\n\n${newPath}\n\n迁移过程中将暂停剪贴板监听。`);
      if (!confirmed) return;
      setMigrating(true);
      setMigrationProgress(0);
      await api.changeDataPath(newPath);
    } catch (e) {
      setMigrating(false);
      window.dispatchEvent(new CustomEvent('app-error', { detail: '迁移失败，已恢复原路径' }));
    }
  }, [dataPath]);

  const handleOpenFolder = useCallback(async () => {
    try { await api.openDataFolder(); } catch { /* ignore */ }
  }, []);

  return (
    <div className="settings-page">
      <SettingsGroup title="外观" icon={<Palette size={14} />} defaultOpen={true}>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon">{settings.theme === 'dark' ? <Moon size={14} /> : settings.theme === 'light' ? <Sun size={14} /> : <Monitor size={14} />}</span>
            <div>
              <div className="setting-label">主题</div>
            </div>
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
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Gem size={14} /></span>
            <div>
              <div className="setting-label">视觉风格</div>
            </div>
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
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><RotateCw size={14} /></span>
            <div>
              <div className="setting-label">面板透明度</div>
              <div className="setting-sublabel">调节面板底板的透明程度</div>
            </div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input type="range" min="50" max="100" value={settings.surface_opacity}
              className="settings-slider"
              onChange={e => onUpdateSetting('surface_opacity', e.target.value)} />
            <span style={{ fontSize: 11, color: 'var(--text-2)', minWidth: 28, textAlign: 'right' }}>
              {settings.surface_opacity}%
            </span>
          </div>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Image size={14} /></span>
            <div>
              <div className="setting-label">背景图</div>
              <div className="setting-sublabel">自定义窗口背景图片</div>
            </div>
          </div>
          <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
            <button className="win-btn" style={{ height: 26, fontSize: 11, padding: '0 10px' }}
              onClick={async () => {
                const filename = await api.pickBackgroundImage();
                if (filename) {
                  onUpdateSetting('background_image', filename);
                }
              }}>
              选择图片
            </button>
            {settings.background_image && (
              <button className="win-btn" style={{ height: 26, fontSize: 11, padding: '0 8px' }}
                onClick={async () => {
                  try {
                    await api.removeBackgroundImage();
                    onUpdateSetting('background_image', '');
                    onUpdateSetting('background_opacity', '100');
                  } catch { /* ignore */ }
                }}>
                <Trash2 size={12} />
              </button>
            )}
          </div>
        </div>
        {settings.background_image && (
          <div className="setting-row">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span className="setting-row-icon"><Palette size={14} /></span>
              <div>
                <div className="setting-label">背景图透明度</div>
              </div>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input type="range" min="70" max="100" value={settings.background_opacity}
                className="settings-slider"
                onChange={e => onUpdateSetting('background_opacity', e.target.value)} />
              <span style={{ fontSize: 11, color: 'var(--text-2)', minWidth: 28, textAlign: 'right' }}>
                {settings.background_opacity}%
              </span>
            </div>
          </div>
        )}
      </SettingsGroup>

      <SettingsGroup title="通用" icon={<Settings size={14} />} defaultOpen={true}>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Power size={14} /></span>
            <div>
              <div className="setting-label">开机自启</div>
            </div>
          </div>
          <button className={`toggle-switch ${settings.autostart ? 'on' : 'off'}`}
            role="switch"
            aria-checked={settings.autostart}
            aria-label="开机自启"
            onClick={() => onUpdateSetting('autostart', settings.autostart ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Radio size={14} /></span>
            <div>
              <div className="setting-label">剪贴板监听</div>
              <div className="setting-sublabel">关闭后不再记录任何剪贴板变化</div>
            </div>
          </div>
          <button className={`toggle-switch ${settings.clipboard_monitoring ? 'on' : 'off'}`}
            role="switch"
            aria-checked={settings.clipboard_monitoring}
            aria-label="剪贴板监听"
            onClick={() => onUpdateSetting('clipboard_monitoring', settings.clipboard_monitoring ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Keyboard size={14} /></span>
            <div>
              <div className="setting-label">全局快捷键</div>
              <div className="setting-sublabel">呼出窗口的快捷键</div>
            </div>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 4 }}>
            <HotkeyRecorder hotkey={settings.hotkey} onUpdateSetting={onUpdateSetting} onError={setHotkeyError} />
            {hotkeyError && <div className="hotkey-error">{hotkeyError}</div>}
          </div>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Monitor size={14} /></span>
            <div>
              <div className="setting-label">贴靠模式</div>
              <div className="setting-sublabel">切换为屏幕边缘的精简面板（Ctrl+`）</div>
            </div>
          </div>
          <button className="win-btn accent" onClick={() => onEnterSnap?.()}>
            进入贴靠
          </button>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Monitor size={14} /></span>
            <div>
              <div className="setting-label">贴靠位置</div>
              <div className="setting-sublabel">选择贴靠面板的屏幕边缘</div>
            </div>
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            {[
              { key: 'right', label: '右侧' },
              { key: 'bottom', label: '底部' },
              { key: 'top', label: '顶部' },
            ].map(opt => (
              <button key={opt.key}
                className={`win-btn${settings.snap_edge === opt.key ? ' accent' : ''}`}
                onClick={() => onUpdateSetting('snap_edge', opt.key)}>
                {opt.label}
              </button>
            ))}
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup title="剪贴板" icon={<ClipboardList size={14} />} defaultOpen={false}>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Copy size={14} /></span>
            <div>
              <div className="setting-label">自动去重</div>
              <div className="setting-sublabel">相同内容不重复记录</div>
            </div>
          </div>
          <button className={`toggle-switch ${settings.deduplicate ? 'on' : 'off'}`}
            role="switch"
            aria-checked={settings.deduplicate}
            aria-label="自动去重"
            onClick={() => onUpdateSetting('deduplicate', settings.deduplicate ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Timer size={14} /></span>
            <div>
              <div className="setting-label">历史保留天数</div>
            </div>
          </div>
          <div style={{ display: 'flex', gap: 4 }}>
            {retentionOptions.map(opt => (
              <button key={opt.value}
                className={`win-btn ${String(settings.retention_days) === opt.value ? 'accent' : ''}`}
                style={{ height: 26, fontSize: 11, padding: '0 8px' }}
                onClick={() => onUpdateSetting('retention_days', opt.value)}>
                {opt.label}
              </button>
            ))}
          </div>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Hash size={14} /></span>
            <div>
              <div className="setting-label">最大历史条数</div>
            </div>
          </div>
          <input className="win-input" type="number" style={{ width: 80, textAlign: 'center' }}
            value={settings.max_history} min={100} max={10000}
            onChange={e => onUpdateSetting('max_history', e.target.value)} />
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><ListOrdered size={14} /></span>
            <div>
              <div className="setting-label">顺序粘贴模式</div>
              <div className="setting-sublabel">按 Alt+V 逐条粘贴队列中的条目</div>
            </div>
          </div>
          <button className={`toggle-switch ${settings.sequential_mode ? 'on' : 'off'}`}
            role="switch"
            aria-checked={settings.sequential_mode}
            aria-label="顺序粘贴模式"
            onClick={() => onUpdateSetting('sequential_mode', settings.sequential_mode ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
      </SettingsGroup>

      <SettingsGroup title="键盘导航" icon={<Keyboard size={14} />} defaultOpen={false}>
        <div className="shortcut-list">
          <div className="shortcut-row"><span className="shortcut-desc">上下移动焦点</span><span className="shortcut-keys"><kbd>↑</kbd><kbd>↓</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">粘贴当前条目</span><span className="shortcut-keys"><kbd>Enter</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">删除当前条目</span><span className="shortcut-keys"><kbd>Delete</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">清除选中 / 隐藏窗口</span><span className="shortcut-keys"><kbd>Esc</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">聚焦搜索框</span><span className="shortcut-keys"><kbd>/</kbd> <span className="shortcut-or">或</span> <kbd>Ctrl</kbd><kbd>F</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">全选</span><span className="shortcut-keys"><kbd>Ctrl</kbd><kbd>A</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">快速粘贴置顶项</span><span className="shortcut-keys"><kbd>Alt</kbd><kbd>1</kbd>~<kbd>9</kbd></span></div>
        </div>
      </SettingsGroup>

      <SettingsGroup title="隐私" icon={<Shield size={14} />} defaultOpen={false}>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><ShieldCheck size={14} /></span>
            <div>
              <div className="setting-label">隐私遮盖</div>
              <div className="setting-sublabel">自动遮盖含敏感标签的条目内容</div>
            </div>
          </div>
          <button className={`toggle-switch ${settings.privacy_protection ? 'on' : 'off'}`}
            role="switch"
            aria-checked={settings.privacy_protection}
            aria-label="隐私遮盖"
            onClick={() => onUpdateSetting('privacy_protection', settings.privacy_protection ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Eye size={14} /></span>
            <div>
              <div className="setting-label">前缀可见字符</div>
            </div>
          </div>
          <input className="win-input" type="number" style={{ width: 60, textAlign: 'center' }}
            value={settings.privacy_prefix_visible ?? 3} min={0} max={10}
            onChange={e => onUpdateSetting('privacy_prefix_visible', e.target.value)} />
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Eye size={14} /></span>
            <div>
              <div className="setting-label">后缀可见字符</div>
            </div>
          </div>
          <input className="win-input" type="number" style={{ width: 60, textAlign: 'center' }}
            value={settings.privacy_suffix_visible ?? 3} min={0} max={10}
            onChange={e => onUpdateSetting('privacy_suffix_visible', e.target.value)} />
        </div>
        <div className="setting-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span className="setting-row-icon"><Mail size={14} /></span>
            <div>
              <div className="setting-label">遮盖邮箱域名</div>
            </div>
          </div>
          <button className={`toggle-switch ${settings.privacy_mask_email_domain ? 'on' : 'off'}`}
            role="switch"
            aria-checked={settings.privacy_mask_email_domain}
            aria-label="遮盖邮箱域名"
            onClick={() => onUpdateSetting('privacy_mask_email_domain', settings.privacy_mask_email_domain ? 'false' : 'true')}>
            <div className="toggle-thumb" />
          </button>
        </div>
        <CustomPatternsRow patterns={settings.custom_sensitive_patterns} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup title="数据管理" icon={<Database size={14} />} defaultOpen={false}>
        <div className="setting-row">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span className="setting-row-icon"><Database size={14} /></span>
            <div>
              <div className="setting-label">存储路径</div>
              <div className="setting-sublabel" style={{ wordBreak: "break-all" }}>{dataPath || "加载中..."}</div>
            </div>
          </div>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 10px" }}
              onClick={handleOpenFolder} title="在资源管理器中打开">
              <FolderOpen size={14} />
            </button>
            <button className="win-btn" style={{ height: 26, fontSize: 11, padding: "0 8px" }}
              onClick={handleChangePath} disabled={migrating} title="修改路径">
              {migrating ? "..." : <Pencil size={14} />}
            </button>
          </div>
        </div>
        {migrating && (
          <div style={{ marginTop: 8 }}>
            <div style={{
              height: 4, borderRadius: 2, background: 'var(--bg-2)',
              overflow: 'hidden',
            }}>
              <div style={{
                height: '100%', borderRadius: 2,
                background: 'var(--accent)',
                width: `${migrationProgress}%`,
                transition: 'width 0.3s ease',
              }} />
            </div>
            <div style={{ fontSize: 11, color: 'var(--text-3)', marginTop: 4 }}>
              迁移进度 {migrationProgress}%
            </div>
          </div>
        )}
      </SettingsGroup>
    </div>
  );
}
