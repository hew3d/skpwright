/** The package version. */
export function version(): string;
/** The names of every target, oldest first. */
export function targets(): string[];
/** What a file is, without building its model. */
export function inspect(bytes: Uint8Array): FileInfo;
/** Read a file. */
export function open(bytes: Uint8Array): Model;

/** A model read from a file. Obtain one with `open`. */
export class Model {
  private constructor();
  readonly info: FileInfo;
  /** The target a model is written for by default: "2027", the latest, for every file. */
  defaultTarget(): string;
  /** The file's thumbnail, or its preview image, as the file holds it. */
  thumbnail(): Uint8Array | undefined;
  toJson(): string;
  meshJson(): string;
  /**
   * Write the model for the target named. Without `env` the save time is
   * the current time and the seed is random.
   */
  convert(target: string, env?: WriteEnv): Converted;
  /** Release the model's memory. */
  free(): void;
}

export interface FileInfo {
  container: "stream" | "archive";
  /** The release the file names itself as, or null. */
  target: string | null;
  /** The file's version string. */
  version: string;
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
