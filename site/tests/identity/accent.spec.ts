// (i) In each state of the converter at most one element on the page has the
// accent ground, and it is the next step (B10).
import { expect, test, type Page } from '@playwright/test';
import {
  chooseFile,
  corpusPath,
  expectState,
  openConverter,
  textNamedSkp,
  dropFiles,
  tid,
} from '../converter/helpers';
import { accent, schemes, settle } from './brand';

declare global {
  interface Window {
    __accentLog: Record<string, string[]>;
    __accented: (color: string) => string[];
  }
}

/** Records, at each state change, the data-part (or tag) of every visible
 * element whose ground is the accent. The logo and the strip are SVG fills, so
 * a ground does not count them. */
async function install(page: Page, color: string): Promise<void> {
  await page.addInitScript((wanted) => {
    window.__accentLog = {};
    window.__accented = (ground) =>
      [...document.querySelectorAll('body, body *')]
        .filter(
          (el) =>
            el.getClientRects().length > 0 &&
            getComputedStyle(el).visibility !== 'hidden' &&
            getComputedStyle(el).backgroundColor === ground,
        )
        .map((el) => el.getAttribute('data-part') ?? el.tagName.toLowerCase());
    new MutationObserver((records) => {
      for (const record of records) {
        const root = record.target as Element;
        const state = root.getAttribute('data-converter-state');
        if (state) window.__accentLog[state] = window.__accented(wanted);
      }
    }).observe(document, { subtree: true, attributes: true, attributeFilter: ['data-converter-state'] });
  }, color);
}

for (const scheme of schemes) {
  test.describe(`(i) vermilion, ${scheme} scheme`, () => {
    test.use({ colorScheme: scheme });
    const color = accent[scheme];

    /** The accented elements now, with the pointer away: a hovered button
     * takes the selected colors. */
    async function now(page: Page): Promise<string[]> {
      await page.mouse.move(0, 0);
      await settle(page);
      return page.evaluate((ground) => window.__accented(ground), color);
    }

    test('starting, idle, reading, ready, converting, done and a file failure', async ({ page, baseURL }) => {
      await install(page, color);
      const session = await openConverter(page, baseURL!, { holdWasm: true });
      await expectState(page, 'starting');
      expect(await now(page), 'starting').toEqual(['choose']);
      session.release();
      await expectState(page, 'idle');
      expect(await now(page), 'idle').toEqual(['choose']);
      await chooseFile(page, corpusPath('2017/house.skp'));
      await expectState(page, 'ready');
      expect(await now(page), 'ready').toEqual(['convert']);
      await tid(page, 'convert').click();
      await expectState(page, 'done');
      expect(await now(page), 'done').toEqual(['download']);
      const log = await page.evaluate(() => window.__accentLog);
      expect(log.reading, 'reading').toEqual([]);
      expect(log.converting, 'converting').toEqual([]);
      await tid(page, 'start-over').click();
      await expectState(page, 'idle');
      await dropFiles(page, [textNamedSkp()]);
      await expectState(page, 'failed');
      expect(await now(page), 'file failure').toEqual(['choose']);
    });

    test('a memory failure', async ({ page, baseURL }) => {
      await install(page, color);
      const session = await openConverter(page, baseURL!);
      await expectState(page, 'idle');
      await chooseFile(page, corpusPath('2017/house.skp'));
      await expectState(page, 'ready');
      await session.injectWorkerError();
      await expectState(page, 'failed');
      expect(await now(page)).toEqual(['retry']);
    });

    test('unavailable', async ({ page, baseURL }) => {
      await install(page, color);
      await openConverter(page, baseURL!, { blockWasm: true });
      await expectState(page, 'unavailable');
      expect(await now(page)).toEqual(['retry']);
    });
  });
}
