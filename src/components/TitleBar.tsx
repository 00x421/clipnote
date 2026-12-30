// SPDX-License-Identifier: GPL-3.0-or-later
import { PanelLeftClose, PanelLeftOpen, Lock, Unlock, Settings, Minus, Maximize2, X } from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { TabType } from '../types';

function getAppWindow() {
  return getCurrentWindow();
}

interface TitleBarProps {
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  windowPinned: boolean;
  onTogglePin: () => void;
  activeTab: TabType;
  onTabChange: (tab: TabType) => void;
  titleCompact: boolean;
}

export default function TitleBar({
  sidebarCollapsed, onToggleSidebar,
  windowPinned, onTogglePin,
  activeTab, onTabChange,
  titleCompact,
}: TitleBarProps) {
  return (
    <div className="titlebar" onMouseDown={e => {
      if ((e.target as HTMLElement).closest('.tb-right')) return;
      if (e.detail > 1) return;
      e.preventDefault();
      getAppWindow().startDragging();
    }} onDoubleClick={e => {
      if ((e.target as HTMLElement).closest('.tb-right')) return;
      getAppWindow().toggleMaximize();
    }}>
      <div className="tb-left">
        <div className="tb-title">
          <span>{titleCompact ? 'ClipNote' : 'ClipNote 剪记'}</span>
        </div>
      </div>
      <div className="tb-center" />
      <div className="tb-right">
        <button className={`tb-btn ${sidebarCollapsed ? '' : 'active'}`} title={sidebarCollapsed ? '显示侧边栏' : '隐藏侧边栏'} onClick={onToggleSidebar}>
          {sidebarCollapsed ? <PanelLeftOpen size={10} /> : <PanelLeftClose size={10} />}
        </button>
        <button className={`tb-btn ${windowPinned ? 'active' : ''}`} title={windowPinned ? '取消置顶' : '置顶窗口'} onClick={onTogglePin}>
          {windowPinned ? <Lock size={10} /> : <Unlock size={10} />}
        </button>
        <button className={`tb-btn ${activeTab === 'settings' ? 'active' : ''}`} title="设置" onClick={() => onTabChange(activeTab === 'settings' ? 'history' : 'settings')}>
          <Settings size={10} />
        </button>
        <button className="tb-btn" title="最小化" onClick={() => getAppWindow().minimize()}>
          <Minus size={10} />
        </button>
        <button className="tb-btn" title="最大化" onClick={() => getAppWindow().toggleMaximize()}>
          <Maximize2 size={10} />
        </button>
        <button className="tb-btn close" title="关闭" onClick={() => getAppWindow().close()}>
          <X size={10} />
        </button>
      </div>
    </div>
  );
}
