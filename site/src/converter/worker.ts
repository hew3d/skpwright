// The converter's Worker. It loads and initializes the wasm as soon as it
// starts, and holds the one open Model so that another target needs no second
// parse (design D35, D36).

import init, { open, targets, type Model } from '../wasm/pkg/skpwright.js';
import { classify } from './failure';
import type { Request, Response } from './protocol';

// The DOM typings, not the worker ones, are in scope: name what is used.
const scope = self as unknown as {
  postMessage(message: Response, transfer?: Transferable[]): void;
  onmessage: ((event: MessageEvent<Request>) => void) | null;
};

let model: Model | null = null;

function release(): void {
  const held = model;
  model = null;
  held?.free();
}

/** The buffer of a byte array that owns all of it, to be transferred. */
function owned(bytes: Uint8Array): ArrayBuffer {
  return bytes.buffer as ArrayBuffer;
}

function handle(request: Request): void {
  if (request.type === 'close') {
    release();
    return;
  }
  if (request.type === 'open') {
    release();
    const opened = open(new Uint8Array(request.bytes));
    try {
      const thumbnail = opened.thumbnail();
      scope.postMessage(
        {
          type: 'opened',
          info: opened.info,
          defaultTarget: opened.defaultTarget(),
          thumbnail,
        },
        thumbnail ? [owned(thumbnail)] : [],
      );
    } catch (error) {
      opened.free();
      throw error;
    }
    model = opened;
    return;
  }
  if (!model) throw new Error('no file is open');
  const result = model.convert(request.target);
  scope.postMessage({ type: 'converted', result }, [owned(result.bytes)]);
}

scope.onmessage = (event) => {
  try {
    handle(event.data);
  } catch (error) {
    scope.postMessage({ type: 'failed', ...classify(error) });
  }
};

init().then(
  () => scope.postMessage({ type: 'ready', targets: targets() }),
  () => scope.postMessage({ type: 'init-failed' }),
);
