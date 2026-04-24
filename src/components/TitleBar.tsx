import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Square, X, Maximize2 } from 'lucide-react';
import { useState } from 'react';

const appWindow = getCurrentWindow();

export default function TitleBar() {
  const [isMaximized, setIsMaximized] = useState(false);

  const handleMinimize = () => appWindow.minimize();

  const handleMaximize = async () => {
    const maximized = await appWindow.isMaximized();
    if (maximized) {
      await appWindow.unmaximize();
      setIsMaximized(false);
    } else {
      await appWindow.maximize();
      setIsMaximized(true);
    }
  };

  const handleClose = () => appWindow.hide();

  return (
    <div className="drag-region flex items-center justify-between h-10 px-3 bg-[var(--bg-secondary)] border-b border-[var(--border-color)]">
      <div className="flex items-center gap-2 no-drag">
        <span className="text-sm font-medium text-[var(--text-primary)]">剪记</span>
      </div>

      <div className="flex items-center gap-1 no-drag">
        <button
          onClick={handleMinimize}
          className="p-1.5 rounded hover:bg-[var(--bg-element)] transition-colors"
          title="最小化"
        >
          <Minus size={14} className="text-[var(--text-secondary)]" />
        </button>
        <button
          onClick={handleMaximize}
          className="p-1.5 rounded hover:bg-[var(--bg-element)] transition-colors"
          title={isMaximized ? "还原" : "最大化"}
        >
          {isMaximized ? (
            <Square size={12} className="text-[var(--text-secondary)]" />
          ) : (
            <Maximize2 size={12} className="text-[var(--text-secondary)]" />
          )}
        </button>
        <button
          onClick={handleClose}
          className="p-1.5 rounded hover:bg-red-500 hover:text-white transition-colors"
          title="关闭"
        >
          <X size={14} className="text-[var(--text-secondary)] hover:text-white" />
        </button>
      </div>
    </div>
  );
}