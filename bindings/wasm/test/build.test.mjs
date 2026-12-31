// The models of `crates/skpwright/examples/acceptance.rs` that are built
// from nothing, built through the package call for call, written for 2017 and
// for the latest release, and compared byte for byte with the files the
// example writes. Then a sequence of the calls that remove, move and keep.
//
// Run after the build:  node --test bindings/wasm/test/*.test.mjs

import { describe, it, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const sk = createRequire(import.meta.url)('../pkg/node/skpwright.js');
const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const ENV = { unix_time: 0, seed: '0' };
const METRE = 39.37007874015748;
const TAU = 2 * Math.PI;

const PNG = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
  0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
  0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0x21, 0x27, 0x07,
  0x00, 0x02, 0xb6, 0x01, 0x05, 0x0a, 0x5b, 0xa6, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
  0x44, 0xae, 0x42, 0x60, 0x82,
]);
const PNG2 = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
  0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
  0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x90, 0x93, 0x3b, 0x01,
  0x00, 0x01, 0x62, 0x01, 0x05, 0x2f, 0xe6, 0x70, 0x8d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
  0x44, 0xae, 0x42, 0x60, 0x82,
]);

const t = (x) => sk.Transform.translation([x, 0, 0]);

// The six faces of a box, each wound to face outward; the face at -Z first,
// then +Z, -Y, +X, +Y and -X.
function addBox(m, within, at, size) {
  const p = (x, y, z) => [at[0] + size[0] * x, at[1] + size[1] * y, at[2] + size[2] * z];
  const loops = [
    [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
    [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
    [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
    [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
    [p(1, 1, 0), p(0, 1, 0), p(0, 1, 1), p(1, 1, 1)],
    [p(0, 1, 0), p(0, 0, 0), p(0, 0, 1), p(0, 1, 1)],
  ];
  return loops.map((ring) => m.addFace(within, ring, []));
}

function builtBox() {
  const m = new sk.Model();
  addBox(m, 'root', [0, 0, 0], [METRE, METRE, METRE]);
  return m;
}

function builtLouver() {
  const m = new sk.Model();
  const post = m.addDefinition('Post', 'component');
  addBox(m, post, [0, 0, 0], [2, 4, 48]);
  const slat = m.addDefinition('Slat', 'component');
  addBox(m, slat, [0, 0, 0], [30, 3, 0.5]);
  for (const x of [0, 32]) m.addInstance('root', post, t(x));
  for (let i = 0; i < 12; i++) {
    m.addInstance('root', slat, sk.Transform.translation([2, 0.5, 2 + 3.75 * i]));
  }
  return m;
}

const someCamera = () => ({
  eye: [100, 100, 100],
  up: [0, 0, 1],
  perspective: true,
  fov_deg: 35,
  scale_2d: 1,
});

function builtEveryKind() {
  const m = new sk.Model();
  const red = m.addMaterial('Red', sk.Color.new(200, 30, 30, 255));
  m.addTexturedMaterial('Brick', PNG, [10, 10]);
  const folder = m.addLayerFolder('Folder');
  const walls = m.addLayer('Walls');
  m.layer(walls).setFolder(folder);
  const part = m.addDefinition('Part', 'component');
  m.addGuidePoint(part, [1, 1, 1]);
  const placed = m.addInstance('root', part, t(10));
  const instance = m.instance(placed);
  instance.setName('Placed');
  instance.setLayer(walls);
  instance.setMaterial(red);
  const [inner] = m.addGroup('root', 'Boxed', t(20));
  m.addGuidePoint(inner, [2, 2, 2]);
  m.addImage('root', PNG2, [5, 5], t(30));
  m.addGuide('root', [1, 2, 3], [0, 0, 1], {});
  m.addGuidePoint('root', [4, 5, 6]);
  const plane = m.addSectionPlane('root', [0, 0, 1, -20]);
  m.sectionPlane(plane).setName('Cut');
  m.addPolyline('root', [[0, 0, 0], [1, 0, 0], [1, 1, 0]]);
  const font = m.addFont({ family: 'Arial', size_pt: 12 });
  m.addText('root', 'note', { type: 'point', value: [7, 8, 9] }, { font });
  m.addDimension('root', { type: 'point', value: [0, 0, 0] }, { type: 'point', value: [10, 0, 0] }, {});
  const style = m.addStyle('Look', sk.RenderingOptions.sketchupDefault());
  m.setActiveStyle(style);
  const scene = m.addScene('View');
  const view = m.scene(scene);
  view.setCamera(someCamera());
  view.setStyle(style);
  view.setHiddenLayers([walls]);
  view.setHiddenEntities([placed]);
  m.addWatermark({ name: 'Mark', image_bytes: PNG, scale: 1 });
  m.addClassification({ name: 'IFC', data: new Uint8Array([1, 2, 3]) });
  const hatch = m.addHatchPattern({ name: 'Cross' });
  m.material(red).setHatch(hatch);
  const environment = m.addEnvironment({ name: 'Dawn' });
  m.setCurrentEnvironment(environment);
  m.addSnap(part, {});
  m.addProcedure(part, { name: 'proc' });
  return m;
}

function builtTextured() {
  const m = new sk.Model();
  const size = [10, 10];
  const brick = m.addTexturedMaterial('Brick', PNG, size);
  const blue = m.addMaterial('Blue', sk.Color.new(30, 60, 200, 255));
  const top = addBox(m, 'root', [0, 0, 0], [METRE, METRE, METRE])[1];
  const pairs = [
    [[0, 0, METRE], [0.25, 0.25]],
    [[METRE, 0, METRE], [0.25 + METRE / 20, 0.25]],
    [[0, METRE, METRE], [0.25, 0.25 + METRE / 20]],
  ];
  const placed = sk.FaceTexture.identity();
  placed.front = sk.FaceTexture.fit([0, 0, 1], pairs, size);
  assert.ok(placed.front, 'no placement');
  placed.flags = [1, 0];
  const face = m.face(top);
  face.setFrontMaterial(brick);
  face.setBackMaterial(blue);
  face.setTexture(placed);
  return m;
}

// An arc of `segments` edges about `center` in the XY plane, from angle 0 to
// `end`. An `end` of a full turn closes the chain.
function addArc(m, exact, center, radius, end, segments) {
  const point = (i) => {
    const a = (end * i) / segments;
    return exact([center[0] + radius * Math.cos(a), center[1] + radius * Math.sin(a), center[2]]);
  };
  const edges = [];
  for (let i = 0; i < segments; i++) {
    const next = end === TAU && i + 1 === segments ? 0 : i + 1;
    edges.push(m.addEdge('root', point(i), point(next)));
  }
  m.addCurve('root', edges, {
    center,
    normal: [0, 0, 1],
    x_axis: [radius, 0, 0],
    y_axis: [0, radius, 0],
    radius,
    start_rad: 0,
    end_rad: end,
  });
}

function builtArcs() {
  const m = new sk.Model();
  const exact = exactPoints('built-arcs-2017.skp');
  addArc(m, exact, [0, 0, 0], 20, TAU, 24);
  addArc(m, exact, [60, 0, 0], 20, Math.PI / 2, 6);
  return m;
}

// The points of the arcs come from the platform's `cos` and `sin`, which the
// engine's differ from in the last bit. They are taken from the file the
// example wrote, after a check that they are the circle's.
function exactPoints(file) {
  const model = sk.open(new Uint8Array(readFileSync(join(dir, file))));
  const points = model.vertices('root').map((v) => v.point());
  model.free();
  return (p) => {
    const found = points.find((q) => q.every((x, i) => Math.abs(x - p[i]) < 1e-9));
    assert.ok(found, `no vertex at ${p}`);
    return found;
  };
}

const MODELS = {
  'built-box': builtBox,
  'built-louver': builtLouver,
  'built-every-kind': builtEveryKind,
  'built-textured': builtTextured,
  'built-arcs': builtArcs,
};

let dir;
before(() => {
  dir = mkdtempSync(join(tmpdir(), 'skpwright-build-test-'));
  execFileSync(
    'cargo',
    ['run', '--release', '--locked', '-p', 'skpwright', '--example', 'acceptance', '--', dir],
    { cwd: REPO, stdio: ['ignore', 'ignore', 'inherit'] },
  );
});
after(() => {
  if (dir) rmSync(dir, { recursive: true, force: true });
});

// As the example writes: unchecked, under another name, what the check of the
// write refuses.
function write(model, name, suffix, release) {
  const options = { release, env: ENV };
  try {
    return { file: `${name}-${suffix}.skp`, ...model.toBytes(options) };
  } catch {
    return { file: `${name}-${suffix}-UNCHECKED.skp`, ...model.toBytes({ ...options, unchecked: true }) };
  }
}

describe('a model built through the package gives the bytes of the Rust example', () => {
  for (const [name, make] of Object.entries(MODELS)) {
    it(name, () => {
      const model = make();
      for (const [suffix, release] of [['2017', '2017'], ['latest', sk.Release.latest()]]) {
        const { file, bytes } = write(model, name, suffix, release);
        const expected = readFileSync(join(dir, file));
        assert.ok(
          Buffer.from(bytes).equals(expected),
          `${file}: ${bytes.length} bytes, the example's ${expected.length}`,
        );
      }
      model.free();
    });
  }
});

describe('removing, moving and keeping', () => {
  it('each call takes its entity out of the model', () => {
    const m = builtEveryKind();
    const red = m.materials()[0];
    const walls = m.layers().find((l) => l.name() === 'Walls').id();
    const part = m.definitions().find((d) => d.name() === 'Part').id();
    const inner = m.definitions().find((d) => d.kind() === 'group').id();
    const root = 'root';

    // The setters the generated tests leave out: each refuses the value of
    // an entity in some state.
    assert.throws(() => red.setColorAlpha(128), (e) => e.kind === 'invalid_input');
    assert.throws(() => red.setColorized(true), (e) => e.kind === 'invalid_input');
    const brick = m.materials().find((x) => x.name() === 'Brick');
    brick.setColorized(true);
    assert.equal(brick.colorized(), true);
    brick.setColor(sk.Color.new(9, 8, 7, 255));
    brick.setColorAlpha(128);
    assert.equal(brick.color().a, 128);
    const scene = m.scenes()[0];
    scene.setHiddenFolders([m.layerFolders()[0].id()]);

    const faces = addBox(m, root, [0, 0, 0], [10, 10, 10]);
    m.removeFace(faces[0]);
    assert.equal(m.faces(root).length, 5);
    m.retainFaces(root, [faces[1], faces[2]]);
    assert.deepEqual(m.faces(root).map((f) => f.id()), [faces[1], faces[2]]);
    const edges = m.edges(root).map((e) => e.id());
    m.removeEdge(edges.at(-1));
    const kept = m.edges(root).slice(0, 3).map((e) => e.id());
    m.retainEdges(root, kept);
    assert.deepEqual(m.edges(root).map((e) => e.id()), kept);

    const [instance] = m.instances(root);
    m.moveInstance(instance.id(), inner);
    assert.ok(m.instances(inner).some((i) => i.id() === instance.id()));
    const [image] = m.images(root);
    m.moveImage(image.id(), part);
    assert.equal(m.images(part).length, 1);
    m.removeImage(image.id());
    assert.equal(m.images(part).length, 0);
    m.removeInstance(instance.id());
    assert.throws(() => instance.name(), (e) => e.kind === 'no_such_entity');

    const segments = [m.addEdge(root, [0, 0, 0], [5, 0, 0]), m.addEdge(root, [5, 0, 0], [5, 5, 0])];
    const curve = m.addCurve(root, segments);
    m.removeCurve(curve);
    assert.equal(m.curves(root).length, 0);

    const radial = m.addCurve(root, segments, {
      center: [0, 0, 0],
      normal: [0, 0, 1],
      x_axis: [5, 0, 0],
      y_axis: [0, 5, 0],
      radius: 5,
      start_rad: 0,
      end_rad: Math.PI / 2,
    });
    assert.ok(radial);

    const each = [
      ['removeText', () => m.texts(root)],
      ['removeDimension', () => m.dimensions(root)],
      ['removeGuide', () => m.guides(root)],
      ['removeGuidePoint', () => m.guidePoints(root)],
      ['removeSectionPlane', () => m.sectionPlanes(root)],
      ['removePolyline', () => m.polylines(root)],
      ['removeScene', () => m.scenes()],
      ['removeStyle', () => m.styles()],
      ['removeFont', () => m.fonts()],
      ['removeWatermark', () => m.watermarks()],
      ['removeClassification', () => m.classifications()],
      ['removeHatchPattern', () => m.hatchPatterns()],
      ['removeEnvironment', () => m.environments()],
      ['removeSnap', () => m.snaps()],
      ['removeProcedure', () => m.procedures()],
      ['removeLayerFolder', () => m.layerFolders()],
      ['removeMaterial', () => m.materials()],
    ];
    for (const [remove, list] of each) {
      const [first] = list();
      assert.ok(first, `${remove}: nothing to remove`);
      const id = first.id();
      m[remove](id);
      assert.ok(!list().some((x) => x.id() === id), remove);
    }
    const [radialDimension] = m.radialDimensions(root);
    assert.equal(radialDimension, undefined);
    const arc = m.edges(root).find((e) => e.curve() !== undefined);
    const added = m.addRadialDimension(root, arc.id(), {});
    m.removeRadialDimension(added);
    assert.equal(m.radialDimensions(root).length, 0);

    m.removeLayer(walls);
    assert.ok(!m.layers().some((l) => l.id() === walls));
    m.removeDefinition(part);
    assert.ok(!m.definitions().some((d) => d.id() === part));

    const before = m.materials().length;
    m.addMaterial('Unused', sk.Color.new(1, 2, 3, 255));
    assert.ok(m.removeUnusedMaterials().length >= 1);
    assert.ok(m.materials().length <= before);
    m.addLayer('Unused');
    assert.ok(m.removeUnusedLayers().length >= 1);
    m.addGroup(root, 'Lost', t(0));
    m.removeInstance(m.instances(root).at(-1).id());
    assert.ok(Array.isArray(m.removeUnplacedGroups()));
    assert.ok(m.toBytes({ env: ENV, unchecked: true }).bytes.length > 0);
    m.free();
  });
});
