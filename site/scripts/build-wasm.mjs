#!/usr/bin/env node
// Build the `web` target of the npm package from this checkout and copy it to
// src/wasm/pkg, and the JSON schema of the documents to public/, where the
// site serves it. Neither copy is committed. Needs what bindings/wasm/build.mjs
// needs: wasm-pack and the wasm32-unknown-unknown target.

import { spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const from = (path) => fileURLToPath(new URL(path, import.meta.url));

const result = spawnSync(
  process.execPath,
  [from('../../bindings/wasm/build.mjs'), '--target', 'web'],
  { stdio: 'inherit' },
);
if (result.error) {
  console.error(`[build-wasm] ${result.error.message}`);
  process.exit(1);
}
if (result.status !== 0) process.exit(result.status ?? 1);

const out = from('../src/wasm/pkg');
rmSync(out, { recursive: true, force: true });
cpSync(from('../../bindings/wasm/pkg/web'), out, { recursive: true });
copyFileSync(from('../../api/skpwright.schema.json'), from('../public/skpwright.schema.json'));
