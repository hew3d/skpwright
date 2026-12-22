#!/usr/bin/env node
// A static server for the built site that applies dist/_headers, so that a
// local run and the tests are under the same response headers as the deployed
// site. It follows the host for what the tests depend on: a directory is
// served by its index.html, a directory path without the final slash
// redirects to the one with it, a missing path gets 404.html with status 404,
// and _headers itself is not served.
//
//   node scripts/serve.mjs [--port 4321] [--root dist]

import { readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';


const TYPES = {
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm',
  '.woff2': 'font/woff2',
};

function fail(message) {
  console.error(`[serve] ${message}`);
  process.exit(1);
}

// The part of the _headers format this site uses: a path pattern, which may
// hold `*`, followed by indented `Name: value` lines. Anything else is an
// error, so a rule the server would ignore cannot pass the tests.
function parseHeaders(text) {
  const rules = [];
  for (const [index, line] of text.split(/\r?\n/).entries()) {
    const trimmed = line.trim();
    if (trimmed === '' || trimmed.startsWith('#')) continue;
    if (!/^\s/.test(line)) {
      if (!trimmed.startsWith('/') || trimmed.includes(':')) {
        fail(`_headers line ${index + 1}: unsupported path pattern`);
      }
      const source = trimmed
        .split('*')
        .map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&'))
        .join('.*');
      rules.push({ pattern: new RegExp(`^${source}$`), headers: [] });
      continue;
    }
    const found = /^([A-Za-z0-9-]+):\s*(.+)$/.exec(trimmed);
    if (!found || rules.length === 0) {
      fail(`_headers line ${index + 1}: unsupported header line`);
    }
    rules.at(-1).headers.push([found[1], found[2]]);
  }
  return rules;
}

const stat = (path) => statSync(path, { throwIfNoEntry: false });

function resolveRequest(pathname) {
  const path = resolve(join(root, pathname));
  if (path !== root && !path.startsWith(root + sep)) return { status: 404 };
  if (pathname === '/_headers') return { status: 404 };
  const info = stat(path);
  if (info?.isFile() && !pathname.endsWith('/')) return { status: 200, file: path };
  if (info?.isDirectory() && stat(join(path, 'index.html'))?.isFile()) {
    if (!pathname.endsWith('/')) return { status: 307, location: `${pathname}/` };
    return { status: 200, file: join(path, 'index.html') };
  }
  return { status: 404 };
}

const options = new Map();
const args = process.argv.slice(2);
for (let i = 0; i < args.length; i += 2) {
  if (!['--port', '--root'].includes(args[i]) || args[i + 1] === undefined) {
    fail('usage: serve.mjs [--port <port>] [--root <directory of the build>]');
  }
  options.set(args[i], args[i + 1]);
}
const port = Number(options.get('--port') ?? 4321);
// The directory is named from the site's folder; it is `dist` unless a test
// build of the Hew integration (scripts/build-hew-test.mjs) is served.
const root = resolve(fileURLToPath(new URL('..', import.meta.url)), options.get('--root') ?? 'dist');

if (!stat(join(root, 'index.html'))) fail('dist/ holds no site; run `pnpm build` first');
const rules = parseHeaders(readFileSync(join(root, '_headers'), 'utf8'));

createServer((request, response) => {
  let pathname;
  try {
    pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
  } catch {
    response.writeHead(400).end();
    return;
  }
  for (const rule of rules) {
    if (!rule.pattern.test(pathname)) continue;
    for (const [name, value] of rule.headers) response.appendHeader(name, value);
  }
  const found = resolveRequest(pathname);
  if (found.location) {
    response.writeHead(found.status, { Location: found.location }).end();
    return;
  }
  const file = found.file ?? join(root, '404.html');
  const body = readFileSync(file);
  response.writeHead(found.status, {
    'Content-Type': TYPES[extname(file)] ?? 'application/octet-stream',
    'Content-Length': body.length,
  });
  response.end(request.method === 'HEAD' ? undefined : body);
}).listen(port, '127.0.0.1', () => {
  console.log(`[serve] http://127.0.0.1:${port}/`);
});
