// Hostile inputs (design D15): no call may trap the module. Every file of the
// hostile set and five corpus files, each with 200 mutations from a fixed
// generator, go through inspect, open, toJson, meshJson, convert and
// thumbnail, with one instance of the package for the whole run. A
// WebAssembly.RuntimeError fails the test, and so does a RangeError, which V8
// throws when the module overflows the stack; any other error is the
// package's own and is accepted.
//
// Run after the build:  node --test bindings/wasm/test/*.test.mjs

import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const WASM_DIR = resolve(HERE, '..');
const REPO = resolve(WASM_DIR, '../..');
const PKG = join(WASM_DIR, 'pkg');
const HOSTILE = join(REPO, 'crates', 'skpwright', 'tests', 'data', 'hostile');
const CORPUS = [
  '2017/box.skp',
  '2017/curve.skp',
  '2017/instance-scaled.skp',
  '2026/box.skp',
  '2026/curve.skp',
].map((name) => join(REPO, 'corpus', name));

const INPUTS = [
  ...readdirSync(HOSTILE).sort().map((name) => join(HOSTILE, name)),
  ...CORPUS,
];

const MASK = (1n << 64n) - 1n;

// A xorshift generator; a fixed seed per input keeps every run the same.
class Xorshift {
  constructor(seed) {
    this.state = (seed & MASK) || 1n;
  }
  next() {
    let x = this.state;
    x ^= (x << 13n) & MASK;
    x ^= x >> 7n;
    x ^= (x << 17n) & MASK;
    this.state = x;
    return x;
  }
}

// The base input, then 200 copies with one to four bytes replaced.
function* cases(base, index) {
  const rng = new Xorshift(0x9E3779B97F4A7C15n ^ BigInt(index + 1));
  yield base;
  for (let i = 0; i < 200; i++) {
    const data = new Uint8Array(base);
    if (data.length > 0) {
      const count = 1 + Number(rng.next() % 4n);
      for (let k = 0; k < count; k++) {
        data[Number(rng.next() % BigInt(data.length))] = Number(rng.next() & 0xffn);
      }
    }
    yield data;
  }
}

let sk;
let tmp;

before(() => {
  // The package is loaded by name, as a user's own code would load it.
  tmp = mkdtempSync(join(tmpdir(), 'skpwright-hostile-'));
  mkdirSync(join(tmp, 'node_modules'));
  symlinkSync(PKG, join(tmp, 'node_modules', 'skpwright'), 'junction');
  writeFileSync(join(tmp, 'entry.cjs'), '');
  sk = createRequire(join(tmp, 'entry.cjs'))('skpwright');
});

after(() => {
  if (tmp) rmSync(tmp, { recursive: true, force: true });
});

// Runs `call`; a trap in the module or an overflow of the stack fails the
// test, any other error is fine.
function run(label, call) {
  try {
    call();
  } catch (e) {
    const trapped = e instanceof WebAssembly.RuntimeError || e instanceof RangeError;
    assert.ok(!trapped, `${label}: ${e}`);
  }
}

describe('hostile inputs', () => {
  it('a trap and an overflow of the stack fail the test', () => {
    const deeper = () => 1 + deeper();
    const trap = () => {
      throw new WebAssembly.RuntimeError('unreachable');
    };
    for (const call of [trap, deeper]) {
      assert.throws(() => run('a call', call), assert.AssertionError);
    }
    run('the package', () => {
      throw new Error('not a SketchUp file');
    });
  });

  it('no mutated input traps the module', () => {
    INPUTS.forEach((path, index) => {
      const base = new Uint8Array(readFileSync(path));
      for (const data of cases(base, index)) {
        run('inspect', () => sk.inspect(data));
        let model;
        run('open', () => {
          model = sk.open(data);
        });
        if (!model) continue;
        run('toJson', () => model.toJson());
        run('meshJson', () => model.meshJson());
        run('thumbnail', () => model.thumbnail());
        run('convert', () => model.convert('2027'));
        model.free();
      }
    });
  });
});
