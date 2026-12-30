// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { getCurrentWindow, PhysicalPosition, PhysicalSize } from '@tauri-apps/api/window';
import { ChevronLeft, ChevronRight, Copy, Download, Maximize, Minus, Plus, Pin, Square, X } from 'lucide-react';
import type { PreviewRequest } from '../hooks/useImageViewer';
import { pinPicture, originalImage, saveOriginalImage, setClipboardImage } from '../hooks/useApi';
import { fit, constrain, zoom, type Size, type View } from '../utils/imageView';
import { ReadingPreview } from './ReadingPreview';
import '../styles/viewer.css';

const win = getCurrentWindow();
const bus = new BroadcastChannel('clipnote-image-viewer');
const area = () => ({ w: innerWidth, h: innerHeight - 38 });
const close = async () => {
  await win.hide();
  bus.postMessage('closed');
};

async function place(request: PreviewRequest, image: Size) {
  const monitor = request.monitor;
  if (!monitor) return;
  const { position, size } = monitor.workArea;
  const dpi = monitor.scaleFactor;
  const maxW = size.width * .85, maxH = size.height * .85;
  const scale = Math.min(dpi, maxW / image.w, (maxH - 38 * dpi) / image.h);
  const w = Math.round(Math.min(maxW, Math.max(360 * dpi, image.w * scale)));
  const h = Math.round(Math.min(maxH, Math.max(280 * dpi, image.h * scale + 38 * dpi)));
  await win.unminimize();
  if (await win.isMaximized()) await win.unmaximize();
  await win.setPosition(new PhysicalPosition(Math.round(position.x + (size.width - w) / 2),
    Math.round(position.y + (size.height - h) / 2)));
  await win.setSize(new PhysicalSize(w, h));
}

export default function ImageViewer() {
  const [request, setRequest] = useState<PreviewRequest>();
  const [index, setIndex] = useState(0);
  const first = useRef(true);
  const revision = useRef(0);
  const dismiss = () => { setRequest(undefined); void close(); };
  useEffect(() => {
    bus.onmessage = ({ data }: MessageEvent<PreviewRequest>) => {
      revision.current++;
      first.current = true;
      document.documentElement.classList.toggle('dark', data.dark);
      setRequest(data);
      setIndex(data.index);
      bus.postMessage('received');
    };
    const off = win.onCloseRequested(event => { event.preventDefault(); dismiss(); });
    bus.postMessage('ready');
    return () => { void off.then(fn => fn()); };
  }, []);
  if (!request) return null;
  const id = request.ids[index];
  const prepare = async (image: Size) => {
      if (first.current) {
        first.current = false;
        await place(request, image);
      }
  };
  const props = { id, index, count: request.ids.length, dismiss, move: setIndex, prepare };
  const key = revision.current + ':' + id;
  return request.images.includes(id) ? <Picture key={key} {...props} /> : <ReadingPreview key={key} {...props} paste={async () => {
    setRequest(undefined);
    await win.hide();
    bus.postMessage({ paste: id });
  }} />;
}

function Picture({ id, index, count, move, dismiss, prepare }: {
  id: number; index: number; count: number; move: (index: number) => void;
  dismiss: () => void; prepare: (image: Size) => Promise<void>;
}) {
  const [source, setSource] = useState('');
  const [image, setImage] = useState<Size>();
  const [view, setView] = useState<View>({ x: 0, y: 0, scale: 1 });
  const [failed, setFailed] = useState(false);
  const [notice, setNotice] = useState('');
  const [idle, setIdle] = useState(false);
  const drag = useRef<{ x: number; y: number } | null>(null);
  const timer = useRef(0);
  const toast = useRef(0);
  const fitting = useRef(true);
  const wake = () => {
    setIdle(false);
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setIdle(true), 2200);
  };
  const reset = () => {
    fitting.current = true;
    if (image) setView(fit(image, area()));
  };
  const change = (factor: number, x = 0, y = 0) => {
    if (!image) return;
    fitting.current = false;
    setView(v => zoom(v, image, area(), v.scale * factor, x, y));
  };
  const pin = async () => {
    try { await pinPicture(id); dismiss(); }
    catch { setNotice('贴图失败'); }
  };
  const action = async (save: boolean) => {
    if (!source || failed) return;
    try {
      if (save) {
        if (!await saveOriginalImage(id)) return;
      } else await setClipboardImage(source);
      setNotice(save ? '已保存' : '已复制原图');
    } catch { setNotice(save ? '保存失败' : '复制失败'); }
    clearTimeout(toast.current);
    toast.current = window.setTimeout(() => setNotice(''), 1500);
  };

  useEffect(() => {
    let cancelled = false;
    const img = new Image();
    async function load() {
      let original = '';
      try {
        original = await originalImage(id);
        if (cancelled) return;
        img.src = original.startsWith('data:') ? original : convertFileSrc(original);
        await img.decode();
      } catch { original = ''; }
      if (cancelled) return;
      const size = original ? { w: img.naturalWidth, h: img.naturalHeight } : { w: 520, h: 320 };
      try { await prepare(size); } catch { /* Keep the last usable window bounds. */ }
      if (cancelled) return;
      if (original) {
        setSource(original);
        setImage(size);
        setView(fit(size, area()));
      } else setFailed(true);
      await win.show();
      if (!cancelled) { await win.setFocus(); wake(); }
    }
    void load().catch(() => {
      if (!cancelled) {
        setFailed(true);
        bus.postMessage('failed');
      }
    });
    return () => {
      cancelled = true;
      img.removeAttribute('src');
      clearTimeout(timer.current);
      clearTimeout(toast.current);
    };
  }, [id]);

  useEffect(() => {
    const resize = () => {
      if (image) setView(v => fitting.current ? fit(image, area()) : constrain(v, image, area()));
    };
    const keys = (e: KeyboardEvent) => {
      if (e.isComposing || e.repeat) return;
      if (e.key === 'Escape' || e.key === ' ') dismiss();
      else if (e.ctrlKey && e.key.toLowerCase() === 't') void pin();
      else if (e.key === 'ArrowLeft' && index > 0) move(index - 1);
      else if (e.key === 'ArrowRight' && index + 1 < count) move(index + 1);
      else if (e.ctrlKey && e.key === '0') reset();
      else if (e.ctrlKey && e.key.toLowerCase() === 'c') void action(false);
      else if (e.ctrlKey && e.key.toLowerCase() === 's') void action(true);
      else return;
      e.preventDefault();
    };
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      change(Math.exp(-Math.sign(e.deltaY) * .18), e.clientX - innerWidth / 2, e.clientY - 38 - area().h / 2);
      wake();
    };
    window.addEventListener('wheel', wheel, { passive: false });
    window.addEventListener('keydown', keys);
    window.addEventListener('resize', resize);
    return () => {
      window.removeEventListener('wheel', wheel);
      window.removeEventListener('keydown', keys);
      window.removeEventListener('resize', resize);
    };
  }, [image, index, source, failed]);

  return <main className={'viewer' + (idle ? ' idle' : '')} onPointerMove={wake} onPointerDown={wake}>
    <header data-tauri-drag-region>
      <span>图片预览</span>
      {image && <small>{image.w} × {image.h}</small>}
      <button title="最小化" onClick={() => win.minimize()}><Minus /></button>
      <button title="最大化 / 还原" onClick={() => win.toggleMaximize()}><Square /></button>
      <button title="关闭 (Esc)" onClick={dismiss}><X /></button>
    </header>
    <div className="viewer-stage"
      onDoubleClick={e => view.scale === 1 ? reset() : change(1 / view.scale,
        e.clientX - innerWidth / 2, e.clientY - 38 - area().h / 2)}
      onPointerDown={e => {
        if (e.button !== 0) return;
        drag.current = { x: e.clientX, y: e.clientY };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onLostPointerCapture={() => { drag.current = null; }}
      onPointerMove={e => {
        if (!drag.current || !image) return;
        const dx = e.clientX - drag.current.x, dy = e.clientY - drag.current.y;
        drag.current = { x: e.clientX, y: e.clientY };
        setView(v => constrain({ ...v, x: v.x + dx, y: v.y + dy }, image, area()));
      }}>
      {image ? <img draggable={false} alt="剪贴板原图" src={source.startsWith('data:') ? source : convertFileSrc(source)}
        style={{ width: image.w, height: image.h, transform: 'translate(' + view.x + 'px,' + view.y + 'px) scale(' + view.scale + ')' }} />
        : failed ? '无法读取原图，图片可能已被移动或删除' : '正在加载…'}
    </div>
    {index > 0 && <button className="viewer-prev" title="上一张 (←)" onClick={() => move(index - 1)}><ChevronLeft /></button>}
    {index + 1 < count && <button className="viewer-next" title="下一张 (→)" onClick={() => move(index + 1)}><ChevronRight /></button>}
    {image && <nav>
      <button title="缩小" onClick={() => change(.8)}><Minus /></button>
      <output>{Math.round(view.scale * 1000) / 10}%</output>
      <button title="放大" onClick={() => change(1.25)}><Plus /></button>
      <button title="适应窗口 (Ctrl+0)" onClick={reset}><Maximize /></button>
      <button title="贴到桌面 (Ctrl+T)" onClick={pin}><Pin /></button>
      <button title="复制原图 (Ctrl+C)" onClick={() => action(false)}><Copy /></button>
      <button title="另存为 (Ctrl+S)" onClick={() => action(true)}><Download /></button>
    </nav>}
    {notice && <aside role="status">{notice}</aside>}
  </main>;
}
