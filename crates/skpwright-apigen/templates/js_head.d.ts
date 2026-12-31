// The declarations of the npm package `skpwright`.
//
// A value of the document's shape has snake_case keys, a 64-bit integer as a
// decimal string and a number that is not finite as its name. A call that
// fails throws a `SkpwrightError`.

/** A number; one that is not finite is its name, as `"NaN"`. */
export type Float = number | "NaN" | "Infinity" | "-Infinity" | `NaN:${string}`;
/** A 64-bit integer, as its decimal string. */
export type Int64 = string;

/** The package version. */
export function version(): string;
/** The names of every target, oldest first. */
export function targets(): Release[];
/** What a file is, without building its model. */
export function inspect(bytes: Uint8Array, options?: ReadOptions | null): FileInfo;
/** Read a file. */
export function open(bytes: Uint8Array, options?: ReadOptions | null): Model;

/** What every failing call throws. */
export class SkpwrightError extends Error {
  /** The library's kind of error, such as `"invalid_input"` or `"limit"`. */
  readonly kind: ErrorKind;
}

export interface FileInfo {
  /** Null for a model not read from a file. */
  container: "stream" | "archive" | null;
  /** The release the file names itself as, or null. */
  target: string | null;
  /** The file's version string; null for a model not read from a file. */
  version: string | null;
  /** The model revision; the archive container only. */
  revision: number | null;
}

export interface Converted {
  bytes: Uint8Array;
  notes: string[];
  /** The target's canonical name. */
  target: string;
}

export interface WriteEnv {
  /** Seconds since the UNIX epoch; must fit an unsigned 32-bit integer. */
  unixTime: number;
  seed: bigint;
}

export interface Walk {
  visits: Visit[];
  truncated: boolean;
}

export interface Written {
  bytes: Uint8Array;
  notes: Note[];
}

export interface Loaded {
  model: Model;
  notes: Note[];
  /** The handle made for each label of the document. */
  labels: Record<string, string>;
}
