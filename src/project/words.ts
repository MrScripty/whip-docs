import type { Step } from '../wire/Step.ts';
import type { Trace } from '../wire/Trace.ts';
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

/** What an agent wrote, without the marks of its markup and without pieces of code. */
export function plain(text: string): string {
  return text
    .replace(/^```[^]*?(^```|$(?![^]))/gm, '')
    .replace(/^#+ /gm, '')
    .replace(/`([^`\n]+)`/g, '$1')
    .replace(/\*\*([^*\n]+)\*\*/g, '$1')
    .replace(/:?\s*$/, (end) => (end.startsWith(':') ? '.' : ''))
    .replace(/\n{3,}/g, '\n\n');
}

/** One sentence about a part, for those who hear where they are instead of seeing it. */
export function reached(node: Node, about: { inside: string; used: number; relies: number; notes: number }): string {
  const count = (many: number, one: string, more: string) => (many === 0 ? [] : [many === 1 ? one : `${many} ${more}`]);
  const place = whereabouts(node);
  return [
    `${node.name}, ${roleOf(node)}${place ? ` in ${place}` : ''}`,
    ...(node.change ? [node.change === 'added' ? 'new' : 'changed'] : []),
    ...(about.inside ? [`has ${about.inside}`] : []),
    ...count(about.used, 'used by 1 part', 'parts use it'),
    ...count(about.relies, 'relies on 1 part', 'parts it relies on'),
    ...count(about.notes, '1 note', 'notes'),
  ].join(', ');
}

/** A place that a followed value passes. */
export interface Stop {
  within: string;
  steps: Step[];
  /** Steps by which it arrives or leaves, or where it is asked about. The others only happen in between. */
  main: Step[];
  /** Whether the value goes from here to the next stop in the list. */
  joined: boolean;
  /** Other places it goes to from here. */
  others: string[];
}

/**
 * Places a value passes, in the order it travels. Values are often formed in several
 * places, so each stop says where it leads. What happens twice in one place is told once.
 */
export function stops({ steps, links }: Pick<Trace, 'steps' | 'links'>, way: 'origin' | 'use'): Stop[] {
  const order = [...steps].sort((a, b) => (way === 'origin' ? b.hops - a.hops : a.hops - b.hops));
  const found = new Map<string, Stop>();
  for (const step of order) {
    const stop = found.get(step.within) ?? { within: step.within, steps: [], main: [], joined: false, others: [] };
    found.set(step.within, stop);
    const same = stop.steps.findIndex((other) => other.kind === step.kind && other.exact === step.exact && written(other) === written(step));
    const known = stop.steps[same];
    if (!known) stop.steps.push(step);
    else if (step.hops < known.hops) stop.steps[same] = step;
  }
  const crossing = new Set(links.filter(([from, to]) => steps[from]?.within !== steps[to]?.within).flat());
  const told = new Set(steps.filter((step, at) => step.hops === 0 || crossing.has(at)).map(({ within, kind, ...step }) => `${within} ${kind} ${written({ kind, ...step })}`));
  const all = [...found.values()];
  for (const stop of all) {
    const main = stop.steps.filter((step) => told.has(`${step.within} ${step.kind} ${written(step)}`));
    // Hiding a single step would save nothing.
    stop.main = main.length === 0 || stop.steps.length - main.length < 2 ? stop.steps : main;
  }
  all.forEach((stop, at) => {
    const leads = new Set(links.filter(([from]) => steps[from]?.within === stop.within).map(([, to]) => steps[to]?.within));
    const next = all[at + 1]?.within;
    stop.joined = next !== undefined && leads.has(next);
    stop.others = all.map(({ within }) => within).filter((within) => within !== stop.within && within !== next && leads.has(within));
  });
  return all;
}

/** A stop of a value, as code: what it is called there, and what it is made from. */
export function written({ kind, name, text }: Pick<Step, 'kind' | 'name' | 'text'>): string {
  const from = text.replace(/\s+/g, ' ').trim();
  if (kind === 'call') return `${name}(${from})`;
  if ((kind === 'local' || kind === 'memory') && from && from !== name) return `${name} = ${from}`;
  return name;
}
