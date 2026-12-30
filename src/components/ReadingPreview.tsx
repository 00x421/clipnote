// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ChevronLeft, ChevronRight, Copy, FolderOpen, Minus, Square, X } from 'lucide-react';
import * as api from '../hooks/useApi';
import type { ClipboardEntry } from '../types';
import type { Size } from '../utils/imageView';
import { buildSandboxedSrcDoc } from '../utils/repairHtml';
import { formatByteSize, getTypeLabel, splitFilePaths } from './clipboard/helpers';
import CodeBlock from './CodeBlock';

const win = getCurrentWindow();

export function ReadingPreview({ id, index, count, move, dismiss, prepare, paste }: {
  id: number; index: number; count: number; move: (index: number) => void;
  dismiss: () => void; prepare: (image: Size) => Promise<void>; paste: () => void;
}) {
  const [entry, setEntry] = useState<ClipboardEntry>();
  const [files, setFiles] = useState<api.FileInfo[]>([]);
  const [plain, setPlain] = useState(false);
  const [font, setFont] = useState(15);
  const [status, setStatus] = useState('');
  const isFile = entry && ['file','files','video','audio'].includes(entry.content_type);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try { await prepare({ w: 720, h: 510 }); } catch { /* retain current bounds */ }
      if (cancelled) return;
      await win.show();
      if (cancelled) return;
      await win.setFocus();
      const row = await api.getClipboardDetail(id);
      if (cancelled) return;
      setEntry(row);
      if (['file','files','audio','video'].includes(row.content_type)) {
        const paths = await api.previewFiles(splitFilePaths(row.content));
        if (!cancelled) setFiles(paths);
      }
    }
    void load().catch(() => { if (!cancelled) setStatus('无法读取记录'); });
    return () => { cancelled = true; };
  }, [id]);

  async function copy() {
    if (!entry) return;
    const selected = window.getSelection()?.toString();
    try {
      if (selected) await api.setClipboardContent(selected);
      else if (isFile) await api.setClipboardFiles(splitFilePaths(entry.content));
      else if (entry.html_content && !plain) await api.setClipboardHtml(entry.html_content, entry.content);
      else await api.setClipboardContent(entry.content);
      setStatus('已复制');
    } catch { setStatus('复制失败'); }
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.isComposing || e.repeat || e.defaultPrevented) return;
      if (e.key === 'Escape' || e.key === ' ') dismiss();
      else if (e.key === 'ArrowLeft' && index) move(index - 1);
      else if (e.key === 'ArrowRight' && index + 1 < count) move(index + 1);
      else if (e.ctrlKey && e.key.toLowerCase() === 'c') void copy();
      else return;
      e.preventDefault();
    };
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      setFont(f => Math.min(36, Math.max(11, f - Math.sign(e.deltaY))));
    };
    window.addEventListener('keydown', key);
    window.addEventListener('wheel', wheel, { passive: false });
    return () => {
      window.removeEventListener('keydown', key);
      window.removeEventListener('wheel', wheel);
    };
  }, [entry, plain, index]);

  return <main className="viewer reading">
    <header data-tauri-drag-region>
      <span>{entry ? getTypeLabel(entry.content_type) : '内容'}预览</span>
      <small>{index + 1} / {count}</small>
      <button title="最小化" onClick={() => win.minimize()}><Minus /></button>
      <button title="最大化 / 还原" onClick={() => win.toggleMaximize()}><Square /></button>
      <button title="关闭" onClick={dismiss}><X /></button>
    </header>
    <section style={{ fontSize: font }}>
      {!entry ? status || '加载中…' : isFile ? files.map((file, i) =>
        <article key={i}>
          <div>{file.path}</div>
          <small>{file.size === null ? '文件不可用' : file.folder ? '文件夹' : formatByteSize(file.size)}
            {file.modified && ' · ' + new Date(file.modified * 1000).toLocaleString('zh-CN')}</small>
          <div>
            <button disabled={file.size === null} onClick={() => api.openFile(file.path).catch(() => setStatus('打开失败'))}>打开</button>
            <button title="打开所在位置" disabled={file.size === null} onClick={() =>
              api.openContent(file.path, 'files').catch(() => setStatus('打开失败'))}><FolderOpen /></button>
          </div>
        </article>) :
        entry.content_type === 'code' ? <CodeBlock content={entry.content} /> :
        entry.html_content && !plain ?
          <iframe sandbox="" title="富文本预览" srcDoc={buildSandboxedSrcDoc(entry.html_content).replace('<head>',
            '<head><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; img-src data:">')} /> :
          <>
            {entry.content_type === 'url' && <h2>{entry.link_title}</h2>}
            <div style={{ whiteSpace: 'pre-wrap' }}>{entry.content}</div>
          </>}
    </section>
    <footer>
      <button title="上一条" disabled={!index} onClick={() => move(index - 1)}><ChevronLeft /></button>
      <button title="下一条" disabled={index + 1 >= count} onClick={() => move(index + 1)}><ChevronRight /></button>
      <small>{status || entry?.source_app}</small>
      {entry?.html_content && <button onClick={() => setPlain(!plain)}>{plain ? '原排版' : '纯文本'}</button>}
      {entry?.content_type === 'url' && <button onClick={() => api.openContent(entry.content, 'url').catch(() => setStatus('打开失败'))}>打开</button>}
      <button disabled={!entry} title="复制" onClick={copy}><Copy /></button>
      <button disabled={!entry} onClick={paste}>粘贴</button>
    </footer>
  </main>;
}
