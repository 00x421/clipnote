// SPDX-License-Identifier: GPL-3.0-or-later
import { Sun, Moon, Monitor, Sparkles, Gem, Palette, RotateCw, Image, Trash2 } from 'lucide-react';
import type { Settings as SettingsType } from '../../types';
import * as api from '../../hooks/useApi';

interface AppearanceGroupProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
}

export function AppearanceGroup({ settings, onUpdateSetting }: AppearanceGroupProps) {
  return (
    <>
      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className="setting-row-icon">{settings.theme === 'dark' ? <Moon size={14} /> : settings.theme === 'light' ? <Sun size={14} /> : <Monitor size={14} />}</span>
          <div>
            <div className="setting-label">主题</div>
          </div>
        </div>
        <div className="appearance-options" role="group" aria-label="主题">
          {[
            { key: 'light', icon: <Sun size={14} />, label: '浅色' },
            { key: 'dark', icon: <Moon size={14} />, label: '深色' },
            { key: 'system', icon: <Monitor size={14} />, label: '系统' },
          ].map(opt => (
            <button key={opt.key}
              aria-pressed={settings.theme === opt.key}
              className="appearance-option"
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
        <div className="appearance-options" role="group" aria-label="视觉风格">
          {[
            { key: 'mica', icon: <Gem size={14} />, label: '云母' },
            { key: 'acrylic', icon: <Sparkles size={14} />, label: '毛玻璃' },
          ].map(opt => (
            <button key={opt.key}
              aria-pressed={settings.style === opt.key}
              className="appearance-option"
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
          <input type="range" aria-label="面板透明度" min="50" max="100" value={settings.surface_opacity}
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
            <div className="setting-sublabel" style={{ color: 'var(--text-3)', fontSize: 10, marginTop: 2 }}>建议使用深色图片效果更佳</div>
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
    </>
  );
}
