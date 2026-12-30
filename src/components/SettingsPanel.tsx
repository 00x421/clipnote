// SPDX-License-Identifier: GPL-3.0-or-later
import { BackupCenter } from './settings/BackupCenter';
import { useState } from 'react';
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
  const [expanded, setExpanded] = useState(['外观', '通用']);
  function group(title: string) {
    return {
      title,
      open: expanded.includes(title),
      onToggle: () => setExpanded(prev => prev.includes(title)
        ? prev.filter(item => item !== title)
        : [...prev, title]),
    };
  }

  return (
    <div className="settings-page">
      <div className="settings-heading">
        <h2>设置</h2>
      </div>
      <SettingsGroup {...group('外观')} icon={<Palette size={14} />}>
        <AppearanceGroup settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup {...group('通用')} icon={<Settings size={14} />}>
        <GeneralGroup settings={settings} onUpdateSetting={onUpdateSetting} onEnterSnap={onEnterSnap} />
      </SettingsGroup>

      <SettingsGroup {...group('剪贴板')} icon={<ClipboardList size={14} />}>
        <ClipboardGroup settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup {...group('隐私')} icon={<Shield size={14} />}>
        <PrivacyGroup settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup {...group('数据管理')} icon={<Database size={14} />}>
        <DataManagementGroup />
      </SettingsGroup>

      <SettingsGroup {...group('备份与恢复')} icon={<Database size={14} />}>
        <BackupCenter open={expanded.includes('备份与恢复')} settings={settings}
          configure={() => {
            setExpanded(prev => [...new Set([...prev, '坚果云与 WebDAV'])]);
            requestAnimationFrame(() => document.getElementById('webdav-account')?.focus());
          }} />
      </SettingsGroup>

      <SettingsGroup {...group('坚果云与 WebDAV')} icon={<Cloud size={14} />}>
        <CloudSyncGroup open={expanded.includes('坚果云与 WebDAV')} settings={settings} onUpdateSetting={onUpdateSetting} />
      </SettingsGroup>

      <SettingsGroup {...group('高级 · 自建服务器')} icon={<Radio size={14} />}>
        <LiveSyncGroup open={expanded.includes('高级 · 自建服务器')} />
      </SettingsGroup>

      <SettingsGroup {...group('键盘导航')} icon={<Keyboard size={14} />}>
        <div className="shortcut-list">
          <div className="shortcut-row"><span className="shortcut-desc">上下移动焦点</span><span className="shortcut-keys"><kbd>↑</kbd><kbd>↓</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">粘贴当前条目</span><span className="shortcut-keys"><kbd>Enter</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">删除选中记录</span><span className="shortcut-keys"><kbd>Delete</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">撤销删除（主面板提示期间）</span><span className="shortcut-keys"><kbd>Ctrl</kbd> + <kbd>Z</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">快速预览或关闭</span><span className="shortcut-keys"><kbd>Space</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">图片贴到桌面</span><span className="shortcut-keys"><kbd>Ctrl</kbd> + <kbd>T</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">清除选中 / 隐藏窗口</span><span className="shortcut-keys"><kbd>Esc</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">聚焦搜索框</span><span className="shortcut-keys"><kbd>/</kbd> <span className="shortcut-or">或</span> <kbd>Ctrl</kbd><kbd>F</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">保存短语</span><span className="shortcut-keys"><kbd>Ctrl</kbd><kbd>Enter</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">全选</span><span className="shortcut-keys"><kbd>Ctrl</kbd><kbd>A</kbd></span></div>
          <div className="shortcut-row"><span className="shortcut-desc">快速粘贴置顶项</span><span className="shortcut-keys"><kbd>Alt</kbd><kbd>1</kbd>~<kbd>9</kbd></span></div>
        </div>
      </SettingsGroup>

      <SettingsGroup {...group('关于')} icon={<Info size={14} />}>
        <AboutGroup />
      </SettingsGroup>
    </div>
  );
}
