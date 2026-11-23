import { Palette, Settings, ClipboardList, Keyboard, Shield, Database, Cloud, Info, Radio } from 'lucide-react';
import type { Settings as SettingsType } from '../types';
import {
  SettingsGroup,
  AppearanceGroup,
  GeneralGroup,
  ClipboardGroup,
  PrivacyGroup,
  DataManagementGroup,
  CloudSyncGroup,
  LiveSyncGroup,
  AboutGroup,
} from './settings';

interface SettingsPanelProps {
  settings: SettingsType;
  onUpdateSetting: (key: string, value: string) => void;
  onEnterSnap?: () => void;
}

export default function SettingsPanel({ settings, onUpdateSetting, onEnterSnap }: SettingsPanelProps) {
  return (
    <div className="settings-page">
      <SettingsGroup title="外观" icon={<Palette size={14} />} defaultOpen={true}>
        <AppearanceGroup settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup title="通用" icon={<Settings size={14} />} defaultOpen={true}>
        <GeneralGroup settings={settings} onUpdateSetting={onUpdateSetting} onEnterSnap={onEnterSnap} />
      </SettingsGroup>

      <SettingsGroup title="剪贴板" icon={<ClipboardList size={14} />} defaultOpen={false}>
        <ClipboardGroup settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup title="隐私" icon={<Shield size={14} />} defaultOpen={false}>
        <PrivacyGroup settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup title="数据管理" icon={<Database size={14} />} defaultOpen={false}>
        <DataManagementGroup />
      </SettingsGroup>

      <SettingsGroup title="实时同步" icon={<Radio size={14} />} defaultOpen={false}>
        <LiveSyncGroup />
      </SettingsGroup>

      <SettingsGroup title="云端同步（WebDAV）" icon={<Cloud size={14} />} defaultOpen={false}>
        <CloudSyncGroup settings={settings} onUpdateSetting={onUpdateSetting} />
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

      <SettingsGroup title="关于" icon={<Info size={14} />} defaultOpen={false}>
        <AboutGroup />
      </SettingsGroup>
    </div>
  );
}
