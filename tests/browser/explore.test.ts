import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';

import { Folder, show, type Shown } from './bridge.ts';

const folder = new Folder();
let shown: Shown;

before(async () => {
  folder.write({
    'src/orders.ts': `import { priceOf } from './prices.ts';
export interface Order { sku: string; amount: number }
export function totalOf(order: Order): number {
  return priceOf(order.sku) * order.amount;
}
`,
    'src/prices.ts': `const PRICES: Record<string, number> = { tea: 4 };
export function priceOf(sku: string): number {
  return PRICES[sku] ?? 0;
}
`,
    'src/checkout.ts': `import { totalOf } from './orders.ts';
export function checkout(kind: string): string {
  const total = totalOf({ sku: kind, amount: 2 });
  return String(total);
}
`,
  });
  folder.git('init', '-q', '-b', 'main');
  folder.commit('feat: a shop');
  shown = await show(folder);
});

after(async () => {
  await shown?.close();
  folder.remove();
});

const find = async (typed: string) => {
  await shown.page.keyboard.press('Control+k');
  await shown.page.keyboard.type(typed);
  await shown.page.getByRole('option').first().waitFor();
  await shown.page.keyboard.press('Enter');
};
const about = (name: string) => shown.page.getByRole('complementary', { name: `About ${name}` });

test('opens a folder and finds a function with what it is connected to', async () => {
  const { page } = shown;
  await page.getByRole('button', { name: 'Open a folder' }).click();
  await page.getByRole('navigation', { name: 'Where you are' }).waitFor();
  await find('totalOf');
  const panel = about('totalOf');
  await panel.getByRole('button', { name: /checkout calls it/ }).waitFor();
  await panel.getByRole('button', { name: /priceOf calls/ }).waitFor();
});

test('follows an argument back to where it was made', async () => {
  const { page } = shown;
  await find('priceOf');
  await about('priceOf').getByRole('button', { name: 'sku', exact: true }).click();
  const steps = about('priceOf').getByRole('listitem');
  await steps.getByRole('button', { name: 'checkout' }).waitFor();
  await page.keyboard.press('Escape');
  await about('priceOf').getByRole('heading', { name: 'Used by' }).waitFor();
});

test('shows an edit as it happens', async () => {
  folder.write({ 'src/prices.ts': `const PRICES: Record<string, number> = { tea: 5 };
export function priceOf(sku: string): number {
  return withTax(PRICES[sku] ?? 0);
}
export function withTax(price: number): number {
  return price * 1.2;
}
` });
  await about('priceOf').getByRole('button', { name: /withTax calls/ }).waitFor();
  await about('priceOf').getByText('changed since the last commit').waitFor();
});

test('can be walked by keyboard, in the model and as text', async () => {
  const { page } = shown;
  await page.getByRole('tree', { name: 'Model of the project' }).focus();
  await page.keyboard.press('Escape');
  await about('prices.ts').waitFor();
  // Somebody who cannot see the model hears where the keys lead.
  await page.getByRole('treeitem', { name: /^prices.ts, file in src/ }).waitFor({ state: 'attached' });
  await page.keyboard.press('Enter');
  await page.getByRole('button', { name: 'Outline' }).click();
  const tree = page.getByRole('tree', { name: 'Outline of the project' });
  await tree.getByRole('treeitem', { name: /^prices.ts/ }).focus();
  await page.keyboard.press('ArrowDown');
  await about('PRICES').waitFor();
  await page.keyboard.press('ArrowLeft');
  await about('prices.ts').waitFor();
});

test('the keys go on from what was found', async () => {
  const { page } = shown;
  const reached = (name: RegExp) => page.getByRole('tree', { name: 'Model of the project' }).getByRole('treeitem', { name });
  await find('totalOf');
  await reached(/^totalOf, function in src.orders.ts, .*used by 1 part/).waitFor({ state: 'attached' });
  assert.equal(await page.evaluate(() => document.activeElement?.getAttribute('aria-label')), 'Model of the project');
  await about('totalOf').getByRole('button', { name: /priceOf calls/ }).press('Enter');
  await reached(/^priceOf/).waitFor({ state: 'attached' });
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === 'Model of the project');
  await page.keyboard.press('Escape');
  await reached(/^prices.ts, file/).waitFor({ state: 'attached' });
});

test('nothing went wrong on the way', () => assert.deepEqual(shown.complaints, []));
