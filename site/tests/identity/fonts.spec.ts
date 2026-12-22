// (b) Every face is in memory at the ready line and no font is requested after
// it (B16, B19). (c) A font file that fails does not hold the converter back.
import { expect, test, type Page } from '@playwright/test';
import { chooseFile, corpusPath, expectState, openConverter, tid } from '../converter/helpers';
import { fontSizes, sortedFontSizes } from './brand';

interface Face {
  family: string;
  weight: string;
  style: string;
  status: string;
}

declare global {
  interface Window {
    __facesAtReady?: Face[];
  }
}

/** Records the state of document.fonts in the task that shows the ready line. */
async function recordFacesAtReady(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const observer = new MutationObserver(() => {
      const line = document.querySelector('[data-testid="ready-line"]');
      if (!line || line.getClientRects().length === 0) return;
      observer.disconnect();
      window.__facesAtReady = [...document.fonts].map((face) => ({
        family: face.family.replace(/^["']|["']$/g, ''),
        weight: face.weight,
        style: face.style,
        status: face.status,
      }));
    });
    observer.observe(document, { subtree: true, childList: true, attributes: true });
  });
}

const isFont = (url: string) => /\/fonts\/[^?]*\.woff2($|\?)/.test(url);

test.describe('fonts at the ready line', () => {
  test('(b) every face is loaded, from the five files, and none is requested later', async ({
    page,
    baseURL,
    request,
  }) => {
    await recordFacesAtReady(page);
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await expect(tid(page, 'ready-line')).toBeVisible();

    const faces = (await page.evaluate(() => window.__facesAtReady)) ?? [];
    expect(faces.map((face) => `${face.family} ${face.weight} ${face.style}`).sort()).toEqual([
      'Archivo Expanded 800 normal',
      'IBM Plex Mono 400 normal',
      'IBM Plex Mono 500 normal',
      'IBM Plex Mono 600 normal',
      'IBM Plex Sans 400 600 normal',
    ]);
    expect(faces.filter((face) => face.status !== 'loaded')).toEqual([]);

    const urls = [...new Set(session.requests.filter(isFont))];
    const sizes: number[] = [];
    for (const url of urls) {
      const response = await request.get(url);
      expect(response.headers()['content-type'], url).toBe('font/woff2');
      sizes.push((await response.body()).length);
    }
    expect(sizes.sort((a, b) => a - b)).toEqual(sortedFontSizes);
    expect(session.externalRequests()).toEqual([]);

    // A conversion draws faces the idle page does not.
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await page.waitForTimeout(500);
    expect(session.requestsAfterReady()).toEqual([]);
  });

  // One file the pages preload and one that only the script's wait asks for.
  for (const [name, size] of [
    ['IBM Plex Sans', fontSizes.plexSans],
    ['IBM Plex Mono 600', fontSizes.monoSemiBold],
  ] as const) {
    test(`(c) with the ${name} file failing, the ready line still appears`, async ({ page, baseURL }) => {
      let aborted = 0;
      await page.route(
        (url) => isFont(url.href),
        async (route) => {
          const response = await route.fetch();
          if ((await response.body()).length !== size) return route.fulfill({ response });
          aborted += 1;
          await route.abort();
        },
      );
      const session = await openConverter(page, baseURL!);
      await expectState(page, 'idle');
      await expect(tid(page, 'ready-line')).toBeVisible();
      expect(aborted, `the ${name} file was requested and aborted`).toBeGreaterThan(0);
      expect(
        await page.evaluate(() => [...document.fonts].filter((face) => face.status === 'error').length),
      ).toBe(1);
      expect(session.pageErrors).toEqual([]);
    });
  }
});
