// SPDX-License-Identifier: GPL-3.0-or-later
import { startDrag } from '@crabnebula/tauri-plugin-drag';
import { dragPaths, previewFiles } from '../hooks/useApi';

let dragging = false;
export const nativeDragging = () => dragging;
export const draggableType = (kind: string) => ['files', 'file', 'image', 'audio', 'video'].includes(kind);

function icon(count: number, image?: HTMLImageElement) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 72;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#486782';
  ctx.fillRect(8, 4, 52, 62);
  if (image?.naturalWidth) {
    const k = 62 / Math.max(image.naturalWidth, image.naturalHeight);
    ctx.drawImage(image, 5, 5, image.naturalWidth * k, image.naturalHeight * k);
  } else {
    ctx.fillStyle = 'white';
    for (const y of [20, 30, 40]) ctx.fillRect(18, y, 28, 3);
  }
  if (count > 1) {
    ctx.fillStyle = '#202124';
    ctx.fillRect(36, 47, 36, 25);
    ctx.fillStyle = 'white';
    ctx.font = '14px sans-serif';
    ctx.textAlign = 'center';
    ctx.fillText(String(count), 54, 65);
  }
  return canvas.toDataURL();
}

export async function dragOut(source: number[] | string, image?: HTMLImageElement) {
  if (dragging) return;
  dragging = true;
  try {
    const paths = typeof source === 'string' ? [source] : await dragPaths(source);
    if (typeof source === 'string' && (await previewFiles(paths))[0]?.size == null) {
      window.dispatchEvent(new CustomEvent('app-error', { detail: '原文件不存在或无法访问' }));
      return;
    }
    let preview: string;
    try { preview = icon(paths.length, image); } catch { preview = icon(paths.length); }
    await startDrag({ item: [...new Set(paths)], icon: preview, mode: 'copy' });
  } catch (err) {
    console.warn('Native drag failed', err);
  } finally { dragging = false; }
}

// Capture before dnd-kit sees the gesture. A click below threshold still selects the card.
export function fileGesture(e: React.PointerEvent<HTMLElement>, source: () => number[] | string) {
  if (e.button !== 0 || e.pointerType !== 'mouse' || e.ctrlKey || e.shiftKey ||
    (e.target as Element).closest('button, input, a, textarea')) return;
  e.stopPropagation();
  const node = e.currentTarget;
  const { pointerId, clientX, clientY } = e;
  node.setPointerCapture(pointerId);
  const prevent = (event: Event) => event.preventDefault();
  const end = () => {
    node.removeEventListener('pointermove', move);
    node.removeEventListener('lostpointercapture', end);
    node.removeEventListener('dragstart', prevent);
  };
  const move = (event: PointerEvent) => {
    if (event.pointerId !== pointerId || Math.hypot(event.clientX - clientX, event.clientY - clientY) < 6) return;
    // Keep `dragstart` prevented until dragOut settles: the native drag begins
    // asynchronously, and Chromium would otherwise start its own HTML5 drag
    // from the image inside the card while ours is still being prepared.
    node.removeEventListener('pointermove', move);
    const block = (click: MouseEvent) => { click.preventDefault(); click.stopPropagation(); };
    node.addEventListener('click', block, { capture: true, once: true });
    void dragOut(source(), node.querySelector('img') ?? undefined).finally(() => {
      setTimeout(() => { node.removeEventListener('click', block, true); end(); }, 0);
    });
  };
  node.addEventListener('dragstart', prevent);
  node.addEventListener('pointermove', move);
  node.addEventListener('lostpointercapture', end);
}
