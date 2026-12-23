import type { Edge } from '../wire/Edge.ts';
import type { EdgeId } from '../wire/EdgeId.ts';
import type { Node } from '../wire/Node.ts';
import type { Patch } from '../wire/Patch.ts';
import type { Scene } from '../wire/Scene.ts';

export type { Edge, Node };

/** The parts of one project and their relations, kept in step by patches. */
export class Project {
  readonly name: string;
  readonly root: string;
  readonly nodes = new Map<number, Node>();
  readonly edges = new Map<string, Edge>();
  private readonly byKey = new Map<string, number>();
  private readonly inside = new Map<number, number[]>();
  private readonly touching = new Map<number, Set<Edge>>();

  constructor(scene: Pick<Scene, 'name' | 'root' | 'nodes' | 'edges'>) {
    this.name = scene.name;
    this.root = scene.root;
    for (const node of scene.nodes) this.put(node);
    for (const edge of scene.edges) this.connect(edge);
    for (const ids of this.inside.values()) this.sort(ids);
  }

  apply(patch: Patch): void {
    for (const id of patch.cut) this.cut(id);
    for (const id of patch.gone) this.remove(id);
    const parents = new Set<number>();
    for (const node of patch.nodes) {
      this.put(node);
      if (node.parent !== null) parents.add(node.parent);
    }
    for (const parent of parents) this.sort(this.inside.get(parent) ?? []);
    for (const edge of patch.edges) this.connect(edge);
  }

  get top(): Node {
    const top = this.find('');
    if (!top) throw new Error('A project always has its own folder.');
    return top;
  }

  find(key: string): Node | undefined {
    const id = this.byKey.get(key);
    return id === undefined ? undefined : this.nodes.get(id);
  }

  /** Falls back to the nearest thing around it that still exists. */
  nearest(key: string): Node {
    let at = key;
    for (;;) {
      const node = this.find(at);
      if (node) return node;
      const hash = at.indexOf('#');
      const cut = hash < 0 ? at.lastIndexOf('/') : Math.max(hash, at.lastIndexOf('.'));
      if (cut <= 0) return this.top;
      at = at.slice(0, cut);
    }
  }

  children(id: number): readonly number[] {
    return this.inside.get(id) ?? [];
  }

  edgesOf(id: number): ReadonlySet<Edge> {
    return this.touching.get(id) ?? NONE;
  }

  /** From the project folder down to the part itself. */
  path(id: number): Node[] {
    const path: Node[] = [];
    let node = this.nodes.get(id);
    while (node) {
      path.unshift(node);
      node = node.parent === null ? undefined : this.nodes.get(node.parent);
    }
    return path;
  }

  contains(outer: number, inner: number): boolean {
    let at: number | null | undefined = inner;
    while (at !== null && at !== undefined) {
      if (at === outer) return true;
      at = this.nodes.get(at)?.parent;
    }
    return false;
  }

  /** The part and everything inside it. */
  *within(id: number): Generator<number> {
    // Not by calling itself: a project has many thousands of parts.
    const pending = [id];
    for (let next = pending.pop(); next !== undefined; next = pending.pop()) {
      yield next;
      const children = this.children(next);
      for (let at = children.length - 1; at >= 0; at -= 1) pending.push(children[at] as number);
    }
  }

  private put(node: Node): void {
    const before = this.nodes.get(node.id);
    this.nodes.set(node.id, node);
    this.byKey.set(node.key, node.id);
    if (before && before.parent === node.parent) return;
    if (before) this.leave(before);
    if (node.parent === null) return;
    const siblings = this.inside.get(node.parent);
    if (siblings) siblings.push(node.id);
    else this.inside.set(node.parent, [node.id]);
  }

  private remove(id: number): void {
    const node = this.nodes.get(id);
    if (!node) return;
    this.leave(node);
    this.nodes.delete(id);
    if (this.byKey.get(node.key) === id) this.byKey.delete(node.key);
    this.inside.delete(id);
  }

  private leave(node: Node): void {
    const siblings = node.parent === null ? undefined : this.inside.get(node.parent);
    const at = siblings?.indexOf(node.id) ?? -1;
    if (siblings && at >= 0) siblings.splice(at, 1);
  }

  private connect(edge: Edge): void {
    const key = edgeKey(edge);
    this.release(key);
    this.edges.set(key, edge);
    for (const id of [edge.from, edge.to]) {
      const edges = this.touching.get(id);
      if (edges) edges.add(edge);
      else this.touching.set(id, new Set([edge]));
    }
  }

  private cut(id: EdgeId): void {
    this.release(edgeKey(id));
  }

  private release(key: string): void {
    const edge = this.edges.get(key);
    if (!edge) return;
    this.edges.delete(key);
    this.touching.get(edge.from)?.delete(edge);
    this.touching.get(edge.to)?.delete(edge);
  }

  /** Reading order inside files, folders before files elsewhere. */
  private sort(ids: number[]): void {
    ids.sort((a, b) => {
      const left = this.nodes.get(a);
      const right = this.nodes.get(b);
      if (!left || !right) return a - b;
      const folders = Number(right.kind === 'directory') - Number(left.kind === 'directory');
      return folders || left.line - right.line || left.name.localeCompare(right.name);
    });
  }
}

const NONE: ReadonlySet<Edge> = new Set();

export function edgeKey(edge: EdgeId): string {
  return `${edge.from}>${edge.to}:${edge.kind}`;
}
