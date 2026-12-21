// Helpers for the tests of the Hew integration. They run against dist-hew, the
// build with both flags on and a stub `<hew-viewer>` (tests/fixtures/hew-viewer)
// in place of Hew's bundle. Hew's own page is never loaded: window.open is
// replaced by a stand-in that returns a real, empty window and records what the
// page posts to it, and Hew's messages are delivered as events on the page.
import { expect, type Page } from '@playwright/test';
import { Session } from '../converter/helpers';

export const HEW_ORIGIN = 'https://app.hew3d.com';

export interface Posted {
  message: { hew: unknown; v: unknown; type: unknown; name: unknown; bytes: unknown };
  targetOrigin: string;
  /** Whether the buffer was in the transfer list (and so was detached). */
  transferred: boolean;
  size: number;
  /** The first 16 bytes, in hex. */
  head: string;
}

export interface Loaded {
  units: string | null;
  view: string | null;
  isFile: boolean;
  name: string | null;
  size: number;
  connected: boolean;
}

declare global {
  interface Window {
    __hewStub?: { mode: string };
    __hewLoads?: Loaded[];
    __hewOpens: { url: string; argc: number }[];
    __hewPosted: Posted[];
    __hewBlock: boolean;
    __hewWin: Window | null;
    __hewFrame: HTMLIFrameElement | null;
    __hewDeliver: (data: unknown, source: 'opened' | 'self' | 'none' | 'other', origin: string) => void;
  }
}

/** Runs in the page before any script. */
function hewWindowStub(): void {
  const w = window;
  w.__hewOpens = [];
  w.__hewPosted = [];
  w.__hewBlock = false;
  w.__hewWin = null;
  w.__hewFrame = null;
  const toHex = (buffer: ArrayBuffer) =>
    [...new Uint8Array(buffer, 0, Math.min(16, buffer.byteLength))]
      .map((b) => b.toString(16).padStart(2, '0'))
      .join('');
  w.open = ((...args: unknown[]) => {
    w.__hewOpens.push({ url: String(args[0]), argc: args.length });
    if (w.__hewBlock) return null;
    const frame = document.createElement('iframe');
    frame.hidden = true;
    document.body.append(frame);
    const win = frame.contentWindow!;
    win.postMessage = ((message: Record<string, unknown>, targetOrigin: string, transfer?: Transferable[]) => {
      const bytes = message.bytes as ArrayBuffer;
      const copy = structuredClone(message, { transfer }) as Record<string, unknown>;
      const size = copy.bytes instanceof ArrayBuffer ? copy.bytes.byteLength : -1;
      w.__hewPosted.push({
        message: { ...copy, bytes: copy.bytes instanceof ArrayBuffer ? 'ArrayBuffer' : copy.bytes } as Posted['message'],
        targetOrigin,
        transferred: bytes instanceof ArrayBuffer && bytes.byteLength === 0 && size > 0,
        size,
        head: copy.bytes instanceof ArrayBuffer ? toHex(copy.bytes) : '',
      });
    }) as typeof win.postMessage;
    w.__hewWin = win;
    w.__hewFrame = frame;
    return win;
  }) as typeof window.open;
  let other: Window | null = null;
  w.__hewDeliver = (data, source, origin) => {
    let from: Window | null = null;
    if (source === 'opened') from = w.__hewWin;
    else if (source === 'self') from = w;
    else if (source === 'other') {
      if (!other) {
        const frame = document.createElement('iframe');
        frame.hidden = true;
        document.body.append(frame);
        other = frame.contentWindow;
      }
      from = other;
    }
    w.dispatchEvent(new MessageEvent('message', { data, origin, source: from }));
  };
}

/** A converter session on the dist-hew build, with the window stand-in installed
 * and, optionally, the stub viewer's mode set. */
export async function openHew(
  page: Page,
  baseURL: string,
  options: { stubMode?: string; blockPopups?: boolean; clock?: boolean } = {},
): Promise<Session> {
  const session = new Session(page, baseURL);
  await session.install();
  await page.addInitScript(hewWindowStub);
  if (options.stubMode) {
    await page.addInitScript((mode) => {
      window.__hewStub = { mode };
    }, options.stubMode);
  }
  if (options.blockPopups) {
    await page.addInitScript(() => {
      window.__hewBlock = true;
    });
  }
  if (options.clock) await page.clock.install();
  await page.goto('/');
  return session;
}

/** Hew's message: the envelope every message has, then `fields`. */
export const hewMessage = (fields: Record<string, unknown>) => ({ hew: 'handoff', v: 1, ...fields });

/** Delivers a message to the page as if `source` had posted it from `origin`. */
export async function deliver(
  page: Page,
  data: unknown,
  source: 'opened' | 'self' | 'none' | 'other' = 'opened',
  origin = HEW_ORIGIN,
): Promise<void> {
  await page.evaluate(([d, s, o]) => window.__hewDeliver(d, s as never, o as string), [data, source, origin] as const);
}

export const posted = (page: Page) => page.evaluate(() => window.__hewPosted);
export const opens = (page: Page) => page.evaluate(() => window.__hewOpens);
export const loads = (page: Page) => page.evaluate(() => window.__hewLoads ?? []);

/** Requests to the viewer's folder, in order. */
export const viewerRequests = (session: Session) =>
  session.requests.filter((url) => new URL(url).pathname.startsWith('/hew-viewer/'));

/** No policy violation and no page error was seen. */
export async function expectNoViolations(session: Session): Promise<void> {
  expect(await session.cspViolations()).toEqual([]);
  expect(session.policyMessages).toEqual([]);
  expect(session.pageErrors).toEqual([]);
}

export const SMALL = '2017/blank-template-box.skp';
export const LARGE = '2017/house.skp';
