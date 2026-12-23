// Run against Vite with GRAPH_TEST_ORIGIN; exercises the browser fixture, not native IPC.
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright');
const assert = require('node:assert/strict');
const origin = process.env.GRAPH_TEST_ORIGIN || 'http://127.0.0.1:1421';

(async () => {
  const browser = await chromium.launch({
    ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}),
    headless: true,
    args: ['--enable-unsafe-swiftshader'],
  });
  try {
    const page = await browser.newPage({ viewport: { width: 1680, height: 1050 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(origin + '/?preview=1');
    const canvas = page.locator('.graph-mount canvas');
    const inspector = page.getByRole('complementary', { name: 'Selection inspector' });
    const file = id => page.locator(`[data-node-id="${id}"]`);
    const selectedFile = () => page.locator('.file-name.selected').getAttribute('data-node-id');
    const symbolIndex = () => page.locator('.symbol-list').first().evaluate(list =>
      [...list.children].findIndex(button => button.classList.contains('selected')));
    const press = key => canvas.press(key);

    await file('dir:src').click();
    await press('Enter');
    assert.equal(await selectedFile(), 'file:src/checkout.rs');
    for (const [key, id] of [
      ['ArrowRight', 'file:src/inventory.rs'], ['ArrowDown', 'file:src/lib.rs'],
      ['ArrowLeft', 'file:src/inventory.rs'], ['ArrowUp', 'file:src/checkout.rs'],
      ['ArrowLeft', 'file:src/receipt.rs'], ['ArrowRight', 'file:src/checkout.rs'],
    ]) {
      await press(key);
      assert.equal(await selectedFile(), id);
    }
    console.log('PASS Enter opens directory files; arrows navigate files and wrap within the directory');

    await press('Enter');
    assert.equal(await page.getByRole('button', { name: 'Collapse src/checkout.rs', exact: true }).getAttribute('aria-expanded'), 'true');
    const count = await page.locator('.symbol-list button').count();
    assert(count > 1);
    assert.equal(await symbolIndex(), 0);
    await page.getByLabel('Intent', { exact: true }).fill('Keep this draft while navigating.');
    await page.getByLabel('Intent', { exact: true }).press('End');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Backspace');
    assert.equal(await page.getByLabel('Intent', { exact: true }).inputValue(), 'Keep this draft while navigating.');
    assert.equal(await symbolIndex(), 0);
    for (let i = 1; i < count; i++) {
      await press('ArrowDown');
      assert.equal(await symbolIndex(), i);
    }
    await press('ArrowRight');
    assert.equal(await symbolIndex(), 0);
    assert.equal(await page.getByLabel('Intent', { exact: true }).inputValue(), 'Keep this draft while navigating.');
    await press('ArrowLeft');
    assert.equal(await symbolIndex(), count - 1);
    await press('ArrowUp');
    assert.equal(await symbolIndex(), count - 2);
    await press('Enter');
    assert.equal(await symbolIndex(), count - 2);
    console.log('PASS All symbols are reachable, Enter at a symbol stays put, drafts survive navigation, and editing keeps normal keys');

    // Other files expanded with the existing disclosure must survive keyboard collapse.
    await page.getByRole('button', { name: 'Expand src/inventory.rs', exact: true }).click();
    const otherCount = await page.locator('.symbol-list').nth(1).locator('button').count();
    await press('Backspace');
    assert.equal(await selectedFile(), 'file:src/checkout.rs');
    assert.equal(await page.locator('.symbol-scene-label').count(), otherCount);
    await press('Enter');
    assert.equal(await symbolIndex(), 0);
    assert.equal(await page.getByLabel('Intent', { exact: true }).inputValue(), 'Keep this draft while navigating.');
    await press('Backspace');
    await press('ArrowRight');
    assert.equal(await selectedFile(), 'file:src/inventory.rs');
    await press('Backspace'); // Expanded file selected without an active symbol.
    assert.equal(await selectedFile(), 'file:src/inventory.rs');
    assert.equal(await page.locator('.symbol-scene-label').count(), 0);
    await press('Backspace');
    assert.equal(await selectedFile(), 'dir:src');
    console.log('PASS Backspace collapses only the current file, preserves drafts, then returns to its directory');

    await press('ArrowDown');
    assert.equal(await selectedFile(), 'dir:src/domain');
    await press('Enter');
    assert.equal(await selectedFile(), 'file:src/domain/mod.rs');
    await press('Backspace');
    assert.equal(await selectedFile(), 'dir:src/domain');
    await press('Backspace');
    assert.equal(await selectedFile(), 'dir:src');
    await press('ArrowDown');
    assert.equal(await selectedFile(), 'dir:src/domain');
    console.log('PASS Nested directory navigation and preferred child memory still work after leaving file navigation');

    await file('repo:.').click();
    await press('Enter');
    assert.equal(await selectedFile(), 'file:Cargo.lock');
    await press('Enter');
    assert.equal(await selectedFile(), 'file:Cargo.lock');
    assert.equal(await page.locator('.symbol-scene-label').count(), 0);
    await press('Backspace');
    assert.equal(await selectedFile(), 'repo:.');
    await press('Backspace');
    assert.equal(await selectedFile(), 'repo:.');
    await press('Tab');
    assert.equal(await selectedFile(), 'file:Cargo.lock');
    await press('Tab');
    assert.equal(await selectedFile(), 'repo:.');
    await press('Shift+Tab');
    assert(!(await canvas.evaluate(element => element === document.activeElement)));
    console.log('PASS Files without symbols, the repository boundary, legacy Tab focus, and Shift+Tab exit remain usable');

    // Repeat the directory -> file -> symbol -> file -> directory path with multilingual analysis.
    await page.goto(origin + '/?preview=mixed');
    await file('dir:api').click();
    await press('Enter');
    const apiFiles = await page.locator('[data-node-id^="file:api/"]').count();
    for (let i = 0; i < apiFiles && await selectedFile() !== 'file:api/handler.py'; i++) await press('ArrowDown');
    assert.equal(await selectedFile(), 'file:api/handler.py');
    await press('Enter');
    assert.equal(await symbolIndex(), 0);
    assert(await inspector.locator('.intent-composer').isVisible());
    await press('ArrowDown');
    assert.equal(await symbolIndex(), 1);
    await press('Backspace');
    assert.equal(await selectedFile(), 'file:api/handler.py');
    await press('Backspace');
    assert.equal(await selectedFile(), 'dir:api');
    assert.deepEqual(errors, []);
    console.log('PASS Multilingual symbol navigation follows the same keyboard path without browser errors');

    // Inspect actual Three.js objects separately, without adding production test hooks.
    await page.evaluate(async () => {
      const { DirectoryGraphScene } = await import('/src/lib/graph-v0/ThreeDirectoryGraphScene.ts');
      const { fileRelationSnapshotToRenderGraph } = await import('/src/lib/graph-v0/adapters.ts');
      const { fixtureFiles } = await import('/src/lib/intent/fileWorkspaceFixture.ts');
      const graph = fileRelationSnapshotToRenderGraph(fixtureFiles);
      graph.nodes.push({ id: 'dir:empty', kind: 'directory', name: 'empty', path: 'empty', parentId: graph.rootNodeId, childIds: [] });
      const root = graph.nodes.find(node => node.id === graph.rootNodeId);
      root.childIds = [...root.childIds, 'dir:empty'];
      const mount = document.createElement('div');
      mount.style.cssText = 'position:fixed;inset:0'; document.body.append(mount);
      const scene = new DirectoryGraphScene(mount);
      const ensure = (condition, message) => { if (!condition) throw Error(message); };
      const options = { layoutAlgorithm: 'weighted-safe-radial-tree', selectedNodeId: 'dir:src', onSelect: selection => {
        options.selectedNodeId = selection.id; scene.updateGraph(graph, options);
      } };
      const key = (key, repeat = false) => mount.querySelector('canvas').dispatchEvent(new KeyboardEvent('keydown', { key, repeat, bubbles: true, cancelable: true }));
      try {
        scene.updateGraph(graph, options);
        const original = scene.nodeEntries.get('file:src/checkout.rs').mesh;
        const position = original.position.clone();
        key('Enter');
        ensure(!scene.nodeEntries.get('dir:src').mesh.visible, 'Directory should be hidden in file focus');
        key('ArrowRight');
        ensure(scene.nodeEntries.get('file:src/checkout.rs').mesh === original, 'Keyboard navigation must retain file meshes');
        const files = scene.focusedDirectoryView.fileNodeIds.map(id => scene.nodeEntries.get(id));
        for (const axis of ['x', 'y', 'z']) {
          const low = Math.min(...files.map(entry => entry.mesh.position[axis] - entry.position.radius));
          const high = Math.max(...files.map(entry => entry.mesh.position[axis] + entry.position.radius));
          ensure(Math.abs(scene.cameraTransition.toTarget[axis] - (low + high) / 2) < 1e-6, 'File framing must use focused mesh positions');
        }
        key('Backspace', true);
        ensure(options.selectedNodeId === 'file:src/inventory.rs', 'Held Backspace must not skip navigation levels');
        key('Backspace');
        ensure(scene.nodeEntries.get('dir:src').mesh.visible && original.position.equals(position), 'Backspace must restore directory and file geometry');
        options.selectedNodeId = 'dir:empty'; scene.updateGraph(graph, options);
        key('Enter');
        ensure(options.selectedNodeId === 'dir:empty' && !scene.focusedDirectoryView, 'Empty directory must stay navigable');
      } finally { scene.dispose(); mount.remove(); }
    });
    assert.deepEqual(errors, []);
    console.log('PASS Camera framing uses focused positions, meshes survive navigation, Backspace restores geometry, and empty directories remain navigable');
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
