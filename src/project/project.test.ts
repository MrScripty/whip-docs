import assert from 'node:assert/strict';
import test from 'node:test';

import { connections, contents } from './connections.ts';
import { find } from './find.ts';
import { edge, node, project } from './samples.ts';
import { how, whereabouts } from './words.ts';

const shop = () => project(
  [node(0, null, 'directory', ''), node(1, 0, 'directory', 'src'), node(2, 1, 'file', 'src/orders.ts'), node(3, 2, 'type', 'src/orders.ts#SiteOrders'), node(4, 3, 'method', 'src/orders.ts#SiteOrders.place'), node(5, 3, 'data', 'src/orders.ts#SiteOrders.open'), node(6, 1, 'file', 'src/shop.ts'), node(7, 6, 'function', 'src/shop.ts#sell')],
  [edge(7, 4), edge(7, 5, 'read'), edge(4, 5, 'write'), edge(6, 2, 'import')],
);
const names = (list: { node: { name: string } }[]) => list.map(({ node: { name } }) => name);

test('a patch replaces, removes and reconnects in place', () => {
  const shown = shop();
  shown.apply({ nodes: [{ ...node(4, 3, 'method', 'src/orders.ts#SiteOrders.place'), change: 'modified' }, node(8, 2, 'function', 'src/orders.ts#total')], gone: [7], edges: [edge(4, 8)], cut: [{ from: 7, to: 4, kind: 'call' }, { from: 7, to: 5, kind: 'read' }], touched: [4] });
  assert.equal(shown.find('src/orders.ts#SiteOrders.place')?.change, 'modified');
  assert.deepEqual(shown.children(2), [3, 8]);
  assert.equal(shown.find('src/shop.ts#sell'), undefined);
  assert.deepEqual([...shown.edgesOf(4)].map(({ from, to }) => `${from}>${to}`), ['4>5', '4>8']);
});

test('something gone is found again as the nearest thing around it', () => {
  const shown = shop();
  assert.equal(shown.nearest('src/orders.ts#SiteOrders.gone.deeper').name, 'SiteOrders');
  assert.equal(shown.nearest('src/orders.ts#gone').name, 'orders.ts');
  assert.equal(shown.nearest('src/old/gone.ts').name, 'src');
  assert.equal(shown.nearest('gone.ts').parent, null);
});

test('connections name types instead of their fields, and files beside files', () => {
  assert.deepEqual(names(connections(shop(), 7).relies), ['SiteOrders', 'place']);
  const file = connections(shop(), 2);
  assert.deepEqual(names(file.used), ['shop.ts']);
  assert.deepEqual(file.used[0]?.kinds.toSorted(), ['call', 'import', 'read']);
  assert.equal(contents(shop(), 3), '1 function, 1 field');
});

test('an import is not worth saying beside something stronger', () => {
  assert.equal(how(['import', 'call'], true), 'calls');
  assert.equal(how(['import'], false), 'imports it');
  assert.equal(whereabouts(node(4, 3, 'method', 'src/orders.ts#SiteOrders.place')), 'src/orders.ts in SiteOrders');
});

test('finding prefers whole names, then beginnings of words', () => {
  const nodes = [...shop().nodes.values()];
  assert.equal(find(nodes, 'place')[0]?.name, 'place');
  assert.equal(find(nodes, 'orders')[0]?.name, 'orders.ts');
  assert.equal(find(nodes, 'orders place')[0]?.name, 'place');
  assert.deepEqual(find(nodes, 'nothing like it'), []);
  assert.deepEqual(find(nodes, '  '), []);
});
