// SPDX-License-Identifier: GPL-3.0-or-later
import { useLayoutEffect, useRef, useState } from 'react';
import { X } from 'lucide-react';

interface Props {
  kind: 'group' | 'snippet';
  initial?: { content: string; title?: string | null };
  onSave: (value: string, title: string) => Promise<void>;
  onClose: () => void;
}

export default function LibraryDialog({ kind, initial, onSave, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [value, setValue] = useState(initial?.content ?? '');
  const [title, setTitle] = useState(initial?.title ?? '');
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const group = kind === 'group';
  const heading = group ? '新建分组' : initial ? '编辑短语' : '新建短语';

  useLayoutEffect(() => {
    const el = dialog.current!;
    el.showModal();
    el.querySelector<HTMLElement>(group ? 'input' : 'textarea')?.focus();
    return () => el.close();
  }, [group]);

  async function save() {
    if (pending || !value.trim()) return;
    setPending(true);
    setFailed(false);
    try {
      await onSave(value.trim(), title.trim());
    } catch {
      setPending(false);
      setFailed(true);
      return;
    }
    onClose();
  }

  return (
    <dialog ref={dialog} className="modal library-dialog" aria-label={heading}
      style={{ width: group ? 320 : 400 }}
      onCancel={e => { e.preventDefault(); if (!pending) onClose(); }}
      onKeyDown={e => {
        e.stopPropagation();
        if (e.nativeEvent.isComposing || e.key !== 'Enter') return;
        if (group ? e.target instanceof HTMLInputElement : e.ctrlKey) {
          e.preventDefault();
          void save();
        }
      }}>
      <div className="modal-header">
        <h2>{heading}</h2>
        <button className="win-btn icon-only" aria-label="关闭" disabled={pending} onClick={onClose}><X size={14} /></button>
      </div>
      <div className="modal-body">
        {group ? (
          <input className="win-input" aria-label="分组名称" placeholder="分组名称" readOnly={pending}
            value={value} onChange={e => setValue(e.target.value)} />
        ) : (
          <>
            <input className="win-input" aria-label="标题（可选）" placeholder="标题（可选）" readOnly={pending}
              value={title} onChange={e => setTitle(e.target.value)} />
            <textarea className="win-input" aria-label="短语内容" placeholder="输入短语内容" readOnly={pending}
              value={value} onChange={e => setValue(e.target.value)} />
          </>
        )}
        {failed && <div role="alert">保存失败，输入已保留，请重试。</div>}
      </div>
      <div className="library-actions">
        {!group && <span>Ctrl + Enter 保存</span>}
        <button className="win-btn" disabled={pending} onClick={onClose}>取消</button>
        <button className="win-btn accent" disabled={pending || !value.trim()} onClick={save}>
          {pending ? '保存中…' : initial ? '保存' : '创建'}
        </button>
      </div>
    </dialog>
  );
}
