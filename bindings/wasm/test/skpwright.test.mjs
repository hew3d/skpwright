// End-to-end test of the npm package `skpwright` (design D13, D14, work
// package B3). It loads the package by name, so the exports map is
// exercised: `bindings/wasm/build.mjs` writes `bindings/wasm/pkg` with its
// manifest, and a temporary `node_modules/skpwright` links to it.
//
// Run after the build:  node --test bindings/wasm/test/*.test.mjs
// Needs Node 22 or later, cargo, and no npm dependency.
// It reads corpus/ and writes only into temporary directories.

import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  mkdtempSync,
  readFileSync,
  readdirSync,
  writeFileSync,
  mkdirSync,
  symlinkSync,
  rmSync,
  existsSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const HERE = dirname(fileURLToPath(import.meta.url));
const WASM_DIR = resolve(HERE, '..');
const REPO = resolve(WASM_DIR, '../..');
const PKG = join(WASM_DIR, 'pkg');
const MANIFEST = join(WASM_DIR, 'Cargo.toml');
const BOX_2017 = join(REPO, 'corpus', '2017', 'box.skp');
const BOX_2026 = join(REPO, 'corpus', '2026', 'box.skp');

// A fixed environment, so the bytes are reproducible and comparable with
// examples/reference.rs. The seed is a decimal u64 on the command line.
const UNIX_TIME = 1700000000;
const SEED = 0x0123456789abcdefn;
const SEED_DECIMAL = SEED.toString();

// The 21 canonical names, oldest first: stream releases 3 to 8 and 2013 to
// 2020, then archive releases 2021 to 2027.
const EXPECTED_TARGETS = [
  '3', '4', '5', '6', '7', '8',
  '2013', '2014', '2015', '2016', '2017', '2018', '2019', '2020',
  '2021', '2022', '2023', '2024', '2025', '2026', '2027',
];

const REFERENCE_TIMEOUT_MS = 20 * 60 * 1000;

const isArchiveTarget = (name) => Number(name) >= 2021;
const containerOf = (name) => (isArchiveTarget(name) ? 'archive' : 'stream');
// A file written for a release names itself as that release.
const inspectTargetOf = (name) => name;

const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

// Each probe script runs as a child process, so `import` is resolved from
// the temporary directory, as a user's own module would be.
function runProbe(file, args, cwd) {
  const r = spawnSync(process.execPath, [file, ...args], {
    cwd,
    encoding: 'utf8',
  });
  assert.equal(r.status, 0, `probe ${file} failed:\n${r.stderr}`);
  const lines = r.stdout.trim().split('\n');
  return JSON.parse(lines[lines.length - 1]);
}

const IMPORT_PROBE = `
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import * as sk from 'skpwright';
const [boxPath, unixTime, seed] = process.argv.slice(2);
const bytes = new Uint8Array(readFileSync(boxPath));
const out = {
  resolved: import.meta.resolve('skpwright'),
  version: sk.version(),
  targets: sk.targets(),
  converted: {},
};
for (const t of ['2017', '2027']) {
  const m = sk.open(bytes);
  const c = m.convert(t, { unixTime: Number(unixTime), seed: BigInt(seed) });
  m.free();
  out.converted[t] = {
    sha: createHash('sha256').update(c.bytes).digest('hex'),
    target: c.target,
    inspectTarget: sk.inspect(c.bytes).target,
  };
}
process.stdout.write(JSON.stringify(out) + '\\n');
`;

const WEB_PROBE = `
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import init, * as sk from 'skpwright/web';
const [boxPath, wasmPath, unixTime, seed] = process.argv.slice(2);
await init({ module_or_path: new Uint8Array(readFileSync(wasmPath)) });
const bytes = new Uint8Array(readFileSync(boxPath));
const out = { version: sk.version(), targets: sk.targets(), converted: {} };
for (const t of ['2017', '2027']) {
  const m = sk.open(bytes);
  const c = m.convert(t, { unixTime: Number(unixTime), seed: BigInt(seed) });
  m.free();
  out.converted[t] = {
    sha: createHash('sha256').update(c.bytes).digest('hex'),
    target: c.target,
    inspectTarget: sk.inspect(c.bytes).target,
  };
}
process.stdout.write(JSON.stringify(out) + '\\n');
`;

let tmp;
let sk; // the package loaded by name through require
let boxBytes;
let box26Bytes;
let textBytes;
let damagedBytes;
const referenceCache = new Map();

// Runs examples/reference.rs and returns the bytes it writes.
function referenceBytes(target) {
  if (!referenceCache.has(target)) {
    const out = join(tmp, `reference-${target}.skp`);
    execFileSync(
      'cargo',
      [
        'run',
        '--release',
        '--manifest-path',
        MANIFEST,
        '--example',
        'reference',
        '--',
        BOX_2017,
        target,
        String(UNIX_TIME),
        SEED_DECIMAL,
        out,
      ],
      { cwd: REPO, stdio: ['ignore', 'ignore', 'inherit'], timeout: REFERENCE_TIMEOUT_MS },
    );
    referenceCache.set(target, readFileSync(out));
  }
  return referenceCache.get(target);
}

function wasmFileOfWeb() {
  const name = readdirSync(join(PKG, 'web')).find((f) => f.endsWith('_bg.wasm'));
  assert.ok(name, 'pkg/web holds no *_bg.wasm file');
  return join(PKG, 'web', name);
}

before(() => {
  for (const f of [BOX_2017, BOX_2026]) {
    assert.ok(existsSync(f), `missing corpus file ${f}`);
  }

  tmp = mkdtempSync(join(tmpdir(), 'skpwright-npm-test-'));
  mkdirSync(join(tmp, 'node_modules'));
  // Link the built package in, so the name resolves through its exports map.
  symlinkSync(PKG, join(tmp, 'node_modules', 'skpwright'), 'junction');

  const requireFromTmp = createRequire(join(tmp, 'entry.cjs'));
  sk = requireFromTmp('skpwright');

  boxBytes = new Uint8Array(readFileSync(BOX_2017));
  box26Bytes = new Uint8Array(readFileSync(BOX_2026));

  textBytes = new TextEncoder().encode('This is a text file, not a model.\n');
  writeFileSync(join(tmp, 'notes.skp'), textBytes);
  // The first half of a 2026 archive: the zip signature remains but the
  // central directory is gone, so the archive is damaged.
  damagedBytes = box26Bytes.slice(0, Math.floor(box26Bytes.length / 2));

  writeFileSync(join(tmp, 'probe-import.mjs'), IMPORT_PROBE);
  writeFileSync(join(tmp, 'probe-web.mjs'), WEB_PROBE);
});

after(() => {
  if (tmp) rmSync(tmp, { recursive: true, force: true });
});

describe('loading the package by name', () => {
  it('require resolves the node CommonJS build through the exports map', () => {
    const resolved = createRequire(join(tmp, 'entry.cjs')).resolve('skpwright');
    assert.ok(
      resolved.endsWith(join('node', 'skpwright.js')),
      `require resolved to ${resolved}`,
    );
  });

  it('import resolves the node ESM entry and loads the same API', () => {
    const got = runProbe('probe-import.mjs', [BOX_2017, String(UNIX_TIME), SEED_DECIMAL], tmp);
    assert.ok(got.resolved.endsWith('/node/index.mjs'), `import resolved to ${got.resolved}`);
    assert.deepEqual(got.targets, EXPECTED_TARGETS);
    assert.equal(got.version, sk.version());
  });

  it('import produces the same bytes as require for 2017 and 2027', () => {
    const got = runProbe('probe-import.mjs', [BOX_2017, String(UNIX_TIME), SEED_DECIMAL], tmp);
    for (const t of ['2017', '2027']) {
      const m = sk.open(boxBytes);
      const c = m.convert(t, { unixTime: UNIX_TIME, seed: SEED });
      m.free();
      assert.equal(got.converted[t].sha, sha256(c.bytes), `import bytes differ for ${t}`);
      assert.equal(got.converted[t].target, t);
    }
  });

  it('the web build initializes in Node from the wasm bytes and matches', () => {
    const got = runProbe(
      'probe-web.mjs',
      [BOX_2017, wasmFileOfWeb(), String(UNIX_TIME), SEED_DECIMAL],
      tmp,
    );
    assert.equal(got.version, sk.version());
    assert.deepEqual(got.targets, EXPECTED_TARGETS);
    for (const t of ['2017', '2027']) {
      const m = sk.open(boxBytes);
      const c = m.convert(t, { unixTime: UNIX_TIME, seed: SEED });
      m.free();
      assert.equal(got.converted[t].sha, sha256(c.bytes), `web bytes differ for ${t}`);
      assert.equal(got.converted[t].inspectTarget, inspectTargetOf(t));
    }
  });
});

describe('module surface', () => {
  it('version() is a non-empty string', () => {
    assert.equal(typeof sk.version(), 'string');
    assert.ok(sk.version().length > 0);
  });

  it('targets() lists the 21 names, oldest first', () => {
    assert.deepEqual(sk.targets(), EXPECTED_TARGETS);
  });

  it('exports the Model class', () => {
    assert.equal(typeof sk.Model, 'function');
    const m = sk.open(boxBytes);
    assert.ok(m instanceof sk.Model);
    m.free();
  });
});

describe('inspect', () => {
  it('reports a stream file as stream with a target and no revision', () => {
    const info = sk.inspect(boxBytes);
    assert.equal(info.container, 'stream');
    assert.equal(info.target, '2017');
    assert.equal(typeof info.version, 'string');
    assert.equal(info.revision, null);
  });

  it('reports a 2026 archive with a numeric revision', () => {
    const info = sk.inspect(box26Bytes);
    assert.equal(info.container, 'archive');
    assert.equal(info.target, '2026');
    assert.equal(typeof info.version, 'string');
    assert.equal(typeof info.revision, 'number');
  });

  it('returns a plain object with exactly the four FileInfo fields', () => {
    const info = sk.inspect(boxBytes);
    assert.equal(Object.getPrototypeOf(info), Object.prototype);
    assert.deepEqual(Object.keys(info).sort(), ['container', 'revision', 'target', 'version']);
    assert.deepEqual(structuredClone(info), info);
  });
});

describe('plain result objects', () => {
  it('Converted is a plain object and survives structuredClone', () => {
    const m = sk.open(boxBytes);
    const c = m.convert('2017', { unixTime: UNIX_TIME, seed: SEED });
    m.free();
    assert.equal(Object.getPrototypeOf(c), Object.prototype);
    assert.deepEqual(Object.keys(c).sort(), ['bytes', 'notes', 'target']);
    const clone = structuredClone(c);
    assert.ok(clone.bytes instanceof Uint8Array);
    assert.deepEqual(clone.bytes, c.bytes);
    assert.deepEqual(clone.notes, c.notes);
    assert.equal(clone.target, c.target);
  });
});

describe('open and Model', () => {
  it('info matches inspect for a stream file', () => {
    const m = sk.open(boxBytes);
    assert.deepEqual(m.info, sk.inspect(boxBytes));
    m.free();
  });

  it('info matches inspect for a 2026 archive', () => {
    const m = sk.open(box26Bytes);
    assert.deepEqual(m.info, sk.inspect(box26Bytes));
    m.free();
  });

  it('defaultTarget() is 2027, the latest target, whatever the file', () => {
    for (const bytes of [boxBytes, box26Bytes]) {
      const m = sk.open(bytes);
      const t = m.defaultTarget();
      assert.equal(typeof t, 'string');
      assert.ok(EXPECTED_TARGETS.includes(t), `defaultTarget() gave ${t}`);
      assert.equal(t, '2027');
      m.free();
    }
  });

  it('thumbnail() is undefined or a Uint8Array', () => {
    const m = sk.open(boxBytes);
    const t = m.thumbnail();
    assert.ok(t === undefined || t instanceof Uint8Array);
    m.free();
  });

  it('toJson() and meshJson() return parseable JSON text', () => {
    const m = sk.open(boxBytes);
    assert.equal(typeof m.toJson(), 'string');
    assert.equal(typeof m.meshJson(), 'string');
    assert.equal(typeof JSON.parse(m.toJson()), 'object');
    assert.equal(typeof JSON.parse(m.meshJson()), 'object');
    m.free();
  });

  it('free() does not throw', () => {
    const m = sk.open(boxBytes);
    assert.doesNotThrow(() => m.free());
  });

  it('convert without env still writes bytes for the named target', () => {
    const m = sk.open(boxBytes);
    const c = m.convert('2027');
    m.free();
    assert.ok(c.bytes.length > 0);
    assert.equal(c.target, '2027');
    assert.equal(sk.inspect(c.bytes).target, '2027');
  });
});

describe('convert every target from corpus/2017/box.skp', () => {
  for (const name of EXPECTED_TARGETS) {
    it(`target ${name}`, () => {
      const m = sk.open(boxBytes);
      let c;
      try {
        c = m.convert(name, { unixTime: UNIX_TIME, seed: SEED });
      } finally {
        m.free();
      }
      assert.ok(c.bytes instanceof Uint8Array);
      assert.ok(c.bytes.length > 0);
      assert.ok(Array.isArray(c.notes));
      assert.ok(c.notes.every((n) => typeof n === 'string'));
      assert.equal(c.target, name);

      const info = sk.inspect(c.bytes);
      assert.equal(info.container, containerOf(name));
      assert.equal(info.target, inspectTargetOf(name));
      assert.equal(typeof info.version, 'string');
      if (containerOf(name) === 'archive') {
        assert.equal(typeof info.revision, 'number');
      } else {
        assert.equal(info.revision, null);
      }
    });
  }
});

describe('bytes equal examples/reference.rs for a fixed env', { timeout: REFERENCE_TIMEOUT_MS }, () => {
  for (const name of EXPECTED_TARGETS) {
    it(`target ${name}`, () => {
      const expected = referenceBytes(name);
      const m = sk.open(boxBytes);
      let c;
      try {
        c = m.convert(name, { unixTime: UNIX_TIME, seed: SEED });
      } finally {
        m.free();
      }
      assert.ok(
        Buffer.from(c.bytes).equals(expected),
        `package bytes differ from reference for ${name}: ` +
          `${c.bytes.length} vs ${expected.length} bytes`,
      );
    });
  }
});

describe('env', () => {
  it('unixTime above the u32 range throws', () => {
    const m = sk.open(boxBytes);
    try {
      assert.throws(() => m.convert('2017', { unixTime: 2 ** 32, seed: SEED }));
    } finally {
      m.free();
    }
  });

  it('unixTime at the top of the u32 range is accepted', () => {
    const m = sk.open(boxBytes);
    try {
      const c = m.convert('2017', { unixTime: 2 ** 32 - 1, seed: SEED });
      assert.ok(c.bytes.length > 0);
    } finally {
      m.free();
    }
  });
});

describe('errors', () => {
  it('the short names 13 to 20 and 21 to 27 are unknown targets', () => {
    const m = sk.open(boxBytes);
    try {
      for (let n = 13; n <= 27; n++) {
        assert.throws(
          () => m.convert(String(n), { unixTime: UNIX_TIME, seed: SEED }),
          (err) => err.message === `unknown target "${n}"`,
        );
      }
    } finally {
      m.free();
    }
  });

  it('an unknown target name throws unknown target "<name>"', () => {
    const m = sk.open(boxBytes);
    try {
      assert.throws(() => m.convert('2099', { unixTime: UNIX_TIME, seed: SEED }), (err) => {
        assert.ok(err instanceof Error);
        assert.equal(err.message, 'unknown target "2099"');
        return true;
      });
    } finally {
      m.free();
    }
  });

  it('inspect throws "not a SketchUp file" for a text file', () => {
    assert.throws(() => sk.inspect(textBytes), /not a SketchUp file/);
  });

  it('open throws "not a SketchUp file" for a text file', () => {
    assert.throws(() => sk.open(textBytes), /not a SketchUp file/);
  });

  it('a damaged archive throws from inspect and from open', () => {
    assert.throws(() => sk.inspect(damagedBytes), (err) => err instanceof Error);
    assert.throws(() => sk.open(damagedBytes), (err) => err instanceof Error);
  });
});
