// An engine exception that unwinds through wasm frames leaves the module's
// stack pointer where it was, and enough of them corrupt the instance. Each
// case here repeats a refused call many times and then uses the same
// instance again. Run after the build:
//   node --test bindings/wasm/test/*.test.mjs
// Needs Node 22 or later and no npm dependency.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const PACKAGE = require.resolve('../pkg/node/skpwright.js');
const BOX = new Uint8Array(
  readFileSync(new URL('../../../corpus/2017/box.skp', import.meta.url)),
);
const ENV = { unixTime: 1700000000, seed: 1n };
const TIMES = 20000;

// A module instance of its own, so one case cannot spoil another.
function fresh() {
  delete require.cache[PACKAGE];
  return require(PACKAGE);
}

function stillWorks(sk) {
  assert.equal(sk.inspect(BOX).target, '2017');
  const model = sk.open(BOX);
  assert.ok(model.convert('2027', ENV).bytes.length > 0);
  assert.ok(model.convert('2017').bytes.length > 0);
  assert.ok(model.toJson().length > 0);
  model.free();
}

function repeat(call, check) {
  for (let i = 0; i < TIMES; i += 1) {
    assert.throws(call, check, `call ${i}`);
  }
}

const says = (message) => (err) => {
  assert.equal(err.constructor, Error, `${err.constructor.name}: ${err.message}`);
  assert.equal(err.message, message);
  return true;
};

const DETACHED = 'bytes is a view of a detached or shrunk buffer';

function detached() {
  const view = BOX.slice();
  structuredClone(view.buffer, { transfer: [view.buffer] });
  return view;
}

function outOfBounds() {
  const buffer = new ArrayBuffer(64, { maxByteLength: 128 });
  const view = new Uint8Array(buffer, 0, 64);
  buffer.resize(16);
  return view;
}

const boom = () => {
  throw new TypeError('boom');
};

const withGetter = (target, key) => Object.defineProperty(target, key, { get: boom });

describe('bytes that cannot be read', () => {
  for (const name of ['inspect', 'open']) {
    for (const [label, make] of [
      ['a detached buffer', detached],
      ['a resizable buffer shrunk under the view', outOfBounds],
    ]) {
      it(`${name}: ${label}`, () => {
        const sk = fresh();
        const view = make();
        repeat(() => sk[name](view), says(DETACHED));
        stillWorks(sk);
      });
    }

    it(`${name}: an empty array is not a SketchUp file`, () => {
      const sk = fresh();
      for (const empty of [new Uint8Array(0), new Uint8Array(new ArrayBuffer(8), 8)]) {
        repeat(() => sk[name](empty), says('not a SketchUp file'));
      }
      stillWorks(sk);
    });
  }
});

describe('properties of the caller on a Uint8Array are not consulted', () => {
  for (const [label, shadow] of [
    ['a throwing length', (v) => withGetter(v, 'length')],
    ['a short length', (v) => Object.defineProperty(v, 'length', { value: 4 })],
    ['a long length', (v) => Object.defineProperty(v, 'length', { value: 2 ** 31 })],
    ['a throwing toStringTag', (v) => withGetter(v, Symbol.toStringTag)],
    ['a throwing buffer', (v) => withGetter(v, 'buffer')],
  ]) {
    it(label, () => {
      const sk = fresh();
      const view = shadow(BOX.slice());
      for (let i = 0; i < 200; i += 1) {
        assert.equal(sk.inspect(view).target, '2017');
      }
      sk.open(view).free();
      stillWorks(sk);
    });
  }

  it('a DataView with a throwing toStringTag is refused', () => {
    const sk = fresh();
    const view = withGetter(new DataView(new ArrayBuffer(8)), Symbol.toStringTag);
    repeat(() => sk.inspect(view), says('bytes must be a Uint8Array'));
    stillWorks(sk);
  });
});

describe('exceptions from the host during a conversion', () => {
  for (const key of ['unixTime', 'seed']) {
    it(`env with a throwing ${key}`, () => {
      const sk = fresh();
      const model = sk.open(BOX);
      const env = withGetter({ ...ENV }, key);
      repeat(
        () => model.convert('2017', env),
        says('env must be an object with unixTime and seed'),
      );
      model.free();
      stillWorks(sk);
    });
  }

  for (const [label, now, message] of [
    ['throws', boom, 'Date.now failed'],
    ['gives a bigint', () => 1n, 'Date.now failed'],
  ]) {
    it(`a Date.now that ${label}`, () => {
      const sk = fresh();
      const model = sk.open(BOX);
      const original = Date.now;
      Date.now = now;
      try {
        repeat(() => model.convert('2017'), says(message));
      } finally {
        Date.now = original;
      }
      model.free();
      stillWorks(sk);
    });
  }

  it('a crypto.getRandomValues that throws', (t) => {
    const sk = fresh();
    const model = sk.open(BOX);
    t.mock.method(globalThis.crypto, 'getRandomValues', boom);
    repeat(() => model.convert('2017'), says('crypto.getRandomValues is not available'));
    t.mock.restoreAll();
    model.free();
    stillWorks(sk);
  });
});

describe('a freed model', () => {
  for (const [label, call] of [
    ['info', (m) => m.info],
    ['toJson', (m) => m.toJson()],
    ['thumbnail', (m) => m.thumbnail()],
    ['defaultTarget', (m) => m.defaultTarget()],
    ['convert', (m) => m.convert('2017', ENV)],
  ]) {
    it(label, () => {
      const sk = fresh();
      const model = sk.open(BOX);
      model.free();
      repeat(() => call(model), Error);
      stillWorks(sk);
    });
  }

  it('free twice', () => {
    const sk = fresh();
    const model = sk.open(BOX);
    for (let i = 0; i < TIMES; i += 1) {
      // wasm-bindgen refuses a second free; either way is fine here.
      try {
        model.free();
      } catch (err) {
        assert.match(err.message, /null pointer/);
      }
    }
    stillWorks(sk);
  });

  it('free from an env getter during convert', () => {
    const sk = fresh();
    for (let i = 0; i < 300; i += 1) {
      const model = sk.open(BOX);
      const env = {
        seed: 1n,
        get unixTime() {
          model.free();
          return 1;
        },
      };
      assert.throws(() => model.convert('2017', env), Error);
    }
    stillWorks(sk);
  });
});
