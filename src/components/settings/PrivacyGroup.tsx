import { useEffect, useMemo, useState } from 'react';
import { ShieldCheck, Eye } from 'lucide-react';
import type { Settings as SettingsType } from '../../types';
import { CustomPatternsRow } from './CustomPatternsRow';
import { ExcludedAppsRow } from './ExcludedAppsRow';
import { getPrivacyCategoryIds } from '../../hooks/useApi';

// Display labels for known category IDs. The authoritative ID list comes
// from the backend (sensitive_detector::PRIVACY_CATEGORY_IDS) — see the
// useEffect below — so this map only handles i18n/labels. Unknown IDs
// (added in backend but not yet labeled here) fall back to the raw ID
// string, making drift immediately visible.
const PRIVACY_CATEGORY_LABELS: Record<string, string> = {
  private_key: '私钥',
  api_key: 'API Key / Token',
  key_value: '密钥键值对',
  credit_card: '信用卡号',
  email: '邮箱',
  cn_phone: '中国手机号',
  intl_phone: '国际号码',
  landline: '座机',
  cn_id: '身份证',
  ipv4: 'IPv4 地址',
  password_like: '强密码风格',
  custom: '自定义规则',
};

interface PrivacyGroupProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
}

export function PrivacyGroup({ settings, onUpdateSetting }: PrivacyGroupProps) {
  const enabled = useMemo<string[]>(() => {
    try { return JSON.parse(settings.privacy_categories || '[]'); } catch { return []; }
  }, [settings.privacy_categories]);

  // Fetch the authoritative category ID list from backend on mount so
  // adding a new category in Rust automatically renders a chip here.
  const [categoryIds, setCategoryIds] = useState<string[]>(
    () => Object.keys(PRIVACY_CATEGORY_LABELS),
  );
  useEffect(() => {
    let cancelled = false;
    getPrivacyCategoryIds()
      .then(ids => { if (!cancelled && ids.length > 0) setCategoryIds(ids); })
      .catch(() => { /* keep fallback list on error */ });
    return () => { cancelled = true; };
  }, []);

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
          {categoryIds.map(id => (
            <button
              key={id}
              type="button"
              className={`privacy-chip${enabled.includes(id) ? ' active' : ''}`}
              onClick={() => toggleCategory(id)}
              aria-pressed={enabled.includes(id)}
            >
              {PRIVACY_CATEGORY_LABELS[id] ?? id}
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
      <ExcludedAppsRow value={settings.excluded_apps} onUpdateSetting={onUpdateSetting} />
    </>
  );
}
