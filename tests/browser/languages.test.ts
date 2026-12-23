import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';

import { Folder, show, type Shown } from './bridge.ts';

/** Every language the README names answers the same questions in the running program. */

/** In each, `total…` names what it was given and hands it to `price…` in another file. */
const LANGUAGES: Record<string, { price: string; total: string; files: Record<string, string> }> = {
  Rust: {
    price: 'price_rust',
    total: 'total_rust',
    files: {
      'rust/src/lib.rs': 'mod prices;\nuse crate::prices::price_rust;\npub struct ShopRust { pub open: bool }\npub fn total_rust(kind: u32) -> u32 {\n    let item = kind;\n    price_rust(item)\n}\n',
      'rust/src/prices.rs': 'pub fn price_rust(sku: u32) -> u32 {\n    sku * 2\n}\n',
    },
  },
  TypeScript: {
    price: 'priceTypescript',
    total: 'totalTypescript',
    files: {
      'typescript/orders.ts': "import { priceTypescript } from './prices.ts';\nexport function totalTypescript(kind: string): number {\n  const item = kind;\n  return priceTypescript(item);\n}\n",
      'typescript/prices.ts': 'export function priceTypescript(sku: string): number {\n  return sku.length;\n}\n',
    },
  },
  TSX: {
    price: 'priceTsx',
    total: 'TotalTsx',
    files: {
      'tsx/Orders.tsx': "import { priceTsx } from './prices';\nexport function TotalTsx({ kind }: { kind: string }) {\n  const item = kind;\n  return <b>{priceTsx(item)}</b>;\n}\n",
      'tsx/prices.tsx': 'export function priceTsx(sku: string) {\n  return <i>{sku}</i>;\n}\n',
    },
  },
  JavaScript: {
    price: 'priceJavascript',
    total: 'totalJavascript',
    files: {
      'javascript/orders.js': "import { priceJavascript } from './prices.js';\nexport function totalJavascript(kind) {\n  const item = kind;\n  return priceJavascript(item);\n}\n",
      'javascript/prices.js': 'export function priceJavascript(sku) {\n  return sku.length;\n}\n',
    },
  },
  JSX: {
    price: 'priceJsx',
    total: 'TotalJsx',
    files: {
      'jsx/Orders.jsx': "import { priceJsx } from './prices';\nexport function TotalJsx({ kind }) {\n  const item = kind;\n  return <b>{priceJsx(item)}</b>;\n}\n",
      'jsx/prices.jsx': 'export function priceJsx(sku) {\n  return <i>{sku}</i>;\n}\n',
    },
  },
  Python: {
    price: 'price_python',
    total: 'total_python',
    files: {
      'python/orders.py': 'from prices import price_python\n\n\ndef total_python(kind):\n    item = kind\n    return price_python(item)\n',
      'python/prices.py': 'def price_python(sku):\n    return len(sku)\n',
    },
  },
  Lua: {
    price: 'price_lua',
    total: 'total_lua',
    files: {
      'lua/orders.lua': "local prices = require('prices')\n\nfunction total_lua(kind)\n  local item = kind\n  return prices.price_lua(item)\nend\n",
      'lua/prices.lua': 'local M = {}\n\nfunction M.price_lua(sku)\n  return #sku\nend\n\nreturn M\n',
    },
  },
  Kotlin: {
    price: 'priceKotlin',
    total: 'totalKotlin',
    files: {
      'kotlin/Orders.kt': 'package shop\n\nfun totalKotlin(kind: String): Int {\n    val item = kind\n    return priceKotlin(item)\n}\n',
      'kotlin/Prices.kt': 'package shop\n\nfun priceKotlin(sku: String): Int {\n    return sku.length\n}\n',
    },
  },
  Zig: {
    price: 'priceZig',
    total: 'totalZig',
    files: {
      'zig/orders.zig': 'const prices = @import("prices.zig");\n\npub fn totalZig(kind: u32) u32 {\n    const item = kind;\n    return prices.priceZig(item);\n}\n',
      'zig/prices.zig': 'pub fn priceZig(sku: u32) u32 {\n    return sku * 2;\n}\n',
    },
  },
  'C#': {
    price: 'PriceSharp',
    total: 'TotalSharp',
    files: {
      'csharp/Orders.cs': 'namespace Shop;\n\npublic class Orders\n{\n    public int TotalSharp(string kind)\n    {\n        var item = kind;\n        return Prices.PriceSharp(item);\n    }\n}\n',
      'csharp/Prices.cs': 'namespace Shop;\n\npublic static class Prices\n{\n    public static int PriceSharp(string sku)\n    {\n        return sku.Length;\n    }\n}\n',
    },
  },
  C: {
    price: 'price_c',
    total: 'total_c',
    files: {
      'c/prices.h': 'int price_c(int sku);\n',
      'c/orders.c': '#include "prices.h"\n\nint total_c(int kind) {\n    int item = kind;\n    return price_c(item);\n}\n',
      'c/prices.c': '#include "prices.h"\n\nint price_c(int sku) {\n    return sku * 2;\n}\n',
    },
  },
  'C++': {
    price: 'priceCpp',
    total: 'totalCpp',
    files: {
      'cpp/prices.hpp': '#pragma once\nnamespace shop { int priceCpp(int sku); }\n',
      'cpp/orders.cpp': '#include "prices.hpp"\n\nint totalCpp(int kind) {\n    int item = kind;\n    return shop::priceCpp(item);\n}\n',
      'cpp/prices.cpp': '#include "prices.hpp"\n\nnamespace shop {\nint priceCpp(int sku) {\n    return sku * 2;\n}\n}\n',
    },
  },
  Odin: {
    price: 'price_odin',
    total: 'total_odin',
    files: {
      'odin/orders.odin': 'package shop\n\ntotal_odin :: proc(kind: int) -> int {\n\titem := kind\n\treturn price_odin(item)\n}\n',
      'odin/prices.odin': 'package shop\n\nprice_odin :: proc(sku: int) -> int {\n\treturn sku * 2\n}\n',
    },
  },
  'Svelte 5': {
    price: 'priceSvelte',
    total: 'totalSvelte',
    files: {
      'svelte/Orders.svelte': "<script lang=\"ts\">\n  import { priceSvelte } from './prices.svelte.ts';\n  let { kind }: { kind: string } = $props();\n  let count = $state(1);\n  function totalSvelte(of: string): number {\n    const item = of;\n    return priceSvelte(item) * count;\n  }\n</script>\n\n<button onclick={() => (count += 1)}>{totalSvelte(kind)}</button>\n",
      'svelte/prices.svelte.ts': 'export function priceSvelte(sku: string): number {\n  return sku.length;\n}\n',
    },
  },
};

const folder = new Folder();
let shown: Shown;

before(async () => {
  for (const { files } of Object.values(LANGUAGES)) folder.write(files);
  folder.git('init', '-q', '-b', 'main');
  folder.commit('feat: a shop in every language');
  shown = await show(folder, undefined, true);
  await shown.page.getByRole('button', { name: 'Open a folder' }).click();
  await shown.page.getByRole('navigation', { name: 'Where you are' }).waitFor();
});

after(async () => {
  await shown?.close();
  folder.remove();
});

const about = (name: string) => shown.page.getByRole('complementary', { name: `About ${name}` });

for (const [language, { price, total }] of Object.entries(LANGUAGES)) {
  test(`${language}: a call is found in another file, and its argument followed to where it was made`, { timeout: 15_000 }, async () => {
    const { page } = shown;
    await page.keyboard.press('Control+k');
    await page.keyboard.type(price);
    await page.getByRole('option', { name: new RegExp(`^${price}\\b.*(function|method)`) }).first().click({ timeout: 5000 });
    const panel = about(price);
    await panel.getByRole('button', { name: new RegExp(`${total} calls it`) }).waitFor({ timeout: 5000 });
    assert.equal(await panel.getByText('Part of it could not be read').count(), 0);

    await panel.getByRole('button', { name: 'sku', exact: true }).click({ timeout: 5000 });
    const caller = panel.getByRole('listitem').filter({ has: page.getByRole('button', { name: total, exact: true }) });
    await caller.locator('code', { hasText: /^item = (kind|of)$/ }).first().waitFor({ timeout: 5000 });
    await panel.getByRole('button', { name: 'Stop following' }).click();
  });
}

test('nothing went wrong on the way', () => assert.deepEqual(shown.complaints, []));
