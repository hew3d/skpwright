// (d) Every character of the site's own content is in the shipped font files
// (B18): the text of the built pages and the converter's strings, which its
// script puts on the page.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { strings } from '../../src/converter/strings';
import { siteRoot } from '../converter/helpers';
import { sortedFontSizes } from './brand';
import { codePoints } from './woff2';

const dist = join(siteRoot, 'dist');

function htmlFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return htmlFiles(path);
    return name.endsWith('.html') ? [path] : [];
  });
}

/** Every string a value of the strings module can give. */
function allStrings(value: unknown): string[] {
  if (typeof value === 'string') return [value];
  if (typeof value === 'function') return allStrings((value as (...a: unknown[]) => unknown)('1', false));
  if (value && typeof value === 'object') return Object.values(value).flatMap(allStrings);
  return [];
}

test('the five font files are built into dist/fonts', () => {
  const dir = join(dist, 'fonts');
  const sizes = existsSync(dir)
    ? readdirSync(dir)
        .filter((name) => name.endsWith('.woff2'))
        .map((name) => statSync(join(dir, name)).size)
        .sort((a, b) => a - b)
    : [];
  expect(sizes).toEqual(sortedFontSizes);
});

test('every character of the content is in every shipped font file', async ({ page }) => {
  const texts = allStrings(strings);
  for (const file of htmlFiles(dist)) {
    // The browser decodes the entities. The page is parsed, not loaded.
    texts.push(
      await page.evaluate((html) => {
        const parsed = new DOMParser().parseFromString(html, 'text/html');
        parsed.querySelectorAll('script, style').forEach((el) => el.remove());
        return `${parsed.title} ${parsed.body.textContent}`;
      }, readFileSync(file, 'utf8')),
    );
  }
  const used = new Set([...texts.join('')].filter((c) => !/[\t\n\r]/.test(c)));
  expect(used.size).toBeGreaterThan(60);

  const dir = join(dist, 'fonts');
  const fonts = existsSync(dir) ? readdirSync(dir).filter((name) => name.endsWith('.woff2')) : [];
  expect(fonts.length, 'font files in dist/fonts').toBeGreaterThan(0);
  for (const name of fonts) {
    const has = codePoints(readFileSync(join(dir, name)));
    const missing = [...used]
      .filter((c) => !has.has(c.codePointAt(0)!))
      .map((c) => `U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}`);
    expect(missing, `characters missing from ${name}`).toEqual([]);
  }
});
