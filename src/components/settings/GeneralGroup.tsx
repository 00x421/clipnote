// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from 'react';
import { Power, Radio, Keyboard, Monitor, Magnet } from 'lucide-react';
import type { Settings as SettingsType } from '../../types';
import { HotkeyRecorder } from './HotkeyRecorder';

interface GeneralGroupProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap?: () => void;
}

export function GeneralGroup({ settings, onUpdateSetting, onEnterSnap }: GeneralGroupProps) {
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);

  return (
    <>
      <div className="setting-row">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className="setting-row-icon"><Power size={14} /></span>
          <div>
            <div className="setting-label">开机自启</div>
            <div className="setting-sublabel">{import.meta.env.DEV ? '开发版仅保存偏好，正式版启动时应用' : '登录 Windows 后在系统托盘运行'}</div>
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
          <span className="setting-row-icon"><Magnet size={14} /></span>
          <div>
            <div className="setting-label">拖到屏幕顶部自动吸附</div>
            <div className="setting-sublabel">窗口拖到屏幕顶部松手后自动贴边</div>
          </div>
        </div>
        <button className={`toggle-switch ${settings.enable_top_snap ? 'on' : 'off'}`}
          role="switch"
          aria-checked={settings.enable_top_snap}
          aria-label="拖到屏幕顶部自动吸附"
          onClick={() => onUpdateSetting('enable_top_snap', settings.enable_top_snap ? 'false' : 'true')}>
          <div className="toggle-thumb" />
        </button>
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
    </>
  );
}
