
// The error every failing call throws. The module makes a plain `Error` of
// this name, which counts as an instance.
export class SkpwrightError extends Error {
  static [Symbol.hasInstance](value) {
    return value instanceof Error && value.name === 'SkpwrightError';
  }
}

// The entity objects of a model share it, so the memory is released here and
// not when the wrapper is collected: a model a caller drops stays for the
// entity objects that hold it.
Model.prototype.free = function free() {
  this.__release();
};
if (Symbol.dispose) Model.prototype[Symbol.dispose] = Model.prototype.free;
