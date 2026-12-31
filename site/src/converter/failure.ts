// How a thrown value is classified (design D37). A failed memory.grow or a
// panic aborts the wasm instance; a RangeError is an allocation that the
// engine refused; the library's `limit` is a read that would take more than
// it may. Everything else is about the file.

import type { FailureKind } from './protocol';

export function classify(error: unknown): { kind: FailureKind; message: string } {
  const limit = error instanceof Error && 'kind' in error && error.kind === 'limit';
  const memory =
    limit ||
    error instanceof RangeError ||
    (typeof WebAssembly === 'object' && error instanceof WebAssembly.RuntimeError);
  return {
    kind: memory ? 'memory' : 'file',
    message: error instanceof Error ? error.message : String(error),
  };
}
