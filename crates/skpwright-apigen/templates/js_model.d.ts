  /** What the file the model was read from is, worked out on each call. */
  readonly info: FileInfo;
  /** The target a model is written for by default: "2027", the latest, for every file. */
  defaultTarget(): string;
  /** The file's thumbnail, or its preview image, as the file holds it. */
  thumbnail(): Uint8Array | undefined;
  /** The model as JSON text. */
  toJson(): string;
  /** The model as the bytes of its JSON text, which a string cannot hold past about 512 MB. */
  toJsonBytes(): Uint8Array;
  /** The model's meshes as JSON text. */
  meshJson(): string;
  /**
   * Write the model for the target named. Without `env` the save time is
   * the current time and the seed is random.
   */
  convert(target: string, env?: WriteEnv): Converted;
  /** Release the model's memory. Every later call on it, and on its entity objects, throws. */
  free(): void;
