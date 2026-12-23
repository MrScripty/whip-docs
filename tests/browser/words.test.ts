import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';

import { Folder, show, type Shown } from './bridge.ts';

const folder = new Folder();
let shown: Shown;

before(async () => {
  folder.git('init', '-q', '-b', 'main');
  folder.write({ 'src/prices.ts': 'export function priceOf(sku: string): number {\n  return sku.length;\n}\n' });
  folder.commit('feat: prices');
  folder.write({ 'src/orders.ts': "import { priceOf } from './prices.ts';\nexport function totalOf(sku: string): number {\n  return priceOf(sku) * 2;\n}\n" });
  folder.commit('feat: orders');
  shown = await show(folder);
  await shown.page.getByRole('button', { name: 'Open a folder' }).click();
  await shown.page.getByRole('navigation', { name: 'Where you are' }).waitFor();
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
const said = 'Never round up.  The buyer\n"always" wins.';

test('keeps what was said, word for word, with the part it was about', async () => {
  await find('priceOf');
  await about('priceOf').getByLabel('What should change here, and why?').fill(said);
  await about('priceOf').getByRole('button', { name: /^(Only save it|Save it)$/ }).click();
  await about('priceOf').getByRole('button', { name: /Never round up/ }).waitFor();
  const kept = join(folder.path, '.whip/intent');
  const records = readdirSync(kept).map((name) => JSON.parse(readFileSync(join(kept, name), 'utf8')) as { text: string; about: { key: string }[] });
  assert.equal(records.length, 1);
  assert.equal(records[0]?.text, said);
  assert.equal(records[0]?.about[0]?.key, 'src/prices.ts#priceOf');
  // Whoever looks at the whole folder finds it too.
  await find('src');
  await about('src').getByRole('button', { name: /about priceOf.*Never round up/s }).waitFor();
});

test('shows the project as it was, and the present again', async () => {
  const { page } = shown;
  await about('src').getByText('Folder with 2 files').waitFor();
  const slider = page.getByRole('slider', { name: 'Moment that is shown' });
  await slider.focus();
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  await about('src').getByText(/^folder with 1 file$/).waitFor();
  assert.match((await slider.getAttribute('aria-valuetext')) ?? '', /feat: prices$/);
  // Nothing had been said by then.
  assert.equal(await about('src').getByRole('button', { name: /Never round up/ }).count(), 0);
  await page.getByRole('button', { name: 'Back to now' }).click();
  await about('src').getByText('Folder with 2 files').waitFor();
  await about('src').getByRole('button', { name: /Never round up/ }).waitFor();
});

test('a new commit joins the timeline', async () => {
  const slider = shown.page.getByRole('slider', { name: 'Moment that is shown' });
  assert.equal(await slider.getAttribute('max'), '2');
  folder.commit('docs: keep the words');
  await shown.page.waitForFunction(() => document.querySelector('input[type=range]')?.getAttribute('max') === '3');
});

test('nothing went wrong on the way', () => assert.deepEqual(shown.complaints, []));
