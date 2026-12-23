import type { Edge } from '../wire/Edge.ts';
import type { EdgeKind } from '../wire/EdgeKind.ts';
import type { Node } from '../wire/Node.ts';
import { Project } from './Project.ts';

/** Small projects for tests. */
export function node(id: number, parent: number | null, kind: Node['kind'], key: string, lines = 10): Node {
  const [file = '', inner] = key.split('#');
  const name = (inner?.split('.') ?? file.split('/')).at(-1) ?? '';
  return { id, key, parent, kind, role: null, name, line: id, endLine: id + lines, lines, language: null, partial: false, unread: null, change: null };
}

export function edge(from: number, to: number, kind: EdgeKind = 'call'): Edge {
  return { from, to, kind, count: 1, exact: true };
}

export function project(nodes: Node[], edges: Edge[]): Project {
  return new Project({ name: 'p', root: '/p', nodes, edges });
}
