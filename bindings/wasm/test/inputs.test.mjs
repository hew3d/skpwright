// What the package does with damaged archives and with arguments of the
// wrong type. Run after the build:  node --test bindings/wasm/test/*.test.mjs
// Needs Node 22 or later and no npm dependency.

import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { runInNewContext } from 'node:vm';

const sk = createRequire(import.meta.url)('../pkg/node/skpwright.js');
const corpus = (name) =>
  new Uint8Array(readFileSync(new URL(`../../../corpus/${name}`, import.meta.url)));

// `bytes` with the first byte of the data of the entry `name` flipped.
function damageEntry(bytes, name) {
  const out = Buffer.from(bytes);
  let header = out.indexOf('PK\x03\x04');
  while (header >= 0 && out.toString('latin1', header + 30, header + 30 + name.length) !== name) {
    header = out.indexOf('PK\x03\x04', header + 4);
  }
  assert.ok(header >= 0, `no entry ${name}`);
  out[header + 30 + name.length + out.readUInt16LE(header + 28)] ^= 0xff;
  return new Uint8Array(out);
}

// An Error with exactly this message, not a trap or an error of the glue.
const says = (message) => (err) => {
  assert.equal(err.constructor, Error, `${err.constructor.name}: ${err.message}`);
  assert.equal(err.message, message);
  return true;
};

describe('damaged and newer archives', () => {
  it('open reads an archive whose thumbnail entry is damaged', () => {
    const intact = corpus('2026/box.skp');
    const damaged = damageEntry(intact, 'meta/model_thumbnail.png');
    assert.throws(() => sk.inspect(damaged), Error);
    const model = sk.open(damaged);
    assert.deepEqual(model.info, sk.inspect(intact));
    assert.ok(model.convert('2017').bytes.length > 0);
    model.free();
  });

  it('info keeps a revision newer than the newest known', () => {
    const bytes = corpus('2027/rev-r74-19-refused.skp');
    const model = sk.open(bytes);
    assert.equal(model.info.revision, 19);
    assert.deepEqual(model.info, sk.inspect(bytes));
    model.free();
  });
});

describe('arguments of the wrong type', () => {
  let model;
  before(() => {
    model = sk.open(corpus('2017/box.skp'));
  });
  after(() => model.free());

  for (const value of [2017, 2099n, true]) {
    it(`convert target ${typeof value} ${value}`, () => {
      assert.throws(() => model.convert(value), says(`unknown target "${value}"`));
    });
  }

  for (const [label, value] of [
    ['an object', {}],
    ['an array', ['2017']],
    ['undefined', undefined],
    ['null', null],
    ['a symbol', Symbol('2017')],
    ['a function', () => '2017'],
    ['a String object', new String('2017')],
  ]) {
    it(`convert target ${label}`, () => {
      assert.throws(() => model.convert(value), says('target must be a string'));
    });
  }

  for (const name of ['inspect', 'open']) {
    for (const [label, value] of [
      ['undefined', undefined],
      ['null', null],
      ['a number', 5],
      ['a huge number', 2 ** 31],
      ['a string', 'box.skp'],
      ['an object', {}],
      ['an array-like object', { length: 2 ** 31 }],
      ['an object that names itself', { [Symbol.toStringTag]: 'Uint8Array', length: 4 }],
      ['an array', [1, 2, 3]],
      ['an ArrayBuffer', new ArrayBuffer(8)],
      ['a DataView', new DataView(new ArrayBuffer(8))],
      ['a Uint16Array', new Uint16Array(8)],
    ]) {
      it(`${name} of ${label}`, () => {
        assert.throws(() => sk[name](value), says('bytes must be a Uint8Array'));
      });
    }
  }

  it('a Buffer and a Uint8Array of another realm are accepted', () => {
    const bytes = corpus('2017/box.skp');
    const foreign = runInNewContext('new Uint8Array(length)', { length: bytes.length });
    foreign.set(bytes);
    for (const value of [Buffer.from(bytes), foreign]) {
      assert.equal(sk.inspect(value).target, '2017');
      sk.open(value).free();
    }
  });

  for (const [env, message] of [
    ['x', 'env must be an object with unixTime and seed'],
    [Symbol('env'), 'env must be an object with unixTime and seed'],
    [{}, 'unixTime must be a number'],
    [{ unixTime: {}, seed: 1n }, 'unixTime must be a number'],
    [{ unixTime: 1, seed: '1' }, 'seed must be a bigint from 0 to 2^64 - 1'],
    [{ unixTime: 1, seed: {} }, 'seed must be a bigint from 0 to 2^64 - 1'],
    [{ unixTime: 1, seed: Symbol('seed') }, 'seed must be a bigint from 0 to 2^64 - 1'],
  ]) {
    it(`env ${typeof env === 'symbol' ? 'a symbol' : String(Object.entries(env).map(([k, v]) => `${k}: ${typeof v}`)) || typeof env}`, () => {
      assert.throws(() => model.convert('2017', env), says(message));
    });
  }

  it('the package still works after the refusals', () => {
    assert.ok(model.convert('2017').bytes.length > 0);
  });
});

describe('arrays in a JSON argument', () => {
  // Write options with one array member, which the package reads before anything else.
  const withArray = (items) => ({ layers: items });
  let model;
  before(() => {
    model = sk.open(corpus('2017/box.skp'));
  });
  after(() => model.free());
  const says = (text) => (err) => {
    assert.ok(err instanceof sk.SkpwrightError, `${err}`);
    assert.equal(err.kind, 'invalid_input', err.message);
    assert.match(err.message, text);
    return true;
  };

  it('an array claiming 2^32 - 1 items is refused, not read', () => {
    const claimed = [];
    claimed.length = 4294967295;
    assert.throws(() => model.toBytes(withArray(claimed)), says(/too long/));
  });

  it('an array longer than the cap is refused before its items are read', () => {
    const claimed = [];
    claimed.length = 2 ** 26 + 1;
    assert.throws(() => model.toBytes(withArray(claimed)), says(/too long/));
  });

  it('a sparse array is refused at its first hole', () => {
    assert.throws(() => model.toBytes(withArray([1, , 3])), says(/sparse/));
    const far = [];
    far.length = 1000;
    far[0] = 1;
    assert.throws(() => model.toBytes(withArray(far)), says(/sparse/));
  });

  it('a dense array is still read', () => {
    assert.throws(() => model.toBytes(withArray([1, 2, 3])), (err) => {
      assert.ok(!/too long|sparse/.test(err.message), err.message);
      return true;
    });
  });
});
