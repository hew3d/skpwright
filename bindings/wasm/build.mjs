#!/usr/bin/env node
// Build the npm package `skpwright` into bindings/wasm/pkg: wasm-pack once
// per target into pkg/{node,bundler,web}, then the files wasm-pack does not
// write (the ESM entry for Node, the manifests, the types, the JSON schema,
// the license).
//
//   node bindings/wasm/build.mjs                every target
//   node bindings/wasm/build.mjs --target web   that one alone
//
// Needs wasm-pack on PATH and the wasm32-unknown-unknown target. No npm
// dependency.

import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const crate = dirname(fileURLToPath(import.meta.url));
const repo = resolve(crate, '../..');
const pkg = join(crate, 'pkg');
// The JSON Schema of the documents, from api/.
const SCHEMA = 'skpwright.schema.json';

// The package's directory names and wasm-pack's names for the targets.
const TARGETS = { node: 'nodejs', bundler: 'bundler', web: 'web' };

function fail(message) {
  console.error(`[build] ${message}`);
  process.exit(1);
}

function chosenTargets(args) {
  if (args.length === 0) return Object.keys(TARGETS);
  const [flag, name] = args;
  if (args.length !== 2 || flag !== '--target' || !Object.hasOwn(TARGETS, name)) {
    fail(`usage: build.mjs [--target ${Object.keys(TARGETS).join('|')}]`);
  }
  return [name];
}

const writeJson = (path, value) => writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);

function build(name) {
  const out = join(pkg, name);
  rmSync(out, { recursive: true, force: true });
  const result = spawnSync(
    'wasm-pack',
    [
      'build', crate,
      '--release',
      '--target', TARGETS[name],
      // Relative to the crate directory.
      '--out-dir', join('pkg', name),
      '--out-name', 'skpwright',
      '--no-pack',
      // Passed to cargo: build what the committed lock file names.
      '--locked',
    ],
    {
      stdio: 'inherit',
      // `strip = true` in the release profile also removes the wasm
      // `target_features` section, without which wasm-bindgen and wasm-opt
      // cannot tell which features the module uses, and wasm-opt rejects
      // it. wasm-opt drops the symbol names itself.
      env: { ...process.env, CARGO_PROFILE_RELEASE_STRIP: 'false' },
    },
  );
  if (result.error) {
    fail(result.error.code === 'ENOENT' ? 'wasm-pack was not found on PATH' : result.error.message);
  }
  if (result.status !== 0) process.exit(result.status ?? 1);
  // wasm-pack ignores everything it writes; `npm pack` would obey that.
  rmSync(join(out, '.gitignore'), { force: true });
  addToGlue(out, name);
  if (name === 'node') writeNodeEntry(out);
  else writeJson(join(out, 'package.json'), { type: 'module' });
  if (name === 'web') writeWebTypes(out);
}

// What `skpwright-apigen generate` writes that wasm-bindgen cannot: the
// error class, the constants and `Model.free`. It goes into the file that
// defines the classes.
function addToGlue(out, name) {
  let added = readFileSync(join(crate, 'src', 'generated', 'entry.js'), 'utf8');
  if (name === 'node') {
    // The Node build is CommonJS.
    const names = [];
    added = added.replace(/^export (class|const) (\w+)/gm, (_, kind, exported) => {
      names.push(exported);
      return `${kind} ${exported}`;
    });
    added += names.map((n) => `exports.${n} = ${n};\n`).join('');
    added = added.replaceAll('Model.prototype', 'exports.Model.prototype');
  }
  const file = join(out, name === 'bundler' ? 'skpwright_bg.js' : 'skpwright.js');
  writeFileSync(file, `${readFileSync(file, 'utf8')}\n${added}`);
  if (name !== 'bundler') return;
  // The bundler's entry names what it takes from that file.
  const entry = join(out, 'skpwright.js');
  const names = [...added.matchAll(/^export (?:class|const) (\w+)/gm)].map((m) => m[1]);
  writeFileSync(entry, `${readFileSync(entry, 'utf8')}export { ${names.join(', ')} } from "./skpwright_bg.js";\n`);
}

// The web build's declarations: the package's, and wasm-bindgen's for the
// loading of the module. One file, so that the directory can be used alone.
function writeWebTypes(out) {
  const file = join(out, 'skpwright.d.ts');
  const own = readFileSync(file, 'utf8');
  const at = own.indexOf('export type InitInput');
  if (at < 0) fail('the web declarations have no InitInput');
  const types = readFileSync(join(crate, 'types', 'skpwright.d.ts'), 'utf8');
  writeFileSync(file, `${types}\n${own.slice(at)}`);
}

// The Node build is CommonJS. This ESM entry re-exports each of its names,
// so `import { open } from "skpwright"` works.
function writeNodeEntry(out) {
  const cjs = createRequire(import.meta.url)(join(out, 'skpwright.js'));
  const names = Object.keys(cjs).filter((n) => !n.startsWith('__')).sort();
  writeFileSync(
    join(out, 'index.mjs'),
    [
      "import cjs from './skpwright.js';",
      '',
      ...names.map((n) => `export const ${n} = cjs.${n};`),
      '',
    ].join('\n'),
  );
}

// The version of the [package] table, which comes first in Cargo.toml.
function crateVersion() {
  const toml = readFileSync(join(crate, 'Cargo.toml'), 'utf8');
  const found = /^version = "([^"]+)"$/m.exec(toml);
  if (!found) fail('Cargo.toml names no version');
  return found[1];
}

function writePackage() {
  mkdirSync(join(pkg, 'types'), { recursive: true });
  copyFileSync(join(crate, 'types', 'skpwright.d.ts'), join(pkg, 'types', 'skpwright.d.ts'));
  copyFileSync(join(repo, 'LICENSE'), join(pkg, 'LICENSE'));
  copyFileSync(join(repo, 'api', SCHEMA), join(pkg, SCHEMA));
  copyFileSync(join(crate, 'README.md'), join(pkg, 'README.md'));
  writeJson(join(pkg, 'package.json'), {
    name: 'skpwright',
    version: crateVersion(),
    description: 'Read SketchUp .skp files and write them for any release',
    license: 'GPL-3.0-only',
    repository: {
      type: 'git',
      url: 'git+https://github.com/hew3d/skpwright.git',
      directory: 'bindings/wasm',
    },
    keywords: ['sketchup', 'skp', 'cad', '3d', 'wasm'],
    engines: { node: '>=22' },
    files: ['node', 'bundler', 'web', 'types', SCHEMA, 'LICENSE'],
    exports: {
      '.': {
        types: './types/skpwright.d.ts',
        node: { import: './node/index.mjs', require: './node/skpwright.js' },
        default: './bundler/skpwright.js',
      },
      './web': { types: './web/skpwright.d.ts', default: './web/skpwright.js' },
      [`./${SCHEMA}`]: `./${SCHEMA}`,
    },
  });
}

for (const name of chosenTargets(process.argv.slice(2))) build(name);
writePackage();
