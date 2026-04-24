import { X, Sun, Moon, Monitor } from 'lucide-react';
import type { Settings as SettingsType } from '../types';

interface SettingsPanelProps {
  settings: SettingsType;
  isOpen: boolean;
  onClose: () => void;
  onUpdateSetting: (key: string, value: string) => void;
}

export default function SettingsPanel({ settings, isOpen, onClose, onUpdateSetting }: SettingsPanelProps) {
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

          {/* Hotkey */}
          <div className="setting-row">
            <div>
              <div className="setting-label">全局快捷键</div>
              <div className="setting-sublabel">呼出窗口的快捷键</div>
            </div>
            <input className="win-input" style={{ width: 100, textAlign: 'center' }} value={settings.hotkey}
              onChange={e => onUpdateSetting('hotkey', e.target.value)} placeholder="Alt+C" />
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
        </div>
      </div>
    </div>
  );
}
