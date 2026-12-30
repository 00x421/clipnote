// SPDX-License-Identifier: GPL-3.0-or-later
import { useLayoutEffect, useRef } from 'react';
import { ClipboardCopy, Pin, Trash2, PanelsTopLeft } from 'lucide-react';

interface ContextMenuProps {
  x: number;
  y: number;
  selectedCount: number;
  isPinned: boolean;
  onCopy: () => void;
  onDesktopPin?: () => void;
  onTogglePin: () => void;
  onDelete: () => void;
  onClose: () => void;
}

export default function ContextMenu({
  x, y, selectedCount, isPinned,
  onCopy, onDesktopPin, onTogglePin, onDelete, onClose,
}: ContextMenuProps) {
  const menu = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = menu.current!;
    const previous = document.activeElement;
    function position() {
      el.style.left = Math.max(8, Math.min(x, window.innerWidth - el.offsetWidth - 8)) + 'px';
      el.style.top = Math.max(8, Math.min(y, window.innerHeight - el.offsetHeight - 8)) + 'px';
    }
    position();
    el.querySelector('button')?.focus({ preventScroll: true });
    window.addEventListener('resize', position);
    return () => {
      window.removeEventListener('resize', position);
      if (previous instanceof HTMLElement && el.contains(document.activeElement)) previous.focus({ preventScroll: true });
    };
  }, [x, y, selectedCount]);

  return (
    <>
      <div className="ctx-overlay" onClick={onClose} onContextMenu={e => { e.preventDefault(); onClose(); }} />
      <div ref={menu} className="ctx-menu" role="menu" aria-label="记录操作"
        onKeyDown={e => {
          e.stopPropagation();
          if (e.nativeEvent.isComposing) return;
          const buttons = Array.from(e.currentTarget.querySelectorAll('button'));
          const i = buttons.findIndex(b => b === document.activeElement);
          const n = buttons.length;
          switch (e.key) {
            case 'Escape': case 'Tab': onClose(); break;
            case 'ArrowDown': buttons[(i + 1) % n].focus(); break;
            case 'ArrowUp': buttons[(i + n - 1) % n].focus(); break;
            case 'Home': buttons[0].focus(); break;
            case 'End': buttons[n - 1].focus(); break;
            case 'Delete': if (!e.repeat) onDelete(); break;
            default: return;
          }
          e.preventDefault();
        }}>
        {selectedCount <= 1 && <>
          <button type="button" className="ctx-item" role="menuitem" onClick={onCopy}>
            <ClipboardCopy size={14} className="ctx-icon" /> <span>复制</span>
          </button>
          {onDesktopPin && <button type="button" className="ctx-item" role="menuitem" onClick={onDesktopPin}>
            <PanelsTopLeft size={14} className="ctx-icon" /> 贴到桌面 <span className="ck">Ctrl+T</span>
          </button>}
          <div className="ctx-div" />
          <button type="button" className="ctx-item" role="menuitem" onClick={onTogglePin}>
            <Pin size={14} className="ctx-icon" /> <span>{isPinned ? '取消置顶' : '置顶'}</span>
          </button>
          <div className="ctx-div" />
        </>}
        <button type="button" className="ctx-item danger" role="menuitem" onClick={onDelete}>
          <Trash2 size={14} className="ctx-icon" /> <span>{selectedCount > 1 ? `删除 ${selectedCount} 条` : '删除'}</span><span className="ck">Del</span>
        </button>
      </div>
    </>
  );
}
