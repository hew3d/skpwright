// With the flags off, which they are in the production build, the site is as
// it was before the Hew integration: the thumbnail, no 3D view, no Open in Hew
// button, no request for a viewer file, and no stub in the output.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { chooseFile, convertTo, corpusPath, expectState, openConverter, siteRoot, tid } from './converter/helpers';
import { strings } from '../src/converter/strings';

test.describe('the Hew integration is off', () => {
  test('the thumbnail stays, and there is no viewer and no button', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await expect(tid(page, 'ready-line')).toHaveText(strings.readyLine);
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await expect(tid(page, 'thumbnail')).toBeVisible();
    await convertTo(page, '2017');
    expect(await page.locator('hew-viewer, [data-part^="hew-"], [data-testid*="hew"], [data-testid="show-in-3d"]').count()).toBe(0);
    await expect(page.locator('#converter')).not.toContainText('app.hew3d.com');
    expect(session.requests.filter((url) => url.includes('hew'))).toEqual([]);
    expect(await session.cspViolations()).toEqual([]);
    expect(session.pageErrors).toEqual([]);
  });

  test('the privacy page says nothing about Hew', async ({ page }) => {
    await page.goto('/privacy/');
    await expect(page.getByRole('main')).not.toContainText('Open in Hew');
  });

  test('the production output holds no stub viewer', () => {
    const script = join(siteRoot, 'dist', 'hew-viewer', 'hew-viewer.js');
    // The real bundle may be there once it has been dropped in; the stub never.
    if (existsSync(script)) expect(readFileSync(script, 'utf8')).not.toContain('__hewStub');
  });
});
