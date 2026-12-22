// What the brand identity design fixes, as the tests under identity/ need it.
import { type Page } from '@playwright/test';

export const schemes = ['light', 'dark'] as const;
export type Scheme = (typeof schemes)[number];

/** The eight routes; the last one is answered by the 404 page. */
export const routes = [
  '/',
  '/get/',
  '/versions/',
  '/clean-room/',
  '/faq/',
  '/privacy/',
  '/licensing/',
  '/no-such-page/',
];

/** The sizes in bytes of the five font files (design B16). The files are used
 * unmodified, and their names on disk are not fixed, so the size names them. */
export const fontSizes = {
  archivo: 53_308,
  plexSans: 68_044,
  monoRegular: 17_544,
  monoMedium: 17_868,
  monoSemiBold: 17_872,
} as const;

export const sortedFontSizes = Object.values(fontSizes).sort((a, b) => a - b);

/** --color-accent (design B8) as a computed color. */
export const accent: Record<Scheme, string> = {
  light: 'rgb(196, 45, 23)',
  dark: 'rgb(255, 106, 77)',
};

/** Waits for the frame after next, so that styles and layout are current. */
export async function settle(page: Page): Promise<void> {
  await page.evaluate(
    () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );
}
