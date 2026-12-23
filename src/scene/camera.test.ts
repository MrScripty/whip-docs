import assert from 'node:assert/strict';
import test from 'node:test';

import { FIELD, between, eye, frame, meet, orbit, pan, ray, zoom, type Look } from './camera.ts';

const look: Look = { x: 10, y: 0, z: -4, distance: 80, pitch: 0.9, turn: 0.4 };
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-6, `${a} is not ${b}`);

test('the middle of the view is the point looked at', () => {
  const hit = meet(ray(look, 1.5, 0, 0), 0);
  near(hit?.x ?? NaN, look.x);
  near(hit?.z ?? NaN, look.z);
});

const project = (from: Look, aspect: number, point: { x: number; y: number; z: number }) => {
  // The view position whose ray passes through the point, found by stepping towards it.
  let [u, v] = [0, 0];
  for (let round = 0; round < 60; round += 1) {
    const hit = meet(ray(from, aspect, u, v), point.y);
    if (!hit) break;
    const [dx, dz] = [point.x - hit.x, point.z - hit.z];
    const scale = 1 / (from.distance * Math.tan(FIELD / 2));
    u += ((dx * Math.cos(from.turn) - dz * Math.sin(from.turn)) * scale * 0.6) / aspect;
    v -= (dx * Math.sin(from.turn) + dz * Math.cos(from.turn)) * scale * Math.sin(from.pitch) * 0.6;
  }
  return [u, v] as const;
};

test('zooming keeps the point under the pointer there, at any height', () => {
  const ground = meet(ray(look, 1.5, 0.6, -0.3), 4);
  assert.ok(ground);
  const hit = { ...ground, y: 4 };
  const zoomed = zoom(look, hit, 0.5, { near: 1, far: 1000 });
  assert.equal(zoomed.y, 4);
  const [u, v] = project(zoomed, 1.5, hit);
  assert.ok(Math.abs(u - 0.6) < 1e-3 && Math.abs(v + 0.3) < 1e-3, `${u}, ${v}`);
});

test('panning keeps hold of what was grabbed', () => {
  const before = meet(ray(look, 1.5, 0.6, -0.3), 3);
  const after = meet(ray(pan(look, 1.5, [0.6, -0.3], [0.1, 0.2], 3), 1.5, 0.1, 0.2), 3);
  near(before?.x ?? NaN, after?.x ?? NaN);
  near(before?.z ?? NaN, after?.z ?? NaN);
});

test('framed places are whole, large and beside an open panel', () => {
  const places = [{ x: 5, y: 2, z: 7, r: 20 }, { x: 40, y: 0, z: -12, r: 9 }];
  for (const turn of [0, 0.7, -2]) {
    const framed = frame({ ...look, turn }, places, 1.6, { left: 0.02, right: 0.3, top: 0.08, bottom: 0.06 });
    let widest = -1;
    for (const place of places) {
      for (let at = 0; at < 24; at += 1) {
        const angle = (at / 24) * Math.PI * 2;
        const [u, v] = project(framed, 1.6, { x: place.x + Math.cos(angle) * place.r, y: place.y, z: place.z + Math.sin(angle) * place.r });
        assert.ok(u > -0.965 && u < 0.405 && v < 0.845 && v > -0.885, `${u}, ${v}`);
        widest = Math.max(widest, (Math.abs(u + 0.28) / 0.68), Math.abs(v + 0.02) / 0.86);
      }
    }
    assert.ok(widest > 0.85, `only ${widest} is used`);
  }
});

test('the view never goes under the table', () => {
  assert.ok(eye(orbit(look, 0, -9)).y > 0);
  assert.ok(orbit(look, 0, 9).pitch < Math.PI / 2);
  near(between(look, { ...look, distance: 20 }, 0.5).distance, 40);
});
