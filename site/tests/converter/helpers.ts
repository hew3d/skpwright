// Shared helpers for the converter tests. The tests observe the converter only
// through data-converter-state, the data-testid values of design D38, the
// network and the console; of the converter's source they import only the
// strings module, for the wording the page must show and announce.
import { execFileSync } from 'node:child_process';
import { existsSync, openSync, closeSync, ftruncateSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';

export const siteRoot = fileURLToPath(new URL('../../', import.meta.url));
export const repoRoot = fileURLToPath(new URL('../../../', import.meta.url));

/** A file as the page sees it: a name and the bytes, whatever the name says. */
export interface Payload {
  name: string;
  type?: string;
  bytes: Buffer;
}

/** The corpus file at `rel` (relative to corpus/), as an absolute path. */
export function corpusPath(rel: string): string {
  const path = join(repoRoot, 'corpus', rel);
  if (!existsSync(path)) throw new Error(`missing corpus file ${path}`);
  return path;
}

export function payloadOf(path: string, name = basename(path)): Payload {
  return { name, bytes: readFileSync(path) };
}

// A fixture written to disk goes into the running test's own output directory,
// which no other test or project writes to while this one reads it.
const fixturePath = (name: string) => test.info().outputPath(name);

/** A copy of corpus/2017/house.skp whose thumbnail starts with `signature`. */
export function houseWithThumbnailSignature(label: string, signature: Buffer): string {
  const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const bytes = readFileSync(corpusPath('2017/house.skp'));
  const at = bytes.indexOf(png);
  if (at < 0) throw new Error('house.skp has no PNG thumbnail to replace');
  signature.copy(bytes, at);
  const path = fixturePath(`house-thumb-${label}.skp`);
  writeFileSync(path, bytes);
  return path;
}

/** A sparse file of 320 MiB (over the 300 MB warning), zeros on disk. */
export function bigSparseFile(): string {
  const path = fixturePath('big-sparse.skp');
  const fd = openSync(path, 'w');
  ftruncateSync(fd, 320 * 1024 * 1024);
  closeSync(fd);
  return path;
}

/** A text file named like a model. */
export function textNamedSkp(): Payload {
  return { name: 'notes.skp', type: 'text/plain', bytes: Buffer.from('This is a text file, not a model.\n') };
}

/** The built CLI, which checks what the downloads are. */
export function cliPath(): string {
  return process.env.SKPWRIGHT_CLI ?? join(repoRoot, 'target', 'release', 'skpwright');
}

/** Runs `skpwright verify` on a file; throws unless it exits 0. */
export function verifyWithCli(path: string): string {
  const cli = cliPath();
  if (!existsSync(cli)) {
    throw new Error(`no CLI at ${cli}: build it with cargo build --release -p skpwright-cli, or set SKPWRIGHT_CLI`);
  }
  return execFileSync(cli, ['verify', path], { encoding: 'utf8' });
}

export interface ControlState {
  visible: boolean;
  disabled: boolean;
}

/** What the page held at one state change, taken in the mutation callback. */
export interface Snapshot {
  state: string | null;
  controls: Record<string, ControlState>;
  text: string;
  live: string;
  indeterminate: boolean;
  csp: string[];
}

declare global {
  interface Window {
    __blobLive: Set<string>;
    __converterLog: { states: Snapshot[]; csp: string[]; workerErrors: string[]; workersWatched: number };
    __workers: Worker[];
    __converterReady?: () => void;
  }
}

/** The channel between a watched Worker and the page. A BroadcastChannel stays
 * apart from the converter's own messages and makes no request. */
const WORKER_CHANNEL = 'test-worker-policy';

/** The converter's Worker script as the build names it. */
const WORKER_SCRIPT = /\/_astro\/worker-[^/]*\.js$/;

/** Put in front of the Worker script by Session.watchWorker. A policy violation
 * in a Worker is raised on the Worker's own scope, where no listener of the
 * page and no Playwright event sees it in every browser. This forwards those
 * events, and the Worker's errors, to the page. On a `probe` message it makes a
 * request, for the test of this detector. */
const workerPrelude = `;(() => {
  const channel = new BroadcastChannel('${WORKER_CHANNEL}');
  const send = (kind, detail) => channel.postMessage({ kind, detail: String(detail) });
  self.addEventListener('securitypolicyviolation', (event) =>
    send('violation', event.effectiveDirective + ' ' + event.blockedURI));
  self.addEventListener('error', (event) => send('error', event.message));
  self.addEventListener('unhandledrejection', (event) => send('error', event.reason));
  const consoleError = console.error.bind(console);
  console.error = (...args) => { send('error', args.join(' ')); consoleError(...args); };
  channel.onmessage = (event) => {
    if (event.data.kind === 'probe') fetch(event.data.url).catch(() => {});
  };
  send('watching', '');
})();
`;

/** Runs in the page before any script. Records each state change, the Worker
 * instances the page creates, and the policy violations of the page and of a
 * watched Worker. */
function recorder(channelName: string) {
  const log = { states: [] as unknown[], csp: [] as string[], workerErrors: [] as string[], workersWatched: 0 };
  Object.defineProperty(window, '__converterLog', { value: log });
  if (typeof BroadcastChannel === 'function') {
    new BroadcastChannel(channelName).onmessage = ({ data }) => {
      if (data.kind === 'watching') log.workersWatched += 1;
      if (data.kind === 'violation') log.csp.push(`worker: ${data.detail}`);
      if (data.kind === 'error') log.workerErrors.push(data.detail);
    };
  }
  document.addEventListener('securitypolicyviolation', (event) => {
    log.csp.push(`${event.effectiveDirective} ${event.blockedURI}`);
  });
  const w = window as unknown as { __workers: unknown[]; Worker: unknown; __converterReady?: () => void };
  w.__workers = [];
  const NativeWorker = window.Worker;
  if (typeof NativeWorker === 'function') {
    w.Worker = new Proxy(NativeWorker, {
      construct(target, args, newTarget) {
        const worker = Reflect.construct(target, args, newTarget);
        w.__workers.push(worker);
        return worker;
      },
    });
  }
  const visible = (el: Element) => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';
  const snapshot = () => {
    const root = document.querySelector('[data-converter-state]');
    const controls: Record<string, { visible: boolean; disabled: boolean }> = {};
    for (const el of document.querySelectorAll('[data-testid]')) {
      controls[el.getAttribute('data-testid') ?? ''] = {
        visible: visible(el),
        disabled:
          el.matches(':disabled') ||
          el.getAttribute('aria-disabled') === 'true' ||
          el.hasAttribute('inert') ||
          el.closest('[inert]') !== null,
      };
    }
    return {
      state: root?.getAttribute('data-converter-state') ?? null,
      controls,
      text: root?.textContent ?? '',
      live: [...document.querySelectorAll('[aria-live], [role="status"], [role="alert"]')]
        .map((el) => el.textContent ?? '')
        .join('|'),
      indeterminate: !!root?.querySelector('progress:not([value]), [role="progressbar"]:not([aria-valuenow])'),
      csp: log.csp.slice(),
    };
  };
  let last: string | null | undefined;
  let signalled = false;
  const check = () => {
    const root = document.querySelector('[data-converter-state]');
    if (!root) return;
    const state = root.getAttribute('data-converter-state');
    if (state !== last) {
      last = state;
      log.states.push(snapshot());
    }
    const ready = document.querySelector('[data-testid="ready-line"]');
    if (!signalled && state === 'idle' && ready && visible(ready)) {
      signalled = true;
      w.__converterReady?.();
    }
  };
  new MutationObserver(check).observe(document, {
    subtree: true,
    childList: true,
    attributes: true,
    characterData: true,
  });
}

/** Runs in the page before any script. Keeps the set of object URLs created and
 * not yet revoked, so a test can ask whether a blob URL is live without fetching
 * it (the policy forbids the page from fetching blob URLs in connect-src terms). */
function blobSpy() {
  const live = new Set<string>();
  Object.defineProperty(window, '__blobLive', { value: live });
  const create = URL.createObjectURL;
  const revoke = URL.revokeObjectURL;
  URL.createObjectURL = function (object: Blob | MediaSource) {
    const url = create.call(URL, object);
    live.add(url);
    return url;
  };
  URL.revokeObjectURL = function (url: string) {
    live.delete(url);
    return revoke.call(URL, url);
  };
}

/** Requests and console of one page, plus the switches a test needs. */
export class Session {
  readonly requests: string[] = [];
  readonly policyMessages: string[] = [];
  readonly pageErrors: string[] = [];
  readyIndex: number | null = null;
  private releaseWasm: (() => void) | null = null;

  constructor(
    readonly page: Page,
    readonly baseURL: string,
  ) {}

  /** Must run before the first navigation. */
  async install(): Promise<void> {
    const page = this.page;
    // Requests from module Workers are reported to the page's request events
    // in Chromium, Firefox and WebKit (checked by recorder.spec.ts).
    page.on('request', (request) => this.requests.push(request.url()));
    page.on('console', (message) => {
      if (/Content Security Policy|Refused to|violates the following|Blocked by/i.test(message.text())) {
        this.policyMessages.push(message.text());
      }
    });
    page.on('pageerror', (error) => this.pageErrors.push(error.message));
    await page.exposeFunction('__converterReady', () => {
      this.readyIndex = this.requests.length;
    });
    await page.addInitScript(blobSpy);
    await page.addInitScript(recorder, WORKER_CHANNEL);
  }

  /** Rewrites the Worker script so that its policy violations and errors reach
   * cspViolations() and workerErrors(). The response keeps its status and
   * headers, so the Worker runs under the policy the server sends. Must run
   * before the first navigation. */
  async watchWorker(): Promise<void> {
    await this.page.route(WORKER_SCRIPT, async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, body: workerPrelude + (await response.text()) });
    });
  }

  /** How many Workers have started with the forwarder in them. */
  async workersWatched(): Promise<number> {
    return this.page.evaluate(() => window.__converterLog.workersWatched);
  }

  async workerErrors(): Promise<string[]> {
    return this.page.evaluate(() => window.__converterLog.workerErrors.slice());
  }

  /** Makes a watched Worker request `url`. */
  async probeFromWorker(url: string): Promise<void> {
    await this.page.evaluate(
      ([name, target]) => new BroadcastChannel(name).postMessage({ kind: 'probe', url: target }),
      [WORKER_CHANNEL, url] as const,
    );
  }

  /** Holds every wasm response until release() is called. */
  async holdWasm(): Promise<void> {
    const gate = new Promise<void>((resolve) => {
      this.releaseWasm = resolve;
    });
    await this.page.route('**/*.wasm', async (route) => {
      await gate;
      await route.continue();
    });
  }

  release(): void {
    this.releaseWasm?.();
  }

  /** Fails every wasm request at the network. */
  async blockWasm(): Promise<void> {
    await this.page.route('**/*.wasm', (route) => route.abort());
  }

  wasmRequests(): number {
    return this.requests.filter((url) => /\.wasm($|\?)/.test(url)).length;
  }

  /** Requests to another origin, in order. Blob and data URLs are not requests to a server. */
  externalRequests(): string[] {
    const own = new URL(this.baseURL).origin;
    return this.requests.filter((url) => !/^(blob|data):/.test(url) && new URL(url).origin !== own);
  }

  /** Every request made after the ready line appeared, except blob and data URLs. */
  requestsAfterReady(): string[] {
    if (this.readyIndex === null) throw new Error('the ready line never appeared');
    return this.requests.slice(this.readyIndex).filter((url) => !/^(blob|data):/.test(url));
  }

  async states(): Promise<Snapshot[]> {
    return this.page.evaluate(() => window.__converterLog.states as never);
  }

  async stateNames(): Promise<string[]> {
    return (await this.states()).map((snap) => snap.state ?? '');
  }

  async workerCount(): Promise<number> {
    return this.page.evaluate(() => window.__workers.length);
  }

  /** Dispatches a Worker error event, as a memory abort would. */
  async injectWorkerError(): Promise<void> {
    await this.page.evaluate(() => {
      const worker = window.__workers.at(-1);
      if (!worker) throw new Error('the page has no Worker');
      worker.dispatchEvent(new ErrorEvent('error', { message: 'simulated memory abort' }));
    });
  }

  async cspViolations(): Promise<string[]> {
    return this.page.evaluate(() => window.__converterLog.csp.slice());
  }
}

/** Opens the home page with the recorder installed. */
export async function openConverter(
  page: Page,
  baseURL: string,
  options: { holdWasm?: boolean; blockWasm?: boolean; watchWorker?: boolean } = {},
): Promise<Session> {
  const session = new Session(page, baseURL);
  await session.install();
  if (options.watchWorker) await session.watchWorker();
  if (options.holdWasm) await session.holdWasm();
  if (options.blockWasm) await session.blockWasm();
  await page.goto('/');
  return session;
}

export const tid = (page: Page, id: string) => page.getByTestId(id);
export const converterRoot = (page: Page) => page.locator('[data-converter-state]');

export async function expectState(page: Page, state: string, timeout = 30_000): Promise<void> {
  await expect(converterRoot(page)).toHaveAttribute('data-converter-state', state, { timeout });
}

/** Chooses a file through the "Choose a file" control, as a visitor does. */
export async function chooseFile(page: Page, file: string | Payload): Promise<void> {
  const chooser = page.waitForEvent('filechooser');
  await tid(page, 'file-input').click();
  const payload = typeof file === 'string' ? file : { name: file.name, mimeType: file.type ?? 'application/octet-stream', buffer: file.bytes };
  await (await chooser).setFiles(payload);
}

/** Dispatches a drag and drop of files on an element, as a browser does for a real drop. */
export async function dropFiles(page: Page, files: Payload[], testid = 'drop-zone'): Promise<void> {
  const items = files.map((file) => ({ name: file.name, type: file.type ?? '', base64: file.bytes.toString('base64') }));
  await tid(page, testid).evaluate((el, list) => {
    const transfer = new DataTransfer();
    for (const item of list) {
      const binary = Uint8Array.from(atob(item.base64), (c) => c.charCodeAt(0));
      transfer.items.add(new File([binary], item.name, { type: item.type }));
    }
    for (const type of ['dragenter', 'dragover', 'drop']) {
      el.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }
  }, items);
}

/** Drops files on the page outside the zone; reports whether each event's default was cancelled. */
export async function dropOutsideZone(page: Page, file: Payload): Promise<{ dragover: boolean; drop: boolean }> {
  const base64 = file.bytes.toString('base64');
  return page.evaluate((b64) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))], 'outside.skp'));
    const over = new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: transfer });
    document.body.dispatchEvent(over);
    const drop = new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer });
    document.body.dispatchEvent(drop);
    return { dragover: over.defaultPrevented, drop: drop.defaultPrevented };
  }, base64);
}

/** The value of the target control: the selected option, or the checked radio. */
export async function selectedTarget(page: Page): Promise<string | null> {
  return tid(page, 'target').evaluate((el) => {
    if (el instanceof HTMLSelectElement) return el.value;
    return el.querySelector<HTMLInputElement>('input:checked')?.value ?? null;
  });
}

/** Every target offered, in order: value, text and disabled flag. */
export async function targetOptions(page: Page): Promise<{ value: string; text: string; disabled: boolean }[]> {
  return tid(page, 'target').evaluate((el) => {
    if (el instanceof HTMLSelectElement) {
      return [...el.options].map((o) => ({ value: o.value, text: o.text, disabled: o.disabled }));
    }
    return [...el.querySelectorAll<HTMLInputElement>('input[type="radio"]')].map((input) => ({
      value: input.value,
      text: input.labels?.[0]?.textContent ?? '',
      disabled: input.disabled,
    }));
  });
}

export async function selectTarget(page: Page, name: string): Promise<void> {
  const control = tid(page, 'target');
  const isSelect = await control.evaluate((el) => el instanceof HTMLSelectElement);
  if (isSelect) await control.selectOption({ value: name });
  else await control.locator(`input[value="${name}"]`).check();
}

/** Whether an object URL is live: created by the page and not yet revoked. Read
 * from the spy installed by Session.install, so nothing fetches the blob. */
export async function blobIsLive(page: Page, url: string): Promise<boolean> {
  return page.evaluate((u) => window.__blobLive.has(u), url);
}

/** Converts the file on the page: picks the target, presses convert, waits for done. */
export async function convertTo(page: Page, target: string): Promise<void> {
  await selectTarget(page, target);
  await tid(page, 'convert').click();
  await expectState(page, 'done');
}

/** The names of the 21 targets, newest first, as D38 orders them. */
export const TARGET_ORDER = [
  '2027', '2026', '2025', '2024', '2023', '2022', '2021', '2020', '2019', '2018', '2017',
  '2016', '2015', '2014', '2013', '8', '7', '6', '5', '4', '3',
];

