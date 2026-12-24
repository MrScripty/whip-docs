import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';

import { Folder, show, type Shown } from './bridge.ts';

/** The principles of Calm Technology, as the running program shows them. The plan lists which test is for which. */

const folder = new Folder();
let shown: Shown;
const asked: string[] = [];

before(async () => {
  folder.write({
    'src/counter.ts': `export interface Counts { total: number }
export class Base { reset(): void {} }
export class Counter extends Base {
  total = 0;
  add(by: number): void { this.total = by; }
  show(): number { return this.total; }
  twice(by: number): number { this.add(by); return this.show(); }
  copy(): Counts { return { total: 0 }; }
}
`,
    'src/far.ts': 'export function far(): number {\n  return 1;\n}\n',
  });
  folder.git('init', '-q', '-b', 'main');
  folder.commit('feat: a counter');
  shown = await show(folder, undefined, true);
  shown.page.on('request', (request) => asked.push(request.url()));
  await shown.page.reload();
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

/** How often the model is drawn while `meanwhile` lasts. */
const drawings = async (meanwhile: () => Promise<unknown>) => {
  await shown.page.evaluate(() => {
    const seen = globalThis as unknown as { drawings: number };
    const kind = WebGL2RenderingContext.prototype;
    if (seen.drawings === undefined) {
      const draw = kind.drawElementsInstanced;
      kind.drawElementsInstanced = function (...given) {
        seen.drawings += 1;
        draw.apply(this, given);
      };
    }
    seen.drawings = 0;
  });
  await meanwhile();
  return shown.page.evaluate(() => (globalThis as unknown as { drawings: number }).drawings);
};
/** What the drawing itself holds, where that cannot be told from the page. */
const drawn = <T>(read: (scene: { warm: Map<number, number>; project: { find(key: string): { id: number } } }) => T) =>
  shown.page.evaluate(`(${read.toString()})(globalThis.whipScene)`) as Promise<T>;
const edges = () => shown.page.locator('.beyond').evaluateAll((sides) => sides.map((side) => Number((side as HTMLElement).style.opacity)));
const quiet = () => shown.page.waitForTimeout(1500);

test('every kind of connection is told apart, in the model and in words', async () => {
  await find('Counter');
  await about('Counter').getByRole('button', { name: /Base extends/ }).waitFor();
  await find('total');
  await about('total').getByRole('button', { name: /add changes it/ }).waitFor();
  await about('total').getByRole('button', { name: /show reads it/ }).waitFor();
  await find('twice');
  await about('twice').getByRole('button', { name: /add calls/ }).waitFor();
  await find('copy');
  await about('copy').getByRole('button', { name: /Counts takes its shape from/ }).waitFor();
  await shown.page.getByRole('button', { name: 'Key' }).click();
  const lines = await shown.page.locator('#key ul').nth(1).locator('li').evaluateAll((items) => items.map((item) => ({ name: item.textContent?.trim(), line: item.querySelector('svg')?.innerHTML })));
  assert.equal(new Set(lines.map(({ line }) => line)).size, lines.length);
  assert.ok(lines.length >= 6);
  await shown.page.getByRole('button', { name: 'Key' }).click();
});

test('a panel is there only while something is selected', async () => {
  assert.equal(await shown.page.getByRole('complementary').count(), 1);
  await shown.page.getByRole('complementary').getByRole('button', { name: 'Close' }).click();
  assert.equal(await shown.page.getByRole('complementary').count(), 0);
});

test('pointing at a part shows what it is connected to, until the pointer leaves', async () => {
  const { page } = shown;
  await page.keyboard.press('0');
  await quiet();
  const ends = () => page.evaluate(`[...globalThis.whipScene.pointed.bundles].map(({ side, to, from }) => side + ' ' + globalThis.whipScene.project.nodes.get(side === 'relies' ? to : from).name)`) as Promise<string[]>;
  assert.deepEqual(await ends(), []);
  const place = (await page.evaluate(`(() => {
    const scene = globalThis.whipScene;
    const { x, y, z } = scene.drawn.get(scene.project.find('src/counter.ts#Counter.twice').id);
    const at = scene.project2(x, y, z);
    const box = scene.canvas.getBoundingClientRect();
    return [box.left + at.x, box.top + at.y];
  })()`)) as [number, number];
  await page.mouse.move(...place);
  await quiet();
  assert.deepEqual((await ends()).sort(), ['relies add', 'relies show']);
  assert.equal(await page.getByRole('complementary').count(), 0);
  await page.mouse.move(place[0], 5);
  await quiet();
  assert.deepEqual(await ends(), []);
});

test('it is still while nothing happens', async () => {
  await quiet();
  assert.equal(await drawings(quiet), 0);
});

test('a change elsewhere is shown, and takes no attention', async () => {
  const { page } = shown;
  await find('twice');
  await about('twice').waitFor();
  await quiet();
  const focus = () => page.evaluate(() => document.activeElement?.outerHTML.slice(0, 80));
  const before = await focus();
  const times = await drawings(async () => {
    folder.write({ 'src/far.ts': 'export function far(): number {\n  return 2;\n}\n' });
    await page.waitForTimeout(2500);
  });
  assert.ok(times > 0);
  // The model shows it on the part itself.
  assert.ok(await drawn((scene) => scene.warm.has(scene.project.find('src/far.ts').id)));
  assert.equal(await focus(), before);
  assert.ok(await about('twice').isVisible());
  // It is told at the edge of the view that it lies beyond, and in no words.
  assert.ok((await edges()).some((warmth) => warmth > 0));
  assert.equal((await page.getByRole('status').allInnerTexts()).join('').trim(), '');
  assert.equal(await page.locator('dialog, [role=dialog], [role=alertdialog], [role=alert], [aria-live=assertive], audio').count(), 0);
});

test('what was noticed fades by itself', async () => {
  // As if a minute and a half had passed.
  await drawn((scene) => {
    for (const [id, at] of scene.warm) scene.warm.set(id, at - 90_000);
  });
  await shown.page.waitForFunction(() => [...document.querySelectorAll<HTMLElement>('.beyond')].every((side) => Number(side.style.opacity) === 0));
  assert.equal(await drawn((scene) => scene.warm.size), 0);
  await quiet();
  assert.equal(await drawings(quiet), 0);
});

test('looking leaves nothing behind', async () => {
  assert.deepEqual(readdirSync(folder.path).sort(), ['.git', 'src']);
  const kept = await shown.page.evaluate(() => [Object.keys(localStorage), document.cookie]);
  assert.deepEqual(kept, [['whip.last-project'], '']);
});

test('the reasons are in the words of a person, to the letter', async () => {
  const words = '  because 2 < 3 — "and"\tit\'s   mine.\nTwo lines ';
  await about('twice').getByLabel('What should change here, and why?').fill(words);
  await about('twice').getByRole('button', { name: /^(Only save it|Save it)/ }).click();
  await about('twice').getByText('Two lines').first().waitFor();
  const [file = ''] = readdirSync(join(folder.path, '.whip/intent'));
  const kept = JSON.parse(readFileSync(join(folder.path, '.whip/intent', file), 'utf8')) as Record<string, unknown>;
  assert.equal(kept.text, words);
  // Nothing else in it could be taken for a reason.
  assert.deepEqual(Object.keys(kept).sort(), ['about', 'at', 'head', 'heard', 'kind', 'text', 'version']);
});

test('it still works without any agent', async () => {
  await about('twice').getByLabel('What should change here, and why?').fill('It should');
  await about('twice').getByRole('button', { name: 'Save it', exact: true }).waitFor();
  assert.equal(await shown.page.getByRole('button', { name: /^Ask / }).count(), 0);
  await about('twice').getByLabel('What should change here, and why?').fill('');
});

test('a file that is broken for a while stays, and says so', async () => {
  folder.write({ 'src/far.ts': 'export function near(): number { return 3; }\nexport function far(: number {{{\n' });
  await find('far.ts');
  await about('far.ts').getByText('Part of it could not be read').waitFor();
  await about('far.ts').getByText(/1 function|2 functions/).waitFor();
  folder.write({ 'src/far.ts': 'export function far(): number {\n  return 2;\n}\n' });
  await about('far.ts').getByText('Part of it could not be read').waitFor({ state: 'detached' });
});

test('nothing leaves this computer', () => {
  assert.ok(asked.length > 0);
  assert.deepEqual(asked.filter((url) => !['127.0.0.1', ''].includes(new URL(url).hostname)), []);
});

test('it still works when the model cannot be drawn', async () => {
  const context = await shown.page.context().browser()!.newContext();
  const page = await context.newPage();
  await page.addInitScript(() => {
    HTMLCanvasElement.prototype.getContext = () => null;
  });
  await page.goto(shown.page.url());
  // The backend still has the folder open, so the page arrives in it by itself.
  await page.getByRole('navigation', { name: 'Where you are' }).waitFor();
  const tree = page.getByRole('tree', { name: 'Outline of the project' });
  if (!(await tree.isVisible())) await page.getByRole('button', { name: 'Outline' }).click();
  await tree.getByRole('treeitem', { name: /^src,/ }).click();
  await tree.getByRole('treeitem', { name: /^counter.ts,/ }).click();
  await page.getByRole('complementary', { name: 'About counter.ts' }).getByLabel('What should change here, and why?').waitFor();
  await context.close();
});

test('nothing went wrong on the way', () => assert.deepEqual(shown.complaints, []));
