// D33 and D39 as the tests can see them: the requests (from the page and from
// its Worker), the console and the policy, storage and cookies, the built HTML,
// the response headers, and playtest 21 (no JavaScript).
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { strings } from '../../src/converter/strings';
import {
  chooseFile,
  corpusPath,
  expectState,
  openConverter,
  siteRoot,
  tid,
} from './helpers';

const CSP_DIRECTIVES = [
  "default-src 'none'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "connect-src 'self'",
  "style-src 'self'",
  "img-src 'self' blob:",
  "font-src 'self'",
  "worker-src 'self'",
  "manifest-src 'self'",
  "form-action 'none'",
  "base-uri 'none'",
  "frame-ancestors 'none'",
];

/** A full conversion of house.skp to 2026, with its download. */
async function convertAndDownload(page: import('@playwright/test').Page): Promise<void> {
  await chooseFile(page, corpusPath('2017/house.skp'));
  await expectState(page, 'ready');
  await tid(page, 'convert').click();
  await expectState(page, 'done');
  const event = page.waitForEvent('download');
  await tid(page, 'download').click();
  await event;
}

function htmlFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return htmlFiles(path);
    return name.endsWith('.html') ? [path] : [];
  });
}

test.describe('network (D33, D35)', () => {
  test('the home page loads nothing from another origin', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    expect(session.externalRequests()).toEqual([]);
  });

  test('no request at all after the ready line appears, through a full conversion', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await expect.poll(() => session.readyIndex).not.toBeNull();
    await convertAndDownload(page);
    // Let late events arrive before the log is read.
    await page.waitForTimeout(500);
    expect(session.requestsAfterReady()).toEqual([]);
  });

  test('no request to another origin through a full conversion', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await convertAndDownload(page);
    await page.waitForTimeout(300);
    expect(session.externalRequests()).toEqual([]);
    expect(session.wasmRequests()).toBe(1);
  });
});

test.describe('console, policy, storage (D33, D39)', () => {
  test('no policy violation in the console or the page, through a full conversion', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { watchWorker: true });
    await expectState(page, 'idle');
    // Without the forwarder, violations in the Worker would go unseen.
    await expect.poll(() => session.workersWatched()).toBe(1);
    await convertAndDownload(page);
    await page.waitForTimeout(300);
    expect(session.policyMessages).toEqual([]);
    expect(session.pageErrors).toEqual([]);
    expect(await session.cspViolations()).toEqual([]);
    expect(await session.workerErrors()).toEqual([]);
  });

  test('document.cookie and both storages are empty on load', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await page.waitForLoadState('load');
    expect(await page.evaluate(() => document.cookie)).toBe('');
    expect(await page.evaluate(() => localStorage.length)).toBe(0);
    expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  });

  test('document.cookie and both storages are empty after a full conversion', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await convertAndDownload(page);
    expect(await page.evaluate(() => document.cookie)).toBe('');
    expect(await page.evaluate(() => localStorage.length)).toBe(0);
    expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  });

  test('the served policy carries every directive of D39 and the other headers', async ({ request }) => {
    for (const path of ['/', '/get/', '/no-such-page/']) {
      const response = await request.get(path);
      const csp = response.headers()['content-security-policy'] ?? '';
      for (const directive of CSP_DIRECTIVES) {
        expect(csp, `${path} carries ${directive}`).toContain(directive);
      }
      expect(response.headers()['referrer-policy']).toBe('no-referrer');
      expect(response.headers()['x-content-type-options']).toBe('nosniff');
      expect(response.headers()['x-dns-prefetch-control']).toBe('off');
    }
  });
});

test.describe('built HTML (D39)', () => {
  const dist = join(siteRoot, 'dist');
  const files = htmlFiles(dist);

  test('the built site holds some pages to check', () => {
    expect(files.length).toBeGreaterThan(0);
  });

  test('no inline script, no style element and no style attribute', () => {
    for (const file of files) {
      const html = readFileSync(file, 'utf8');
      const name = file.slice(dist.length);
      expect(html, `${name}: inline script`).not.toMatch(/<script\b(?![^>]*\bsrc=)[^>]*>/i);
      expect(html, `${name}: style element`).not.toMatch(/<style[\s>]/i);
      expect(html, `${name}: style attribute`).not.toMatch(/\sstyle\s*=/i);
    }
  });

  test('every script, stylesheet, icon and image is the site\'s own', () => {
    // Resources only: a canonical or navigation link to another origin is not a fetch.
    const resource = /<(?:script|img|source|iframe)\b[^>]*\bsrc\s*=\s*["']([^"']+)["']|<link\b[^>]*\brel\s*=\s*["']?(?:stylesheet|icon|preload|modulepreload)[^>]*\bhref\s*=\s*["']([^"']+)["']/gi;
    for (const file of files) {
      const html = readFileSync(file, 'utf8');
      const name = file.slice(dist.length);
      for (const match of html.matchAll(resource)) {
        const url = match[1] ?? match[2];
        expect(url, `${name}: ${url}`).not.toMatch(/^(https?:)?\/\/|^data:|^javascript:/i);
      }
    }
  });
});

test.describe('without JavaScript (playtest 21)', () => {
  test('the page reads whole and the zone says the converter needs JavaScript', async ({ browser, baseURL }) => {
    const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
    const page = await context.newPage();
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await expect(page.getByTestId('trademark')).toContainText('trademark of Trimble Inc.');
    // The converter's own sentence: the front page names JavaScript elsewhere too.
    const converter = page.locator('#converter');
    await expect(converter.getByText(strings.noScript, { exact: true })).toBeVisible();
    await expect(converter.getByTestId('file-input')).toBeHidden();
    await context.close();
  });
});
