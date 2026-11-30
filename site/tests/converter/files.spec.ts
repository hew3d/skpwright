// Playtest 17, 18 and 19's recovery, the failures of D37, the file rules of
// D38 (content over name, first of several, drops outside the zone), the
// 300 MB rule, and the thumbnail rule of D40.
import { expect, test } from '@playwright/test';
import {
  bigSparseFile,
  chooseFile,
  converterRoot,
  corpusPath,
  dropFiles,
  dropOutsideZone,
  expectState,
  houseWithThumbnailSignature,
  openConverter,
  payloadOf,
  selectedTarget,
  tid,
  textNamedSkp,
} from './helpers';

test.describe('failures and file rules', () => {
  test('playtest 17: a text file named .skp fails with the library message; start over recovers', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await dropFiles(page, [textNamedSkp()]);
    await expectState(page, 'failed');
    await expect(tid(page, 'message')).toContainText('not a SketchUp file');
    await tid(page, 'start-over').click();
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2017');
  });

  test('playtest 18: two files drop; the first opens and a line says the other was ignored', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await dropFiles(page, [
      payloadOf(corpusPath('2027/f-hatch-pattern.skp')),
      payloadOf(corpusPath('2017/house.skp')),
    ]);
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2027');
    await expect(converterRoot(page)).toContainText('f-hatch-pattern.skp');
    await expect(converterRoot(page)).toContainText(/ignored/i);
  });

  test('playtest 18: a drop outside the zone is cancelled, so the page does not navigate', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    const before = page.url();
    await page.evaluate(() => {
      (window as unknown as { marker: string }).marker = 'same document';
    });
    const prevented = await dropOutsideZone(page, payloadOf(corpusPath('2017/house.skp')));
    expect(prevented).toEqual({ dragover: true, drop: true });
    expect(page.url()).toBe(before);
    expect(await page.evaluate(() => (window as unknown as { marker?: string }).marker)).toBe('same document');
    await expectState(page, 'idle');
  });

  test('a file is judged by its content, not its name', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await dropFiles(page, [{ name: 'house.txt', type: 'text/plain', bytes: payloadOf(corpusPath('2017/house.skp')).bytes }]);
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2017');
    expect(await selectedTarget(page)).toBe('2026');
  });

  test('a file of 300 MB or more: reading is recorded, the failure gives the tool pointer', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, bigSparseFile());
    await expectState(page, 'failed', 90_000);
    await expect(tid(page, 'message')).toBeVisible();
    await expect(converterRoot(page).locator('a[href="/get/"]')).toBeVisible();
    const states = await session.states();
    const reading = states.find((s) => s.state === 'reading');
    expect(reading, 'reading was recorded').toBeDefined();
    expect(reading!.text).toContain('big-sparse.skp');
    expect(reading!.indeterminate).toBe(true);
    expect(reading!.controls['file-input']?.disabled).toBe(true);
    await tid(page, 'start-over').click();
    await expectState(page, 'idle');
  });

  test('a small failure gives no tool pointer', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await dropFiles(page, [textNamedSkp()]);
    await expectState(page, 'failed');
    await expect(converterRoot(page).locator('a[href="/get/"]')).toBeHidden();
  });
});

test.describe('the preview pane (D40)', () => {
  test('a PNG thumbnail is shown with its caption and loads', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await expect(converterRoot(page).getByText('Thumbnail saved in the file')).toBeVisible();
    const image = page.locator('img[data-testid="thumbnail"], [data-testid="thumbnail"] img');
    await expect(image).toBeVisible();
    await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
    expect(await image.getAttribute('src')).toMatch(/^blob:/);
  });

  test('a thumbnail that starts with the JPEG signature is shown', async ({ page, baseURL }) => {
    const path = houseWithThumbnailSignature('jpeg', Buffer.from([0xff, 0xd8, 0xff, 0xe0]));
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, path);
    await expectState(page, 'ready');
    await expect(tid(page, 'thumbnail')).toBeVisible();
    await expect(converterRoot(page).getByText('Thumbnail saved in the file')).toBeVisible();
  });

  test('a thumbnail with another signature is omitted, with no caption', async ({ page, baseURL }) => {
    const path = houseWithThumbnailSignature('gif', Buffer.from('GIF89a', 'latin1'));
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, path);
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2017');
    await expect(tid(page, 'thumbnail')).toBeHidden();
    await expect(converterRoot(page).getByText('Thumbnail saved in the file')).toBeHidden();
    await expect(tid(page, 'convert')).toBeVisible();
  });
});
