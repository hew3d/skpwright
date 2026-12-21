// "Open in Hew": the page opens app.hew3d.com and passes it one file by
// postMessage, so that no server sits in between. Hew's side is a state
// machine of its own; this is the page's half of the protocol.
//
//   page opens https://app.hew3d.com/?handoff=1 (no noopener: Hew needs the
//   opener), then, in messages that are plain objects with hew: 'handoff', v: 1:
//     Hew  -> page  { type: 'ready' }                  once
//     page -> Hew   { type: 'file', name, bytes }      once, bytes transferred
//     Hew  -> page  { type: 'received' }
//     Hew  -> page  { type: 'result', status }         opened | declined | failed | unsupported
//
// Every message from Hew is checked for its origin and for being from the
// window the page opened. Hew takes one file per page load, within 120 s of
// its ready message.

export const HEW_ORIGIN = 'https://app.hew3d.com';
export const HEW_URL = `${HEW_ORIGIN}/?handoff=1`;
/** Where the fallback sends the visitor: the app, without the handoff. */
export const hewUrl = HEW_ORIGIN;

/** How long a first visit may take to send `ready` (Hew loads a 14 MB kernel). */
const READY_TIMEOUT_MS = 90_000;
/** How often the page looks for a closed window. */
const CLOSED_POLL_MS = 500;
const NAME_LIMIT = 255;

export type HandoffStatus =
  | 'blocked'
  | 'waiting'
  | 'sending'
  | 'received'
  | 'opened'
  | 'declined'
  | 'failed'
  | 'unsupported'
  | 'timeout'
  | 'closed'
  | 'readFailure';

/** The statuses after which nothing more happens, and the ones that call for
 * the fallback of downloading the file and dropping it onto Hew. */
export const FINAL: readonly HandoffStatus[] = [
  'blocked', 'opened', 'declined', 'failed', 'unsupported', 'timeout', 'closed', 'readFailure',
];
export const NEEDS_FALLBACK: readonly HandoffStatus[] = [
  'blocked', 'failed', 'unsupported', 'timeout', 'closed', 'readFailure',
];

const RESULTS = ['opened', 'declined', 'failed', 'unsupported'] as const;
type Result = (typeof RESULTS)[number];

/** A non-empty base name of at most 255 characters. */
export function handoffName(name: string): string {
  const base = name.split(/[\\/]/).pop() ?? '';
  return base === '' ? 'model.skp' : base.slice(0, NAME_LIMIT);
}

/**
 * Starts a handoff. Must be called from the click handler, so that the
 * browser lets the window open. Returns a function that abandons it: the
 * listener and the timers go, the window is left alone.
 */
export function startHandoff(
  name: string,
  read: () => Promise<ArrayBuffer>,
  onStatus: (status: HandoffStatus) => void,
): () => void {
  let win: Window | null = null;
  try {
    win = window.open(HEW_URL);
  } catch {
    win = null;
  }
  if (!win) {
    onStatus('blocked');
    return () => {};
  }
  const opened: Window = win;

  let over = false;
  let sent = false;
  let readyTimer: ReturnType<typeof setTimeout> | undefined;
  let closedTimer: ReturnType<typeof setInterval> | undefined;

  const finish = (status: HandoffStatus) => {
    if (over) return;
    stop();
    onStatus(status);
  };
  function stop() {
    over = true;
    clearTimeout(readyTimer);
    clearInterval(closedTimer);
    window.removeEventListener('message', onMessage);
  }

  async function send() {
    let bytes: ArrayBuffer;
    try {
      bytes = await read();
    } catch {
      finish('readFailure');
      return;
    }
    if (over) return;
    if (bytes.byteLength === 0) {
      finish('readFailure');
      return;
    }
    onStatus('sending');
    try {
      opened.postMessage(
        { hew: 'handoff', v: 1, type: 'file', name: handoffName(name), bytes },
        HEW_ORIGIN,
        [bytes],
      );
    } catch {
      finish('failed');
    }
  }

  function onMessage(event: MessageEvent): void {
    if (event.origin !== HEW_ORIGIN || event.source !== opened) return;
    const data: unknown = event.data;
    if (typeof data !== 'object' || data === null) return;
    const message = data as { hew?: unknown; v?: unknown; type?: unknown; status?: unknown };
    if (message.hew !== 'handoff' || message.v !== 1) return;
    if (message.type === 'ready') {
      if (sent) return;
      sent = true;
      clearTimeout(readyTimer);
      void send();
    } else if (message.type === 'received') {
      if (sent && !over) onStatus('received');
    } else if (message.type === 'result') {
      if (!sent) return;
      const status = RESULTS.includes(message.status as Result)
        ? (message.status as Result)
        : 'failed';
      finish(status);
    }
  }

  window.addEventListener('message', onMessage);
  readyTimer = setTimeout(() => finish('timeout'), READY_TIMEOUT_MS);
  // After `received` Hew waits for the visitor, with no time limit, so only a
  // closed window ends the wait.
  closedTimer = setInterval(() => {
    if (opened.closed) finish('closed');
  }, CLOSED_POLL_MS);
  onStatus('waiting');
  return () => {
    if (!over) stop();
  };
}
