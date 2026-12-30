// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, it } from 'vitest';
import { fit, zoom, constrain } from '../imageView';

const area = { w: 800, h: 600 };
const image = { w: 1600, h: 1200 };

it('fits long and wide captures without upscaling small images', () => {
  expect(fit({ w: 400, h: 12000 }, area).scale).toBe(.05);
  expect(fit({ w: 3200, h: 400 }, area).scale).toBe(.25);
  expect(fit({ w: 32, h: 32 }, area).scale).toBe(1);
});

it('keeps the pointer over the same pixel and recenters at fit', () => {
  const enlarged = zoom(fit(image, area), image, area, 1, 100, -80);
  expect(enlarged).toEqual({ scale: 1, x: -100, y: 80 });
  expect(zoom(enlarged, image, area, .5)).toEqual(fit(image, area));
});

it('limits panning to the visible bounds', () => {
  expect(constrain({ scale: 1, x: 500, y: -500 }, image, area))
    .toEqual({ scale: 1, x: 400, y: -300 });
});

it('shrinks below 100% and stays centered below fit', () => {
  const size = { w: 1273, h: 509 };
  const start = fit(size, size);
  expect(zoom(start, size, size, start.scale * .8, 90, 60))
    .toEqual({ scale: .8, x: 0, y: 0 });
  expect(zoom(start, size, size, .01).scale).toBe(.1);
});

it('can shrink a long capture already fitted at 5%', () => {
  const tall = { w: 400, h: 12000 };
  expect(zoom(fit(tall, area), tall, area, .04).scale).toBe(.04);
});
