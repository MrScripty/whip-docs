import type { Node } from './Project.ts';

/**
 * How well a part answers what was typed, or null when it does not. Every typed word
 * has to appear; the last part of a name counts more than the folders around it.
 */
export function score(node: Node, words: readonly string[]): number | null {
  const name = node.name.toLowerCase();
  const key = node.key.toLowerCase();
  let total = node.kind === 'directory' ? 0.5 : node.kind === 'data' ? 0 : 1;
  for (const word of words) {
    if (name === word) total += 12;
    else if (name.startsWith(word)) total += 8;
    else if (startsPart(node.name, word)) total += 6;
    else if (name.includes(word)) total += 4;
    else if (key.includes(word)) total += 1.5;
    else return null;
  }
  return total - Math.min(name.length, 60) / 60;
}

export function find(nodes: Iterable<Node>, typed: string, most = 12): Node[] {
  const words = typed.toLowerCase().split(/[\s/]+/).filter(Boolean);
  if (words.length === 0) return [];
  const found: { node: Node; score: number }[] = [];
  for (const node of nodes) {
    if (node.parent === null) continue;
    const value = score(node, words);
    if (value !== null) found.push({ node, score: value });
  }
  return found
    .sort((a, b) => b.score - a.score || a.node.key.localeCompare(b.node.key))
    .slice(0, most)
    .map(({ node }) => node);
}

/** `scene` finds `SiteScene` and `site_scene` at the start of a part of the name. */
function startsPart(name: string, word: string): boolean {
  const parts = name.replace(/([a-z\d])([A-Z])/g, '$1 $2').toLowerCase().split(/[^a-z\d]+/);
  return parts.some((_, at) => parts.slice(at).join('').startsWith(word));
}
