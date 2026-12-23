import assert from 'node:assert/strict';
import test from 'node:test';

import type { Project } from '../project/Project.ts';
import { edge, node, project } from '../project/samples.ts';
import { Layout, arrange, levels } from './layout.ts';

function sample(): Project {
  const nodes = [node(0, null, 'directory', ''), node(1, 0, 'file', 'a.ts'), node(2, 0, 'file', 'b.ts'), node(3, 0, 'file', 'c.ts')];
  for (let id = 4; id < 40; id += 1) {
    const file = Math.floor((id - 4) / 12) + 1;
    nodes.push(node(id, file, 'function', `f${file}#x${id}`, 4 + ((id * 7) % 60)));
  }
  return project(nodes, [edge(4, 16), edge(5, 16), edge(17, 28), edge(4, 5), edge(5, 6)]);
}

function overlaps(shown: Project, layout: Layout): string[] {
  const found: string[] = [];
  for (const id of shown.nodes.keys()) {
    const children = shown.children(id);
    const own = layout.spots.get(id);
    for (const [at, a] of children.entries()) {
      const one = layout.spots.get(a);
      if (!one || !own) continue;
      if (Math.hypot(one.x, one.z) + one.r > own.r + 1e-6) found.push(`${a} leaves ${id}`);
      for (const b of children.slice(at + 1)) {
        const two = layout.spots.get(b);
        if (two && Math.hypot(one.x - two.x, one.z - two.z) < one.r + two.r - 0.02) found.push(`${a} meets ${b}`);
      }
    }
  }
  return found;
}

test('everything fits inside what contains it, without touching its siblings', () => {
  const shown = sample();
  const layout = new Layout();
  layout.update(shown);
  assert.deepEqual(overlaps(shown, layout), []);
});

test('callers stand left of what they rely on', () => {
  const shown = sample();
  const layout = new Layout();
  layout.update(shown);
  const x = (id: number) => layout.spots.get(id)?.x ?? NaN;
  assert.ok(x(1) < x(2) && x(2) < x(3));
  assert.ok(x(4) < x(5) && x(5) < x(6));
});

test('cycles still settle on a level each', () => {
  const found = levels([1, 2, 3], [[1, 2, 1], [2, 3, 1], [3, 1, 1]]);
  for (const level of found.values()) assert.ok(Math.abs(level) < 1e-6);
});

test('the same project always looks the same', () => {
  const [first, second] = [new Layout(), new Layout()];
  first.update(sample());
  second.update(sample());
  assert.deepEqual([...first.spots], [...second.spots]);
});

test('an addition leaves the rest nearly where it was', () => {
  const shown = sample();
  const layout = new Layout();
  layout.update(shown);
  const before = new Map([...layout.spots].map(([id, spot]) => [id, { ...spot }]));
  shown.apply({ nodes: [node(99, 1, 'function', 'a.ts#new')], gone: [], edges: [edge(4, 99)], cut: [], touched: [99] });
  layout.update(shown);
  assert.deepEqual(overlaps(shown, layout), []);
  for (const id of shown.children(1)) {
    const old = before.get(id);
    const now = layout.spots.get(id);
    if (old && now) assert.ok(Math.hypot(old.x - now.x, old.z - now.z) < old.r * 2, `${id} jumped`);
  }
  for (const id of shown.children(2)) assert.deepEqual(layout.spots.get(id), before.get(id));
});

test('a patch leads to the same places as looking at everything again', () => {
  const [one, all] = [sample(), sample()];
  const [quick, whole] = [new Layout(), new Layout()];
  quick.update(one);
  whole.update(all);
  const patches = [
    { nodes: [node(99, 1, 'function', 'a.ts#new', 50)], gone: [], edges: [edge(4, 99)], cut: [], touched: [] },
    { nodes: [node(20, 2, 'function', 'f2#x20', 900)], gone: [6, 30], edges: [], cut: [], touched: [] },
    { nodes: [node(100, 0, 'directory', 'd'), node(101, 100, 'file', 'd/e.ts')], gone: [99], edges: [], cut: [], touched: [] },
    { nodes: [], gone: [100, 101], edges: [], cut: [], touched: [] },
  ];
  for (const patch of patches) {
    one.apply(patch);
    all.apply(patch);
    quick.update(one, patch);
    whole.update(all);
    assert.deepEqual(new Map([...quick.spots].sort(([a], [b]) => a - b)), new Map([...whole.spots].sort(([a], [b]) => a - b)));
  }
});

test('hundreds of siblings are placed quickly', () => {
  const items = Array.from({ length: 600 }, (_, id) => ({ id, r: 1 + (id % 7) / 3 }));
  const started = performance.now();
  const { r } = arrange(items, items.slice(1).map((item) => [item.id >> 1, item.id, 1] as const));
  assert.ok(performance.now() - started < 2500);
  const filled = items.reduce((sum, item) => sum + item.r * item.r, 0) / (r * r);
  assert.ok(filled > 0.35, `only ${filled.toFixed(2)} of the ground is used`);
});

test('a few large parts among many small ones leave room for all', () => {
  const items = Array.from({ length: 400 }, (_, id) => ({ id, r: id % 50 === 0 ? 30 + id / 20 : 0.6 + (id % 9) / 3 }));
  const { spots } = arrange(items, items.slice(1).map((item) => [item.id % 5 === 0 ? 50 : 0, item.id, 1 + (item.id % 4)] as const));
  const placed = [...spots.values()];
  const met = placed.flatMap((a, at) => placed.slice(at + 1).filter((b) => Math.hypot(a.x - b.x, a.z - b.z) < a.r + b.r - 0.001));
  assert.equal(met.length, 0);
});

test('looking at another time leaves the places of today alone', () => {
  const today = new Layout();
  today.update(sample());
  const before = JSON.stringify([...today.spots]);
  const then = today.copy();
  then.update(project([node(0, null, 'directory', ''), node(1, 0, 'file', 'a.ts')], []));
  assert.equal(JSON.stringify([...today.spots]), before);
});
