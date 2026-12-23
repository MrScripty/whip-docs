import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { after, before, test } from 'node:test';

import { Folder, show, type Shown } from './bridge.ts';

const folder = new Folder();
let shown: Shown;
const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');

before(async () => {
  folder.git('init', '-q', '-b', 'main');
  folder.write({
    'src/prices.ts': 'export function priceOf(sku: string): number {\n  return sku.length;\n}\n',
    'src/orders.ts': "import { priceOf } from './prices.ts';\nexport function totalOf(sku: string): number {\n  return priceOf(sku) * 2;\n}\n",
  });
  folder.commit('feat: a shop');
  folder.write({ 'src/orders.ts': 'export function totalOf(): number {\n  return 0;\n}\n' });
  shown = await show(folder);
});

after(async () => {
  await shown?.close();
  folder.remove();
});

/** Problems that a tool can find, in both colour schemes. */
async function problems(): Promise<string[]> {
  const found: string[] = [];
  for (const colorScheme of ['light', 'dark'] as const) {
    await shown.page.emulateMedia({ colorScheme });
    await shown.page.evaluate(axe);
    found.push(
      ...(await shown.page.evaluate(async () => {
        const { axe } = globalThis as unknown as { axe: { run(): Promise<{ passes: unknown[]; violations: { id: string; nodes: { html: string; failureSummary: string }[] }[] }> } };
        const { passes, violations } = await axe.run();
        if (passes.length < 8) throw new Error(`Only ${passes.length} rules had anything to look at.`);
        return violations.flatMap(({ id, nodes }) => nodes.map(({ html, failureSummary }) => `${id}: ${html.slice(0, 160)}\n${failureSummary}`));
      })).map((text) => `${colorScheme} ${text}`),
    );
  }
  return found;
}

test('the first screen has names and contrast', async () => {
  await shown.page.getByRole('button', { name: 'Open a folder' }).waitFor();
  assert.deepEqual(await problems(), []);
});

test('so does everything around an open project', async () => {
  const { page } = shown;
  await page.getByRole('button', { name: 'Open a folder' }).click();
  await page.getByRole('navigation', { name: 'Where you are' }).waitFor();
  await page.getByRole('button', { name: 'Outline' }).click();
  await page.getByRole('button', { name: 'Key' }).click();
  assert.deepEqual(await problems(), []);
});

test('several parts can be chosen, and spoken about, without a pointer', async () => {
  const { page } = shown;
  const row = (name: string) => page.getByRole('tree', { name: 'Outline of the project' }).getByRole('treeitem', { name: new RegExp(`^${name},`) });
  await row('src').focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  const first = page.getByRole('tree', { name: 'Outline of the project' }).getByRole('treeitem', { selected: true });
  await first.waitFor();
  const [one, other] = (await first.getAttribute('aria-label'))?.startsWith('orders') ? ['orders.ts', 'prices.ts'] : ['prices.ts', 'orders.ts'];
  await row(other).focus();
  await page.keyboard.press('Control+Enter');
  assert.equal(await page.getByRole('tree', { name: 'Outline of the project' }).getByRole('treeitem', { selected: true }).count(), 2);
  await page.getByText(`About ${one}, ${other}`).waitFor();
  await page.getByLabel('What should change here, and why?').fill('Keep these two together.');
  assert.deepEqual(await problems(), []);
});

test('nothing went wrong on the way', () => assert.deepEqual(shown.complaints, []));
