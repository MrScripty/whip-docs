import {
  BufferGeometry,
  ConeGeometry,
  ExtrudeGeometry,
  LatheGeometry,
  Path,
  PlaneGeometry,
  Shape as Outline,
  Vector2,
} from 'three';

import type { Kind } from '../wire/Kind.ts';

/** One outline per kind of thing, all one unit in radius and height, standing on zero. */
export type Shape = 'plate' | 'slab' | 'hex' | 'ring' | 'dome' | 'peg' | 'cone' | 'sheet';

export const SHAPES: readonly Shape[] = ['plate', 'slab', 'hex', 'ring', 'dome', 'peg', 'cone', 'sheet'];

export function shapeOf(kind: Kind): Shape {
  switch (kind) {
    case 'directory':
      return 'plate';
    case 'file':
      return 'slab';
    case 'contract':
      return 'ring';
    case 'type':
    case 'module':
      return 'hex';
    case 'function':
    case 'method':
      return 'dome';
    case 'data':
      return 'peg';
  }
}

export function geometry(shape: Shape): BufferGeometry {
  switch (shape) {
    case 'plate':
      return lathe([[0, 1], [0.985, 1], [1, 0.93], [1, 0]], 72);
    case 'peg':
      return lathe([[0, 1], [0.8, 1], [0.95, 0.94], [1, 0.8], [1, 0]], 24);
    case 'dome':
      return lathe([[0, 1], [0.35, 0.985], [0.62, 0.93], [0.82, 0.82], [0.94, 0.66], [1, 0.45], [1, 0]], 40);
    case 'cone':
      return new ConeGeometry(1, 1, 28).translate(0, 0.5, 0);
    case 'sheet':
      return sheet();
    case 'slab':
      return extrude(squircle(0.93));
    case 'hex':
      return extrude(polygon(6, 1));
    case 'ring': {
      const outline = polygon(6, 1);
      outline.holes.push(new Path(polygon(6, 0.72).getPoints().reverse()));
      return extrude(outline);
    }
  }
}

/** A sheet of paper standing up, slightly curled. One wide, three quarters high. */
function sheet(): BufferGeometry {
  const paper = new PlaneGeometry(2, 1, 12, 1).translate(0, 0.5, 0);
  const at = paper.getAttribute('position');
  for (let i = 0; i < at.count; i += 1) at.setZ(i, 0.16 * Math.cos(at.getX(i) * 1.5) - 0.1 * at.getY(i));
  paper.computeVertexNormals();
  return paper;
}

function lathe(points: [number, number][], segments: number): BufferGeometry {
  return new LatheGeometry(points.map(([x, y]) => new Vector2(x, y)).reverse(), segments);
}

function polygon(sides: number, r: number): Outline {
  const outline = new Outline();
  for (let at = 0; at < sides; at += 1) {
    const angle = (at / sides) * Math.PI * 2;
    if (at === 0) outline.moveTo(Math.cos(angle) * r, Math.sin(angle) * r);
    else outline.lineTo(Math.cos(angle) * r, Math.sin(angle) * r);
  }
  outline.closePath();
  return outline;
}

/** A square with its corners taken off, which fits the round ground it stands on. */
function squircle(r: number): Outline {
  const outline = new Outline();
  const steps = 72;
  for (let at = 0; at <= steps; at += 1) {
    const angle = (at / steps) * Math.PI * 2;
    const [c, s] = [Math.cos(angle), Math.sin(angle)];
    const x = Math.sign(c) * Math.abs(c) ** 0.42 * r;
    const y = Math.sign(s) * Math.abs(s) ** 0.42 * r;
    if (at === 0) outline.moveTo(x, y);
    else outline.lineTo(x, y);
  }
  return outline;
}

function extrude(outline: Outline): BufferGeometry {
  return new ExtrudeGeometry(outline, { depth: 1, bevelEnabled: false, curveSegments: 1 }).rotateX(-Math.PI / 2);
}
