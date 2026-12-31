// Every getter against the document, and every setter given a value its
// getter returned (design D9). Run after the build:
//   node --test bindings/wasm/test/*.test.mjs

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const sk = createRequire(import.meta.url)('../pkg/node/skpwright.js');

const FILES = [
  '2017/house.skp',
  '2025/genuine_scenes_2025.skp',
  'third-party/theater-2017.skp',
  // Every kind the API creates, which the three above do not hold.
  '../crates/skpwright-apigen/tests/data/built-every-kind.skp',
];
const ENV = { unix_time: 0, seed: '0' };

const read = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url));
const SCHEMA = JSON.parse(read('api/skpwright.schema.json'));

// ---- the schema, for what a key that is left out stands for

function resolve(node) {
  while (node && node.$ref) {
    const target = SCHEMA.$defs[node.$ref.split('/').pop()];
    node = node.default === undefined ? target : { ...target, default: node.default };
  }
  if (node && node.anyOf) {
    const options = node.anyOf.filter((o) => o.type !== 'null');
    const nullable = options.length < node.anyOf.length;
    if (options.length === 1) {
      return { ...resolve(options[0]), default: node.default, nullable };
    }
  }
  return node ?? {};
}

const property = (node, key) => resolve(resolve(node).properties?.[key]);

// Every element of the document that has an id, with its schema.
function index(doc) {
  const out = new Map();
  const walk = (value, node) => {
    node = resolve(node);
    if (Array.isArray(value)) {
      for (const item of value) walk(item, node.items);
    } else if (value && typeof value === 'object') {
      if (typeof value.id === 'string') out.set(value.id, { element: value, node });
      for (const [key, v] of Object.entries(value)) {
        walk(v, node.properties?.[key] ?? (key === 'folders' ? node : undefined));
      }
    }
  };
  walk(doc, SCHEMA);
  return out;
}

// ---- comparison

const base64 = (bytes) => Buffer.from(bytes).toString('base64');
const absent = (v) => v === undefined || v === null;
const empty = (v) =>
  absent(v) || (Array.isArray(v) && v.length === 0) || v === false || v === 0 || v === '';

// A value a getter gave against the one the document holds under `node`.
function same(got, held, node, where) {
  if (held === undefined) {
    if (node.default !== undefined) return same(got, node.default, resolve({ ...node, default: undefined }), where);
    if (got && typeof got === 'object' && !Array.isArray(got) && !(got instanceof Uint8Array)) {
      for (const [key, v] of Object.entries(got)) same(v, undefined, property(node, key), `${where}.${key}`);
      return;
    }
    assert.ok(empty(got), `${where}: ${JSON.stringify(got)} where the document has nothing`);
    return;
  }
  // A reference that names nothing is held in its raw form: it has no handle.
  if (held && typeof held === 'object' && 'raw' in held) return;
  if (got instanceof Uint8Array) {
    assert.equal(base64(got), held, where);
  } else if (absent(got)) {
    assert.ok(absent(held), `${where}: nothing where the document has ${JSON.stringify(held)}`);
  } else if (typeof got === 'bigint') {
    assert.equal(String(got), String(held), where);
  } else if (typeof got === 'number') {
    // A number that is not finite is its name in the document.
    const number = typeof held === 'string' ? Number(held) : held;
    assert.ok(Object.is(got, number) || got === number, `${where}: ${got} is not ${held}`);
  } else if (Array.isArray(got)) {
    assert.ok(Array.isArray(held), `${where}: a list against ${JSON.stringify(held)}`);
    assert.equal(got.length, held.length, `${where}: the lengths`);
    got.forEach((v, i) => same(v, held[i], resolve(resolve(node).items), `${where}[${i}]`));
  } else if (typeof got === 'object') {
    assert.equal(typeof held, 'object', `${where}: an object against ${JSON.stringify(held)}`);
    for (const [key, v] of Object.entries(got)) same(v, held[key], property(node, key), `${where}.${key}`);
  } else {
    assert.equal(got, held, where);
  }
}

const labelOf = (v) => (v && typeof v === 'object' && !Array.isArray(v) && 'id' in v ? v.id : v);

function compare(state, got, element, node, getter, where) {
  // What an absent page behavior reads is known, so it is not let pass as any
  // value, as the table's "present" would have it.
  if (getter.key === 'page_behavior') getter = { ...getter, compare: 'equal' };
  if (getter.compare === 'fields') {
    for (const [key, v] of Object.entries(got)) same(v, element[key], property(node, key), `${where}.${key}`);
    return;
  }
  let held = element;
  let at = node;
  for (const key of getter.key === '.' ? [] : getter.key.split('.')) {
    held = held?.[key];
    at = property(at, key);
  }
  // An absent `layer` stands for the model's default one.
  if (getter.key === 'layer' && held === undefined) held = state.defaultLayer;
  switch (getter.compare) {
    case 'ids':
      assert.deepEqual(got.map((x) => (typeof x === 'string' ? x : x.id())), (held ?? []).map(labelOf), where);
      break;
    case 'present':
      if (held !== undefined && held !== null) {
        if (got && typeof got === 'object' && !(got instanceof Uint8Array) && !Array.isArray(got)) {
          for (const [key, v] of Object.entries(got)) {
            if (held[key] !== undefined) same(v, held[key], property(at, key), `${where}.${key}`);
          }
        } else {
          same(got, held, at, where);
        }
      }
      break;
    case 'first':
      same(got, held?.[0], resolve(resolve(at).items), where);
      break;
    case 'vertices':
      same(got && !got.points ? got.map((l) => l.vertices) : got?.vertices, held ?? [], at, where);
      break;
    default:
      same(got, held, at, where);
  }
}

// ---- the model and its entities

const containers = (model) => ['root', ...model.definitions().map((d) => `definition:${d.id().split(':')[1]}`)];

// Every entity of every kind, as `word -> [object]`.
function entities(model) {
  const out = new Map();
  for (const kind of KINDS) {
    const all = kind.within
      ? containers(model).flatMap((w) => model[kind.list](w))
      : model[kind.list]();
    out.set(kind.word, all);
  }
  return out;
}

// The element of the document that holds a container's run.
function runs(doc) {
  const out = new Map();
  for (const run of doc.geometry ?? []) {
    const within = run.within;
    out.set(typeof within === 'string' && within !== 'root' ? within : 'root', run);
  }
  return out;
}

const call = (target, name, args) => target[name](...args);

function load(path) {
  const model = sk.open(read(`corpus/${path}`));
  const doc = JSON.parse(model.toJson());
  return { model, doc, ids: index(doc), all: entities(model), runs: runs(doc), defaultLayer: model.defaultLayer() };
}

function checkGetters(state) {
  const { model, doc, ids, all, runs: byContainer } = state;
  let checked = 0;
  for (const getter of GETTERS) {
    if (getter.on === null) {
      if (getter.args.length === 0) {
        compare(state, call(model, getter.get, []), doc, SCHEMA, getter, `model.${getter.get}`);
        checked++;
        continue;
      }
      assert.deepEqual(getter.args, ['within'], `${getter.get}: arguments the test does not know`);
      // A key of a container's run, or a list of the document whose
      // elements name their container.
      const path = getter.key.split('.');
      const key = path.at(-1);
      for (const within of containers(model)) {
        const held =
          path[0] === 'geometry'
            ? byContainer.get(within)?.[key]
            : doc[key]?.filter((e) => (e.within ?? 'root') === within);
        const node = path[0] === 'geometry' ? resolve(SCHEMA.$defs.geometry) : resolve(SCHEMA);
        compare(state, model[getter.get](within), { [key]: held }, node, { ...getter, key }, `model.${getter.get}(${within})`);
        checked++;
      }
      continue;
    }
    for (const entity of all.get(getter.on)) {
      const found = ids.get(entity.id());
      assert.ok(found, `${entity.id()} is not in the document`);
      compare(state, entity[getter.get](), found.element, found.node, getter, `${entity.id()}.${getter.get}`);
      checked++;
    }
  }
  assert.ok(checked > 100, `${checked}`);
}

// ---- setters

const at = (value, path) => path.reduce((v, key) => v?.[key], value);

// The arguments of a setter from the value its getter gave.
function argumentsOf(setter, keys, value) {
  const values = setter.values;
  return setter.args.map((name) => {
    if (setter.keys.includes(name)) return keys[name];
    if (values.length === 1) return value;
    return value?.[name];
  });
}

// What the getter of a setter reads for `target`.
function reading(setter, target, keys) {
  const args = setter.keys.map((k) => keys[k]);
  return at(call(target, setter.get, args), setter.path);
}

// The targets and the keys of one setter: what is read and set.
function places(state, setter) {
  const { model, all } = state;
  if (setter.on !== null) return all.get(setter.on).map((target) => ({ target, keys: {} }));
  if (setter.keys.length === 0) return [{ target: model, keys: {} }];
  switch (setter.keys.join()) {
    case 'within':
      return containers(model).map((within) => ({ target: model, keys: { within } }));
    case 'v':
      return all.get('vertex').map((v) => ({ target: model, keys: { v: v.id() } }));
    case 'owner':
      return ['model', ...all.get('material').map((m) => m.id()), ...all.get('layer').map((l) => l.id())]
        .map((owner) => ({ target: model, keys: { owner } }));
    default:
      return assert.fail(`${setter.set}: keys the test does not know`);
  }
}

// The description of a procedure kind is read from the list of them.
function describeKinds(model, setter) {
  for (const kind of model[setter.get]()) {
    model[setter.set](kind.name, kind.description);
    assert.equal(model[setter.get]().find((k) => k.name === kind.name).description, kind.description);
  }
}

function checkSetter(state, setter) {
  const where = setter.set;
  if (setter.args.includes('name') && setter.args.includes('description')) {
    describeKinds(state.model, setter);
    return;
  }
  const found = places(state, setter);
  if (found.length === 0) return;
  const value = ({ target, keys }) => reading(setter, target, keys);
  const usable = (v) => v !== undefined || setter.values.every((a) => a.optional);
  // The model's own dictionaries hold what the model keeps itself, so they
  // are not given to another owner or taken from one.
  // The model's dictionaries are all that couples `setAttributes`; another
  // owner takes the next one's.
  const coupled = setter.coupled && setter.set !== 'setAttributes';
  if (!coupled && found[0].keys.owner !== 'model') {
    // A value of another entity, or the entity's own when there is one.
    const [first] = found;
    const other = found.slice(1).find((p) => usable(value(p)) && !isOther(value(p))) ?? first;
    const given = value(other);
    if (!usable(given)) return;
    first.target[setter.set](...argumentsOf(setter, first.keys, given));
    assert.deepEqual(value(first), given, where);
    return;
  }
  if (!coupled) {
    const [mine] = found;
    mine.target[setter.set](...argumentsOf(setter, mine.keys, value(mine)));
    checkOthers(setter, found.slice(1), value);
    return;
  }
  for (const place of found) {
    const own = value(place);
    if (own === undefined) continue;
    place.target[setter.set](...argumentsOf(setter, place.keys, own));
    assert.deepEqual(value(place), own, where);
  }
}

// The setter given another entity's value, for the owners after the model.
function checkOthers(setter, places, value) {
  const [first] = places;
  if (!first) return;
  const other = places.slice(1).find((p) => !isOther(value(p))) ?? first;
  const given = value(other);
  first.target[setter.set](...argumentsOf(setter, first.keys, given));
  assert.deepEqual(value(first), given, setter.set);
}

// An anchor kept as the file has it is not given to another entity.
const isOther = (v) => v && typeof v === 'object' && v.type === 'other';

describe('the getters give what the document holds', () => {
  for (const file of FILES) {
    it(file, () => {
      const state = load(file);
      checkGetters(state);
      state.model.free();
    });
  }
});

describe('the setters take what the getters give', () => {
  for (const file of FILES) {
    it(file, () => {
      const state = load(file);
      const failures = [];
      for (const setter of SETTERS) {
        try {
          checkSetter(state, setter);
        } catch (e) {
          failures.push(`${setter.on ?? 'model'}.${setter.set}: ${e.message}`);
        }
      }
      assert.deepEqual(failures, []);
      assert.ok(state.model.toBytes({ env: ENV, unchecked: true }).bytes.length > 0);
      state.model.free();
    });
  }
});
