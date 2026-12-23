import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';

const WINDOWS = process.platform === 'win32';
/** The first start on a new Windows machine takes 11 s when nothing else happens there. */
const OPENING = 120_000;
const ELEMENT = 'element-6066-11e4-a52e-4f735466cecf';

/** The real program in a real window, driven through WebDriver on a screen of its own. */
export class Window {
  private readonly session: string;
  private readonly running: ChildProcess[];
  private readonly home: string;

  private constructor(session: string, running: ChildProcess[], home: string) {
    this.session = session;
    this.running = running;
    this.home = home;
  }

  static async open(folder: string, programs?: string): Promise<Window> {
    const home = mkdtempSync(join(tmpdir(), 'whip-home-'));
    const running: ChildProcess[] = [];
    const display = `:${90 + (process.pid % 400)}`;
    const hidden = !WINDOWS && !process.env.WHIP_SHOW;
    if (hidden) running.push(spawn('Xvfb', [display, '-screen', '0', '1400x900x24', '-nolisten', 'tcp'], { stdio: 'ignore' }));
    const [port, native] = [await free(), await free()];
    const env = {
      ...process.env,
      ...(hidden ? { DISPLAY: display, WAYLAND_DISPLAY: '', GDK_BACKEND: 'x11' } : {}),
      // Settings of the person who runs this stay out of it.
      XDG_DATA_HOME: home,
      XDG_CACHE_HOME: home,
    };
    // Windows names it `Path`, and would keep both.
    const path = Object.keys(env).find((name) => name.toUpperCase() === 'PATH') ?? 'PATH';
    Object.assign(env, { [path]: [programs, process.env.PATH].filter(Boolean).join(delimiter) });
    // Windows drives its web view with the driver of the Edge browser.
    const edge = WINDOWS ? ['--native-driver', join(process.env.EDGEWEBDRIVER ?? '', 'msedgedriver.exe')] : [];
    running.push(spawn('tauri-driver', ['--port', String(port), '--native-port', String(native), ...edge], { env, stdio: process.env.CI ? 'inherit' : 'ignore', detached: !WINDOWS }));
    const driver = `http://127.0.0.1:${port}`;
    const application = process.env.WHIP_APP ?? join(process.cwd(), `target/release/whip-docs${WINDOWS ? '.exe' : ''}`);
    const capabilities = { alwaysMatch: { 'tauri:options': { application } } };
    let session = '';
    const window = () => new Window(session, running, home);
    for (let tries = 0; !session; tries += 1) {
      try {
        const reply = await send<{ sessionId: string }>(`${driver}/session`, 'POST', { capabilities }, OPENING);
        session = `${driver}/session/${reply.sessionId}`;
      } catch (cause) {
        // A driver that is there and does not answer will not do so later.
        if (tries > 40 || (cause instanceof Error && cause.name === 'TimeoutError')) {
          await window().close();
          throw cause;
        }
        await sleep(250);
      }
    }
    const opened = window();
    // The folder dialog belongs to the system, so the last project is opened instead.
    try {
      await opened.until(`return location.origin !== 'null' && document.readyState === 'complete'`);
      await opened.run(`localStorage.setItem('whip.last-project', arguments[0]); location.reload();`, folder);
      return opened;
    } catch (cause) {
      await opened.close();
      throw cause;
    }
  }

  run<T>(script: string, ...args: unknown[]): Promise<T> {
    return send<T>(`${this.session}/execute/sync`, 'POST', { script, args });
  }

  async until<T>(script: string, ...args: unknown[]): Promise<T> {
    for (let tries = 0; tries < 150; tries += 1) {
      const met = await this.run<T>(script, ...args).catch(() => null);
      if (met) return met;
      await sleep(100);
    }
    throw new Error(`It did not happen in time: ${script} ${JSON.stringify(args)}\n${await this.run<string>('return document.body.innerText')}`);
  }

  /** Types as a keyboard would, into whatever has the focus. */
  async type(text: string): Promise<void> {
    const actions = [...text].flatMap((value) => [
      { type: 'keyDown', value },
      { type: 'keyUp', value },
    ]);
    await send(`${this.session}/actions`, 'POST', { actions: [{ type: 'key', id: 'keys', actions }] });
  }

  async click(xpath: string): Promise<void> {
    await this.until(`return document.evaluate(arguments[0], document, null, 9).singleNodeValue !== null`, xpath);
    const found = await send<Record<string, string>>(`${this.session}/element`, 'POST', { using: 'xpath', value: xpath });
    await send(`${this.session}/element/${found[ELEMENT]}/click`, 'POST', {});
  }

  async picture(): Promise<Buffer> {
    return Buffer.from(await send<string>(`${this.session}/screenshot`, 'GET'), 'base64');
  }

  async close(): Promise<void> {
    if (this.session) await send(this.session, 'DELETE').catch(() => {});
    for (const child of this.running.reverse()) {
      // The driver has the native driver as its child.
      if (WINDOWS) execFileSync('taskkill', ['/T', '/F', '/PID', String(child.pid)], { stdio: 'ignore' });
      else if (child.spawnargs[0] === 'tauri-driver' && child.pid) process.kill(-child.pid);
      else child.kill();
    }
    await sleep(300);
    rmSync(this.home, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
}

async function send<T>(address: string, method: string, body?: unknown, patience = 30_000): Promise<T> {
  const reply = await fetch(address, { method, signal: AbortSignal.timeout(patience), ...(body ? { body: JSON.stringify(body), headers: { 'content-type': 'application/json' } } : {}) });
  const { value } = (await reply.json()) as { value: T & { error?: string; message?: string } };
  if (!reply.ok) throw new Error(`${value.error}: ${value.message}`);
  return value;
}

function free(): Promise<number> {
  return new Promise((resolve) => {
    const server = createServer().listen(0, '127.0.0.1', () => {
      const address = server.address();
      server.close(() => resolve(typeof address === 'object' && address ? address.port : 0));
    });
  });
}

export function sleep(time: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, time));
}
