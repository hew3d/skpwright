// The 3D view in the preview slot (design D40, D41), against the stub viewer.
import { expect, test } from '@playwright/test';
import { chooseFile, corpusPath, expectState, tid } from '../converter/helpers';
import { strings } from '../../src/converter/strings';
import { LARGE, SMALL, expectNoViolations, loads, openHew, viewerRequests } from './helpers';

test.describe('the 3D view', () => {
  test('loads only after a file is chosen, with the units and view set first', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await expectState(page, 'idle');
    expect(viewerRequests(session)).toEqual([]);
    expect(await page.locator('hew-viewer').count()).toBe(0);

    await chooseFile(page, corpusPath(SMALL));
    await expectState(page, 'ready');
    await expect(tid(page, 'viewer')).toBeVisible();
    await expect(tid(page, 'viewer-status')).toHaveText(strings.viewerCaption);
    expect(viewerRequests(session).map((url) => new URL(url).pathname)).toEqual(['/hew-viewer/hew-viewer.js']);

    const [load, ...more] = await loads(page);
    expect(more).toEqual([]);
    expect(load).toMatchObject({ units: 'm', view: 'fit', isFile: true, name: 'blank-template-box.skp', connected: true });
    // The viewer replaces the thumbnail.
    await expect(tid(page, 'thumbnail')).toBeHidden();
    await expectNoViolations(session);
  });

  test('a second file replaces the first, and start over removes the view', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath(SMALL));
    await expectState(page, 'ready');
    await expect(tid(page, 'viewer-status')).toHaveText(strings.viewerCaption);
    await chooseFile(page, corpusPath('2017/curve.skp'));
    await expect(page.locator('hew-viewer')).toHaveCount(1);
    await expect.poll(async () => (await loads(page)).map((l) => l.name)).toEqual([
      'blank-template-box.skp',
      'curve.skp',
    ]);
    await tid(page, 'start-over').click();
    await expect(page.locator('hew-viewer')).toHaveCount(0);
    await expectNoViolations(session);
  });

  test('a large file keeps the thumbnail and a Show in 3D button; the click loads the view', async ({ page, baseURL }) => {
    const session = await openHew(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath(LARGE));
    await expectState(page, 'ready');
    await expect(tid(page, 'thumbnail')).toBeVisible();
    await expect(tid(page, 'viewer-status')).toHaveText(strings.viewerLarge);
    await expect(tid(page, 'show-in-3d')).toHaveText(strings.viewerShow);
    expect(viewerRequests(session)).toEqual([]);
    expect(await loads(page)).toEqual([]);

    await tid(page, 'show-in-3d').click();
    await expect(tid(page, 'viewer')).toBeVisible();
    await expect(tid(page, 'viewer-status')).toHaveText(strings.viewerCaption);
    await expect(tid(page, 'show-in-3d')).toHaveCount(0);
    expect((await loads(page))[0]).toMatchObject({ units: 'm', view: 'fit', isFile: true, name: 'house.skp' });
    await expect(tid(page, 'thumbnail')).toBeHidden();
    await expectNoViolations(session);
  });

  for (const [mode, message] of [
    ['error', strings.viewerFailed],
    ['empty', strings.viewerEmpty],
    ['late-error', strings.viewerFailed],
  ] as const) {
    test(`the viewer's ${mode} state falls back to the thumbnail with a message`, async ({ page, baseURL }) => {
      const session = await openHew(page, baseURL!, { stubMode: mode });
      await expectState(page, 'idle');
      await chooseFile(page, corpusPath(SMALL));
      await expectState(page, 'ready');
      await expect(tid(page, 'viewer-status')).toHaveText(message);
      await expect(tid(page, 'viewer')).toHaveCount(0);
      await expect(tid(page, 'thumbnail')).toBeVisible();
      // The rest of the converter still works.
      await tid(page, 'convert').click();
      await expectState(page, 'done');
      await expectNoViolations(session);
    });
  }

  test('a bundle that is not there falls back to the thumbnail with a message', async ({ page, baseURL }) => {
    await page.route('**/hew-viewer/hew-viewer.js', (route) => route.abort());
    const session = await openHew(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath(SMALL));
    await expectState(page, 'ready');
    await expect(tid(page, 'viewer-status')).toHaveText(strings.viewerUnavailable);
    await expect(tid(page, 'thumbnail')).toBeVisible();
    expect(session.pageErrors).toEqual([]);
  });

  test('the ready line says the 3D view loads files of its own', async ({ page, baseURL }) => {
    await openHew(page, baseURL!);
    await expectState(page, 'idle');
    await expect(tid(page, 'ready-line')).toHaveText(strings.readyLineWithViewer);
  });
});
