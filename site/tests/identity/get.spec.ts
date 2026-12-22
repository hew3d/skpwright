// (f) Get it: the two selectors (B43, B43a, B43b). A panel is known by content
// only it holds, so nothing here depends on how the panels are marked up.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { libraries, pages } from '../../src/content/site';
import { libraryVersion } from '../version';

const text = pages.get;
const systems = ['linux', 'macos', 'windows'] as const;

/** Something only that panel holds: a download's file name. */
const systemPanels = systems.map((id) => ({
  name: text.tool.os[id].heading,
  content: (page: Page): Locator =>
    page.getByText(text.tool.os[id].downloads[0].file(libraryVersion), { exact: true }),
}));

/** The first line of the library's example that no other example has. */
const marks: Record<string, string> = {
  rust: 'use skpwright::{Model, Release, WriteOptions};',
  javascript: 'import { readFileSync, writeFileSync }',
  python: 'model = skpwright.open("chair.skp")',
  c: '#include "skpwright.h"',
};
const libraryPanels = libraries.map((library) => ({
  name: library.name,
  content: (page: Page): Locator => page.locator('pre').filter({ hasText: marks[library.id] }),
}));

const selectors = [
  { heading: text.tool.heading, panels: systemPanels, first: 'macOS' },
  { heading: text.library.heading, panels: libraryPanels, first: 'Rust' },
];

/** The radio group named by the section heading. */
const group = (page: Page, heading: string): Locator =>
  page
    .getByRole('radiogroup', { name: heading, exact: true })
    .or(page.getByRole('group', { name: heading, exact: true }));

const radio = (page: Page, heading: string, name: string): Locator =>
  group(page, heading).getByRole('radio', { name, exact: true });

/** A radio's label, which is what a visitor clicks; the radio itself is hidden. */
const label = (page: Page, heading: string, name: string): Locator =>
  group(page, heading)
    .locator('label')
    .filter({ hasText: new RegExp(`^\\s*${name}\\s*$`) });

async function expectChosen(page: Page, index: number, name: string): Promise<void> {
  const { heading, panels } = selectors[index];
  for (const panel of panels) {
    if (panel.name === name) {
      await expect(radio(page, heading, panel.name)).toBeChecked();
      await expect(panel.content(page), `${panel.name} panel`).toBeVisible();
    } else {
      await expect(radio(page, heading, panel.name)).not.toBeChecked();
      await expect(panel.content(page), `${panel.name} panel`).toBeHidden();
    }
  }
}

test.describe('Get it selectors', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/get/');
  });

  test('each group is named by its section heading and offers its options in order', async ({ page }) => {
    for (const { heading, panels } of selectors) {
      const radios = group(page, heading).getByRole('radio');
      await expect(radios).toHaveCount(panels.length);
      for (const [index, panel] of panels.entries()) {
        await expect(radios.nth(index)).toHaveAccessibleName(panel.name);
        await expect(radios.nth(index)).toHaveAttribute('autocomplete', 'off');
      }
      const labelledBy = await radios
        .first()
        .evaluate((el) => el.closest('[aria-labelledby]')?.getAttribute('aria-labelledby') ?? '');
      await expect(page.locator(`h2[id="${labelledBy}"]`)).toHaveText(heading);
    }
  });

  test('macOS and Rust are chosen at first, and every panel is in the page', async ({ page }) => {
    for (const [index, { panels, first }] of selectors.entries()) {
      for (const panel of panels) await expect(panel.content(page)).toHaveCount(1);
      await expectChosen(page, index, first);
    }
    await expect(page.getByText(text.tool.checksums)).toBeVisible();
    await expect(page.getByText('cargo add skpwright', { exact: true })).toBeVisible();
  });

  test('a click switches the panel', async ({ page }) => {
    for (const [index, { heading, panels }] of selectors.entries()) {
      for (const panel of [...panels].reverse()) {
        await label(page, heading, panel.name).click();
        await expectChosen(page, index, panel.name);
        await expect(page.getByText(text.tool.checksums)).toBeVisible();
      }
    }
  });

  test('arrow keys move the choice and the panel follows', async ({ page }) => {
    for (const [index, { heading, panels, first }] of selectors.entries()) {
      let at = panels.findIndex((panel) => panel.name === first);
      await radio(page, heading, first).focus();
      // No step runs off an end: WebKit does not wrap there.
      for (const step of at === 0 ? [1, 1, -1] : [1, -1, -1]) {
        await page.keyboard.press(step > 0 ? 'ArrowRight' : 'ArrowLeft');
        at += step;
        await expect(radio(page, heading, panels[at].name)).toBeFocused();
        await expectChosen(page, index, panels[at].name);
      }
    }
  });

  test('in print, the selectors are not shown and every panel is', async ({ page }) => {
    for (const { heading, panels } of selectors) {
      await expect(group(page, heading).getByRole('radio')).toHaveCount(panels.length);
    }
    await page.emulateMedia({ media: 'print' });
    for (const { panels } of selectors) {
      for (const panel of panels) {
        await expect(panel.content(page), `${panel.name} panel`).toBeVisible();
        await expect(
          page.getByRole('heading', { level: 3, name: panel.name, exact: true }),
          `${panel.name} heading`,
        ).toBeVisible();
        await expect(page.locator('label').filter({ hasText: new RegExp(`^\\s*${panel.name}\\s*$`) })).toBeHidden();
      }
    }
  });
});
