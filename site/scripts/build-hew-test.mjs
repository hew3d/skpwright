#!/usr/bin/env node
// Builds the site into dist-hew with the Hew integration switched on, and puts
// the stub viewer of tests/fixtures/hew-viewer/ where the real bundle goes. The
// Playwright config serves the result for the tests of the integration. It is
// a test build: dist, the production output, never holds the stub.
//
// The converter's wasm must be built already (`pnpm build` does it).

import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const from = (path) => fileURLToPath(new URL(path, import.meta.url));

if (!existsSync(from('../src/wasm/pkg'))) {
  console.error('[build-hew-test] src/wasm/pkg is missing; run `pnpm build` first');
  process.exit(1);
}

const astro = from('../node_modules/astro/bin/astro.mjs');
const result = spawnSync(process.execPath, [astro, 'build', '--outDir', 'dist-hew'], {
  cwd: from('..'),
  stdio: 'inherit',
  env: {
    ...process.env,
    SKPWRIGHT_HEW_PREVIEW: '1',
    SKPWRIGHT_HEW_HANDOFF: '1',
    // Between the sizes of two corpus files, so that one loads by itself and
    // the other waits for "Show in 3D".
    SKPWRIGHT_HEW_AUTO_LIMIT: '1000000',
  },
});
if (result.error || result.status !== 0) {
  console.error('[build-hew-test] the build failed');
  process.exit(result.status ?? 1);
}

rmSync(from('../dist-hew/hew-viewer'), { recursive: true, force: true });
cpSync(from('../tests/fixtures/hew-viewer'), from('../dist-hew/hew-viewer'), { recursive: true });
