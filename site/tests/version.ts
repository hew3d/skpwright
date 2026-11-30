// The version the footer must show, read as a test reads files. src/version.ts
// needs the bundler.
import { readFileSync } from 'node:fs';

const manifest = readFileSync(new URL('../../Cargo.toml', import.meta.url), 'utf8');
export const libraryVersion =
  /^\[workspace\.package\][^[]*?^version\s*=\s*"([^"]+)"/m.exec(manifest)?.[1] ?? 'missing';
