import assert from 'node:assert/strict';
import { chmodSync, existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';

import { Folder, show, type Shown } from './bridge.ts';

const folder = new Folder();
const programs = new Folder();
let shown: Shown;

/** Reports like Claude Code does, and waits for a sign before each step. */
const AGENT = `#!/bin/sh
cat > task.txt
echo $$ > agent.pid
step() { while [ ! -e "$1" ]; do sleep 0.05; done; }
say() { echo '{"type":"assistant","message":{"content":['"$1"']}}'; }
say '{"type":"tool_use","name":"Read","input":{"file_path":"'"$PWD"'/src/prices.ts"}}'
step one
say '{"type":"tool_use","name":"Edit","input":{"file_path":"'"$PWD"'/src/orders.ts"}}'
echo 'export function thanks(): string { return "Thank you"; }' >> src/orders.ts
step two
say '{"type":"text","text":"Buyers are thanked now."}'
`;

before(async () => {
  programs.write({ claude: AGENT });
  chmodSync(join(programs.path, 'claude'), 0o755);
  folder.write({
    'src/prices.ts': 'export function priceOf(sku: string): number {\n  return sku.length;\n}\n',
    'src/orders.ts': 'export function place(): void {}\n',
  });
  shown = await show(folder, programs.path);
  await shown.page.getByRole('button', { name: 'Open a folder' }).click();
  await shown.page.getByRole('navigation', { name: 'Where you are' }).waitFor();
});

after(async () => {
  await shown?.close();
  folder.remove();
  programs.remove();
});

const about = (name: string) => shown.page.getByRole('complementary', { name: `About ${name}` });
const working = () => shown.page.getByRole('region', { name: 'Claude Code' });

test('an agent gets the words, is seen at work, and leaves what it changed beside them', async () => {
  const { page } = shown;
  await page.keyboard.press('Control+k');
  await page.keyboard.type('orders.ts');
  await page.getByRole('option').first().waitFor();
  await page.keyboard.press('Enter');
  await about('orders.ts').getByLabel('What should change here, and why?').fill('Thank people who buy.');
  await about('orders.ts').getByRole('button', { name: 'Ask Claude Code' }).click();
  await working().getByText('is reading').waitFor();
  await working().getByRole('button', { name: 'prices.ts' }).waitFor();

  folder.write({ one: '' });
  await working().getByText('is changing').waitFor();
  // The new function is there before the agent has finished.
  await page.getByRole('button', { name: 'Outline' }).click();
  await page.getByRole('tree', { name: 'Outline of the project' }).getByRole('treeitem', { name: /^orders.ts/ }).focus();
  await page.keyboard.press('ArrowRight');
  await page.getByRole('treeitem', { name: /^thanks/ }).waitFor();
  await page.getByRole('button', { name: 'Outline' }).click();

  folder.write({ two: '' });
  await working().getByText('Buyers are thanked now.').waitFor();
  await working().getByRole('button', { name: '1 part changed.' }).click();
  await about('orders.ts').getByText('1 part changed while Claude Code worked').waitFor();
  await working().getByRole('button', { name: 'Close' }).click();
  await working().waitFor({ state: 'detached' });
});

test('an agent can be stopped', async () => {
  folder.drop('one');
  const panel = about('orders.ts');
  await panel.getByLabel('What should change here, and why?').fill('Take your time.');
  await panel.getByRole('button', { name: 'Ask Claude Code' }).click();
  await working().getByText('is reading').waitFor();
  await working().getByRole('button', { name: 'Stop it' }).click();
  await working().getByText('Claude Code was stopped.').waitFor();
  await panel.getByText('Nothing changed while Claude Code worked, until it was stopped').waitFor();
});

test('a terminal is followed only while that is wanted', async () => {
  const { page } = shown;
  await page.getByRole('navigation', { name: 'Where you are' }).getByRole('button').first().click();
  const settings = join(folder.path, '.claude/settings.local.json');
  const choice = page.getByLabel(/Show Claude Code at work/);
  assert.equal(await choice.isChecked(), false);
  assert.deepEqual([settings, join(folder.path, '.whip/live')].filter(existsSync), []);
  // Answers come late here, so that an old one could undo a newer wish.
  await page.route('**/request', async (route) => {
    const response = await route.fetch();
    if (route.request().postData()?.includes('"agents"')) await page.waitForTimeout(400);
    await route.fulfill({ response });
  });
  await choice.check();
  await until(() => existsSync(settings));
  await page.waitForTimeout(100);
  await choice.uncheck();
  for (let looks = 0; looks < 20; looks += 1) {
    assert.equal(await choice.isChecked(), false);
    await page.waitForTimeout(50);
  }
  await page.unroute('**/request');
  await until(() => !existsSync(settings));
});

test('nothing went wrong on the way', () => assert.deepEqual(shown.complaints, []));

test('an agent ends with the program that started it', async () => {
  const panel = shown.page.getByRole('complementary');
  await panel.getByLabel('What should change here, and why?').fill('Wait for a sign.');
  await panel.getByRole('button', { name: 'Ask Claude Code' }).click();
  await working().getByText('is reading').waitFor();
  const agent = Number(readFileSync(join(folder.path, 'agent.pid'), 'utf8'));
  process.kill(agent, 0);
  await shown.close();
  assert.throws(() => process.kill(agent, 0), { code: 'ESRCH' });
});

async function until(met: () => boolean): Promise<void> {
  for (let tries = 0; tries < 200; tries += 1) {
    if (met()) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error('It did not happen in ten seconds.');
}
