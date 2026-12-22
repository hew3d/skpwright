// (e) The site's icon is the small icon of the master set, byte for byte (B30).
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { repoRoot, siteRoot } from '../converter/helpers';

test('public/brand/logo.svg equals brand/icon-small.svg', () => {
  const master = join(repoRoot, 'brand', 'icon-small.svg');
  expect(existsSync(master), `${master} exists`).toBe(true);
  const copy = readFileSync(join(siteRoot, 'public', 'brand', 'logo.svg'));
  expect(copy.toString('utf8')).toBe(readFileSync(master, 'utf8'));
  expect(copy.equals(readFileSync(master))).toBe(true);
});
