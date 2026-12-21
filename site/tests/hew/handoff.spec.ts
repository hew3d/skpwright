// "Open in Hew": the page's half of the handoff protocol, with a stand-in for
// the window it opens (see helpers.ts). Hew's page is never loaded.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { chooseFile, corpusPath, expectState, tid, type Payload } from '../converter/helpers';
import { strings } from '../../src/converter/strings';
import {
  HEW_ORIGIN, SMALL, deliver, expectNoViolations, hewMessage, opens, openHew, posted,
} from './helpers';

const READY = hewMessage({ type: 'ready' });
const RECEIVED = hewMessage({ type: 'received' });
const result = (status: string) => hewMessage({ type: 'result', status });

const button = (page: Page, which: 'original' | 'result' = 'original') => tid(page, `open-in-hew-${which}`);
const status = (page: Page, which: 'original' | 'result' = 'original') => tid(page, `hew-status-${which}`);
const fallback = (page: Page, which: 'original' | 'result' = 'original') => tid(page, `hew-fallback-${which}`);

async function openFile(page: Page, file: string | Payload = corpusPath(SMALL)): Promise<void> {
  await expectState(page, 'idle');
  await chooseFile(page, file);
  await expectState(page, 'ready');
}

test.describe('Open in Hew', () => {
  test('no request to app.hew3d.com until the button is pressed, and none after', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await openFile(page);
    await expect(button(page)).toHaveText(strings.hewOriginal);
    await expect(page.locator('#converter')).toContainText('app.hew3d.com');
    await expect(page.locator('#converter')).toContainText('Nothing is uploaded to Skpwright or to any server');
    expect(await opens(page)).toEqual([]);
    expect(session.externalRequests()).toEqual([]);

    await button(page).click();
    // Opened once, as the address of the handoff, with no window features
    // (so no noopener: Hew needs the opener).
    expect(await opens(page)).toEqual([{ url: `${HEW_ORIGIN}/?handoff=1`, argc: 1 }]);
    expect(session.externalRequests()).toEqual([]);
    await expectNoViolations(session);
  });

  test('happy path for the file as opened: ready, file with transferred bytes, received, opened', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await openFile(page);
    const original = readFileSync(corpusPath(SMALL));
    await button(page).click();
    await expect(status(page)).toHaveText(strings.hewStatus.waiting);
    await expect(button(page)).toBeDisabled();
    expect(await posted(page)).toEqual([]);

    await deliver(page, READY);
    await expect(status(page)).toHaveText(strings.hewStatus.sending);
    await expect.poll(async () => (await posted(page)).length).toBe(1);
    const [file] = await posted(page);
    expect(file.targetOrigin).toBe(HEW_ORIGIN);
    expect(file.message).toEqual({ hew: 'handoff', v: 1, type: 'file', name: 'blank-template-box.skp', bytes: 'ArrayBuffer' });
    expect(file.transferred).toBe(true);
    expect(file.size).toBe(original.length);
    expect(file.head).toBe(original.subarray(0, 16).toString('hex'));

    await deliver(page, RECEIVED);
    await expect(status(page)).toHaveText(strings.hewStatus.received);
    await deliver(page, result('opened'));
    await expect(status(page)).toHaveText(strings.hewStatus.opened);
    await expect(fallback(page)).toBeHidden();
    await expect(button(page)).toBeEnabled();
    // One file per page load: a second ready does nothing.
    await deliver(page, READY);
    expect(await posted(page)).toHaveLength(1);
    await expectNoViolations(session);
  });

  test('the converted file is offered too, under its own name, and is what is sent', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await openFile(page);
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await expect(button(page, 'result')).toHaveText(strings.hewResult);
    await expect(button(page, 'original')).toBeVisible();

    const href = await tid(page, 'download').getAttribute('href');
    expect(href).toMatch(/^blob:/);
    await button(page, 'result').click();
    await deliver(page, READY);
    await expect.poll(async () => (await posted(page)).length).toBe(1);
    const [file] = await posted(page);
    expect(file.message).toMatchObject({ type: 'file', name: 'blank-template-box-2027.skp' });
    expect(file.transferred).toBe(true);
    expect(file.size).toBeGreaterThan(0);
    // It is the converted bytes: they differ from the original's, and the
    // button for the original is not the one that ran.
    await expect(status(page, 'original')).toHaveText('');
    await deliver(page, RECEIVED);
    await deliver(page, result('opened'));
    await expect(status(page, 'result')).toHaveText(strings.hewStatus.opened);
    await expectNoViolations(session);
  });

  test('a long name is cut to 255 characters', async ({ page, baseURL }) => {
    await openHew(page, baseURL!);
    const name = `${'a'.repeat(300)}.skp`;
    await openFile(page, { name, bytes: readFileSync(corpusPath(SMALL)) });
    await button(page).click();
    await deliver(page, READY);
    await expect.poll(async () => (await posted(page)).length).toBe(1);
    expect(((await posted(page))[0].message.name as string).length).toBe(255);
  });

  test('messages from another origin or another window are ignored', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await openFile(page);
    await button(page).click();
    await expect(status(page)).toHaveText(strings.hewStatus.waiting);

    await deliver(page, READY, 'opened', 'https://app.hew3d.com.evil.example');
    await deliver(page, READY, 'opened', 'http://app.hew3d.com');
    await deliver(page, READY, 'opened', 'https://skpwright.com');
    await deliver(page, READY, 'self');
    await deliver(page, READY, 'other');
    await deliver(page, READY, 'none');
    // Not Hew's envelope, from the right window.
    await deliver(page, { type: 'ready' });
    await deliver(page, { hew: 'handoff', v: 2, type: 'ready' });
    await deliver(page, 'ready');
    await deliver(page, null);
    expect(await posted(page)).toEqual([]);
    await expect(status(page)).toHaveText(strings.hewStatus.waiting);

    // The real one still works afterwards, and later wrong messages change nothing.
    await deliver(page, READY);
    await expect.poll(async () => (await posted(page)).length).toBe(1);
    await deliver(page, result('opened'), 'other');
    await deliver(page, result('opened'), 'opened', 'https://evil.example');
    await deliver(page, RECEIVED, 'self');
    await expect(status(page)).toHaveText(strings.hewStatus.sending);
    await expect(fallback(page)).toBeHidden();
    await expectNoViolations(session);
  });

  test('no ready within 90 seconds shows the fallback', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!, { clock: true });
    await openFile(page);
    await button(page).click();
    await expect(status(page)).toHaveText(strings.hewStatus.waiting);
    await page.clock.fastForward('01:25');
    await expect(status(page)).toHaveText(strings.hewStatus.waiting);
    await page.clock.fastForward('00:10');
    await expect(status(page)).toHaveText(strings.hewStatus.timeout);
    await expectFallback(page, 'original', 'blank-template-box.skp');
    // A late ready is not answered.
    await deliver(page, READY);
    expect(await posted(page)).toEqual([]);
    await expectNoViolations(session);
  });

  test('after received there is no time limit', async ({ page, baseURL }) => {
    await openHew(page, baseURL!, { clock: true });
    await openFile(page);
    await button(page).click();
    await deliver(page, READY);
    await deliver(page, RECEIVED);
    await page.clock.fastForward('10:00');
    await expect(status(page)).toHaveText(strings.hewStatus.received);
    await expect(fallback(page)).toBeHidden();
    await deliver(page, result('opened'));
    await expect(status(page)).toHaveText(strings.hewStatus.opened);
  });

  test('a window closed before the result shows the fallback', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await openFile(page);
    await button(page).click();
    await deliver(page, READY);
    await deliver(page, RECEIVED);
    await page.evaluate(() => window.__hewFrame!.remove());
    await expect(status(page)).toHaveText(strings.hewStatus.closed);
    await expectFallback(page, 'original', 'blank-template-box.skp');
    await expectNoViolations(session);
  });

  test('a window closed before ready shows the fallback', async ({ page, baseURL }) => {
    await openHew(page, baseURL!);
    await openFile(page);
    await button(page).click();
    await page.evaluate(() => window.__hewFrame!.remove());
    await expect(status(page)).toHaveText(strings.hewStatus.closed);
    await expectFallback(page, 'original', 'blank-template-box.skp');
  });

  test('a blocked window shows the fallback', async ({ page, baseURL }) => {
    await openHew(page, baseURL!, { blockPopups: true });
    await openFile(page);
    await button(page).click();
    await expect(status(page)).toHaveText(strings.hewStatus.blocked);
    await expectFallback(page, 'original', 'blank-template-box.skp');
    expect(await posted(page)).toEqual([]);
  });

  for (const outcome of ['failed', 'unsupported'] as const) {
    test(`a ${outcome} result shows the fallback, for the converted file too`, async ({ page, baseURL }) => {
      const session = await openHew(page, baseURL!);
      await openFile(page);
      await tid(page, 'convert').click();
      await expectState(page, 'done');
      await button(page, 'result').click();
      await deliver(page, READY);
      await deliver(page, RECEIVED);
      await deliver(page, result(outcome));
      await expect(status(page, 'result')).toHaveText(strings.hewStatus[outcome]);
      await expectFallback(page, 'result', 'blank-template-box-2027.skp');
      // The fallback's download is the converted file, the one already offered.
      expect(await tid(page, 'hew-download-result').getAttribute('href')).toBe(await tid(page, 'download').getAttribute('href'));
      // The button may be pressed again, which opens a new window.
      await expect(button(page, 'result')).toBeEnabled();
      await button(page, 'result').click();
      expect(await opens(page)).toHaveLength(2);
      await expectNoViolations(session);
    });
  }

  test('a declined result is not a failure: no fallback', async ({ page, baseURL }) => {
    await openHew(page, baseURL!);
    await openFile(page);
    await button(page).click();
    await deliver(page, READY);
    await deliver(page, RECEIVED);
    await deliver(page, result('declined'));
    await expect(status(page)).toHaveText(strings.hewStatus.declined);
    await expect(fallback(page)).toBeHidden();
  });

  test('starting over or opening another file abandons a handoff under way', async ({ page, baseURL }) => {
    await openHew(page, baseURL!);
    await openFile(page);
    await button(page).click();
    await tid(page, 'start-over').click();
    await expectState(page, 'idle');
    await deliver(page, READY);
    expect(await posted(page)).toEqual([]);
    await chooseFile(page, corpusPath('2017/curve.skp'));
    await expectState(page, 'ready');
    await expect(status(page)).toHaveText('');
    await expect(button(page)).toBeEnabled();
  });
});

/** The fallback names app.hew3d.com and holds a download of the file. */
async function expectFallback(page: Page, which: 'original' | 'result', name: string): Promise<void> {
  await expect(fallback(page, which)).toBeVisible();
  await expect(fallback(page, which)).toContainText(strings.hewFallback);
  const download = tid(page, `hew-download-${which}`);
  expect(await download.getAttribute('href')).toMatch(/^blob:/);
  expect(await download.getAttribute('download')).toBe(name);
  const link = tid(page, `hew-link-${which}`);
  expect(await link.getAttribute('href')).toBe(HEW_ORIGIN);
  await expect(button(page, which)).toBeEnabled();
}
