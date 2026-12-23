import type { EdgeKind } from '../wire/EdgeKind.ts';
import type { Node } from './Project.ts';

/** What a part is, in the word its own language uses. */
export function roleOf(node: Node): string {
  if (node.role) return node.role;
  return node.parent === null ? 'project' : node.kind === 'directory' ? 'folder' : node.kind;
}

export function lines(count: number): string {
  return count === 1 ? '1 line' : `${count.toLocaleString('en')} lines`;
}

const OUT: Record<EdgeKind, string> = {
  call: 'calls',
  read: 'reads',
  write: 'changes',
  type: 'takes its shape from',
  inherit: 'extends',
  import: 'imports',
};

const IN: Record<EdgeKind, string> = {
  call: 'calls it',
  read: 'reads it',
  write: 'changes it',
  type: 'uses its shape',
  inherit: 'extends it',
  import: 'imports it',
};

const ORDER: EdgeKind[] = ['write', 'inherit', 'call', 'read', 'type', 'import'];

/** An import is only worth saying when nothing stronger is known. */
export function how(kinds: readonly EdgeKind[], out: boolean): string {
  const known = ORDER.filter((kind) => kinds.includes(kind));
  const said = known.length > 1 ? known.filter((kind) => kind !== 'import') : known;
  return said.slice(0, 2).map((kind) => (out ? OUT : IN)[kind]).join(', ');
}

/** The folder a part lives in and its file, without its own name. */
export function whereabouts(node: Node): string {
  const [file = '', inner] = node.key.split('#');
  if (inner === undefined) return file.includes('/') ? file.slice(0, file.lastIndexOf('/')) : '';
  const outer = inner.includes('.') ? ` in ${inner.slice(0, inner.lastIndexOf('.'))}` : '';
  return file + outer;
}
