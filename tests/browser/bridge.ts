import { spawn, execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { createInterface } from 'node:readline';

import { chromium, type Page } from 'playwright-core';

/** A project folder with a Git history, thrown away afterwards. */
export class Folder {
  readonly path = mkdtempSync(join(tmpdir(), 'whip-browser-'));

  write(files: Record<string, string>): void {
    for (const [path, text] of Object.entries(files)) {
      mkdirSync(dirname(join(this.path, path)), { recursive: true });
      writeFileSync(join(this.path, path), text);
    }
  }

  drop(path: string): void {
    rmSync(join(this.path, path));
  }

  git(...words: string[]): void {
    const identity = ['-c', 'user.name=test', '-c', 'user.email=test@example.invalid', '-c', 'core.hooksPath=/dev/null'];
    execFileSync('git', [...identity, ...words], { cwd: this.path, stdio: 'ignore' });
  }

  commit(message: string): void {
    this.git('add', '-A');
    this.git('commit', '-qm', message);
  }

  remove(): void {
    rmSync(this.path, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
}

export interface Shown {
  page: Page;
  /** Anything the page complained about. */
  complaints: string[];
  close(): Promise<void>;
}

/** Shows a folder in a real browser, with the real backend behind it. Programs in `programs` are found first;
    `alone` hides those that the person at this computer has installed. */
export async function show(folder: Folder, programs?: string, alone = false): Promise<Shown> {
  const own = alone ? { PATH: '/usr/bin:/bin', HOME: folder.path } : process.env;
  const bridge = spawn(process.env.WHIP_BRIDGE ?? 'target/debug/whip-bridge', ['dist-bridge'], {
    stdio: ['ignore', 'pipe', 'inherit'],
    env: { ...process.env, ...own, PATH: [programs, own.PATH].filter(Boolean).join(delimiter) },
  });
  const address = await new Promise<string>((resolve, reject) => {
    createInterface(bridge.stdout).once('line', resolve);
    bridge.once('error', reject);
    bridge.once('exit', (code) => reject(new Error(`The bridge ended with ${code}.`)));
  });
  const browser = await chromium.launch({
    ...(process.env.WHIP_BROWSER ? { executablePath: process.env.WHIP_BROWSER } : { channel: 'chrome' }),
    args: ['--enable-unsafe-swiftshader'],
  }).catch((error: unknown) => {
    // Left alone, it would keep the test waiting for ever.
    bridge.kill();
    throw error;
  });
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, reducedMotion: 'reduce' });
  const complaints: string[] = [];
  page.on('pageerror', (error) => complaints.push(error.message));
  page.on('console', (message) => {
    // The browser reports a refusal without saying of what. That is told below.
    if (message.type() === 'error' && !message.text().includes('status of 422')) complaints.push(message.text());
  });
  page.on('response', async (response) => {
    if (response.status() !== 422) return;
    const refusal = await response.text().catch(() => 'an answer that was lost');
    // A part may vanish between seeing it and asking about it. The interface expects that.
    if (!refusal.includes('"code":"gone"')) complaints.push(`${response.request().postData()} was refused: ${refusal}`);
  });
  await page.goto(`${address}&open=${encodeURIComponent(folder.path)}`);
  return {
    page,
    complaints,
    async close() {
      if (bridge.exitCode !== null) return;
      await browser.close();
      bridge.removeAllListeners('exit');
      const ended = new Promise((resolve) => bridge.once('exit', resolve));
      bridge.kill();
      await ended;
    },
  };
}
