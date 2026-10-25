# corpus/model — SketchUp's own exports of the 2017 corpus

Ground truth for the files in [`../2017/`](../2017/), keyed by the 2017 file
name. Each file describes the model, not a format, so the same ground truth
serves every release's twin (`../3/` through `../8/`, `../2013/` through `../2016/`,
`../2026/`).

| extension | source |
|---|---|
| `.dae` | SketchUp 2017 COLLADA export of the same-named `../2017/` file. Carries coordinates, connectivity, material colors, and UVs. |
| `.json` | SketchUp's content dump of the same-named `../2017/` file, made through SketchUp's Ruby console. Top-level fields: `source`, `errors`, `model`, `layers`, `materials`, `definitions`, `entities`, `pages`. Lengths are in inches. A definition with more than 300 entities is elided to `{name, guid, group, entity_count, bounds, elided: true}`, and so is the top-level `entities` list of `pid-stress.json` (48,654 entities of one repeated box). `errors` lists problems met while dumping (empty in every file). `model.path` holds the source file name only. A construction line has `start` and `end` null (it is infinite; `direction` holds its axis). `materials[].texture.filename` is the path SketchUp stored with the texture. |

The exporter's texture folders are not kept (see [`../README.md`](../README.md)).
