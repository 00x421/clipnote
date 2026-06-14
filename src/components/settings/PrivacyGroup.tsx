import { useMemo } from 'react';
import { ShieldCheck, Eye } from 'lucide-react';
import type { Settings as SettingsType } from '../../types';
import { CustomPatternsRow } from './CustomPatternsRow';

const PRIVACY_CATEGORIES: Array<{ id: string; label: string }> = [
  { id: 'private_key', label: '私钥' },
  { id: 'api_key', label: 'API Key / Token' },
  { id: 'key_value', label: '密钥键值对' },
  { id: 'credit_card', label: '信用卡号' },
  { id: 'email', label: '邮箱' },
  { id: 'cn_phone', label: '中国手机号' },
  { id: 'intl_phone', label: '国际号码' },
  { id: 'landline', label: '座机' },
  { id: 'cn_id', label: '身份证' },
  { id: 'ipv4', label: 'IPv4 地址' },
  { id: 'password_like', label: '强密码风格' },
  { id: 'custom', label: '自定义规则' },
];

interface PrivacyGroupProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
}

export function PrivacyGroup({ settings, onUpdateSetting }: PrivacyGroupProps) {
  const enabled = useMemo<string[]>(() => {
    try { return JSON.parse(settings.privacy_categories || '[]'); } catch { return []; }
  }, [settings.privacy_categories]);

  const toggleCategory = (id: string) => {
    const next = enabled.includes(id)
      ? enabled.filter(c => c !== id)
      : [...enabled, id];
    onUpdateSetting('privacy_categories', JSON.stringify(next));
  };

  return (
    <>
      <div className="setting-row" style={{ flexDirection: 'column', alignItems: 'stretch', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className="setting-row-icon"><ShieldCheck size={14} /></span>
          <div>
            <div className="setting-label">隐私遮盖类别</div>
            <div className="setting-sublabel">点击启用需要自动遮盖的内容类型</div>
          </div>
        </div>
        <div className="privacy-chips">
          {PRIVACY_CATEGORIES.map(cat => (
            <button
              key={cat.id}
              type="button"
              className={`privacy-chip${enabled.includes(cat.id) ? ' active' : ''}`}
              onClick={() => toggleCategory(cat.id)}
              aria-pressed={enabled.includes(cat.id)}
            >
              {cat.label}
            </button>
          ))}
        </div>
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
      <CustomPatternsRow patterns={settings.custom_sensitive_patterns} onUpdateSetting={onUpdateSetting} />
    </>
  );
}
