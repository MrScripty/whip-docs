import type { Node, Project } from '../project/Project.ts';
import type { Patch } from '../wire/Patch.ts';

/**
 * Where everything stands. A part sits inside the thing that contains it, at a place
 * that never depends on the view, so people can remember where things are. Among
 * siblings, what starts work stands left and what it relies on stands right.
 */
export interface Spot {
  /** Relative to the centre of what contains it. */
  x: number;
  z: number;
  /** Radius of the ground it takes up. */
  r: number;
}

export interface Item {
  id: number;
  r: number;
  /** Where it stood before, to be kept as far as possible. */
  before?: Spot;
}

/** Work flows from the first to the second. */
export type Pull = readonly [from: number, to: number, weight: number];

export class Layout {
  readonly spots = new Map<number, Spot>();

  /**
   * Places everything, moving what was already placed as little as possible. With the
   * patch that led to this project, whatever it leaves alone is not looked at.
   */
  update(project: Project, patch?: Pick<Patch, 'nodes' | 'gone'>): void {
    const touched = patch && this.around(patch);
    let pulls: Map<number, Pull[]> | undefined;
    for (const id of patch?.gone ?? this.spots.keys()) {
      if (project.nodes.has(id)) continue;
      for (const known of [this.spots, this.counts, this.above]) known.delete(id);
    }
    this.place(project, project.top.id, (id) => (pulls ??= siblingPulls(project)).get(id) ?? [], touched);
  }

  /** What changed and everything around it, where it stood and where it stands. */
  private around(patch: Pick<Patch, 'nodes' | 'gone'>): ReadonlySet<number> {
    const touched = new Set<number>();
    const parents = new Map(patch.nodes.map((node) => [node.id, node.parent]));
    const climb = (from: number | null | undefined) => {
      for (let at = from; at !== null && at !== undefined; at = parents.get(at) ?? this.above.get(at)) {
        if (touched.has(at)) return;
        touched.add(at);
      }
    };
    for (const id of patch.gone) climb(this.above.get(id));
    for (const node of patch.nodes) {
      climb(node.id);
      climb(this.above.get(node.id));
    }
    return touched;
  }

  /** The same places, to change without losing these. */
  copy(): Layout {
    const copy = new Layout();
    for (const [id, spot] of this.spots) copy.spots.set(id, { ...spot });
    for (const [id, count] of this.counts) copy.counts.set(id, count);
    for (const [id, parent] of this.above) copy.above.set(id, parent);
    return copy;
  }

  private place(project: Project, id: number, pulls: (id: number) => readonly Pull[], touched?: ReadonlySet<number>): number {
    const node = project.nodes.get(id);
    if (!node) return 0;
    const same = touched && !touched.has(id) ? this.spots.get(id) : undefined;
    if (same) return same.r;
    let moved = false;
    const items: Item[] = [];
    for (const child of project.children(id)) {
      const before = this.spots.get(child);
      const r = this.place(project, child, pulls, touched);
      this.above.set(child, id);
      moved ||= !before || Math.abs(before.r - r) > 1e-6;
      items.push({ id: child, r, before });
    }
    const known = this.spots.get(id);
    let r = known?.r ?? 0;
    const count = this.counts.get(id);
    if (moved || !known || count !== items.length) {
      // The project itself has no edge, so it may take the shape of a window.
      const arranged = arrange(items, pulls(id), node.parent === null ? 1.4 : 1);
      for (const item of items) {
        const spot = arranged.spots.get(item.id);
        if (spot) this.spots.set(item.id, spot);
      }
      r = Math.max(ownSize(node), arranged.r + margin(node, arranged.r));
      this.counts.set(id, items.length);
    } else if (items.length === 0) {
      r = ownSize(node);
    }
    this.spots.set(id, { x: known?.x ?? 0, z: known?.z ?? 0, r });
    return r;
  }

  private readonly counts = new Map<number, number>();
  /** What each part stood in. */
  private readonly above = new Map<number, number>();
}

/** How much ground a part needs for itself. Area follows the amount of code. */
export function ownSize(node: Node): number {
  const lines = Math.min(Math.max(node.lines, 1), 1200);
  switch (node.kind) {
    case 'data':
      return 0.62;
    case 'function':
    case 'method':
      return 0.8 + 0.3 * Math.sqrt(lines);
    case 'file':
      return 1.4 + 0.32 * Math.sqrt(lines);
    default:
      return 1.2;
  }
}

function margin(node: Node, r: number): number {
  switch (node.kind) {
    case 'directory':
      return 1.2 + r * 0.05;
    case 'file':
      return 0.8 + r * 0.06;
    default:
      return 0.5 + r * 0.05;
  }
}

/** Every relation, seen between the two siblings that contain its ends. */
export function siblingPulls(project: Project): Map<number, Pull[]> {
  // Parents and depths by number: large projects have hundreds of thousands of relations.
  const order = [...project.within(project.top.id)];
  const size = order.reduce((most, id) => Math.max(most, id), 0) + 1;
  const parents = new Int32Array(size).fill(-1);
  const depths = new Int32Array(size);
  for (const id of order) {
    const parent = project.nodes.get(id)?.parent ?? -1;
    parents[id] = parent;
    if (parent >= 0) depths[id] = (depths[parent] ?? 0) + 1;
  }
  const parent = (id: number) => parents[id] ?? -1;
  const sums = new Map<number, Map<number, [number, number, number]>>();
  for (const edge of project.edges.values()) {
    let { from, to } = edge;
    for (let more = (depths[from] ?? 0) - (depths[to] ?? 0); more > 0; more -= 1) from = parent(from);
    for (let more = (depths[to] ?? 0) - (depths[from] ?? 0); more > 0; more -= 1) to = parent(to);
    if (from === to) continue;
    while (parent(from) !== parent(to)) {
      from = parent(from);
      to = parent(to);
    }
    const above = parent(from);
    if (above < 0) continue;
    const pairs = sums.get(above) ?? new Map<number, [number, number, number]>();
    sums.set(above, pairs);
    // One number for both: ids stay far below this.
    const key = from * 0x4000000 + to;
    const pair = pairs.get(key);
    const weight = edge.kind === 'import' ? 0.5 : 1;
    if (pair) pair[2] += weight;
    else pairs.set(key, [from, to, weight]);
  }
  const pulls = new Map<number, Pull[]>();
  for (const [id, pairs] of sums) pulls.set(id, [...pairs.values()]);
  return pulls;
}

/**
 * How far along the flow of work each item is. Solves, as evenly as cycles allow, for
 * every item standing one step after what uses it.
 */
export function levels(ids: readonly number[], pulls: readonly Pull[]): Map<number, number> {
  const index = new Map(ids.map((id, at) => [id, at]));
  const known = pulls.flatMap(([from, to, amount]) => {
    const [a, b] = [index.get(from), index.get(to)];
    return a === undefined || b === undefined ? [] : [[a, b, 1 + Math.log2(amount + 1)] as const];
  });
  const level = new Float64Array(ids.length);
  const value = new Float64Array(ids.length);
  const weight = new Float64Array(ids.length);
  for (let round = 0; round < 60 && known.length > 0; round += 1) {
    value.fill(0);
    weight.fill(0);
    for (const [a, b, w] of known) {
      value[b] = at(value, b) + (at(level, a) + 1) * w;
      value[a] = at(value, a) + (at(level, b) - 1) * w;
      weight[a] = at(weight, a) + w;
      weight[b] = at(weight, b) + w;
    }
    let most = 0;
    for (let i = 0; i < level.length; i += 1) {
      if (weight[i] === 0) continue;
      const step = (at(value, i) / at(weight, i) - at(level, i)) / 2;
      level[i] = at(level, i) + step;
      most = Math.max(most, Math.abs(step));
    }
    if (most < 0.005) break;
  }
  return new Map(ids.map((id, i) => [id, at(level, i)]));
}

/** Reads an index that is known to be there. */
function at(list: Float64Array, index: number): number {
  return list[index] ?? 0;
}

/** Round bodies as columns: these loops run millions of times for a large project. */
interface Bodies {
  x: Float64Array;
  z: Float64Array;
  r: Float64Array;
  /** By left edge; kept between rounds because it hardly changes. */
  order: Int32Array;
  /** The same in that order, only while pushing apart. */
  inX: Float64Array;
  inZ: Float64Array;
  inR: Float64Array;
}

export function arrange(items: readonly Item[], pulls: readonly Pull[], wide = 1): { spots: Map<number, Spot>; r: number } {
  const spots = new Map<number, Spot>();
  const [first] = items;
  if (!first) return { spots, r: 0 };
  if (items.length === 1) {
    spots.set(first.id, { x: 0, z: 0, r: first.r });
    return { spots, r: first.r };
  }
  const size = items.length;
  const settled = items.filter((item) => item.before).length;
  const keep = settled > 0 && settled >= size / 2;
  const level = levels(items.map((item) => item.id), pulls);
  const steps = [...level.values()];
  const low = Math.min(...steps);
  const spread = Math.max(...steps) - low || 1;
  const area = items.reduce((sum, item) => sum + item.r * item.r, 0);
  const reach = Math.sqrt(area) * 1.15;
  const linked = new Set(pulls.flatMap(([from, to]) => [from, to]));
  const index = new Map(items.map((item, i) => [item.id, i]));
  const bodies: Bodies = {
    x: new Float64Array(size),
    z: new Float64Array(size),
    r: Float64Array.from(items, (item) => item.r),
    order: Int32Array.from(items, (_, i) => i),
    inX: new Float64Array(size),
    inZ: new Float64Array(size),
    inR: new Float64Array(size),
  };
  const { x, z, r } = bodies;
  const flow = new Float64Array(size).fill(NaN);
  const fixed = items.map((item) => (keep ? item.before : undefined));
  items.forEach((item, i) => {
    // The golden angle spreads items evenly without chance.
    const angle = i * 2.399963;
    const out = reach * 0.8 * Math.sqrt((i + 0.5) / size);
    if (linked.has(item.id)) flow[i] = (((level.get(item.id) ?? 0) - low) / spread - 0.5) * 1.5 * reach * Math.sqrt(wide);
    x[i] = fixed[i]?.x ?? (linked.has(item.id) ? at(flow, i) : Math.cos(angle) * out);
    z[i] = fixed[i]?.z ?? Math.sin(angle) * out;
  });
  const springs = pulls.flatMap(([from, to, weight]) => {
    const [a, b] = [index.get(from), index.get(to)];
    return a === undefined || b === undefined ? [] : [[a, b, 0.06 * Math.min(1, 0.4 + Math.log2(weight + 1) * 0.2)] as const];
  });
  if (keep) {
    // New parts appear beside what they are connected to.
    for (const [a, b] of springs) {
      if (!fixed[a] && fixed[b]) { x[a] = at(x, b) - at(r, a) - at(r, b); z[a] = at(z, b); }
      if (!fixed[b] && fixed[a]) { x[b] = at(x, a) + at(r, a) + at(r, b); z[b] = at(z, a); }
    }
  }
  const gap = 0.24 + 0.05 * Math.sqrt(area / size);
  const rounds = keep ? 60 : Math.min(100, 50 + size);
  for (let round = 0; round < rounds; round += 1) {
    const heat = 1 - round / rounds;
    for (const [a, b, strength] of springs) {
      const dz = (at(z, b) - at(z, a)) * strength * heat;
      if (!fixed[a]) z[a] = at(z, a) + dz;
      if (!fixed[b]) z[b] = at(z, b) - dz;
    }
    // First into order, then close together: the order survives the closing up.
    const ordering = heat > 0.45;
    const pull = ordering ? 0.02 : 0.08;
    for (let i = 0; i < size; i += 1) {
      const before = fixed[i];
      if (before) {
        x[i] = at(x, i) + (before.x - at(x, i)) * 0.08;
        z[i] = at(z, i) + (before.z - at(z, i)) * 0.08;
        continue;
      }
      let across = at(x, i);
      if (ordering && !Number.isNaN(at(flow, i))) across += (at(flow, i) - across) * 0.12;
      x[i] = across - (across * pull) / wide;
      z[i] = at(z, i) - at(z, i) * pull * wide;
    }
    separate(bodies, gap);
  }
  // Only collisions decide the end, so that nothing overlaps.
  for (let round = 0; round < 200 && separate(bodies, gap * 0.8) > gap * 0.5; round += 1) {
    if (round < 60) continue;
    // Too crowded to sort out in place, so everything makes a little room.
    for (let i = 0; i < size; i += 1) { x[i] = at(x, i) * 1.002; z[i] = at(z, i) * 1.002; }
  }

  const centre = keep ? { x: 0, z: 0 } : enclosingCentre(bodies);
  let around = 0;
  items.forEach((item, i) => {
    const spot = { x: at(x, i) - centre.x, z: at(z, i) - centre.z, r: item.r };
    spots.set(item.id, spot);
    around = Math.max(around, Math.hypot(spot.x, spot.z) + item.r);
  });
  return { spots, r: around };
}

/**
 * Pushes overlapping bodies apart. Returns by how much the worst did overlap. Most of the time an
 * arrangement takes is spent here, so it works on copies that lie in order in memory.
 */
function separate(bodies: Bodies, gap: number): number {
  const { order, inX, inZ, inR } = bodies;
  const size = order.length;
  sortByLeftEdge(bodies);
  for (let i = 0; i < size; i += 1) {
    const body = order[i] as number;
    inX[i] = bodies.x[body] as number;
    inZ[i] = bodies.z[body] as number;
    inR[i] = bodies.r[body] as number;
  }
  let worst = 0;
  for (let i = 0; i < size; i += 1) {
    const ra = inR[i] as number;
    let xa = inX[i] as number;
    let za = inZ[i] as number;
    for (let j = i + 1; j < size; j += 1) {
      const rb = inR[j] as number;
      const xb = inX[j] as number;
      const beyond = xb - rb - xa - ra;
      // Sorted by left edge: nothing further right can touch, bar drift this round.
      if (beyond > gap * 4) break;
      if (beyond > gap) continue;
      const wanted = ra + rb + gap;
      const zb = inZ[j] as number;
      let dx = xb - xa;
      let dz = zb - za;
      let square = dx * dx + dz * dz;
      if (square >= wanted * wanted) continue;
      if (square < 1e-8) {
        dx = 0.01 * (j - i);
        dz = 0.01;
        square = dx * dx + dz * dz;
      }
      const distance = Math.sqrt(square);
      worst = Math.max(worst, wanted - distance);
      const push = (wanted - distance) / distance;
      // Small things make way for large ones.
      const share = (rb * rb) / (ra * ra + rb * rb);
      xa -= dx * push * share;
      za -= dz * push * share;
      inX[j] = xb + dx * push * (1 - share);
      inZ[j] = zb + dz * push * (1 - share);
    }
    const body = order[i] as number;
    // Whoever comes later no longer looks at this one.
    bodies.x[body] = xa;
    bodies.z[body] = za;
  }
  return worst;
}

function sortByLeftEdge({ x, r, order }: Bodies): void {
  for (let i = 1; i < order.length; i += 1) {
    const moving = order[i] as number;
    const edge = (x[moving] as number) - (r[moving] as number);
    let to = i;
    while (to > 0) {
      const before = order[to - 1] as number;
      if ((x[before] as number) - (r[before] as number) <= edge) break;
      order[to] = before;
      to -= 1;
    }
    order[to] = moving;
  }
}

/** Steps towards whatever is furthest away, by less each time (Bădoiu and Clarkson). */
function enclosingCentre({ x, z, r }: Bodies): { x: number; z: number } {
  const centre = { x: 0, z: 0 };
  for (let round = 1; round <= 150; round += 1) {
    let far = 0;
    let reach = -1;
    for (let i = 0; i < x.length; i += 1) {
      const distance = Math.sqrt((at(x, i) - centre.x) ** 2 + (at(z, i) - centre.z) ** 2) + at(r, i);
      if (distance > reach) { reach = distance; far = i; }
    }
    const [dx, dz] = [at(x, far) - centre.x, at(z, far) - centre.z];
    // The furthest point of a round body lies behind its centre.
    const step = (1 + at(r, far) / (Math.hypot(dx, dz) || 1)) / (round + 1);
    centre.x += dx * step;
    centre.z += dz * step;
  }
  return centre;
}
