import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import * as THREE from 'three';
import { buildModel, catalog, captionNote, stoneDisclosure } from '../renderer/build.js';
import { checkConstruction, minDistance, TOUCH } from '../renderer/check.js';
import { smoothOutline } from '../renderer/geometry.js';
import { fitDistance, frameOf, framesWhole, pictureSize, viewFor } from '../renderer/layouts.js';
import { createMaterials, luminance, meleeSpec, tracedJade, tracedMaterial, GEMS, JADES, METALS } from '../renderer/materials.js';
import { barBlend, vertexRimColours } from '../renderer/parts.js';
import { addLightTent, buildScene, cameraPose } from '../renderer/scenes.js';
import { healSpecks } from '../renderer/specks.js';
import { WRIST_EXPONENT, cordStrand } from '../renderer/threads.js';

const dir = new URL('../examples/', import.meta.url);

function meshCount(root) {
  let n = 0;
  root.traverse((o) => { if (o.isMesh) n++; });
  return n;
}

for (const file of readdirSync(dir).filter((f) => f.endsWith('.json'))) {
  test(`example ${file} builds without errors`, () => {
    const concept = JSON.parse(readFileSync(new URL(file, dir), 'utf8'));
    const built = buildModel(concept.model);
    assert.deepEqual(built.errors, []);
    assert.deepEqual(built.construction, [], 'every part touches the piece');
    assert.ok(meshCount(built.root) > 0);
    const box = new THREE.Box3().setFromObject(built.root);
    for (const v of [box.min, box.max]) assert.ok([v.x, v.y, v.z].every(Number.isFinite));
  });
}

test('every catalogue part type has a builder or a layout finding', () => {
  for (const type of Object.keys(catalog.parts)) {
    const model = { layout: 'pendant', parts: [{ id: 's', type: 'cabochon' }, { type, around: 's' }] };
    const built = buildModel(model);
    assert.ok(!built.errors.some((e) => e.includes('unknown part type')), `${type}: ${built.errors}`);
  }
});

test('unknown part type and bad numbers are reported, not skipped silently', () => {
  const built = buildModel({ layout: 'pendant', parts: [{ type: 'dragon' }, { id: 's', type: 'cabochon', height: -2 }] });
  assert.ok(built.errors.some((e) => e.includes('dragon') && e.includes('unknown part type')));
  assert.ok(built.errors.some((e) => e.includes('height')));
});

test('a part around a missing stone is reported', () => {
  const built = buildModel({ layout: 'pendant', parts: [{ type: 'bezel', around: 'nope' }] });
  assert.ok(built.errors.some((e) => e.includes('around')));
});

test('a photo stone takes its size from the source facts', () => {
  const sources = { S1: { aspect: 0.75, length_mm: 20, width_mm: 15, outline: null } };
  const built = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'cabochon', material: { photo: 'S1' } }] }, { photos: { S1: null }, sources });
  assert.deepEqual(built.errors, []);
  const s = built.stones.get('s');
  assert.equal(s.length, 20);
  assert.equal(s.width, 15);
});

test('a photo that is not a source of the project is an error', () => {
  const built = buildModel({ layout: 'pendant', parts: [{ type: 'cabochon', material: { photo: 'S9' } }] });
  assert.ok(built.errors.some((e) => e.includes('S9')));
});

test('captions name only the stones a concept uses', () => {
  const preset = { layout: 'pendant', parts: [{ id: 's', type: 'donut', material: 'jade-icy' }, { type: 'bezel' }] };
  assert.deepEqual(stoneDisclosure(preset), { photos: [], presets: ['jade-icy'] });
  assert.equal(captionNote(preset), 'simulated stone (jade-icy) · conceptual visualisation');
  const photo = { layout: 'pendant', parts: [{ id: 's', type: 'cabochon', material: { photo: 'S6' } }, { type: 'accent', gem: 'diamond' }] };
  assert.deepEqual(stoneDisclosure(photo), { photos: ['S6'], presets: [] });
  assert.match(captionNote(photo), /^stone from photo S6 · /);
  assert.doesNotMatch(captionNote(photo), /S1|simulated/);
});

/** The setting group of a built model (stones and ornaments, without findings). */
function setting(built) {
  return built.root.children[0].children[0].children[0];
}

test('an ornament at 12 o\'clock is centred on the stone axis', () => {
  for (const type of ['cloud', 'scroll', 'leaf']) {
    const built = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'donut', outer: 18, inner: 8 }, { type, around: 's', angle: 0, ...(type === 'leaf' ? { length: 6 } : { size: 6 }) }] });
    assert.deepEqual(built.errors, []);
    const orn = setting(built).children[1];
    const box = new THREE.Box3().setFromObject(orn);
    assert.ok(Math.abs((box.min.x + box.max.x) / 2) < 0.1, `${type} centred at x=${(box.min.x + box.max.x) / 2}`);
  }
});

test('floating granules are reported with their gap', () => {
  // Spec scenario: granules 1.2 mm outside the outline, 0.9 mm across, leave a 0.75 mm gap.
  const built = buildModel({ layout: 'ring', parts: [
    { id: 's', type: 'cabochon', length: 14, width: 10 },
    { type: 'granules', around: 's', offset: 1.2, size: 0.9 },
  ] });
  assert.deepEqual(built.errors, []);
  const p = built.construction.find((e) => e.startsWith('part 2 (granules'));
  assert.ok(p, built.construction.join('; '));
  const mm = Number(p.match(/([0-9.]+) mm/)[1]);
  assert.ok(Math.abs(mm - 0.75) < 0.011, `gap ${mm}, exactly 1.2 - 0.9 / 2`);
});

test('the bail hangs from a cloud at 12 o\'clock and the piece is joined', () => {
  const built = buildModel({ layout: 'necklace', parts: [
    { id: 's', type: 'donut', outer: 18, inner: 8, thickness: 5 },
    { type: 'cloud', around: 's', angle: 0, offset: -1, size: 6 },
  ] });
  assert.deepEqual(built.errors, []);
  assert.deepEqual(built.construction, []);
});

test('threads need a stone with a hole', () => {
  for (const type of ['chain-through', 'cord-loop']) {
    const built = buildModel({ layout: 'necklace', parts: [{ id: 'c', type: 'cabochon' }, { type }] });
    assert.ok(built.errors.some((e) => e.includes(`${type} needs a stone with a hole`)), built.errors.join('; '));
  }
  const br = buildModel({ layout: 'bracelet', parts: [{ id: 'c', type: 'cabochon' }, { type: 'bracelet-thread' }, { type: 'chain-band' }] });
  assert.ok(br.errors.some((e) => e.includes('needs a stone with a hole')));
});

test('a chain through a donut passes through its hole and the donut hangs on it', () => {
  const built = buildModel({ layout: 'necklace', parts: [{ id: 's', type: 'donut', outer: 25, inner: 7, thickness: 5 }, { type: 'chain-through', link: 1.2 }] });
  assert.deepEqual(built.errors, []);
  assert.deepEqual(built.construction, []);
  let inHole = 0;
  let bails = 0;
  built.root.traverse((o) => {
    if (o.geometry?.type === 'TorusGeometry') {
      const p = o.getWorldPosition(new THREE.Vector3());
      if (Math.hypot(p.x, p.y) < 3.5 && p.z > 0 && p.z < 5) inHole++;
    }
    if (o.userData.partLabel?.includes('bail')) bails++;
  });
  assert.ok(inHole >= 1, 'at least one link inside the hole');
  assert.equal(bails, 0, 'no bail with a chain through the stone');
});

test('a bracelet thread has a spacer bead touching the rim on each side', () => {
  const built = buildModel({ layout: 'bracelet', metal: 'gold-18k-yellow', parts: [
    { id: 's', type: 'donut', outer: 14, inner: 4, thickness: 4.5 },
    { type: 'bracelet-thread', material: 'cord-red', bead: { size: 4 } },
    { type: 'braided-band', color: 'red' },
  ] });
  assert.deepEqual(built.errors, []);
  assert.deepEqual(built.construction, []);
  const beads = [];
  built.root.traverse((o) => { if (o.geometry?.type === 'SphereGeometry') beads.push(o.getWorldPosition(new THREE.Vector3())); });
  assert.equal(beads.length, 2);
  const stone = built.stones.get('s').object.getWorldPosition(new THREE.Vector3());
  for (const b of beads) assert.ok(Math.abs(b.distanceTo(stone) - (7 + 2)) < 0.5, `bead at ${b.distanceTo(stone)} mm from the centre`);
  assert.ok(built.wrist.a > built.wrist.b, 'the wrist is wider than it is deep');
});

test('a photo donut takes its edge colours from the photo rim at the same angle', () => {
  const sources = { S1: { aspect: 1, length_mm: 20, width_mm: 20, hole_ratio: 0.3, colour: '#3a8f5a', uv_box: [0, 0, 1, 1] } };
  const built = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'donut', thickness: 4, material: { photo: 'S1' } }] }, { photos: { S1: null }, sources });
  assert.deepEqual(built.errors, []);
  const [face, edge] = built.stones.get('s').object.children;
  assert.ok(face.geometry.attributes.position.count > 0 && edge.geometry.attributes.position.count > 0);
  const pos = edge.geometry.attributes.position, uv = edge.geometry.attributes.uv;
  let checked = 0;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i), rho = Math.hypot(x, y);
    if (rho < 9.7) continue; // outer edge only (R = 10)
    const a = Math.atan2(y, x);
    const u = (0.94 * 10 * Math.cos(a) + 10) / 20, v = (0.94 * 10 * Math.sin(a) + 10) / 20;
    assert.ok(Math.abs(uv.getX(i) - u) < 1e-4 && Math.abs(uv.getY(i) - v) < 1e-4, `uv at angle ${a}`);
    checked++;
  }
  assert.ok(checked > 100);
  // The face keeps the plain planar mapping of the photo.
  const fp = face.geometry.attributes.position, fu = face.geometry.attributes.uv;
  for (let i = 0; i < fp.count; i += 37) assert.ok(Math.abs(fu.getX(i) - (fp.getX(i) + 10) / 20) < 1e-4);
});

test('a chain through a hole is one chain with evenly spaced links in the hole', () => {
  const built = buildModel({ layout: 'necklace', parts: [{ id: 's', type: 'donut', outer: 25, inner: 7, thickness: 5 }, { type: 'chain-through', link: 1.2 }] });
  const inHole = [];
  built.root.traverse((o) => {
    if (o.geometry?.type !== 'TorusGeometry') return;
    const p = o.getWorldPosition(new THREE.Vector3());
    if (Math.hypot(p.x, p.y) < 3.5 && p.z > -0.5 && p.z < 5.5) inHole.push(p);
  });
  assert.ok(inHole.length >= 2, `links in the hole: ${inHole.length}`);
  for (let i = 0; i < inHole.length; i++) for (let j = i + 1; j < inHole.length; j++) {
    assert.ok(inHole[i].distanceTo(inHole[j]) >= 0.6, `links ${i} and ${j} are ${inHole[i].distanceTo(inHole[j]).toFixed(2)} mm apart`);
  }
});

/** A traced oval outline with the pixel steps of a cut-out `px` pixels across. */
function tracedOval(px = 120) {
  return Array.from({ length: 180 }, (_, i) => {
    const a = (i / 180) * Math.PI * 2;
    return [Math.cos(a), Math.sin(a)].map((v) => Math.round(v * px * 0.5) / px);
  });
}

const PHOTO = { S1: { aspect: 0.8, length_mm: 20, width_mm: 16, colour: '#3a8f5a', uv_box: [0.1, 0.05, 0.9, 0.95], outline: tracedOval() } };
const photoModel = (layout, stone, ...parts) => buildModel(
  { layout, parts: [{ id: 's', material: { photo: 'S1' }, ...stone }, ...parts] }, { photos: { S1: null }, sources: PHOTO });

test('the pixel steps of a traced outline are smoothed without changing its size', () => {
  const raw = tracedOval(), out = smoothOutline(raw);
  const worst = (pts) => Math.max(...pts.map(([x, y]) => Math.abs(Math.hypot(x, y) - 0.5)));
  const kink = (pts) => Math.max(...pts.map(([x, y], i) => {
    const a = pts[(i + 179) % 180], b = pts[(i + 1) % 180];
    return Math.abs(Math.hypot(...a) + Math.hypot(...b) - 2 * Math.hypot(x, y));
  }));
  assert.ok(worst(out) < 0.005, `off by ${worst(out)}`);
  assert.ok(kink(out) < kink(raw) / 4, `kink ${kink(raw)} -> ${kink(out)}`);
});

for (const stone of [{ type: 'cabochon' }, { type: 'plaque', thickness: 5 }]) {
  test(`a photo ${stone.type} shows the photo on its face only; its side samples the rim at the same angle`, () => {
    const built = photoModel('pendant', stone);
    assert.deepEqual(built.errors, []);
    assert.deepEqual(built.construction, []);
    const [face, side, fade] = built.stones.get('s').object.children;
    const planar = (x, y) => [0.1 + 0.8 * ((x + 8) / 16), 0.05 + 0.9 * ((y + 10) / 20)];
    const { position: fp, uv: fu, normal: fn } = face.geometry.attributes;
    assert.ok(face.material.isMeshBasicMaterial && !face.material.transparent && face.material.toneMapped === false);
    for (let i = 0; i < fp.count; i++) {
      const [u, v] = planar(fp.getX(i), fp.getY(i));
      assert.ok(Math.abs(fu.getX(i) - u) < 1e-5 && Math.abs(fu.getY(i) - v) < 1e-5, 'planar mapping');
      assert.ok(fn.getZ(i) > 0.4, 'the face turns towards the viewer');
    }
    const { position: sp, uv: su } = side.geometry.attributes;
    let checked = 0;
    for (let i = 0; i < sp.count; i++) {
      const x = sp.getX(i), y = sp.getY(i);
      const e = Math.hypot(x / 8, y / 10);
      if (e < 0.97) continue;
      const [u, v] = planar((x / e) * 0.92, (y / e) * 0.92);
      assert.ok(Math.hypot(su.getX(i) - u, su.getY(i) - v) < 0.02, `side uv at ${x}, ${y}`);
      checked++;
    }
    assert.ok(checked > 100);
    assert.ok(side.material.isMeshPhysicalMaterial, 'the side is lit');
    // The back is part of the side, and the photo fades from 1 to 0 outside the face.
    assert.ok(new THREE.Box3().setFromBufferAttribute(sp).min.z < new THREE.Box3().setFromBufferAttribute(fp).min.z - 1);
    const alpha = Array.from({ length: fade.geometry.attributes.color.count }, (_, i) => fade.geometry.attributes.color.getW(i));
    assert.equal(Math.max(...alpha), 1);
    assert.equal(Math.min(...alpha), 0);
  });
}

test('a preset cabochon and a photo stone with a hole keep one mesh', () => {
  const preset = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'cabochon' }] });
  assert.ok(preset.stones.get('s').object.isMesh);
  const holed = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'plaque', material: { photo: 'S1' } }] }, { photos: { S1: null }, sources: { S1: { ...PHOTO.S1, hole_ratio: 0.3 } } });
  assert.ok(holed.stones.get('s').object.isMesh);
});

test('a bezel closes onto a photo stone all round, below its face', () => {
  for (const stone of [{ type: 'cabochon' }, { type: 'plaque', thickness: 5 }, { type: 'cabochon', height: 12 }]) {
    const built = photoModel('pendant', stone, { type: 'bezel' });
    assert.deepEqual([...built.errors, ...built.construction], []);
    const s = built.stones.get('s');
    const wall = setting(built).children[1].children[0].geometry.attributes.position;
    // At the lip's height, for every direction: the wall's nearest point to the stone's surface there.
    const gaps = s.surface(s.rimZ).map(() => Infinity);
    for (let i = 0; i < wall.count; i++) {
      const z = wall.getZ(i);
      assert.ok(z <= s.rimZ + 1e-3, 'the lip stays below the face');
      if (z < s.girdle) continue;
      const k = i % gaps.length;
      gaps[k] = Math.min(gaps[k], Math.hypot(wall.getX(i) - s.surface(z)[k].x, wall.getY(i) - s.surface(z)[k].y));
    }
    assert.ok(Math.max(...gaps) <= 0.1, `gap ${Math.max(...gaps)}`);
  }
});

test('prongs touch a photo stone and the ring is joined', () => {
  for (const stone of [{ type: 'cabochon', length: 12 }, { type: 'plaque', length: 14, thickness: 4 }]) {
    const built = photoModel('ring', stone, { type: 'prongs' });
    assert.deepEqual([...built.errors, ...built.construction], []);
    const s = built.stones.get('s');
    const prongs = setting(built).children[1].children.slice(0, 8);
    for (let i = 0; i < 8; i += 2) assert.ok(minDistance(prongs[i], s.object) < 0.25, `prong ${i / 2} at ${minDistance(prongs[i], s.object)} mm`);
  }
});

/** The red braided bracelet example, or a variation of it, built without findings. */
function bracelet(stone = {}, band = {}) {
  const built = buildModel({ layout: 'bracelet', metal: 'gold-18k-yellow', parts: [
    { id: 's', type: 'donut', outer: 14, inner: 4, thickness: 3.5, ...stone },
    { type: 'bracelet-thread', material: 'cord-red', thickness: 1, bead: { size: 3.5 } },
    { type: 'braided-band', color: 'red', width: 3.8, thickness: 2, ...band },
  ] });
  assert.deepEqual(built.errors, []);
  assert.deepEqual(built.construction, []);
  return built;
}

/** The object a part of the spec was built into. */
function partOf(built, type) {
  let found = null;
  built.root.traverse((o) => { if (o.userData.partLabel?.includes(`(${type})`)) found = o; });
  assert.ok(found, type);
  return found;
}

function vertices(object, filter = () => true) {
  const out = [];
  object.updateWorldMatrix(true, true);
  object.traverse((o) => {
    if (!o.isMesh || !filter(o)) return;
    const pos = o.geometry.attributes.position;
    for (let i = 0; i < pos.count; i++) out.push(new THREE.Vector3().fromBufferAttribute(pos, i).applyMatrix4(o.matrixWorld));
  });
  return out;
}

const beadsOf = (built) => {
  const out = [];
  built.root.traverse((o) => { if (o.geometry?.type === 'SphereGeometry') out.push(o.getWorldPosition(new THREE.Vector3())); });
  return out;
};

test('a braided band lies on the wrist and never enters it', () => {
  // Also a band much thicker than the stone, which has to lift the stone.
  for (const built of [bracelet(), bracelet({ thickness: 2 }, { thickness: 5, width: 8 })]) {
    const { a, b } = built.wrist;
    let under = Infinity;
    for (const v of vertices(partOf(built, 'braided-band'))) {
      const level = Math.abs(v.y / b) ** WRIST_EXPONENT + Math.abs(v.z / a) ** WRIST_EXPONENT;
      assert.ok(level > 1, `band vertex ${v.toArray().map((x) => x.toFixed(2))} is inside the wrist`);
      if (v.y < 0 && Math.abs(v.z) < 2) under = Math.min(under, -v.y - b);
    }
    assert.ok(under > 0 && under <= 0.6, `gap under the wrist ${under}`);
  }
});

test('a braided band has the same knots on both halves', () => {
  const band = partOf(bracelet(), 'braided-band');
  // Centre line of the front cord: the middle of each ring of its tube (the last vertex closes it).
  const pos = band.children[0].geometry.attributes.position;
  const ring = 9;
  const line = [];
  for (let i = 0; i < pos.count; i += ring) {
    const c = new THREE.Vector3();
    for (let j = 0; j < ring - 1; j++) c.add(new THREE.Vector3().fromBufferAttribute(pos, i + j));
    line.push(c.divideScalar(ring - 1));
  }
  const turns = line.filter((p, i) => i > 0 && i < line.length - 1 && Math.abs(p.x) > Math.abs(line[i - 1].x) && Math.abs(p.x) >= Math.abs(line[i + 1].x)).slice(3, -3);
  assert.ok(turns.length > 80, `${turns.length} half knots`);
  turns.forEach((p, i) => { if (i) assert.ok(p.x * turns[i - 1].x < 0, 'the cord crosses the band at every half knot'); });
  const gaps = turns.slice(2).map((p, i) => p.distanceTo(turns[i]));
  const mean = (l) => l.reduce((x, y) => x + y, 0) / l.length;
  const left = gaps.slice(0, gaps.length >> 1), right = gaps.slice(gaps.length >> 1);
  assert.ok(Math.abs(mean(left) / mean(right) - 1) < 0.03, `${mean(left)} and ${mean(right)} mm`);
  const reach = (l) => mean(l.map((p) => Math.abs(p.x)));
  assert.ok(Math.abs(reach(turns.slice(0, 30)) / reach(turns.slice(-30)) - 1) < 0.03);
});

test('threads end inside the beads and the band starts inside them', () => {
  const built = bracelet();
  const R = 1.75;
  const beads = beadsOf(built);
  const nearest = (v) => beads.reduce((m, c) => (v.distanceTo(c) < v.distanceTo(m) ? c : m));
  for (const v of vertices(partOf(built, 'bracelet-thread'), (o) => o.geometry.type !== 'SphereGeometry')) {
    const c = nearest(v);
    if (Math.abs(v.z) > Math.abs(c.z)) assert.ok(v.distanceTo(c) < R, 'a thread sticks out of the bead');
  }
  let hidden = 0;
  for (const v of vertices(partOf(built, 'braided-band'))) {
    const c = nearest(v);
    if (v.y < c.y - 3 || Math.abs(v.z) > Math.abs(c.z) + 0.75 * R) continue;
    assert.ok(v.distanceTo(c) < R, `the band shows beside the bead at ${v.distanceTo(c).toFixed(2)} mm`);
    hidden++;
  }
  assert.ok(hidden > 0, 'the band reaches into the bead');
});

test('a chain bends round the hole with even, interlocking links and stays out of the stone', () => {
  const outer = 25, inner = 7, T = 5, link = 1.2;
  const built = buildModel({ layout: 'necklace', parts: [{ id: 's', type: 'donut', outer, inner, thickness: T }, { type: 'chain-through', link }] });
  assert.deepEqual(built.construction, []);
  const c = [];
  built.root.traverse((o) => { if (o.geometry?.type === 'TorusGeometry') c.push(o.getWorldPosition(new THREE.Vector3())); });
  const gaps = c.slice(1).map((p, i) => p.distanceTo(c[i]));
  assert.ok(Math.max(...gaps) / Math.min(...gaps) < 1.15, `links ${Math.min(...gaps)} to ${Math.max(...gaps)} mm apart`);
  assert.ok(Math.max(...gaps) < link * 0.88, 'neighbours reach into each other');
  const round = T * 0.45;
  for (const p of c) {
    // Depth inside the stone's rounded section.
    const rho = Math.hypot(p.x, p.y);
    const qx = Math.abs(rho - (outer + inner) / 4) - ((outer - inner) / 4 - round), qz = Math.abs(p.z - T / 2) - (T / 2 - round);
    const d = Math.hypot(Math.max(qx, 0), Math.max(qz, 0)) + Math.min(Math.max(qx, qz), 0) - round;
    assert.ok(d > 0, `a link centre is ${(-d).toFixed(2)} mm inside the stone`);
  }
});

test('cords and chains hang: they part at once and grow steeper', () => {
  const steeper = (pts, what) => {
    const angle = pts.slice(1).map((p, i) => Math.atan2(Math.abs(p.x - pts[i].x), p.y - pts[i].y));
    assert.ok(angle[0] > 0.5, `${what} parts at ${angle[0]} rad`);
    angle.slice(1).forEach((v, i) => assert.ok(v <= angle[i] + 1e-6, `${what} opens again at point ${i}`));
    assert.ok(angle.at(-1) < angle[0] * 0.6, `${what} ends at ${angle.at(-1)} rad`);
  };
  steeper(cordStrand(new THREE.Vector3(1, 15, 2), 1, 12.5), 'cord');
  const built = buildModel({ layout: 'necklace', parts: [{ id: 's', type: 'cabochon' }] });
  const links = partOfLayout(built, 'chain').children[1].children.map((o) => o.position);
  steeper(links.filter((_, i) => i % 4 === 0), 'chain');
  // The plain cord part, hung from a bail, falls the same way.
  const corded = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'cabochon' }, { type: 'cord', knots: 0 }] });
  const pts = partOf(corded, 'cord').children[1].geometry.parameters.path.getPoints(40);
  steeper(pts.filter((_, i) => i % 4 === 0), 'cord on a bail');
});

/** A finding the layout added by itself. */
function partOfLayout(built, type) {
  let found = null;
  built.root.traverse((o) => { if (o.userData.partLabel?.startsWith(`${type} (added`)) found = o; });
  return found;
}

test('the wrist scene shows no end of the arm', () => {
  const built = bracelet({ outer: 18, inner: 5, thickness: 4 });
  const box = frameOf(built.root);
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const setup = buildScene('wrist', { box, sphere, layout: 'bracelet', stoneBox: box, wrist: built.wrist });
  const pose = cameraPose(setup, sphere);
  const camera = new THREE.PerspectiveCamera(pose.fov, 1, 0.1, 20000);
  camera.up.copy(setup.up);
  camera.position.copy(pose.position);
  camera.lookAt(sphere.center);
  camera.updateMatrixWorld(true);
  const arm = setup.group.getObjectByName('arm');
  const pts = vertices(arm);
  const ends = [Math.min(...pts.map((p) => p.x)), Math.max(...pts.map((p) => p.x))];
  for (const x of ends) {
    for (const p of pts.filter((q) => Math.abs(q.x - x) < 1e-3)) {
      const n = p.clone().project(camera);
      assert.ok(Math.abs(n.x) > 1 || Math.abs(n.y) > 1, `the arm's end at x = ${x} is in the picture`);
    }
  }
});

test('a capture covers the whole window, not the shorter headless viewport', () => {
  const headless = { innerWidth: 700, innerHeight: 613, outerWidth: 700, outerHeight: 700 };
  assert.deepEqual(pictureSize(headless, false), [700, 700]);
  assert.deepEqual(pictureSize(headless, true), [700, 613]);
  assert.deepEqual(pictureSize({ innerWidth: 700, innerHeight: 700, outerWidth: 0, outerHeight: 0 }, false), [700, 700]);
});

test('the light tent lifts every direction, most from above, in float and half-float maps', () => {
  const half = THREE.DataUtils.toHalfFloat, full = THREE.DataUtils.fromHalfFloat;
  for (const [data, read] of [[new Float32Array(2 * 8 * 4).fill(0.1), (v) => v], [new Uint16Array(2 * 8 * 4).fill(half(0.1)), full]]) {
    const hdr = { image: { data, width: 2, height: 8 }, flipY: true };
    addLightTent(hdr, 1);
    const zenith = read(data[0]), nadir = read(data[7 * 2 * 4]);
    assert.ok(zenith > 1.05 && zenith < 1.15 && nadir > 0.3 && nadir < zenith, `${zenith} above, ${nadir} below`);
    assert.ok(Math.abs(read(data[3]) - 0.1) < 1e-3, 'alpha is not light');
  }
});

test('no scene surface cuts through a bracelet', () => {
  const built = bracelet();
  const box = frameOf(built.root);
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const bottom = new THREE.Box3().setFromObject(built.root).min.y;
  const band = vertices(partOf(built, 'braided-band'));
  for (const name of ['studio', 'suede']) {
    const { group } = buildScene(name, { box, sphere, layout: 'bracelet', stoneBox: box, bottom, wrist: built.wrist });
    const surface = group.children[0];
    surface.material.side = THREE.DoubleSide;
    group.updateMatrixWorld(true);
    const floor = new THREE.Raycaster(new THREE.Vector3(0, 100, 0), new THREE.Vector3(0, -1, 0)).intersectObject(surface)[0];
    assert.ok(band.every((v) => v.y > floor.point.y), `${name}: the floor at ${floor.point.y} cuts the band`);
  }
});

test('no closed part is inside out (a path tracer would show it black)', () => {
  const volume = (o) => {
    const g = o.geometry.index ? o.geometry.toNonIndexed() : o.geometry;
    const p = g.attributes.position;
    const [a, b, c] = [0, 1, 2].map(() => new THREE.Vector3());
    let v = 0;
    for (let i = 0; i < p.count; i += 3) {
      [a, b, c].forEach((q, k) => q.fromBufferAttribute(p, i + k).applyMatrix4(o.matrixWorld));
      v += a.dot(b.cross(c)) / 6;
    }
    return v;
  };
  for (const f of readdirSync(dir).filter((x) => x.endsWith('.json'))) {
    const { root } = buildModel(JSON.parse(readFileSync(new URL(f, dir))).model);
    root.updateMatrixWorld(true);
    root.traverse((o) => { if (o.isMesh && !o.isInstancedMesh) assert.ok(volume(o) > -0.01, `${f}: ${o.geometry.type} has volume ${volume(o)}`); });
  }
});

test('a ring is shown with its stone, from above', () => {
  const box = new THREE.Box3(new THREE.Vector3(-5, -10, -10), new THREE.Vector3(5, 15, 10));
  const { viewDir } = buildScene('studio', { box, sphere: box.getBoundingSphere(new THREE.Sphere()), layout: 'ring', stoneBox: box, wrist: null });
  assert.ok(viewDir.y > 0.5, `looks down by ${viewDir.y}`);
});

test('stray black specks are repaired, the photo is not', () => {
  const N = 8;
  const image = (...black) => {
    const d = Uint8ClampedArray.from({ length: N * N * 4 }, (_, i) => (i % 4 === 3 ? 255 : 200));
    for (const [x, y] of black) d.set([0, 0, 0], (y * N + x) * 4);
    return d;
  };
  const square = [[3, 3], [4, 3], [3, 4], [4, 4]];
  for (const speck of [[[3, 3]], [[3, 3], [4, 3]], [[3, 3], [3, 4]], square]) {
    const final = image(...speck);
    assert.equal(healSpecks(image(...speck), final, N, N), 1);
    assert.deepEqual(final, image());
  }
  // Black only in the photo drawn on top: the photo's own pixels stay.
  const photo = image(...square);
  assert.equal(healSpecks(image(), photo, N, N), 0);
  assert.deepEqual(photo, image(...square));
  // A dark area of the picture stays.
  const area = [...square, [5, 3], [5, 4]];
  assert.equal(healSpecks(image(...area), image(...area), N, N), 0);
});

test('the suede surface lies under the whole piece', () => {
  for (const f of readdirSync(dir).filter((x) => x.endsWith('.json'))) {
    const built = buildModel(JSON.parse(readFileSync(new URL(f, dir))).model);
    const box = frameOf(built.root);
    const bottom = new THREE.Box3().setFromObject(built.root).min.y;
    const { group } = buildScene('suede', { box, sphere: box.getBoundingSphere(new THREE.Sphere()), layout: built.layout, stoneBox: box, bottom, wrist: built.wrist });
    const gap = bottom - group.children[0].position.y;
    assert.ok(gap > 0 && gap < 0.1, `${f}: ${gap} mm above the suede`);
  }
});

// ---------- tighten-spec-validation ----------

const cab = { id: 's', type: 'cabochon', length: 14, width: 10, height: 5 };

test('a misspelt or unknown parameter is a spec error that names the part and the nearest parameter', () => {
  const cases = [
    [{ layout: 'pendant', parts: [{ ...cab, heigth: 9 }] }, 'part 1 (cabochon "s"): unknown parameter heigth; did you mean height?'],
    [{ layout: 'pendant', parts: [cab, { type: 'bezel', hieght: 3 }] }, 'part 2 (bezel): unknown parameter hieght; did you mean height?'],
    [{ layout: 'pendant', parts: [cab, { type: 'bezel', lip: 0.4 }] }, 'part 2 (bezel): unknown parameter lip (bezel reads: around, material, thickness, height)'],
    [{ layout: 'pendant', parts: [cab, { type: 'bezel', position: [0, 1, 0] }] }, 'part 2 (bezel): unknown parameter position'],
    [{ layout: 'pendant', parts: [cab, { type: 'petals', position: [0, 1, 0] }] }, 'part 2 (petals): unknown parameter position'],
    [{ layout: 'charm', parts: [cab, { type: 'jump-ring', position: [0, 1, 0] }] }, 'part 2 (jump-ring): unknown parameter position'],
    [{ layout: 'pendant', parts: [cab, { type: 'cord', material: 'cord-red' }] }, 'part 2 (cord): unknown parameter material'],
    [{ layout: 'bracelet', parts: [{ id: 'd', type: 'donut', outer: 14, inner: 4, thickness: 3.5 }, { type: 'bracelet-thread', bead: { size: 3, colour: 'red' } }] }, 'part 2 (bracelet-thread) bead: unknown parameter colour'],
  ];
  for (const [model, message] of cases) {
    const { errors } = buildModel(model, { check: false });
    assert.ok(errors.some((e) => e.startsWith(message)), `${message} <- ${errors.join(' | ')}`);
    assert.equal(errors.length, 1, errors.join(' | '));
  }
});

test('a parameter the placement does not use is reported, not ignored', () => {
  const { errors } = buildModel({ layout: 'pendant', parts: [cab, { type: 'leaf', around: 's', position: [0, 20, 0] }] }, { check: false });
  assert.deepEqual(errors, ['part 2 (leaf): position is not used in this placement (it has no effect; remove it)']);
  // Without a stone to go around, position places the leaf and angle is the one not used.
  const free = buildModel({ layout: 'brooch', parts: [{ type: 'leaf', position: [0, 2, 0], angle: 30 }] }, { check: false });
  assert.deepEqual(free.errors, ['part 1 (leaf): angle is not used in this placement (it has no effect; remove it)']);
});

test('unknown model keys and values outside a list are spec errors', () => {
  const errs = (model) => buildModel(model, { check: false }).errors;
  assert.deepEqual(errs({ layout: 'pendant', metals: 'platinum', parts: [cab] }), ['model: unknown key metals; did you mean metal?']);
  assert.ok(errs({ layout: 'ring', orientation: 'sideways', parts: [cab] })[0].startsWith('model: orientation must be one of north-south, east-west'));
  assert.ok(errs({ layout: 'pendant', orientation: 'east-west', parts: [cab] })[0].startsWith('model: orientation has no effect with layout pendant'));
  assert.deepEqual(errs({ layout: 'ring', orientation: 'east-west', parts: [cab] }), []);
  assert.ok(errs({ layout: 'bracelet', parts: [cab, { type: 'bracelet-chain', style: 'snake' }] })[0].includes('style must be one of cable, rope, box'));
  assert.deepEqual(errs({ layout: 'bracelet', parts: [cab, { type: 'bracelet-chain', style: 'rope' }] }), []);
});

test('the catalogue lists exactly the parameters each part reads', () => {
  const donut = { id: 'd', type: 'donut', outer: 14, inner: 4, thickness: 3.5 };
  const findingLayout = {
    bail: 'pendant', 'jump-ring': 'charm', chain: 'necklace', cord: 'pendant', 'ring-shank': 'ring', 'bangle-band': 'bangle',
    'bracelet-chain': 'bracelet', 'earring-hook': 'earring', 'stud-post': 'earring', 'brooch-pin': 'brooch', 'hair-stick': 'hair-pin',
    'chain-through': 'pendant', 'cord-loop': 'pendant',
  };
  for (const [type, entry] of Object.entries(catalog.parts)) {
    const models = [];
    if (entry.group === 'finding') {
      if (['bracelet-thread', 'braided-band', 'chain-band'].includes(type)) {
        models.push({ layout: 'bracelet', parts: [donut, { type: 'bracelet-thread', bead: { size: 3 } }, ...(type === 'bracelet-thread' ? [] : [{ type }])] });
      } else models.push({ layout: findingLayout[type], parts: [type.includes('-through') || type === 'cord-loop' ? donut : cab, { type }] });
    } else {
      // Around the first stone, and free-standing (ornaments then take position).
      models.push({ layout: 'brooch', parts: [cab, { type }] }, { layout: 'brooch', parts: [{ type, position: [0, 0, 0] }] });
    }
    const read = new Set();
    for (const model of models) {
      const built = buildModel(model, { check: false });
      assert.ok(!built.errors.some((e) => e.includes('unknown parameter')), `${type}: ${built.errors}`);
      for (const k of built.reads.get(type) ?? []) read.add(k);
    }
    assert.deepEqual([...read].sort(), [...entry.params].sort(), `${type}: parameters read by the code (left) against parts.json (right)`);
    // The summary a designer reads names every parameter too (material and around are common to all).
    for (const k of entry.params) {
      if (k !== 'material' && k !== 'around') assert.ok(new RegExp(`\\b${k}\\b`).test(entry.summary), `${type}: summary does not mention ${k}`);
    }
  }
});

test('the spec format reference documents every parameter of every part', () => {
  const doc = readFileSync(new URL('../skills/jewelry-design/references/spec-format.md', import.meta.url), 'utf8');
  for (const [type, entry] of Object.entries(catalog.parts)) {
    const row = doc.split('\n').find((l) => l.startsWith(`| \`${type}\` |`));
    assert.ok(row, `${type} has no row in spec-format.md`);
    for (const k of entry.params) {
      if (k === 'material' || k === 'around' || k === 'position' || k === 'rotation') continue; // described once above the tables
      assert.ok(row.includes(`\`${k}\``), `${type}: spec-format.md does not document ${k}`);
    }
    // And nothing the part does not read: every `name` in the row is a parameter, a value or a type.
    const named = [...row.matchAll(/`([a-z_]+)`/g)].map((m) => m[1]).filter((n) => n !== type);
    for (const n of named) {
      assert.ok(entry.params.includes(n) || ['size', 'material'].includes(n) && type === 'bracelet-thread', `${type}: spec-format.md names ${n}, which the part does not read`);
    }
  }
});

const problemsOf = (model) => {
  const built = buildModel(model);
  assert.deepEqual(built.errors, []);
  return built.construction;
};

test('only the main stone starts as joined: a second stone far away is reported', () => {
  const c = problemsOf({ layout: 'pendant', parts: [cab, { type: 'bezel', around: 's' }, { id: 'b', type: 'cabochon', length: 8, width: 8, position: [40, 0, 0] }] });
  assert.equal(c.length, 1, c.join(' | '));
  assert.match(c[0], /^part 3 \(cabochon "b"\): does not touch the piece \((\d+\.\d\d) mm from the piece\)$/);
  const mm = Number(c[0].match(/([0-9.]+) mm/)[1]);
  assert.ok(mm > 29.9 && mm < 30.2, `40 mm between centres, ${mm} mm between the bezel and the second stone`);
  // Held by a shared back plate, the second stone is part of the piece.
  assert.deepEqual(problemsOf({ layout: 'pendant', parts: [cab, { id: 'b', type: 'cabochon', length: 8, width: 8, position: [8.5, 0, 0] }, { type: 'bezel', around: 's' }, { type: 'bezel', around: 'b' }] }), []);
});

test('a model without a stone is checked from its first part', () => {
  const c = problemsOf({ layout: 'bangle', parts: [{ type: 'bangle-band' }, { type: 'leaf', position: [0, 50, 0] }] });
  assert.equal(c.length, 1, c.join(' | '));
  assert.match(c[0], /^part 2 \(leaf\): does not touch the piece \(\d+\.\d\d mm from the piece\)$/);
  assert.deepEqual(problemsOf({ layout: 'bangle', parts: [{ type: 'bangle-band' }] }), []);
});

test('each body of a part must be joined: one touching granule does not join the ring', () => {
  const c = problemsOf({ layout: 'earring', parts: [cab, { type: 'granules', around: 's', offset: 6, size: 0.9, count: 24 }, { type: 'leaf', around: 's', angle: 90, length: 9, tilt: 0, z: 0 }, { type: 'stud-post' }] });
  assert.equal(c.length, 1, c.join(' | '));
  const m = c[0].match(/^part 2 \(granules\): (\d+) of its 24 bodies do not touch the piece \(([0-9.]+) mm/);
  assert.ok(m, c[0]);
  assert.ok(Number(m[1]) >= 21 && Number(m[1]) <= 23, `${m[1]} granules float`);
  // Every granule on the stone's edge: joined.
  assert.deepEqual(problemsOf({ layout: 'pendant', parts: [cab, { type: 'granules', around: 's' }] }), []);
});

test('an ornament or finding sunk into a stone is reported; settings and threads are not', () => {
  const inside = problemsOf({ layout: 'pendant', parts: [cab, { type: 'granules', around: 's', offset: -3 }] });
  assert.ok(inside.some((e) => /^part 2 \(granules\): sunk into the stone \(\d+ of its \d+ bodies are up to \d\.\d\d mm deep, \d+ % inside\)/.test(e)), inside.join(' | '));
  const through = problemsOf({ layout: 'pendant', parts: [cab, { type: 'leaf', around: 's', angle: 90, length: 20, offset: -15, z: 2 }] });
  assert.ok(through.some((e) => e.startsWith('part 2 (leaf): sunk into the stone')), through.join(' | '));
  const depth = Number(through.find((e) => e.includes('sunk')).match(/up to ([0-9.]+) mm deep/)[1]);
  assert.ok(depth > 1 && depth < 2.6, `leaf ${depth} mm deep in a stone 5 mm high`);
  for (const setting of ['bezel', 'prongs', 'halo', 'back-plate', 'wire-wrap', 'frame']) {
    assert.deepEqual(problemsOf({ layout: 'pendant', parts: [cab, { type: setting, around: 's' }, ...(setting === 'frame' ? [] : [])] }).filter((e) => e.includes('sunk')), [], setting);
  }
  const donut = { id: 'd', type: 'donut', outer: 25, inner: 7, thickness: 5 };
  assert.deepEqual(problemsOf({ layout: 'necklace', parts: [donut, { type: 'cord-loop' }] }), []);
  assert.deepEqual(problemsOf({ layout: 'necklace', parts: [donut, { type: 'chain-through' }] }), []);
});

test('the tolerance is 0.1 mm between surfaces, whatever the size of the parts', () => {
  const slab = (z, id) => ({ id, type: 'plaque', length: 40, width: 26, thickness: 5, corner: 0, position: [0, 0, z] });
  assert.equal(TOUCH, 0.1);
  const apart = problemsOf({ layout: 'pendant', parts: [slab(0, 'a'), slab(5.3, 'b')] });
  assert.deepEqual(apart, ['part 2 (plaque "b"): does not touch the piece (0.30 mm from the piece)']);
  assert.deepEqual(problemsOf({ layout: 'pendant', parts: [slab(0, 'a'), slab(5.08, 'b')] }), []);
  // Exact, not sampled: two thin crossed bars whose nearest points are inside their faces.
  const bar = (rz, z) => {
    const m = new THREE.Mesh(new THREE.BoxGeometry(30, 1, 1));
    m.rotation.z = rz; m.position.z = z;
    return m;
  };
  assert.ok(Math.abs(minDistance(bar(0, 0), bar(Math.PI / 2, 1.25)) - 0.25) < 1e-9);
  assert.equal(minDistance(bar(0, 0), bar(Math.PI / 2, 0.5)), 0, 'crossing bars are 0 apart');
  assert.deepEqual(checkConstruction([{ label: 'a', object: bar(0, 0) }, { label: 'b', object: bar(Math.PI / 2, 1.25) }]), ['b: does not touch the piece (0.25 mm from the piece)']);
});

test('a layout adds its default finding only when the spec has none of that kind', () => {
  const types = (model) => {
    const built = buildModel(model);
    assert.deepEqual(built.errors, []);
    assert.deepEqual(built.construction, []);
    const seen = [];
    built.root.traverse((o) => { if (o.userData.partType && catalog.parts[o.userData.partType]?.group === 'finding') seen.push(o.userData.partType); });
    return seen.sort();
  };
  const set = [cab, { type: 'bezel', around: 's' }];
  assert.deepEqual(types({ layout: 'earring', parts: set }), ['earring-hook']);
  assert.deepEqual(types({ layout: 'earring', parts: [...set, { type: 'stud-post' }] }), ['stud-post'], 'a stud has no hook and joins the piece');
  assert.deepEqual(types({ layout: 'charm', parts: set }), ['jump-ring']);
  assert.deepEqual(types({ layout: 'charm', parts: [...set, { type: 'bail' }] }), ['bail']);
  assert.deepEqual(types({ layout: 'necklace', parts: set }), ['bail', 'chain']);
  assert.deepEqual(types({ layout: 'necklace', parts: [...set, { type: 'cord' }] }), ['bail', 'cord']);
  assert.deepEqual(types({ layout: 'pendant', parts: [...set, { type: 'jump-ring' }, { type: 'chain' }] }), ['chain', 'jump-ring']);
});

test('two findings of one kind, or the same finding twice, are spec errors', () => {
  const set = [cab, { type: 'bezel', around: 's' }];
  const errs = (layout, ...extra) => buildModel({ layout, parts: [...set, ...extra] }, { check: false }).errors;
  assert.deepEqual(errs('earring', { type: 'stud-post' }, { type: 'earring-hook' }), ['part 4 (earring-hook): a piece takes an earring-hook or a stud-post, not both (part 3 is a stud-post)']);
  assert.deepEqual(errs('charm', { type: 'jump-ring' }, { type: 'bail' }), ['part 4 (bail): a piece takes a bail or a jump-ring, not both (part 3 is a jump-ring)']);
  assert.deepEqual(errs('pendant', { type: 'cord' }, { type: 'chain' }), ['part 4 (chain): a piece takes a chain or a cord, not both (part 3 is a cord)']);
  assert.deepEqual(errs('pendant', { type: 'chain' }, { type: 'chain', link: 3 }), ['part 4 (chain): chain is given twice (part 3 and part 4); a piece takes one']);
  assert.deepEqual(errs('ring', { type: 'ring-shank' }, { type: 'ring-shank', split: true }), ['part 4 (ring-shank): ring-shank is given twice (part 3 and part 4); a piece takes one']);
});

test('a stud post reaches the back of the stone inside its bezel', () => {
  const built = buildModel({ layout: 'earring', parts: [{ ...cab, shape: 'round', length: 8, width: 8, height: 3.5 }, { type: 'bezel', around: 's' }, { type: 'stud-post', length: 9 }] });
  assert.deepEqual(built.errors, []);
  assert.deepEqual(built.construction, []);
  let post;
  built.root.traverse((o) => { if (o.userData.partType === 'stud-post') post = o; });
  const box = new THREE.Box3().setFromObject(post);
  const stone = new THREE.Box3().setFromObject(built.stones.get('s').object);
  assert.ok(box.max.z > stone.min.z && box.max.z - stone.min.z < 0.3, 'the post is let 0.15 mm into the stone\'s back');
  assert.ok(Math.abs(box.max.z - box.min.z - 9) < 0.01, 'and keeps its length');
});

test('default settings and ornaments join the stone they go around', () => {
  // Combinations that need a setting to stand on (documented in spec-format.md) are left out.
  const needSetting = { bead: ['wire-wrap', 'petals'], faceted: ['wire-wrap', 'petals', 'cloud'] };
  for (const stone of ['cabochon', 'plaque', 'donut', 'bead', 'faceted']) {
    for (const [type, entry] of Object.entries(catalog.parts)) {
      if (!['setting', 'ornament'].includes(entry.group) || needSetting[stone]?.includes(type)) continue;
      const built = buildModel({ layout: 'pendant', parts: [{ id: 's', type: stone }, { type }] });
      assert.deepEqual(built.errors, [], `${type} on ${stone}`);
      assert.deepEqual(built.construction, [], `${type} on ${stone}`);
    }
  }
});

/** Share of the picture's width and height that the points span, seen by a camera at `position`. */
function spanInPicture(points, position, target, up, fov, aspect = 1) {
  const camera = new THREE.PerspectiveCamera(fov, aspect, 0.1, 5000);
  camera.up.copy(up);
  camera.position.copy(position);
  camera.lookAt(target);
  camera.updateMatrixWorld(true);
  camera.updateProjectionMatrix();
  const box = new THREE.Box2();
  for (const p of points) { const q = p.clone().project(camera); box.expandByPoint(new THREE.Vector2(q.x, q.y)); }
  return { width: (box.max.x - box.min.x) / 2, height: (box.max.y - box.min.y) / 2, box };
}

test('front and top differ for rings, bangles and bracelets; hanging pieces keep their views', () => {
  for (const layout of ['ring', 'bangle', 'bracelet']) {
    const front = viewFor(layout, 'front'), top = viewFor(layout, 'top');
    assert.ok(front.dir.angleTo(top.dir) > 0.8, `${layout}: front and top are ${front.dir.angleTo(top.dir)} rad apart`);
    assert.ok(top.dir.y > 0.95, 'top looks straight down on the stone');
    // The loop of a band lies in the YZ plane: seen with no X in the direction it is an edge-on bar.
    assert.ok(Math.abs(front.dir.x) > 0.3, 'front is turned along the band, so the loop reads as an open ring');
    const dirs = ['front', 'three-quarter', 'side', 'back', 'top'].map((v) => viewFor(layout, v).dir);
    for (let i = 0; i < dirs.length; i++) for (let j = i + 1; j < dirs.length; j++) assert.ok(dirs[i].angleTo(dirs[j]) > 0.3, `${layout}: views ${i} and ${j} coincide`);
  }
  assert.deepEqual(viewFor('pendant', 'front').dir.toArray(), [0, 0, 1]);
});

test('the three-quarter and side drafts of a bracelet or bangle show the whole loop', () => {
  assert.ok(framesWhole('bracelet', 'three-quarter') && framesWhole('bracelet', 'side') && framesWhole('bangle', 'side'));
  assert.ok(!framesWhole('bracelet', 'top') && !framesWhole('bracelet', 'front') && !framesWhole('ring', 'side') && !framesWhole('necklace', 'three-quarter'));
  const built = bracelet();
  const all = vertices(built.root);
  const close = frameOf(built.root), whole = frameOf(built.root, { whole: true });
  assert.ok(all.every((v) => whole.containsPoint(v)), 'the whole frame holds the band');
  assert.ok(!all.every((v) => close.containsPoint(v)), 'the close frame leaves the band out');
  for (const view of ['three-quarter', 'side']) {
    const v = viewFor('bracelet', view);
    const sphere = whole.getBoundingSphere(new THREE.Sphere());
    const position = sphere.center.clone().addScaledVector(v.dir, fitDistance(sphere.radius, 26, 1) * 1.12);
    const span = spanInPicture(all, position, sphere.center, v.up, 26);
    assert.ok(span.box.min.x > -1 && span.box.max.x < 1 && span.box.min.y > -1 && span.box.max.y < 1, `${view}: the band leaves the picture`);
    assert.ok(Math.max(span.width, span.height) > 0.5, `${view}: the loop fills ${Math.max(span.width, span.height)} of the picture`);
  }
});

test('the camera distance fits the narrower side of the picture', () => {
  const square = fitDistance(10, 26, 1), tall = fitDistance(10, 26, 0.5), wide = fitDistance(10, 26, 2);
  assert.ok(Math.abs(square - 10 / Math.sin((13 * Math.PI) / 180)) < 1e-9);
  assert.equal(wide, square, 'a wide picture is limited by its height');
  assert.ok(tall > square * 1.9, 'a picture half as wide needs about twice the distance');
  // A sphere at that distance stays inside a tall picture.
  const pts = [new THREE.Vector3(-10, 0, 0), new THREE.Vector3(10, 0, 0), new THREE.Vector3(0, 10, 0), new THREE.Vector3(0, -10, 0)];
  const span = spanInPicture(pts, new THREE.Vector3(0, 0, tall), new THREE.Vector3(), new THREE.Vector3(0, 1, 0), 26, 0.5);
  assert.ok(span.box.min.x >= -1 && span.box.max.x <= 1, 'not clipped left or right');
});

test('white metals are bright and distinct, rose gold is a pale pink', () => {
  const rgb = (name) => { const c = new THREE.Color(METALS[name].color); return [c.r, c.g, c.b]; };
  const lum = (name) => luminance(METALS[name].color);
  // Bright: every white metal reflects at least three quarters of the light.
  for (const name of ['silver-925', 'platinum', 'gold-18k-white']) assert.ok(lum(name) > 0.75, `${name} luminance ${lum(name)}`);
  assert.ok(lum('silver-925') > lum('platinum') && lum('silver-925') > lum('gold-18k-white'), 'silver is the lightest');
  // Distinct by cast: platinum cool (blue above red), white gold warm (red above blue), silver neutral.
  const cast = (name) => rgb(name)[0] - rgb(name)[2];
  assert.ok(cast('platinum') < -0.03, `platinum cast ${cast('platinum')}`);
  assert.ok(cast('gold-18k-white') > 0.08, `white gold cast ${cast('gold-18k-white')}`);
  assert.ok(Math.abs(cast('silver-925')) < 0.02);
  assert.ok(cast('gold-18k-white') < cast('gold-18k-yellow') / 3, 'white gold is far less yellow than yellow gold');
  // Rose gold: pink (red > green > blue), pale (lighter than 0.6, far lighter than copper at about 0.25).
  const [r, g, b] = rgb('gold-18k-rose');
  assert.ok(r > g && g > b && lum('gold-18k-rose') > 0.6 && lum('gold-18k-rose') < 0.75, `rose ${[r, g, b]} luminance ${lum('gold-18k-rose')}`);
  assert.ok((r - b) / r < 0.5 && r - g > 0.2, 'pale, and pink rather than yellow');
  // A draft lets white metals mirror a brighter tent than yellow gold (they have no colour of their own).
  const material = createMaterials({}, () => {});
  assert.ok(material('platinum').userData.draftEnv > material('gold-18k-yellow').userData.draftEnv);
  for (const name of Object.keys(METALS)) assert.ok(catalog.metals.includes(name));
});

test('small diamonds are bright mirror facets in both renderers; larger stones keep the gem material', () => {
  const errors = [];
  const material = createMaterials({}, (e) => errors.push(e));
  for (const name of Object.keys(GEMS)) {
    const m = material(meleeSpec(name));
    assert.ok(m.transmission === 0 && m.metalness === 1 && m.roughness <= 0.1, `${name}: melee has no transmission`);
    assert.ok(luminance(m.color.getHex(THREE.SRGBColorSpace)) >= luminance(GEMS[name].color), `${name}: at least as light as the gem`);
    const traced = tracedMaterial(m);
    assert.ok(traced.transmission === 0 && traced.metalness === 1 && traced.color.equals(m.color), 'the path tracer draws the same material');
  }
  assert.ok(luminance(material(meleeSpec(undefined)).color.getHex(THREE.SRGBColorSpace)) > 0.95, 'a diamond is white');
  assert.ok(material('diamond').transmission > 0.5, 'a faceted centre stone is still transmissive');
  assert.deepEqual(meleeSpec('jade-icy'), 'jade-icy', 'a small stone of another material keeps that material');
  // The parts that set small stones use it.
  for (const type of ['halo', 'accent', 'accent-row']) {
    const built = buildModel({ layout: 'pendant', parts: [cab, { type, around: 's' }] }, { check: false });
    let melee = 0;
    built.root.traverse((o) => { if (o.isMesh && o.material.userData.melee === 'diamond') melee++; });
    assert.ok(melee > 0, `${type} has bright small stones`);
  }
  assert.deepEqual(errors, []);
});

test('a jade preset has the same colour in a draft and in a path-traced image', () => {
  const material = createMaterials({}, () => {});
  for (const [name, j] of Object.entries(JADES)) {
    const draft = material(name), traced = tracedMaterial(draft);
    // The draft lets little of the scene through; the traced material none: the preset's colours decide.
    assert.ok(draft.transmission <= 0.16, `${name}: draft transmission ${draft.transmission}`);
    assert.equal(traced.transmission, 0, name);
    assert.equal(traced.clearcoat, 0, 'clearcoat renders black in the path tracer');
    // The traced body colour is the preset's, lifted by one factor for all channels (hue kept): never
    // darker, at most twice as light, and a preset that is already light is not changed.
    const mid = new THREE.Color(j.a).lerp(new THREE.Color(j.b), 0.5);
    const lifts = ['r', 'g', 'b'].filter((k) => mid[k] > 0.01 && traced.color[k] < 1).map((k) => traced.color[k] / mid[k]);
    assert.ok(lifts.every((l) => l >= 1 - 1e-6 && l <= 2 + 1e-6 && Math.abs(l - lifts[0]) < 1e-6), `${name}: lifted ${lifts}`);
    const b = tracedJade(j.b, j);
    assert.ok(Math.max(b.r, b.g, b.b) <= Math.max(0.9001, Math.max(...new THREE.Color(j.b).toArray())), `${name}: not past a bright body`);
    assert.ok(luminance(j.b) >= luminance(j.a), `${name}: colour b is the lighter of the two`);
  }
  assert.ok(luminance(JADES['jade-icy'].a) > 0.6, 'icy jade is pale');
  assert.ok(luminance(JADES['jade-imperial-green'].b) < 0.35, 'imperial green is saturated, not pale');
  // Imperial green is lifted to a bright green in the traced image; icy jade is left as it is.
  const imperial = tracedJade(JADES['jade-imperial-green'].b, JADES['jade-imperial-green']);
  assert.ok(imperial.g > 0.75 && imperial.g > 4 * imperial.r, `traced imperial green ${imperial.toArray()}`);
  assert.ok(tracedJade(JADES['jade-icy'].a, JADES['jade-icy']).equals(new THREE.Color(JADES['jade-icy'].a)));
});

test('a ring rests on the studio surface and fills the picture', () => {
  const built = buildModel(JSON.parse(readFileSync(new URL('halo-ring.json', dir))).model);
  const box = frameOf(built.root);
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const bottom = new THREE.Box3().setFromObject(built.root).min.y;
  const setup = buildScene('studio', { box, sphere, layout: 'ring', stoneBox: box, bottom, wrist: null });
  const sweep = setup.group.children[0];
  setup.group.updateMatrixWorld(true);
  // The floor is flat under the whole ring and the ring stands on it.
  for (const [x, z] of [[0, 0], [box.min.x, box.min.z], [box.max.x, box.max.z], [0, box.min.z], [0, box.max.z]]) {
    const hit = new THREE.Raycaster(new THREE.Vector3(x, 500, z), new THREE.Vector3(0, -1, 0)).intersectObject(sweep)[0];
    assert.ok(hit, `no floor under (${x}, ${z})`);
    const gap = bottom - hit.point.y;
    assert.ok(gap > 0 && gap < 0.1, `the ring is ${gap} mm above the floor at (${x}, ${z})`);
  }
  const pose = cameraPose(setup, sphere);
  const span = spanInPicture(vertices(built.root), pose.position, sphere.center, setup.up, pose.fov);
  assert.ok(span.width > 0.5 && span.width < 0.98 && span.height < 0.98, `the ring spans ${span.width} of the width and ${span.height} of the height`);
});

test('the back of a photo donut changes colour smoothly from the hole to the rim', () => {
  assert.equal(barBlend(2, 10, 2), 0);
  assert.equal(barBlend(10, 10, 2), 1);
  assert.ok(barBlend(6, 10, 2) > 0.4 && barBlend(6, 10, 2) < 0.6);
  // Colour a donut's back with red round the hole and blue at the rim: no triangle may jump.
  const sources = { S1: { aspect: 1, length_mm: 20, width_mm: 20, hole_ratio: 0.3, colour: '#3a8f5a', uv_box: [0, 0, 1, 1] } };
  const built = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'donut', thickness: 4, material: { photo: 'S1' } }] }, { photos: { S1: null }, sources, check: false });
  const [, rest] = built.stones.get('s').object.children;
  const g = rest.geometry.clone();
  const red = new THREE.Color(1, 0, 0), blue = new THREE.Color(0, 0, 1);
  vertexRimColours(g, 10, 3, (from) => (from < 0.6 ? red : blue));
  const pos = g.attributes.position, col = g.attributes.color;
  let worst = 0, mixed = 0;
  for (let i = 0; i + 2 < pos.count; i += 3) {
    const reds = [0, 1, 2].map((k) => col.getX(i + k));
    worst = Math.max(worst, Math.max(...reds) - Math.min(...reds));
    if (reds.some((v) => v > 0.05 && v < 0.95)) mixed++;
  }
  assert.ok(worst < 0.25, `a triangle changes colour by ${worst} (a hard switch gives 1)`);
  assert.ok(mixed > 100, 'the back blends over many triangles');
  // The rim and the bore keep their own band.
  for (let i = 0; i < pos.count; i++) {
    const rho = Math.hypot(pos.getX(i), pos.getY(i));
    if (rho > 9.5) assert.equal(col.getZ(i), 1);
    if (rho < 3.5) assert.equal(col.getX(i), 1);
  }
});

test('findings a layout adds stand on the piece; a combination that cannot hold is reported', () => {
  // A brooch pin on a bare stone, on a bezel-set stone and behind a plaque: hinge and catch reach the back.
  for (const parts of [[cab], [cab, { type: 'bezel', around: 's' }], [{ id: 'p', type: 'plaque' }, { type: 'back-plate', around: 'p' }]]) {
    assert.deepEqual(problemsOf({ layout: 'brooch', parts }), [], JSON.stringify(parts));
  }
  assert.deepEqual(problemsOf({ layout: 'hair-pin', parts: [cab, { type: 'bezel', around: 's' }] }), []);
  assert.deepEqual(problemsOf({ layout: 'pendant', parts: [{ id: 'd', type: 'donut' }, { type: 'bail', style: 'tube' }] }), [], 'a tube bail stands on the stone, not in it');
  const petals = problemsOf({ layout: 'ring', parts: [{ id: 'b', type: 'bead' }, { type: 'petals', around: 'b' }] });
  assert.equal(petals.length, 1, petals.join(' | '));
  assert.match(petals[0], /^part 2 \(petals\): does not touch the piece \(\d\.\d\d mm from the piece\)$/);
});
