// What the generated tests do not reach: JSON in both forms, the options of
// a read, errors and their kinds, `free`, the values that cross in a form of
// their own, and the other two builds.
//
// Run after the build:  node --test bindings/wasm/test/*.test.mjs

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const sk = createRequire(import.meta.url)('../pkg/node/skpwright.js');

describe('the JSON schema', () => {
  it('is a member of the package, as api/ holds it', () => {
    const at = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
    assert.equal(at('../pkg/skpwright.schema.json'), at('../../../api/skpwright.schema.json'));
    const manifest = JSON.parse(at('../pkg/package.json'));
    assert.ok(manifest.files.includes('skpwright.schema.json'));
    assert.equal(manifest.exports['./skpwright.schema.json'], './skpwright.schema.json');
  });
});
const read = (path) =>
  new Uint8Array(readFileSync(new URL(`../../../corpus/${path}`, import.meta.url)));
const BOX = read('2017/box.skp');
const ENV = { unix_time: 0, seed: '0' };
// A PNG of one red pixel.
const PNG = new Uint8Array(
  Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mM4IScHAAK2AQUKW6YGAAAAAElFTkSuQmCC',
    'base64',
  ),
);

const kind = (name) => (e) => {
  assert.ok(e instanceof Error && e instanceof sk.SkpwrightError, `${e}`);
  assert.equal(e.kind, name, e.message);
  return true;
};

describe('JSON', () => {
  // Playtest line 11.
  it('a model loaded from JSON writes what a conversion writes', () => {
    const model = sk.open(BOX);
    const text = model.toJson();
    const converted = model.convert('2027', { unixTime: 0, seed: 0n });
    for (const given of [text, model.toJsonBytes()]) {
      const { model: loaded, notes, labels } = sk.Model.fromJson(given);
      assert.deepEqual(notes, []);
      assert.ok(Object.keys(labels).length > 0);
      const written = loaded.toBytes({ release: '2027', env: ENV });
      assert.deepEqual(written.bytes, converted.bytes);
    }
    assert.deepEqual(model.toJsonBytes(), new TextEncoder().encode(text));
  });

  it('refuses what is not a document, with its kind', () => {
    assert.throws(() => sk.Model.fromJson('{"nonsense": 1}'), kind('invalid_input'));
    assert.throws(() => sk.Model.fromJson(new Uint8Array([0xff, 0xfe])), kind('invalid_input'));
    assert.throws(() => sk.Model.fromJson(7), kind('invalid_input'));
  });

  it('a label named __proto__ is a member of the labels', () => {
    const text = JSON.stringify({ skpwright: { schema: 1 }, materials: [{ id: '__proto__', name: 'a', color: { r: 1, g: 2, b: 3, a: 255 } }] });
    const { labels } = sk.Model.fromJson(text);
    assert.equal(Object.getPrototypeOf(labels), Object.prototype);
    assert.ok(Object.hasOwn(labels, '__proto__'));
  });
});

describe('read options', () => {
  const small = { work: 1 };
  it('every reading call takes them last', () => {
    for (const read of [
      () => sk.open(BOX, small),
      () => sk.inspect(read2026(), small),
      () => sk.Model.parse(BOX, small),
      () => sk.Model.parseWith(BOX, small),
      () => sk.verify(BOX, small),
      () => sk.verifyWith(BOX, small),
      () => sk.inspectWith(read2026(), small),
      () => sk.Model.fromJson(sk.open(BOX).toJson(), small),
    ]) {
      assert.throws(read, kind('limit'));
    }
    assert.ok(sk.open(BOX, { work: sk.ReadOptions.defaultWork() }));
    assert.equal(sk.ReadOptions.defaultWork(), 1n << 34n);
    assert.equal(sk.ReadOptions.defaultMemory(), 8n << 30n);
  });

  it('refuses a key it does not know', () => {
    assert.throws(() => sk.open(BOX, { wrok: 1 }), kind('invalid_input'));
  });
});

const read2026 = () => read('2026/box.skp');

describe('errors', () => {
  it('each has its kind', () => {
    assert.throws(() => sk.open(new Uint8Array([1, 2, 3])), kind('not_sketch_up'));
    const model = sk.open(BOX);
    assert.throws(() => model.convert('1'), kind('invalid_input'));
    assert.throws(() => model.addMaterial(7, sk.Color.new(1, 2, 3, 4)), kind('invalid_input'));
    assert.throws(() => model.removeMaterial('material:999'), kind('no_such_entity'));
    assert.throws(() => model.removeMaterial('nonsense'), kind('invalid_input'));
    assert.throws(() => sk.Color.new(256, 0, 0, 0), kind('invalid_input'));
  });

  it('an entity object of a removed entity', () => {
    const model = new sk.Model();
    const material = model.material(model.addMaterial('a', sk.Color.new(1, 2, 3, 4)));
    model.removeMaterial(material.id());
    assert.equal(model.material(material.id()), undefined);
    assert.throws(() => material.name(), kind('no_such_entity'));
    assert.throws(() => material.setName('b'), kind('no_such_entity'));
  });

  it('a value that refers to itself', () => {
    const model = new sk.Model();
    const value = { type: 'array', value: [] };
    value.value.push(value);
    assert.throws(
      () => model.setAttributes('model', [{ name: 'a', entries: [{ key: 'k', value }] }]),
      kind('invalid_input'),
    );
  });
});

describe('free', () => {
  it('ends the model and its entity objects', () => {
    const model = sk.open(BOX);
    const [face] = model.faces('root');
    model.free();
    model.free();
    for (const call of [() => model.toJson(), () => model.faces('root'), () => face.hidden(), () => model.info]) {
      assert.throws(call, kind('invalid_input'));
    }
  });

  it('an entity object keeps its model', () => {
    const face = (() => sk.open(BOX).faces('root')[0])();
    assert.equal(face.hidden(), false);
  });

  it('info of a built model has nulls', () => {
    assert.deepEqual(new sk.Model().info, {
      container: null,
      target: null,
      version: null,
      revision: null,
    });
  });
});

describe('the forms of values', () => {
  it('bytes are a Uint8Array wherever the document has base64', () => {
    const model = new sk.Model();
    const png = PNG;
    const material = model.material(model.addTexturedMaterial('t', png, [1, 1]));
    assert.deepEqual(material.texture().image, png);
    model.setThumbnail(png);
    assert.deepEqual(model.storedThumbnail(), png);
    const value = { type: 'bytes8', value: new Uint8Array(8).fill(9) };
    model.setAttributes('model', [{ name: 'd', entries: [{ key: 'k', value }] }]);
    assert.deepEqual(model.attributes('model')[0].entries[0].value, value);
    const id = model.addClassification({ name: 'c', data: png });
    assert.deepEqual(model.classification(id).data().data, png);
  });

  it('a number that is not finite is a number alone and a name in an object', () => {
    const moved = sk.Transform.translation([Infinity, NaN, -0]);
    assert.ok(moved.includes(Infinity) && moved.some(Number.isNaN) && moved.some((x) => Object.is(x, -0)));
    const model = new sk.Model();
    const camera = { eye: [Infinity, 0, 0], up: [0, 0, 1] };
    model.setCamera(camera);
    assert.equal(model.camera().eye[0], 'Infinity');
  });

  it('64-bit integers are bigint alone and text in an object', () => {
    const env = sk.WriteEnvironment.system();
    assert.equal(typeof env.seed, 'string');
    assert.ok(env.unix_time > 1_700_000_000);
  });

  // The exclusion: `uvAt` needs no material when a size is given.
  it('uvAt takes a size without a material', () => {
    const model = sk.open(BOX);
    const [face] = model.faces('root');
    const uv = model.uvAt(face.id(), 'front', undefined, [0, 0, 0], [10, 10]);
    assert.equal(uv.length, 2);
    assert.throws(() => model.uvAt(face.id(), 'front', undefined, [0, 0, 0]), kind('invalid_input'));
  });

  it('the constants are numbers', () => {
    assert.equal(sk.INCHES_PER_METER, 39.37007874015748);
    assert.equal(sk.METERS_PER_INCH, 0.0254);
    assert.equal(sk.Release.latest(), '2027');
  });
});

describe('the other builds', () => {
  it('the bundler and web builds export what the node build does', () => {
    const names = Object.keys(sk).filter((n) => !n.startsWith('__'));
    for (const file of ['bundler/skpwright.js', 'web/skpwright.js']) {
      const url = new URL(`../pkg/${file}`, import.meta.url);
      assert.ok(existsSync(url), file);
      const texts = [readFileSync(url, 'utf8')];
      if (file.startsWith('bundler')) {
        texts.push(readFileSync(new URL('../pkg/bundler/skpwright_bg.js', import.meta.url), 'utf8'));
      }
      for (const name of names) {
        const found = new RegExp(`export (class|function|const) ${name}\\b|\\b${name}\\b[^;]*from "./skpwright_bg.js"`);
        assert.ok(texts.some((t) => found.test(t)), `${file} does not export ${name}`);
      }
    }
  });
});
