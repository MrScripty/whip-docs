import { owner } from '../project/connections.ts';
import type { Project } from '../project/Project.ts';
import type { EdgeKind } from '../wire/EdgeKind.ts';
import type { Patch } from '../wire/Patch.ts';

/** How a relation stands to the selection. */
export type Side = 'rest' | 'own' | 'relies' | 'used';

/** Relations between two parts that are in view, drawn as one thread. */
export interface Bundle {
  from: number;
  to: number;
  /** Beside a selected function or type each kind has its own thread; elsewhere this is the most telling one. */
  kind: EdgeKind;
  count: number;
  exact: boolean;
  side: Side;
}

const KINDS: readonly EdgeKind[] = ['call', 'read', 'write', 'type', 'inherit', 'import'];
/** How much a kind says, in the order of `KINDS`: a change to memory most, an import least. */
const TELLS = [4, 3, 6, 2, 5, 1];
const SIDES: readonly Side[] = ['relies', 'used', 'own', 'rest'];

/**
 * All relations of a project as plain numbers. What is in view changes with every
 * step of a zoom, and each change regroups every relation, so this has to be quick.
 */
export class Web {
  private readonly ids: Int32Array;
  /** The position of each part, by its number. */
  private readonly at: Int32Array;
  private readonly parent: Int32Array;
  /** The first position after a part's own; everything between is inside it. */
  private readonly end: Int32Array;
  private readonly file: Int32Array;
  private readonly owner: Int32Array;
  private readonly from: Int32Array;
  private readonly to: Int32Array;
  private readonly kind: Uint8Array;
  private readonly count: Int32Array;
  private readonly exact: Uint8Array;
  private readonly holder: Int32Array;

  constructor(project: Project) {
    // Parents come before what they contain, so that one pass can hand things down.
    const order = [...project.within(project.top.id)];
    const size = order.length;
    this.ids = Int32Array.from(order);
    this.at = new Int32Array(order.reduce((most, id) => Math.max(most, id), 0) + 1).fill(-1);
    order.forEach((id, at) => { this.at[id] = at; });
    this.parent = new Int32Array(size);
    this.end = new Int32Array(size);
    this.file = new Int32Array(size);
    this.owner = new Int32Array(size);
    this.holder = new Int32Array(size);
    order.forEach((id, at) => {
      const node = project.nodes.get(id);
      const above = node?.parent === null || node?.parent === undefined ? -1 : this.place(node.parent);
      this.parent[at] = above;
      // Whatever is in a file or a folder stands for itself or for the file it is in.
      const around = above < 0 ? -1 : (this.file[above] ?? -1);
      const inFile = around >= 0 && project.nodes.get(order[around] ?? -1)?.kind === 'file';
      this.file[at] = inFile && node?.kind !== 'file' ? around : at;
      this.owner[at] = this.place(owner(project, id)?.id ?? id);
    });
    for (let at = size - 1; at >= 0; at -= 1) {
      this.end[at] = Math.max(this.end[at] ?? 0, at + 1);
      const above = this.parent[at] ?? -1;
      if (above >= 0) this.end[above] = Math.max(this.end[above] ?? 0, this.end[at] ?? 0);
    }
    const edges = project.edges.size;
    this.from = new Int32Array(edges);
    this.to = new Int32Array(edges);
    this.kind = new Uint8Array(edges);
    this.count = new Int32Array(edges);
    this.exact = new Uint8Array(edges);
    let at = 0;
    for (const edge of project.edges.values()) {
      this.from[at] = Math.max(0, this.place(edge.from));
      this.to[at] = Math.max(0, this.place(edge.to));
      this.kind[at] = KINDS.indexOf(edge.kind);
      this.count[at] = edge.count;
      this.exact[at] = Number(edge.exact);
      at += 1;
    }
  }

  /** Whether a patch leaves every part and relation in this table as it is. */
  outlasts(patch: Pick<Patch, 'nodes' | 'gone' | 'edges' | 'cut'>): boolean {
    return patch.gone.length + patch.edges.length + patch.cut.length === 0 && patch.nodes.every(({ id }) => this.place(id) >= 0);
  }

  private place(id: number): number {
    return this.at[id] ?? -1;
  }

  /**
   * Joins relations between the deepest parts in view, the most used first. Beside a
   * selected file or folder stand whole files, beside smaller parts functions and types.
   */
  gather(seen: ReadonlyMap<number, unknown>, selected: number | null, coarse: boolean, most: number): Bundle[] {
    const { parent, holder, end, from, to } = this;
    const size = this.ids.length;
    for (let at = 0; at < size; at += 1) {
      const above = parent[at] ?? -1;
      holder[at] = seen.has(this.ids[at] ?? -1) ? at : above < 0 ? -1 : (holder[above] ?? -1);
    }
    const chosen = selected === null ? -1 : this.place(selected);
    const last = chosen < 0 ? -1 : (end[chosen] ?? -1);
    const beside = coarse ? this.file : this.owner;
    const known = new Map<number, number>();
    const found: { a: number; b: number; kind: number; side: number; count: number; exact: number }[] = [];
    for (let edge = 0; edge < from.length; edge += 1) {
      const f = from[edge] ?? 0;
      const t = to[edge] ?? 0;
      let a: number;
      let b: number;
      let side = 3;
      const kind = this.kind[edge] ?? 0;
      if (chosen < 0) {
        a = holder[f] ?? -1;
        b = holder[t] ?? -1;
      } else {
        const fromInside = f >= chosen && f < last;
        const toInside = t >= chosen && t < last;
        if (!fromInside && !toInside) continue;
        if (fromInside && toInside) {
          a = holder[f] ?? -1;
          b = holder[t] ?? -1;
          side = 2;
        } else {
          // What is out of view is still named: its thread leads to the edge of the view.
          const other = fromInside ? (beside[t] ?? t) : (beside[f] ?? f);
          const shown = holder[other] ?? -1;
          const around = shown < 0 || (shown <= chosen && last <= (end[shown] ?? 0));
          const own = holder[chosen] ?? -1;
          a = fromInside ? own : around ? other : shown;
          b = fromInside ? (around ? other : shown) : own;
          side = fromInside ? 0 : 1;
        }
      }
      // A thread to something around it would say nothing.
      if (a < 0 || b < 0 || (a <= b && b < (end[a] ?? 0)) || (b <= a && a < (end[b] ?? 0))) continue;
      const key = (a * size + b) * KINDS.length + (side < 2 && !coarse ? kind : 0);
      const index = known.get(key);
      const bundle = index === undefined ? undefined : found[index];
      if (bundle) {
        bundle.count += this.count[edge] ?? 0;
        bundle.exact |= this.exact[edge] ?? 0;
        if ((TELLS[kind] ?? 0) > (TELLS[bundle.kind] ?? 0)) bundle.kind = kind;
      } else {
        known.set(key, found.length);
        found.push({ a, b, kind, side, count: this.count[edge] ?? 0, exact: this.exact[edge] ?? 0 });
      }
    }
    return found
      .sort((one, two) => Number(one.side === 2) - Number(two.side === 2) || two.count - one.count)
      .slice(0, most)
      .map(({ a, b, kind, side, count, exact }) => ({
        from: this.ids[a] ?? 0,
        to: this.ids[b] ?? 0,
        kind: KINDS[kind] ?? 'call',
        side: SIDES[side] ?? 'rest',
        count,
        exact: exact === 1,
      }));
  }
}
