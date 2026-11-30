// The messages between the page and its Worker (design D35 to D37).

import type { Converted, FileInfo } from '../wasm/pkg/skpwright.js';

export type { Converted, FileInfo };

export type Request =
  /** Frees the held model, then opens these bytes. */
  | { type: 'open'; bytes: ArrayBuffer }
  /** Writes the held model for a target. */
  | { type: 'convert'; target: string }
  /** Frees the held model. */
  | { type: 'close' };

/** A memory failure leaves the Worker unusable; a file failure does not. */
export type FailureKind = 'file' | 'memory';

export type Response =
  /** The wasm is initialized. The targets are oldest first. */
  | { type: 'ready'; targets: string[] }
  | { type: 'init-failed' }
  | {
      type: 'opened';
      info: FileInfo;
      defaultTarget: string;
      thumbnail: Uint8Array | undefined;
    }
  | { type: 'converted'; result: Converted }
  | { type: 'failed'; kind: FailureKind; message: string };
