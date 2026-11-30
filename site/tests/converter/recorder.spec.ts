// Checks the detectors the other converter tests rely on. A request made from a
// module Worker must reach the session's request log, from the site's own
// origin and from another one: only the probe page and its Worker script are
// routed; the target is not, so the request really leaves the browser. And a
// policy violation in the converter's own Worker must reach the session.
import { expect, test } from '@playwright/test';
import { Session, expectState, openConverter } from './helpers';

const pageHtml = `<!DOCTYPE html><html><body><script>
  const worker = new Worker('/detector-worker.js', { type: 'module' });
  worker.onmessage = (event) => { document.title = 'done ' + event.data; };
  worker.postMessage(new URL(location.href).searchParams.get('target'));
</script></body></html>`;

const workerJs = `onmessage = (event) => {
  fetch(event.data).then((r) => postMessage('status ' + r.status), () => postMessage('failed'));
};`;

for (const [label, target] of [
  ['same origin', '/detector-target.txt'],
  ['another origin', 'http://127.0.0.1:4330/detector-target.txt'],
] as const) {
  test(`a request from a Worker is logged (${label})`, async ({ page, baseURL }) => {
    const session = new Session(page, baseURL!);
    await session.install();
    await page.route(`${baseURL}/detector-probe.html*`, (route) =>
      route.fulfill({ status: 200, contentType: 'text/html', body: pageHtml }),
    );
    await page.route(`${baseURL}/detector-worker.js`, (route) =>
      route.fulfill({ status: 200, contentType: 'text/javascript', body: workerJs }),
    );
    await page.goto(`/detector-probe.html?target=${encodeURIComponent(target)}`);
    await expect(page).toHaveTitle(/^done /, { timeout: 15_000 });
    const expected = new URL(target, baseURL).href;
    expect(session.requests).toContain(expected);
  });
}

test('a policy violation in the converter\'s Worker reaches the session', async ({ page, baseURL }) => {
  const session = await openConverter(page, baseURL!, { watchWorker: true });
  await expectState(page, 'idle');
  await expect.poll(() => session.workersWatched()).toBe(1);
  expect(await session.cspViolations()).toEqual([]);
  // The policy refuses this, so it also shows the rewritten Worker is under it.
  await session.probeFromWorker('http://127.0.0.1:4330/detector-target.txt');
  await expect.poll(() => session.cspViolations()).toEqual([
    expect.stringContaining('worker: connect-src http://127.0.0.1:4330'),
  ]);
});
