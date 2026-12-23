/**
 * Looks at the model the way a person leans over a table: a point on the ground, how
 * far away, how steep, from which side. Plain numbers, so it can be tested alone.
 */
export interface Look {
  x: number;
  /** Height of the terrace looked at. */
  y: number;
  z: number;
  distance: number;
  /** Radians above the horizon. */
  pitch: number;
  /** Radians around the point, zero from the front. */
  turn: number;
}

export const FIELD = (32 * Math.PI) / 180;
const FLATTEST = 0.42;
const STEEPEST = Math.PI / 2 - 0.02;

export interface Ray { ox: number; oy: number; oz: number; dx: number; dy: number; dz: number }

export function eye(look: Look): { x: number; y: number; z: number } {
  const flat = Math.cos(look.pitch) * look.distance;
  return {
    x: look.x + Math.sin(look.turn) * flat,
    y: look.y + Math.sin(look.pitch) * look.distance,
    z: look.z + Math.cos(look.turn) * flat,
  };
}

/** The line from the eye through a point of the view; `u` and `v` run from -1 to 1. */
export function ray(look: Look, aspect: number, u: number, v: number): Ray {
  const from = eye(look);
  const forward = { x: (look.x - from.x) / look.distance, y: (look.y - from.y) / look.distance, z: (look.z - from.z) / look.distance };
  const right = { x: Math.cos(look.turn), y: 0, z: -Math.sin(look.turn) };
  const up = {
    x: right.y * forward.z - right.z * forward.y,
    y: right.z * forward.x - right.x * forward.z,
    z: right.x * forward.y - right.y * forward.x,
  };
  const half = Math.tan(FIELD / 2);
  const dx = forward.x + right.x * u * half * aspect + up.x * v * half;
  const dy = forward.y + right.y * u * half * aspect + up.y * v * half;
  const dz = forward.z + right.z * u * half * aspect + up.z * v * half;
  const length = Math.hypot(dx, dy, dz);
  return { ox: from.x, oy: from.y, oz: from.z, dx: dx / length, dy: dy / length, dz: dz / length };
}

/** Where a line meets the level at height `y`. */
export function meet(line: Ray, y: number): { x: number; z: number } | null {
  if (line.dy > -1e-6) return null;
  const t = (y - line.oy) / line.dy;
  return t < 0 ? null : { x: line.ox + line.dx * t, z: line.oz + line.dz * t };
}

/**
 * Goes nearer to or further from a point of the model, which stays under the pointer.
 * Afterwards the view rests on the terrace that point belongs to.
 */
export function zoom(look: Look, hit: { x: number; y: number; z: number }, factor: number, limits: { near: number; far: number }): Look {
  const f = Math.min(limits.far, Math.max(limits.near, look.distance * factor)) / look.distance;
  const from = eye(look);
  const at = { x: hit.x + (from.x - hit.x) * f, y: hit.y + (from.y - hit.y) * f, z: hit.z + (from.z - hit.z) * f };
  const distance = (at.y - hit.y) / Math.sin(look.pitch);
  const flat = Math.cos(look.pitch) * distance;
  return { ...look, x: at.x - Math.sin(look.turn) * flat, y: hit.y, z: at.z - Math.cos(look.turn) * flat, distance };
}

/** Moves so that what was grabbed at `from`, at height `y`, is at `to`. */
export function pan(look: Look, aspect: number, from: [number, number], to: [number, number], y = look.y): Look {
  const a = meet(ray(look, aspect, ...from), y);
  const b = meet(ray(look, aspect, ...to), y);
  return a && b ? { ...look, x: look.x + a.x - b.x, z: look.z + a.z - b.z } : look;
}

export function orbit(look: Look, turn: number, pitch: number): Look {
  return { ...look, turn: look.turn + turn, pitch: Math.min(STEEPEST, Math.max(FLATTEST, look.pitch + pitch)) };
}

export interface Place { x: number; y: number; z: number; r: number }

/** Room to leave free, as shares of the width and height. */
export interface Margins { left: number; right: number; top: number; bottom: number }

/** The nearest look, at the same slant, that shows every place whole within the margins. */
export function frame(look: Look, places: readonly Place[], aspect: number, margins: Margins): Look {
  if (places.length === 0) return look;
  const half = Math.tan(FIELD / 2);
  const [c, s] = [Math.cos(look.turn), Math.sin(look.turn)];
  const [sp, cp] = [Math.sin(look.pitch), Math.cos(look.pitch)];
  const y = Math.max(...places.map((place) => place.y));
  // Along the view: to the right, up, and towards the eye.
  const seen = places.map((place) => {
    const right = place.x * c - place.z * s;
    const near = place.x * s + place.z * c;
    const high = place.y - y;
    return { right, up: high * cp - near * sp, towards: high * sp + near * cp, r: place.r };
  });
  const [left, rightEdge] = [(2 * margins.left - 1) * half * aspect, (1 - 2 * margins.right) * half * aspect];
  const [low, top] = [(2 * margins.bottom - 1) * half, (1 - 2 * margins.top) * half];
  // How far the rim of a round place on the ground reaches past each edge of the view.
  const beyond = {
    left: Math.hypot(1, left * cp),
    right: Math.hypot(1, rightEdge * cp),
    low: Math.abs(sp - low * cp),
    top: Math.abs(sp - top * cp),
  };
  // For a given distance, each edge of each place limits where the middle may be.
  const middle = (distance: number) => {
    let [x0, x1, y0, y1] = [-Infinity, Infinity, -Infinity, Infinity];
    let clear = true;
    for (const place of seen) {
      const depth = distance - place.towards;
      clear &&= depth > place.r * cp;
      x0 = Math.max(x0, place.right + place.r * beyond.right - rightEdge * depth);
      x1 = Math.min(x1, place.right - place.r * beyond.left - left * depth);
      y0 = Math.max(y0, place.up + place.r * beyond.top - top * depth);
      y1 = Math.min(y1, place.up - place.r * beyond.low - low * depth);
    }
    return { fits: clear && x0 <= x1 && y0 <= y1, right: (x0 + x1) / 2, up: (y0 + y1) / 2 };
  };
  let [near, far] = [1e-2, 1];
  while (!middle(far).fits && far < 1e7) far *= 2;
  for (let round = 0; round < 40; round += 1) {
    const between = (near + far) / 2;
    if (middle(between).fits) far = between;
    else near = between;
  }
  const found = middle(far);
  // The middle of the view, brought down along the line of sight onto the terrace.
  const back = -found.up / sp;
  return {
    ...look,
    x: found.right * c + back * s,
    y,
    z: -found.right * s + back * c,
    distance: far + (found.up * cp) / sp,
  };
}

/** Between two looks. Distance changes by ratio, which reads as even movement. */
export function between(a: Look, b: Look, t: number): Look {
  const mix = (from: number, to: number) => from + (to - from) * t;
  return {
    x: mix(a.x, b.x),
    y: mix(a.y, b.y),
    z: mix(a.z, b.z),
    distance: a.distance * (b.distance / a.distance) ** t,
    pitch: mix(a.pitch, b.pitch),
    turn: mix(a.turn, b.turn),
  };
}
