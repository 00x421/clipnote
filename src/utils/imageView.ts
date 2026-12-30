// SPDX-License-Identifier: GPL-3.0-or-later
export type Size = { w: number; h: number };
export type View = { scale: number; x: number; y: number };

export function fit(image: Size, area: Size): View {
  return { scale: Math.min(1, area.w / image.w, area.h / image.h), x: 0, y: 0 };
}

export function constrain(view: View, image: Size, area: Size): View {
  const clamp = (n: number, overflow: number) => {
    if (overflow <= 0) return 0;
    const limit = overflow / 2;
    return Math.max(-limit, Math.min(n, limit));
  };
  return { scale: view.scale, x: clamp(view.x, image.w * view.scale - area.w),
    y: clamp(view.y, image.h * view.scale - area.h) };
}

export function zoom(view: View, image: Size, area: Size, target: number, x = 0, y = 0) {
  // Long screenshots may already fit below 10%. Allow further zooming out.
  const minimum = Math.min(0.1, fit(image, area).scale / 2);
  const scale = Math.min(16, Math.max(minimum, target));
  const ratio = scale / view.scale;
  return constrain({ scale, x: x + (view.x - x) * ratio, y: y + (view.y - y) * ratio }, image, area);
}
