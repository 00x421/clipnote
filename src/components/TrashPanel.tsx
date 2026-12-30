// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from 'react';
import { Pin, RotateCcw, Trash2 } from 'lucide-react';
import { Virtuoso } from 'react-virtuoso';
import { imagePreview, listTrash, purgeTrash, restoreTrash, type TrashItem } from '../hooks/useApi';
import { getTypeLabel } from './clipboard/helpers';
import './trash.css';

function Thumbnail({ id }: { id: number }) {
  const [src, setSrc] = useState('');
  useEffect(() => {
    let closed = false;
    let url = '';
    void imagePreview(id, false, true).then(data => {
      if (closed || data.byteLength <= 8) return;
      url = URL.createObjectURL(new Blob([new Uint8Array(data, 8)], { type: 'image/png' }));
      setSrc(url);
    }).catch(() => { /* The text label remains usable if the original is missing. */ });
    return () => { closed = true; if (url) URL.revokeObjectURL(url); };
  }, [id]);
  return src ? <img width={44} height={36} src={src} alt="" /> : null;
}

export function TrashPanel() {
  const [rows, setRows] = useState<TrashItem[]>([]);
  const [selected, setSelected] = useState(new Set<number>());
  const [busy, setBusy] = useState(true);
  const [message, setMessage] = useState('');
  const [failed, setFailed] = useState(false);

  async function refresh() {
    setBusy(true);
    try {
      setRows(await listTrash());
      setSelected(new Set());
      setFailed(false);
    } catch { setFailed(true); }
    finally { setBusy(false); }
  }
  useEffect(() => { void refresh(); }, []);

  async function apply(ids: number[], permanent = false) {
    if (!ids.length || busy) return;
    if (permanent && !window.confirm('永久删除这 ' + ids.length + ' 条记录？此操作无法恢复。')) return;
    setBusy(true);
    setMessage('');
    try {
      if (permanent) await purgeTrash(ids);
      else {
        const restored = await restoreTrash(ids);
        setMessage('已恢复 ' + restored + ' 条' +
          (restored < ids.length ? '，其余记录已存在或已过期' : ''));
      }
      await refresh();
    } catch { setBusy(false); }
  }

  return <section className="trash-panel">
    <header>
      <h2>回收站</h2>
      <button className="win-btn" disabled={busy || !rows.length}
        onClick={() => apply(rows.map(r => r.id), true)}>清空回收站</button>
    </header>
    <p role="status">{message || '记录保留 7 天，到期后自动清除'}</p>
    {failed ? <button className="win-btn" onClick={refresh}>重新加载</button> :
      !rows.length ? <div className="trash-empty">{busy ? '正在加载…' : '回收站为空'}</div> :
      <>
        <div className="trash-controls">
          <label><input type="checkbox" checked={selected.size === rows.length} disabled={busy}
            onChange={e => setSelected(new Set(e.target.checked ? rows.map(r => r.id) : []))} />
            全选（{selected.size || rows.length}）</label>
          <button disabled={busy || !selected.size} onClick={() => apply([...selected])}>恢复选中</button>
          <button disabled={busy || !selected.size} onClick={() => apply([...selected], true)}>永久删除</button>
        </div>
        <Virtuoso style={{ flex: 1 }} data={rows} computeItemKey={(_, row) => row.id}
          itemContent={(_, row) => <div className="trash-row">
            <input type="checkbox" aria-label="选择记录" checked={selected.has(row.id)} disabled={busy}
              onChange={() => setSelected(prev => {
                const next = new Set(prev);
                if (next.has(row.id)) next.delete(row.id);
                else next.add(row.id);
                return next;
              })} />
            {row.content_type === 'image' && <Thumbnail id={row.id} />}
            <div className="trash-detail">
              <small>{row.is_pinned && <Pin size={11} />} {getTypeLabel(row.content_type)} · {row.source_app}
                {' · '}{new Date(row.deleted_at * 1000).toLocaleString('zh-CN')} 删除</small>
              <div>{row.preview.startsWith('data:image/') ? '图片' : row.preview || getTypeLabel(row.content_type)}</div>
            </div>
            <button className="icon-btn" title="恢复" disabled={busy} onClick={() => apply([row.id])}><RotateCcw size={15} /></button>
            <button className="icon-btn" title="永久删除" disabled={busy} onClick={() => apply([row.id], true)}><Trash2 size={15} /></button>
          </div>} />
      </>}
  </section>;
}
