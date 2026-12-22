// Defects a review of the brand identity found: code color in an FAQ answer,
// the current-page mark in forced colors, the compact drop hint, the failure
// bar's focus ring and the text of the install and download rows, read or copied.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { chooseFile, corpusPath, expectState, textNamedSkp, tid } from '../converter/helpers';
import { schemes, settle } from './brand';

for (const scheme of schemes) {
  test.describe(`${scheme} scheme`, () => {
    test.use({ colorScheme: scheme });

    test('a code block in an FAQ answer has the band colors', async ({ page }) => {
      await page.goto('/faq/');
      const block = page.locator('.faq-entry pre').first();
      await expect(block).toBeVisible();
      const colors = await block.evaluate((pre) => {
        const probe = document.body.appendChild(document.createElement('span'));
        probe.style.color = 'var(--color-band-text)';
        probe.style.backgroundColor = 'var(--color-band-bg)';
        const band = getComputedStyle(probe);
        const expected = [band.color, band.backgroundColor];
        probe.remove();
        const code = pre.querySelector('code') ?? pre;
        return { expected, found: [getComputedStyle(code).color, getComputedStyle(pre).backgroundColor] };
      });
      expect(colors.found).toEqual(colors.expected);
    });
  });
}

/** The pixels of the link's bottom 2 px, and of the 2 px of ground above. */
async function underline(page: Page, link: Locator) {
  const box = (await link.boundingBox())!;
  const strip = (y: number) =>
    page.screenshot({ clip: { x: box.x, y, width: box.width, height: 2 } });
  return { edge: await strip(box.y + box.height - 2), ground: await strip(box.y + box.height - 6) };
}

test.describe('forced colors', () => {
  test.skip(({ browserName }) => browserName === 'webkit', 'WebKit has no forced-colors mode');

  for (const scheme of schemes) {
    test(`only the current page is underlined, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ forcedColors: 'active', colorScheme: scheme });
      await page.goto('/faq/');
      await page.evaluate(() => document.fonts.ready);
      await settle(page);
      const links = page.locator('.site-header nav a');
      let current = 0;
      for (const link of await links.all()) {
        const marked = (await link.getAttribute('aria-current')) === 'page';
        const { edge, ground } = await underline(page, link);
        expect(edge.equals(ground), `${await link.textContent()}: unmarked`).toBe(!marked);
        current += marked ? 1 : 0;
      }
      expect(current).toBe(1);
    });
  }
});

async function expectHintBesideButton(page: Page, width: number): Promise<void> {
  await settle(page);
  const button = (await tid(page, 'file-input').boundingBox())!;
  const hint = (await page.locator('[data-part="drop-hint"]').boundingBox())!;
  const middle = hint.y + hint.height / 2;
  expect(hint.x, `${width}: to the right`).toBeGreaterThanOrEqual(button.x + button.width);
  expect(middle, `${width}: on the button's row`).toBeGreaterThan(button.y);
  expect(middle, `${width}: on the button's row`).toBeLessThan(button.y + button.height);
}

for (const width of [1100, 1280, 1440]) {
  test.describe(`${width} px`, () => {
    test.use({ viewport: { width, height: 900 } });

    test('the compact drop hint is beside the button, file open and failed', async ({ page }) => {
      await page.goto('/');
      await expectState(page, 'idle');
      await page.evaluate(() => document.fonts.ready);
      await chooseFile(page, corpusPath('2017/house.skp'));
      await expectState(page, 'ready');
      await expectHintBesideButton(page, width);
      await chooseFile(page, textNamedSkp());
      await expectState(page, 'failed');
      await expectHintBesideButton(page, width);
    });
  });
}

test('the failure bar draws its focus ring inside the band', async ({ page }) => {
  await page.goto('/');
  await expectState(page, 'idle');
  await chooseFile(page, textNamedSkp());
  await expectState(page, 'failed');
  const message = tid(page, 'message');
  await expect(message).toBeFocused();
  // Firefox and WebKit draw the ring only for focus that follows a key.
  // Focus that moves on from a keyboard-focused element keeps the ring.
  await page.keyboard.press('Tab');
  await message.focus();
  const ring = await message.evaluate((el) => {
    const style = getComputedStyle(el);
    return [el.matches(':focus-visible'), style.outlineStyle, style.outlineWidth, style.outlineOffset];
  });
  expect(ring).toEqual([true, 'solid', '2px', '-4px']);
});

test('an install row reads as its name, a colon and its command', async ({ page }) => {
  await page.goto('/');
  const rows = page.locator('li.install');
  expect(await rows.count()).toBeGreaterThan(0);
  for (const row of await rows.all()) {
    const name = (await row.locator('strong').textContent())!.replace(/: $/, '');
    const how = row.locator('.install-how');
    const text = (await row.textContent())!.trim();
    if ((await how.count()) === 0) expect(text).toBe(name);
    else expect(text).toBe(`${name}: ${(await how.textContent())!.trim()}`);
  }
});

/** The text a selection of the whole element copies. */
function copied(row: Locator): Promise<string> {
  return row.evaluate((el) => {
    const selection = getSelection()!;
    selection.selectAllChildren(el);
    return selection.toString();
  });
}

for (const { path, rows, value } of [
  { path: '/', rows: 'li.install:has(.install-how)', value: '.install-how' },
  { path: '/get/', rows: 'li.download:visible', value: 'code' },
]) {
  test(`a copied row of ${path} keeps the colon on its label's line`, async ({ page }) => {
    await page.goto(path);
    await page.evaluate(() => document.fonts.ready);
    const found = page.locator(rows);
    expect(await found.count()).toBeGreaterThan(0);
    for (const row of await found.all()) {
      const text = await copied(row);
      const first = (await row.locator(value).locator('xpath=preceding-sibling::*[1]').textContent())!;
      expect(text.split('\n')[0].trimEnd(), JSON.stringify(text)).toBe(first.trimEnd());
      expect(first, JSON.stringify(text)).toMatch(/: $/);
      expect(text).not.toMatch(/\n\s*:/);
    }
  });
}

/** The two selectors of the Get it page: the chosen radio, and the next one. */
const selectors = [
  { checked: 'os-macos', next: 'os-windows' },
  { checked: 'lib-rust', next: 'lib-javascript' },
];

test.describe('Get it selectors in forced colors', () => {
  test.skip(({ browserName }) => browserName === 'webkit', 'WebKit has no forced-colors mode');

  for (const scheme of schemes) {
    test(`the chosen option has a heavier border and no other size, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ forcedColors: 'active', colorScheme: scheme });
      await page.goto('/get/');
      await page.evaluate(() => document.fonts.ready);
      const look = (id: string) =>
        page.locator(`label[for="${id}"]`).evaluate((label) => {
          const { width, height } = label.getBoundingClientRect();
          const { borderTopWidth, borderLeftWidth } = getComputedStyle(label);
          return { size: [width, height], border: [borderTopWidth, borderLeftWidth] };
        });
      for (const { checked, next } of selectors) {
        const [chosen, other] = [await look(checked), await look(next)];
        expect(chosen.border, checked).toEqual(['4px', '4px']);
        expect(other.border, next).toEqual(['1px', '1px']);
        await page.locator(`label[for="${next}"]`).click();
        const [left, taken] = [await look(checked), await look(next)];
        expect(left.border, checked).toEqual(['1px', '1px']);
        expect(taken.border, next).toEqual(['4px', '4px']);
        for (const [before, after] of [[chosen, left], [other, taken]]) {
          expect(after.size[0]).toBeCloseTo(before.size[0], 1);
          expect(after.size[1]).toBeCloseTo(before.size[1], 1);
        }
      }
    });
  }
});

test('the focus ring follows an arrow key through a Get it selector', async ({ page }) => {
  await page.goto('/get/');
  const ring = (id: string) =>
    page.locator(`label[for="${id}"]`).evaluate((label) => {
      const { outlineStyle, outlineWidth, outlineOffset } = getComputedStyle(label);
      return outlineStyle === 'none' ? 'none' : [outlineStyle, outlineWidth, outlineOffset].join(' ');
    });
  for (const { checked, next } of selectors) {
    await page.locator(`#${checked}`).focus();
    for (const [key, to, from] of [['ArrowRight', next, checked], ['ArrowLeft', checked, next]]) {
      await page.keyboard.press(key);
      await expect(page.locator(`#${to}`)).toBeFocused();
      expect(await ring(to), `${key}: ${to}`).toBe('solid 2px 2px');
      expect(await ring(from), `${key}: ${from}`).toBe('none');
    }
  }
});

test('a click on a Get it option draws no focus ring', async ({ page, browserName }) => {
  test.skip(browserName === 'webkit', 'the ring there shows for any focus of a radio');
  await page.goto('/get/');
  for (const { next } of selectors) {
    const label = page.locator(`label[for="${next}"]`);
    await label.click();
    await expect(page.locator(`#${next}`)).toBeFocused();
    expect(await label.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe('none');
  }
});

test('a download row reads as its label, a colon and its file name', async ({ page }) => {
  await page.goto('/get/');
  const rows = page.locator('li.download');
  expect(await rows.count()).toBeGreaterThan(0);
  for (const row of await rows.all()) {
    const label = (await row.locator('> span').textContent())!;
    const file = (await row.locator('code').textContent())!;
    expect(label).toMatch(/[^:]: $/);
    expect((await row.textContent())!.trim()).toBe(`${label}${file}`);
  }
});

/** The number of lines the first occurrence of `text` in the element is drawn on. */
function linesOf(element: Locator, text: string): Promise<number> {
  return element.evaluate((el, wanted) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const start = el.textContent!.indexOf(wanted);
    const tops = new Set<number>();
    let offset = 0;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const length = node.textContent!.length;
      for (let i = Math.max(0, start - offset); i < Math.min(length, start + wanted.length - offset); i++) {
        const range = document.createRange();
        range.setStart(node, i);
        range.setEnd(node, i + 1);
        const rect = range.getClientRects()[0];
        if (rect?.width) tops.add(Math.round(rect.top));
      }
      offset += length;
    }
    return tops.size;
  }, text);
}

for (const width of [900, 1440]) {
  test(`a clean-room heading does not break at its hyphen, ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/clean-room/');
    await page.evaluate(() => document.fonts.ready);
    const heading = page.locator('.rail-head h2').first();
    expect(await linesOf(heading, 'clean-room')).toBe(1);
  });
}

for (const width of [320, 375]) {
  test(`the Versions table caption is inside its box, ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/versions/');
    await page.evaluate(() => document.fonts.ready);
    const found = await page.locator('.table-box').evaluate((box) => {
      const range = document.createRange();
      range.selectNodeContents(box.querySelector('caption')!);
      const text = range.getBoundingClientRect();
      const frame = box.getBoundingClientRect();
      return {
        inside: text.left >= frame.left && text.right <= frame.right,
        scrolls: box.scrollWidth > box.clientWidth,
      };
    });
    expect(found).toEqual({ inside: true, scrolls: true });
  });

  test(`each drawing caption line stays on one line, ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/clean-room/');
    await page.evaluate(() => document.fonts.ready);
    const lines = page.locator('.drawing figcaption span');
    expect(await lines.count()).toBe(2);
    for (const line of await lines.all()) {
      expect(await linesOf(line, (await line.textContent())!)).toBe(1);
    }
    const sideways = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(sideways).toBe(0);
  });
}
