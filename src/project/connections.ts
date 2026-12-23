import type { EdgeKind } from '../wire/EdgeKind.ts';
import type { Node, Project } from './Project.ts';

/** One other part that something is connected to, and how. */
export interface Connection {
  node: Node;
  kinds: EdgeKind[];
  count: number;
  exact: boolean;
}

export interface Connections {
  /** What it needs. */
  relies: Connection[];
  /** What needs it. */
  used: Connection[];
}

/**
 * What a part and everything in it is connected to outside itself. Files and folders
 * are told about other files; smaller parts about other parts.
 */
export function connections(project: Project, id: number): Connections {
  const node = project.nodes.get(id);
  const coarse = node?.kind === 'file' || node?.kind === 'directory' || node?.kind === 'module';
  const relies = new Map<number, Connection>();
  const used = new Map<number, Connection>();
  // Nothing lies outside the project itself.
  const inside = new Set(node?.parent === null ? [] : project.within(id));
  for (const inner of inside) {
    for (const edge of project.edgesOf(inner)) {
      const out = edge.from === inner;
      const other = out ? edge.to : edge.from;
      if (inside.has(other)) continue;
      const seen = coarse ? fileOf(project, other) : owner(project, other);
      if (!seen) continue;
      const side = out ? relies : used;
      const known = side.get(seen.id);
      if (!known) {
        side.set(seen.id, { node: seen, kinds: [edge.kind], count: edge.count, exact: edge.exact });
        continue;
      }
      if (!known.kinds.includes(edge.kind)) known.kinds.push(edge.kind);
      known.count += edge.count;
      known.exact ||= edge.exact;
    }
  }
  const order = (side: Map<number, Connection>) =>
    [...side.values()].sort((a, b) => b.count - a.count || a.node.key.localeCompare(b.node.key));
  return { relies: order(relies), used: order(used) };
}

export function fileOf(project: Project, id: number): Node | undefined {
  return project.path(id).findLast((node) => node.kind === 'file') ?? project.nodes.get(id);
}

/** Fields belong to their type: it is the type that people know by name. */
export function owner(project: Project, id: number): Node | undefined {
  const node = project.nodes.get(id);
  const parent = node && node.parent !== null ? project.nodes.get(node.parent) : undefined;
  const member = node?.kind === 'data' && parent && parent.kind !== 'file' && parent.kind !== 'directory';
  return member ? parent : node;
}

/** What a part is made of, largest groups first: `26 functions, 11 fields`. */
export function contents(project: Project, id: number): string {
  const node = project.nodes.get(id);
  const within = node?.kind === 'directory' ? [...project.within(id)].filter((at) => project.nodes.get(at)?.kind === 'file') : project.children(id);
  const counts = new Map<string, number>();
  for (const child of within) {
    const kind = project.nodes.get(child)?.kind;
    if (!kind) continue;
    const word = GROUP[kind] ?? (node?.kind === 'file' ? 'value' : 'field');
    counts.set(word, (counts.get(word) ?? 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1]).slice(0, 3).map(([word, count]) => `${count.toLocaleString('en')} ${word}${count === 1 ? '' : 's'}`).join(', ');
}

const GROUP: Partial<Record<Node['kind'], string>> = {
  directory: 'folder',
  file: 'file',
  module: 'module',
  type: 'type',
  contract: 'interface',
  function: 'function',
  method: 'function',
};
