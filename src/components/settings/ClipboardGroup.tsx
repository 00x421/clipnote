// SPDX-License-Identifier: GPL-3.0-or-later
import { Copy, Timer, Hash, ListOrdered } from 'lucide-react';
import type { Settings as SettingsType } from '../../types';
import NumberInput from './NumberInput';

const retentionOptions = [
  { value: '1', label: '1天' },
  { value: '3', label: '3天' },
  { value: '7', label: '7天' },
  { value: '30', label: '30天' },
  { value: '0', label: '永久' },
];

interface ClipboardGroupProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
}

export function ClipboardGroup({ settings, onUpdateSetting }: ClipboardGroupProps) {
  return (
    <>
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
        <NumberInput
          value={settings.max_history} min={100} max={10000} width={80}
          ariaLabel="最大历史条数"
          onCommit={v => onUpdateSetting('max_history', v)} />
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
    </>
  );
}
