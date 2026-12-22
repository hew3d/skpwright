// Playtest 14 to 16 and 20 (D38 controls, D36 single parse, D40 revocation),
// with downloads checked by the built CLI.
import { expect, test, type Page } from '@playwright/test';
import {
  TARGET_ORDER,
  blobIsLive,
  chooseFile,
  convertTo,
  converterRoot,
  corpusPath,
  dropFiles,
  expectState,
  openConverter,
  payloadOf,
  selectTarget,
  selectedTarget,
  targetOptions,
  tid,
  verifyWithCli,
} from './helpers';

const ALL = [
  'drop-zone', 'file-input', 'message', 'retry', 'ready-line', 'source', 'thumbnail',
  'target', 'convert', 'start-over', 'download', 'notes',
];

async function expectShown(page: Page, shown: string[]): Promise<void> {
  for (const id of ALL) {
    const locator = tid(page, id);
    if (shown.includes(id)) await expect(locator, `${id} is shown`).toBeVisible();
    else await expect(locator, `${id} is not shown`).toBeHidden();
  }
}

/** Clicks the download link and returns the Playwright download. */
async function download(page: Page) {
  const event = page.waitForEvent('download');
  await tid(page, 'download').click();
  return event;
}

test.describe('the conversion flow', () => {
  test('playtest 14: house.skp opens as SketchUp 2017, converts to the default 2027 and the download verifies', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2017');
    await expect(tid(page, 'thumbnail')).toBeVisible();
    await expect(converterRoot(page)).toContainText('Thumbnail saved in the file');
    expect(await selectedTarget(page)).toBe('2027');

    await tid(page, 'convert').click();
    await expectState(page, 'done');
    const file = await download(page);
    expect(file.suggestedFilename()).toBe('house-2027.skp');
    const path = await file.path();
    expect(path).toBeTruthy();
    verifyWithCli(path!);
    expect(session.pageErrors).toEqual([]);
  });

  test('playtest 15: a 2027 file dropped offline opens as SketchUp 2027, converts to 2017 once chosen, with its notes', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await page.context().setOffline(true);
    await dropFiles(page, [payloadOf(corpusPath('2027/f-hatch-pattern.skp'))]);
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2027');
    expect(await selectedTarget(page)).toBe('2027');
    await selectTarget(page, '2017');

    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await expect(tid(page, 'notes')).toBeVisible();
    await expect(tid(page, 'notes')).toContainText('Not carried into 2017');
    await expect(tid(page, 'notes')).toContainText(/hatch/i);
    const file = await download(page);
    expect(file.suggestedFilename()).toBe('f-hatch-pattern-2017.skp');
    verifyWithCli((await file.path())!);
  });

  test('playtest 16: another target replaces the result; start over frees it and returns to idle', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    const thumbnailUrl = await tid(page, 'thumbnail').getAttribute('src');
    await convertTo(page, '2026');
    const firstUrl = await tid(page, 'download').getAttribute('href');
    expect(firstUrl).toMatch(/^blob:/);

    // Changing the selection leaves the previous result in place.
    await selectTarget(page, '2025');
    await expect(converterRoot(page)).toHaveAttribute('data-converter-state', 'done');
    await expect(tid(page, 'download')).toHaveAttribute('href', firstUrl!);
    expect(await blobIsLive(page, firstUrl!)).toBe(true);

    await tid(page, 'convert').click();
    await expectState(page, 'done');
    const file = await download(page);
    expect(file.suggestedFilename()).toBe('house-2025.skp');
    verifyWithCli((await file.path())!);
    const secondUrl = await tid(page, 'download').getAttribute('href');
    expect(secondUrl).not.toBe(firstUrl);
    expect(await blobIsLive(page, firstUrl!)).toBe(false);

    await tid(page, 'start-over').click();
    await expectState(page, 'idle');
    expect(await blobIsLive(page, secondUrl!)).toBe(false);
    expect(await blobIsLive(page, thumbnailUrl!)).toBe(false);
    // D36: the Worker lives as long as the page and the wasm is fetched once.
    expect(await session.workerCount()).toBe(1);
    expect(session.wasmRequests()).toBe(1);
  });

  test('convert is enabled for the own release and for a target already converted', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await selectTarget(page, '2017');
    await expect(tid(page, 'convert')).toBeEnabled();
    await convertTo(page, '2026');
    await expect(tid(page, 'convert')).toBeEnabled();
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await expect(tid(page, 'download')).toBeVisible();
  });

  test('the target list: 21 names newest first, this file marked and selectable, the default preselected', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    const options = await targetOptions(page);
    expect(options.map((o) => o.value)).toEqual(TARGET_ORDER);
    expect(options.every((o) => !o.disabled)).toBe(true);
    const marked = options.filter((o) => /this file/i.test(o.text));
    expect(marked.map((o) => o.value)).toEqual(['2017']);
    expect(await selectedTarget(page)).toBe('2027');
  });

  test('a file chosen in ready replaces the held one', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await chooseFile(page, corpusPath('2027/f-hatch-pattern.skp'));
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2027');
    expect(await selectedTarget(page)).toBe('2027');
  });

  test('a file dropped in done replaces the held one and its result', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await convertTo(page, '2026');
    await dropFiles(page, [payloadOf(corpusPath('2027/f-hatch-pattern.skp'))]);
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2027');
    await expect(tid(page, 'download')).toBeHidden();
  });

  test('done shows the ready controls, the result and the download', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await expectShown(page, ['drop-zone', 'file-input', 'source', 'thumbnail', 'target', 'convert', 'start-over']);
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await expectShown(page, ['drop-zone', 'file-input', 'source', 'thumbnail', 'target', 'convert', 'start-over', 'download', 'notes']);
    await expect(tid(page, 'download')).toHaveAttribute('download', 'house-2027.skp');
  });

  test('playtest 20: keyboard only, from the file button to the download', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    const focused = () =>
      page.evaluate(() => {
        const el = document.activeElement;
        return {
          testid: el?.closest('[data-testid]')?.getAttribute('data-testid') ?? null,
          tag: el?.tagName ?? null,
        };
      });
    const tabTo = async (predicate: (f: { testid: string | null; tag: string | null }) => boolean) => {
      for (let i = 0; i < 40; i++) {
        if (predicate(await focused())) return;
        await page.keyboard.press('Tab');
      }
      throw new Error('focus did not reach the control');
    };

    await tabTo((f) => f.testid === 'file-input');
    const chooser = page.waitForEvent('filechooser');
    await page.keyboard.press('Enter');
    await (await chooser).setFiles(corpusPath('2017/house.skp'));
    await expectState(page, 'ready');

    await tabTo((f) => f.testid === 'target');
    for (let i = 0; i < 40 && (await selectedTarget(page)) !== '2025'; i++) {
      await page.keyboard.press('ArrowDown');
    }
    expect(await selectedTarget(page)).toBe('2025');

    await tabTo((f) => f.testid === 'convert');
    await page.keyboard.press('Enter');
    await expectState(page, 'done');

    await tabTo((f) => f.testid === 'download');
    const event = page.waitForEvent('download');
    await page.keyboard.press('Enter');
    const file = await event;
    expect(file.suggestedFilename()).toBe('house-2025.skp');
    verifyWithCli((await file.path())!);
  });
});
