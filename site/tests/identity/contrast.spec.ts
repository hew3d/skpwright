// (a) The colors of tokens.css in both schemes: the values of design B8 and the
// contrast of the pairs of B9. The stylesheet is given to the browser, which
// resolves var() and any color syntax.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { schemes, type Scheme } from './brand';

const tokensCss = readFileSync(new URL('../../src/styles/tokens.css', import.meta.url), 'utf8');

/** Token (without --color-), light value, dark value. */
const table: [string, string, string][] = [
  ['bg', '#EEF1F0', '#10151A'],
  ['surface', '#FBFCFB', '#182026'],
  ['code-bg', '#FBFCFB', '#182026'],
  ['text', '#10151A', '#EEF1F0'],
  ['text-secondary', '#2B343A', '#D5DBD9'],
  ['text-muted', '#4A555C', '#A3AEB3'],
  ['border', '#C9D0CE', '#2F3A41'],
  ['rule', '#10151A', '#EEF1F0'],
  ['grid', '#E0E5E3', '#172026'],
  ['accent', '#C42D17', '#FF6A4D'],
  ['accent-contrast', '#FFFFFF', '#10151A'],
  ['link', '#2146C7', '#8FAAFF'],
  ['focus-ring', '#2146C7', '#8FAAFF'],
  ['band-bg', '#10151A', '#182026'],
  ['band-edge', '#10151A', '#2F3A41'],
  ['band-text', '#EEF1F0', '#EEF1F0'],
  ['band-lead', '#D5DBD9', '#D5DBD9'],
  ['band-muted', '#A3AEB3', '#A3AEB3'],
  ['band-rule', '#4A555C', '#2F3A41'],
  ['band-link', '#8FAAFF', '#8FAAFF'],
  ['selected-bg', '#10151A', '#EEF1F0'],
  ['selected-text', '#EEF1F0', '#10151A'],
  ['logo-upper', '#10151A', '#EEF1F0'],
  ['logo-lower', '#C42D17', '#FF6A4D'],
];

/** Text pairs, foreground on ground: 4.5:1. */
const textPairs: [string, string][] = [
  ...['text', 'text-secondary', 'text-muted', 'link'].flatMap(
    (fg): [string, string][] => [[fg, 'bg'], [fg, 'surface']],
  ),
  ['accent-contrast', 'accent'],
  ['band-text', 'band-bg'],
  ['band-lead', 'band-bg'],
  ['band-muted', 'band-bg'],
  ['band-link', 'band-bg'],
  ['selected-text', 'selected-bg'],
];

/** Non-text pairs: 3:1. (band-link on band-bg is held to 4.5 above.) */
const linePairs: [string, string][] = [
  ['rule', 'bg'],
  ['rule', 'surface'],
  ['focus-ring', 'bg'],
  ['focus-ring', 'surface'],
];

type Rgb = [number, number, number];

/** The color each token computes to; null for a token the file does not define. */
async function tokens(page: Page, scheme: Scheme): Promise<Record<string, Rgb | null>> {
  await page.emulateMedia({ colorScheme: scheme });
  await page.setContent('<!doctype html><html><head></head><body><i></i></body></html>');
  await page.addStyleTag({ content: tokensCss });
  return page.evaluate((names) => {
    const probe = document.querySelector('i')!;
    const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
    return Object.fromEntries(
      names.map((name) => {
        const declared = getComputedStyle(document.documentElement).getPropertyValue(`--color-${name}`);
        if (declared.trim() === '') return [name, null];
        probe.style.color = `var(--color-${name})`;
        canvas.clearRect(0, 0, 1, 1);
        canvas.fillStyle = getComputedStyle(probe).color;
        canvas.fillRect(0, 0, 1, 1);
        const [r, g, b] = canvas.getImageData(0, 0, 1, 1).data;
        return [name, [r, g, b]];
      }),
    ) as Record<string, [number, number, number] | null>;
  }, table.map(([name]) => name));
}

function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map((channel) => {
    const c = channel / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const hex = (rgb: Rgb | null) =>
  rgb && '#' + rgb.map((c) => c.toString(16).padStart(2, '0')).join('').toUpperCase();

for (const scheme of schemes) {
  test.describe(`tokens, ${scheme} scheme`, () => {
    test('every token of B8 has its value', async ({ page }) => {
      const found = await tokens(page, scheme);
      expect(Object.fromEntries(table.map(([name]) => [name, hex(found[name])]))).toEqual(
        Object.fromEntries(table.map(([name, light, dark]) => [name, scheme === 'light' ? light : dark])),
      );
    });

    test('the pairs of B9 have their contrast', async ({ page }) => {
      const found = await tokens(page, scheme);
      const failures: string[] = [];
      const check = (pairs: [string, string][], minimum: number) => {
        for (const [fg, bg] of pairs) {
          const [a, b] = [found[fg], found[bg]];
          if (!a || !b) failures.push(`${fg} on ${bg}: ${!a ? fg : bg} is not defined`);
          else if (contrast(a, b) < minimum) {
            failures.push(`${fg} on ${bg}: ${contrast(a, b).toFixed(2)} < ${minimum}`);
          }
        }
      };
      check(textPairs, 4.5);
      check(linePairs, 3);
      expect(failures).toEqual([]);
    });
  });
}
