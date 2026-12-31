import { expect, test } from '@playwright/test';
import { libraryVersion } from './version';

const routes = [
  '/',
  '/get/',
  '/versions/',
  '/clean-room/',
  '/faq/',
  '/privacy/',
  '/licensing/',
];

for (const route of routes) {
  test(`${route} loads under the policy`, async ({ page }) => {
    const problems: string[] = [];
    page.on('console', (message) => {
      if (['error', 'warning'].includes(message.type())) problems.push(message.text());
    });
    page.on('pageerror', (error) => problems.push(error.message));

    const response = await page.goto(route);
    expect(response?.status()).toBe(200);
    expect(response?.headers()['content-security-policy']).toContain("default-src 'none'");
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await expect(page.getByTestId('trademark')).toContainText('trademark of Trimble Inc.');
    await expect(page.getByTestId('library-version')).toContainText(libraryVersion);
    // The stylesheet was let through.
    await expect(page.locator('.site-footer')).toHaveCSS('border-top-style', 'solid');
    expect(problems).toEqual([]);
  });
}

test('the JSON schema is served', async ({ request }) => {
  const response = await request.get('/skpwright.schema.json');
  expect(response.status()).toBe(200);
  const schema = await response.json();
  expect(schema.$schema).toBe('https://json-schema.org/draft/2020-12/schema');
});

test('a missing page gets the 404 page', async ({ page }) => {
  const response = await page.goto('/no-such-page/');
  expect(response?.status()).toBe(404);
  await expect(page.getByRole('main').getByRole('link')).toHaveAttribute('href', '/');
});

test('the policy is enforced', async ({ page }) => {
  await page.goto('/');
  const directive = await page.evaluate(
    () =>
      new Promise<string>((resolve) => {
        document.addEventListener('securitypolicyviolation', (event) =>
          resolve(event.effectiveDirective),
        );
        const script = document.createElement('script');
        script.textContent = 'document.title = "ran"';
        document.body.append(script);
      }),
  );
  expect(directive).toMatch(/^script-src/);
  expect(await page.title()).not.toBe('ran');
});
