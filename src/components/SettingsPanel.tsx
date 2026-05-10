import { X, Sun, Moon, Monitor, Sparkles, Gem } from 'lucide-react';
import type { Settings as SettingsType } from '../types';

interface SettingsPanelProps {
  settings: SettingsType;
  isOpen: boolean;
  onClose: () => void;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap?: () => void;
}

export default function SettingsPanel({ settings, isOpen, onClose, onUpdateSetting, onEnterSnap }: SettingsPanelProps) {
  if (!isOpen) return null;

  return (
    <div className="overlay" onClick={onClose}>
      <div className="modal" style={{ minWidth: 420 }} onClick={e => e.stopPropagation()}>
        <div className="modal-header">
          <h2>设置</h2>
          <button className="win-btn icon-only" style={{ width: 28, height: 28 }} onClick={onClose}>
            <X size={14} />
          </button>
        </div>

        <div className="modal-body">
          {/* Theme */}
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

          {/* Visual Style */}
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

          {/* Surface Opacity */}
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

          {/* Hotkey */}
          <div className="setting-row">
            <div>
              <div className="setting-label">全局快捷键</div>
              <div className="setting-sublabel">呼出窗口的快捷键</div>
            </div>
            <input className="win-input" style={{ width: 100, textAlign: 'center' }} value={settings.hotkey}
              onChange={e => onUpdateSetting('hotkey', e.target.value)} placeholder="Alt+C" />
          </div>

          {/* Snap Mode */}
          <div className="setting-row">
            <div>
              <div className="setting-label">贴靠模式</div>
              <div className="setting-sublabel">切换为屏幕边缘的精简面板（Ctrl+`）</div>
            </div>
            <button className="win-btn accent" onClick={() => { onClose(); onEnterSnap?.(); }}>
              进入贴靠
            </button>
          </div>

          {/* Auto start */}
          <div className="setting-row">
            <div>
              <div className="setting-label">开机自启</div>
            </div>
            <button className={`toggle-switch ${settings.autostart ? 'on' : 'off'}`}
              onClick={() => onUpdateSetting('autostart', settings.autostart ? 'false' : 'true')}>
              <div className="toggle-thumb" />
            </button>
          </div>

          {/* Deduplicate */}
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

          {/* Retention */}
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

          {/* Max history */}
          <div className="setting-row">
            <div>
              <div className="setting-label">最大历史条数</div>
            </div>
            <input className="win-input" type="number" style={{ width: 80, textAlign: 'center' }}
              value={settings.max_history} min={100} max={10000}
              onChange={e => onUpdateSetting('max_history', e.target.value)} />
          </div>

          {/* Privacy Protection */}
          <div style={{ borderTop: '1px solid var(--border)', margin: '12px 0', paddingTop: 12 }}>
            <div className="setting-label" style={{ marginBottom: 8, fontSize: 13, fontWeight: 600 }}>隐私保护</div>
          </div>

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

          {/* Sequential Paste */}
          <div style={{ borderTop: '1px solid var(--border)', margin: '12px 0', paddingTop: 12 }}>
            <div className="setting-label" style={{ marginBottom: 8, fontSize: 13, fontWeight: 600 }}>粘贴模式</div>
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

        </div>
      </div>
    </div>
  );
}
