// (g) No page scrolls sideways at 320 px (B47). (h) Every route loads in both
// color schemes with nothing on the console.
import { expect, test, type Page } from '@playwright/test';
import { chooseFile, corpusPath, expectState, payloadOf, tid } from '../converter/helpers';
import { routes, schemes, settle } from './brand';

async function expectNoSidewaysScroll(page: Page, where: string): Promise<void> {
  await settle(page);
  const found = await page.evaluate(() => ({
    scroll: document.documentElement.scrollWidth,
    client: document.documentElement.clientWidth,
    // Clipping the page would pass the measurement and cut the content off.
    clipped: [document.documentElement, document.body]
      .map((el) => getComputedStyle(el).overflowX)
      .filter((overflow) => overflow === 'hidden' || overflow === 'clip'),
  }));
  expect(found.scroll, `${where}: scroll width`).toBeLessThanOrEqual(found.client);
  expect(found.clipped, `${where}: the page must not clip`).toEqual([]);
}

test.describe('(g) 320 px', () => {
  test.use({ viewport: { width: 320, height: 640 } });

  for (const route of routes) {
    test(`${route} does not scroll sideways`, async ({ page }) => {
      await page.goto(route);
      await page.evaluate(() => document.fonts.ready);
      await expectNoSidewaysScroll(page, route);
    });
  }

  test('each Get it choice does not scroll sideways', async ({ page }) => {
    await page.goto('/get/');
    await page.evaluate(() => document.fonts.ready);
    const labels = page.locator('label').filter({ hasText: /^\s*(Linux|macOS|Windows|Rust|JavaScript|Python|C)\s*$/ });
    for (const label of await labels.all()) {
      await label.click();
      await expectNoSidewaysScroll(page, `/get/ with ${await label.textContent()} chosen`);
    }
  });

  test('the converter with a long file name does not scroll sideways', async ({ page }) => {
    await page.goto('/');
    await expectState(page, 'idle');
    const name = `${'a-very-long-model-name-without-any-space'.repeat(3)}.skp`;
    await chooseFile(page, payloadOf(corpusPath('2017/house.skp'), name));
    await expectState(page, 'ready');
    await expectNoSidewaysScroll(page, 'ready');
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await expectNoSidewaysScroll(page, 'done');
  });
});

for (const scheme of schemes) {
  test.describe(`(h) ${scheme} scheme`, () => {
    test.use({ colorScheme: scheme });

    for (const route of routes) {
      test(`${route} loads with no console message`, async ({ page }) => {
        const messages: string[] = [];
        page.on('console', (message) => messages.push(`${message.type()}: ${message.text()}`));
        page.on('pageerror', (error) => messages.push(`pageerror: ${error.message}`));
        await page.goto(route);
        if (route === '/') await expectState(page, 'idle');
        await page.evaluate(() => document.fonts.ready);
        // A browser reports an unused preload some seconds after the load.
        await page.waitForTimeout(3500);
        // The browser's own report of the 404 document is not the page's.
        const expected = route === '/no-such-page/' ? /status of 404/ : null;
        expect(messages.filter((message) => !expected?.test(message))).toEqual([]);
      });
    }
  });
}
