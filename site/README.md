# Skpwright site

The site and its in-browser converter. `pnpm build` builds the converter's
wasm and the site into `dist/`; `pnpm exec playwright test` runs the tests
against the built site, under the response headers of `public/_headers`.

## The Hew viewer and "Open in Hew"

The page can show the opened file in Hew's embedded viewer and hand the file
to app.hew3d.com. Both are built in and switched off, so the site works
without Hew's bundle. Both flags are in `src/config.ts` and are read at build
time from the environment:

| Flag | Environment variable | Effect |
|---|---|---|
| `hewViewer.live` | `SKPWRIGHT_HEW_PREVIEW=1` | the 3D view replaces the thumbnail |
| `hewViewer.autoLoadLimit` | `SKPWRIGHT_HEW_AUTO_LIMIT` (bytes) | from this size the page keeps the thumbnail and shows "Show in 3D" |
| `hewHandoff.live` | `SKPWRIGHT_HEW_HANDOFF=1` | the "Open in Hew" buttons and the privacy paragraph |

To turn them on:

1. Take the viewer bundle of Hew 1.6.0 or later and copy all nine files of
   it, kept together, into `public/hew-viewer/`: `hew-viewer.js`,
   `hew-viewer.wasm`, `hew-viewer-skp.js`, `hew-viewer-skp.wasm` and the
   license and readme files. The page loads `/hew-viewer/hew-viewer.js` only
   after a file is chosen; the viewer fetches the `skp` pair only for a
   SketchUp file.
2. Build with the flags: `SKPWRIGHT_HEW_PREVIEW=1 SKPWRIGHT_HEW_HANDOFF=1
   pnpm build`. To make that the default, change the two `live` values in
   `src/config.ts`.
3. Rerun the checks below, and open the page in a browser with the real
   bundle: the policy (`public/_headers`) is meant to need no change, but
   only the real bundle can show it. Watch the console for a
   `Content-Security-Policy` message while a file is chosen and the view
   loads. Hew accepts a handoff only from `https://skpwright.com`, so the
   button cannot be tried against the real app from any other address.

The code is in `src/converter/viewer.ts` (the 3D view; its units and view
are set in one function, `viewerSettings`), `handoff.ts` (the protocol with
Hew) and `hew.ts` (the buttons).

### Checks

`pnpm build`, `pnpm exec astro check` and the whole Playwright run. The run
also builds `dist-hew/` with both flags on and a stub `<hew-viewer>`
(`tests/fixtures/hew-viewer/`) in place of the bundle, serves it, and runs
`tests/hew/` against it in three browsers. The stub is not part of `dist/`.
`tests/hew-off.spec.ts` checks the default build. The stub follows Hew's
documented API (`load`, `state`, the `hew-viewer-state` event); when Hew
changes that API, change the stub and these tests with the page.
