// How a thrown value is classified (design D37). A failed memory.grow or a
// panic aborts the wasm instance; a RangeError is an allocation that the
// engine refused. Everything else is about the file.

import type { FailureKind } from './protocol';

export function classify(error: unknown): { kind: FailureKind; message: string } {
  const memory =
    error instanceof RangeError ||
    (typeof WebAssembly === 'object' && error instanceof WebAssembly.RuntimeError);
  return {
    kind: memory ? 'memory' : 'file',
    message: error instanceof Error ? error.message : String(error),
  };
}
