import assert from 'node:assert/strict';
import { chmodSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';

import { Folder } from '../browser/bridge.ts';
import { Window } from './window.ts';

const folder = new Folder();
const programs = new Folder();
let window: Window;
const ENTER = '\uE007';

before(async () => {
  folder.git('init', '-q', '-b', 'main');
  folder.write({ 'src/prices.ts': 'export function priceOf(sku: string): number {\n  return sku.length;\n}\n' });
  folder.commit('feat: prices');
  folder.write({ 'src/orders.ts': "import { priceOf } from './prices.ts';\nexport function totalOf(sku: string): number {\n  return priceOf(sku) * 2;\n}\n" });
  folder.commit('feat: orders');
  programs.write({
    claude: `#!/bin/sh
cat > /dev/null
echo '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"'"$PWD"'/src/orders.ts"}}]}}'
echo 'export function thanks(): string { return "Thank you"; }' >> src/orders.ts
echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Buyers are thanked now."}]}}'
`,
  });
  chmodSync(join(programs.path, 'claude'), 0o755);
  window = await Window.open(folder.path, programs.path);
});

after(async () => {
  await window?.close();
  folder.remove();
  programs.remove();
});

const shows = (text: string) => window.until(`return document.body.innerText.includes(arguments[0])`, text);

test('the program draws a project and finds a function in it', async () => {
  await window.until(`return document.querySelector('header nav') !== null`);
  assert.equal(await window.run(`return document.querySelectorAll('canvas').length`), 2);
  await window.type('/');
  await window.type('totalOf');
  await window.until(`return document.querySelector('[role=option]') !== null`);
  await window.type(ENTER);
  await shows('Function of 3 lines');
  await shows('priceOf');
});

test('words are kept, an agent acts on them, and the change is seen', async () => {
  await window.click(`//textarea[@id='say']`);
  await window.type('Thank people who buy.');
  await window.click(`//button[normalize-space()='Ask Claude Code']`);
  await shows('Buyers are thanked now.');
  await shows('Claude Code has finished.');
  await shows('1 part changed');
  assert.equal(readdirSync(join(folder.path, '.whip/intent')).length, 2);
});

test('the timeline shows the project before', async () => {
  await window.run(`const r=document.querySelector('input[type=range]'); r.value='0'; r.dispatchEvent(new Event('input',{bubbles:true}))`);
  await shows('feat: prices');
  await window.click(`//button[normalize-space()='Back to now']`);
  await window.until(`return !document.body.innerText.includes('Back to now')`);
});
