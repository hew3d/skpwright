// D38: the states of the converter, the controls each one shows, and the
// transitions the design names. Transient states are observed through the
// recorder (every state change, with the page's controls at that moment).
import { expect, test, type Page } from '@playwright/test';
import { strings } from '../../src/converter/strings';
import {
  chooseFile,
  converterRoot,
  corpusPath,
  dropFiles,
  expectState,
  openConverter,
  payloadOf,
  textNamedSkp,
  tid,
  type Snapshot,
} from './helpers';

const ALL = [
  'drop-zone', 'file-input', 'message', 'retry', 'ready-line', 'source', 'thumbnail',
  'target', 'convert', 'start-over', 'download', 'notes',
];

/** Asserts that at each recorded state change a live region held that state's
 * own announcement. Details, such as the failure's message, may follow it. */
function expectAnnounced(states: Snapshot[]): void {
  for (const [index, snap] of states.entries()) {
    const sentence = strings.announce[snap.state as keyof typeof strings.announce];
    expect(sentence, `an announcement is defined for ${snap.state}`).toBeTruthy();
    expect(
      snap.live.split('|').some((text) => text.trim().startsWith(sentence)),
      `change ${index}, to ${snap.state}: live text "${snap.live}" announces "${sentence}"`,
    ).toBe(true);
  }
}

/** Asserts that at no recorded state change the live regions said a sentence
 * twice. */
function expectNoRepeatedSentence(states: Snapshot[]): void {
  for (const snap of states) {
    const sentences = snap.live
      .split(/\||(?<=[.!?…])\s+/)
      .map((sentence) => sentence.trim())
      .filter((sentence) => sentence !== '');
    expect(sentences, `in ${snap.state}: live text "${snap.live}"`).toEqual([...new Set(sentences)]);
  }
}

/** Asserts the controls a state shows, and that every other control is not shown. */
async function expectControls(page: Page, shown: string[]): Promise<void> {
  for (const id of ALL) {
    const locator = tid(page, id);
    if (shown.includes(id)) await expect(locator, `${id} is shown`).toBeVisible();
    else await expect(locator, `${id} is not shown`).toBeHidden();
  }
}

test.describe('states and the controls they show (D38)', () => {
  test('starting: the zone and the file button, with the wasm held', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { holdWasm: true });
    await expectState(page, 'starting');
    await expectControls(page, ['drop-zone', 'file-input']);
    await expect(tid(page, 'file-input')).toContainText('Choose a file');
    // D35: the Worker exists and fetches the wasm before any file is chosen.
    await expect.poll(() => session.workerCount()).toBe(1);
    await expect.poll(() => session.wasmRequests()).toBeGreaterThan(0);
    session.release();
    await expectState(page, 'idle');
  });

  test('starting: a file dropped while starting is held and opened when ready', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { holdWasm: true });
    await expectState(page, 'starting');
    await dropFiles(page, [payloadOf(corpusPath('2017/house.skp'))]);
    await expectState(page, 'starting');
    await expect(converterRoot(page)).toContainText('house.skp');
    session.release();
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2017');
  });

  test('starting: a file chosen with the button while starting is held', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { holdWasm: true });
    await expectState(page, 'starting');
    await chooseFile(page, corpusPath('2027/f-hatch-pattern.skp'));
    await expectState(page, 'starting');
    await expect(converterRoot(page)).toContainText('f-hatch-pattern.skp');
    session.release();
    await expectState(page, 'ready');
    await expect(tid(page, 'source')).toHaveText('SketchUp 2027');
  });

  test('unavailable: wasm blocked shows the message and the tool pointer; retry starts a new Worker', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { blockWasm: true });
    await expectState(page, 'unavailable');
    await expectControls(page, ['message', 'retry']);
    await expect(converterRoot(page).locator('a[href="/get/"]')).toBeVisible();
    expect(await session.workerCount()).toBe(1);
    await page.unroute('**/*.wasm');
    await tid(page, 'retry').click();
    await expect.poll(() => session.workerCount()).toBe(2);
    await expectState(page, 'idle');
  });

  test('unavailable: a browser without module Workers', async ({ page, baseURL }) => {
    await page.addInitScript(() => {
      delete (window as unknown as { Worker?: unknown }).Worker;
    });
    await openConverter(page, baseURL!);
    await expectState(page, 'unavailable');
    await expectControls(page, ['message', 'retry']);
  });

  test('unavailable: a browser without WebAssembly', async ({ page, baseURL }) => {
    await page.addInitScript(() => {
      delete (window as unknown as { WebAssembly?: unknown }).WebAssembly;
    });
    await openConverter(page, baseURL!);
    await expectState(page, 'unavailable');
    await expectControls(page, ['message', 'retry']);
  });

  test('idle: the zone, the privacy line and the ready line; no file controls', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await expectControls(page, ['drop-zone', 'file-input', 'ready-line']);
    await expect(tid(page, 'ready-line')).not.toBeEmpty();
    await expect(tid(page, 'file-input')).toContainText('Choose a file');
  });

  test('the file input has no accept and no multiple', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    const inputs = page.locator('input[type="file"]');
    await expect(inputs).not.toHaveCount(0);
    for (const input of await inputs.all()) {
      await expect(input).not.toHaveAttribute('accept', /.*/);
      await expect(input).not.toHaveAttribute('multiple', /.*/);
    }
  });

  test('ready: the file, its source, the target list and convert; no download', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await expectControls(page, ['drop-zone', 'file-input', 'source', 'thumbnail', 'target', 'convert', 'start-over']);
    await expect(tid(page, 'source')).toHaveText('SketchUp 2017');
  });

  test('done: the result, download and the controls of ready', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await expectControls(page, [
      'drop-zone', 'file-input', 'source', 'thumbnail', 'target', 'convert', 'start-over', 'download', 'notes',
    ]);
    await expect(converterRoot(page)).toContainText('house-2027.skp');
    await expect(tid(page, 'download')).toHaveAttribute('download', 'house-2027.skp');
  });

  test('failed (file): the message, start-over, the file button and the zone', async ({ page, baseURL }) => {
    await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await dropFiles(page, [{ name: 'notes.skp', bytes: Buffer.from('plain text\n') }]);
    await expectState(page, 'failed');
    await expectControls(page, ['message', 'start-over', 'file-input', 'drop-zone']);
    await expect(tid(page, 'message')).toContainText('not a SketchUp file');
    await expect(converterRoot(page).locator('a[href="/get/"]')).toBeHidden();
  });

  test('failed (memory): the message and retry only; retry reloads the page', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await page.evaluate(() => {
      (window as unknown as { marker: string }).marker = 'before';
    });
    await session.injectWorkerError();
    await expectState(page, 'failed');
    await expectControls(page, ['message', 'retry']);
    await expect(converterRoot(page).locator('a[href="/get/"]')).toBeVisible();
    // The page is not read while it is being replaced: an evaluation that the
    // navigation cuts off throws instead of being polled again.
    const reloaded = page.waitForEvent('load');
    await tid(page, 'retry').click();
    await reloaded;
    expect(await page.evaluate(() => (window as unknown as { marker?: string }).marker)).toBeUndefined();
    // The reloaded page's recorder logs every state it enters, so `starting`
    // is checked from the log rather than by polling a state that may be brief.
    await expect.poll(() => session.stateNames()).toContain('starting');
  });

  test('every state change is announced through a live region', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await tid(page, 'start-over').click();
    await expectState(page, 'idle');
    await dropFiles(page, [textNamedSkp()]);
    await expectState(page, 'failed');
    const states = await session.states();
    expect(states.map((s) => s.state)).toEqual([
      'starting', 'idle', 'reading', 'ready', 'converting', 'done', 'idle', 'reading', 'failed',
    ]);
    expectAnnounced(states);
  });

  test('the change to unavailable is announced through a live region', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { blockWasm: true });
    await expectState(page, 'unavailable');
    const states = await session.states();
    expect(states.map((s) => s.state)).toContain('unavailable');
    expectAnnounced(states);
  });

  test('no live region says a sentence twice, in any state', async ({ page, baseURL }) => {
    // Every state but unavailable: a held file, two files dropped as one, a
    // conversion, a file failure and a memory failure.
    const session = await openConverter(page, baseURL!, { holdWasm: true });
    await expectState(page, 'starting');
    await chooseFile(page, corpusPath('2017/house.skp'));
    // A file chosen while starting changes no state, so the recorder takes no
    // snapshot of its announcement: read the live region before it is replaced.
    await expect(page.getByRole('status')).toContainText('house.skp');
    const held = await page.getByRole('status').textContent();
    session.release();
    await expectState(page, 'ready');
    const house = payloadOf(corpusPath('2017/house.skp'));
    await dropFiles(page, [house, textNamedSkp()]);
    await expectState(page, 'ready');
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    await tid(page, 'start-over').click();
    await expectState(page, 'idle');
    await dropFiles(page, [textNamedSkp()]);
    await expectState(page, 'failed');
    await session.injectWorkerError();
    await expect(tid(page, 'retry')).toBeVisible();
    // The memory failure follows another failure, so the state's name does not
    // change and the recorder takes no snapshot of it: read it from the page.
    const memory = await page.getByRole('status').textContent();
    const states = await session.states();
    for (const expected of ['starting', 'reading', 'ready', 'converting', 'done', 'idle', 'failed']) {
      expect(states.map((s) => s.state), `${expected} was entered`).toContain(expected);
    }
    expect(memory).toContain(strings.memoryFailure);
    const starting = states.find((s) => s.state === 'starting')!;
    expectNoRepeatedSentence([
      ...states,
      { ...starting, live: held ?? '' },
      { ...states.at(-1)!, live: memory ?? '' },
    ]);
  });

  test('no live region says a sentence twice when the converter is unavailable', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!, { blockWasm: true });
    await expectState(page, 'unavailable');
    const states = await session.states();
    expect(states.map((s) => s.state)).toContain('unavailable');
    expectNoRepeatedSentence(states);
  });

  test('reading and converting: the zone and the button are disabled; the progress is indeterminate', async ({ page, baseURL }) => {
    const session = await openConverter(page, baseURL!);
    await expectState(page, 'idle');
    await chooseFile(page, corpusPath('2017/house.skp'));
    await expectState(page, 'ready');
    await tid(page, 'convert').click();
    await expectState(page, 'done');
    const states = await session.states();
    const reading = states.find((s) => s.state === 'reading');
    const converting = states.find((s) => s.state === 'converting');
    expect(reading, 'a reading state was recorded').toBeDefined();
    expect(converting, 'a converting state was recorded').toBeDefined();
    expect(reading!.text).toContain('house.skp');
    expect(reading!.indeterminate).toBe(true);
    expect(reading!.controls['file-input']?.disabled).toBe(true);
    expect(reading!.controls['drop-zone']?.disabled).toBe(true);
    expect(converting!.indeterminate).toBe(true);
    expect(converting!.controls['target']?.disabled).toBe(true);
    expect(converting!.controls['convert']?.disabled).toBe(true);
    expect(converting!.controls['file-input']?.disabled).toBe(true);
    expect(converting!.controls['drop-zone']?.disabled).toBe(true);
  });
});
