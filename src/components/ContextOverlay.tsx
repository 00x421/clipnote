import { ClipboardCopy, Pin, Trash2 } from 'lucide-react';

interface ContextMenuProps {
  x: number;
  y: number;
  selectedCount: number;
  isPinned: boolean;
  onCopy: () => void;
  onTogglePin: () => void;
  onDelete: () => void;
  onClose: () => void;
}

export default function ContextMenu({
  x, y, selectedCount, isPinned,
  onCopy, onTogglePin, onDelete, onClose,
}: ContextMenuProps) {
  return (
    <>
      <div className="ctx-overlay" onClick={onClose} onContextMenu={onClose} />
      <div className="ctx-menu" role="menu" style={{ left: x, top: y }}>
        {selectedCount <= 1 && <>
          <div className="ctx-item" role="menuitem" onClick={onCopy}>
            <ClipboardCopy size={14} className="ctx-icon" /> <span>复制</span>
          </div>
          <div className="ctx-div" />
          <div className="ctx-item" role="menuitem" onClick={onTogglePin}>
            <Pin size={14} className="ctx-icon" /> <span>{isPinned ? '取消置顶' : '置顶'}</span>
          </div>
          <div className="ctx-div" />
        </>}
        <div className="ctx-item danger" role="menuitem" onClick={onDelete}>
          <Trash2 size={14} className="ctx-icon" /> <span>{selectedCount > 1 ? `删除 ${selectedCount} 条` : '删除'}</span>
        </div>
      </div>
    </>
  );
}
