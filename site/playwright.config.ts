// The tests run against the built site, served by scripts/serve.mjs with
// dist/_headers applied, so the content security policy is enforced. Run
// `pnpm build` first.
import { defineConfig, devices } from '@playwright/test';

const port = 4329;
const baseURL = `http://127.0.0.1:${port}`;
// The tests of the Hew integration (tests/hew/) run against a second build,
// dist-hew, with the integration on and a stub viewer in place of the bundle.
const hewPort = 4330;
const hewURL = `http://127.0.0.1:${hewPort}`;

export default defineConfig({
  testDir: './tests',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL,
    bypassCSP: false,
    trace: 'retain-on-failure',
  },
  webServer: [
    {
      command: `node scripts/serve.mjs --port ${port}`,
      url: baseURL,
      // A server left over from another checkout would serve another build.
      reuseExistingServer: false,
    },
    {
      command: `node scripts/build-hew-test.mjs && node scripts/serve.mjs --port ${hewPort} --root dist-hew`,
      url: hewURL,
      reuseExistingServer: false,
      timeout: 600_000,
    },
  ],
  projects: [
    { name: 'chromium', testIgnore: /\/tests\/hew\//, use: { ...devices['Desktop Chrome'] } },
    { name: 'firefox', testIgnore: /\/tests\/hew\//, use: { ...devices['Desktop Firefox'] } },
    { name: 'webkit', testIgnore: /\/tests\/hew\//, use: { ...devices['Desktop Safari'] } },
    {
      name: 'hew-chromium',
      testMatch: /\/tests\/hew\/.*\.spec\.ts/,
      use: { ...devices['Desktop Chrome'], baseURL: hewURL },
    },
    {
      name: 'hew-firefox',
      testMatch: /\/tests\/hew\/.*\.spec\.ts/,
      use: { ...devices['Desktop Firefox'], baseURL: hewURL },
    },
    {
      name: 'hew-webkit',
      testMatch: /\/tests\/hew\/.*\.spec\.ts/,
      use: { ...devices['Desktop Safari'], baseURL: hewURL },
    },
  ],
});
