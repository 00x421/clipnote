import { ShieldCheck, Eye, Mail } from 'lucide-react';
import type { Settings as SettingsType } from '../../types';
import { CustomPatternsRow } from './CustomPatternsRow';

interface PrivacyGroupProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
}

export function PrivacyGroup({ settings, onUpdateSetting }: PrivacyGroupProps) {
  return (
    <>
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
    </>
  );
}
