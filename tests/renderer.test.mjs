import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import * as THREE from 'three';
import { buildModel, catalog, captionNote, stoneDisclosure } from '../renderer/build.js';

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
    const built = buildModel({ layout: 'pendant', parts: [{ id: 's', type: 'donut', outer: 18, inner: 8 }, { type, around: 's', angle: 0, size: 6 }] });
    assert.deepEqual(built.errors, []);
    const orn = setting(built).children[1];
    const box = new THREE.Box3().setFromObject(orn);
    assert.ok(Math.abs((box.min.x + box.max.x) / 2) < 0.1, `${type} centred at x=${(box.min.x + box.max.x) / 2}`);
  }
});

test('floating granules are reported with their gap', () => {
  // Spec scenario: granules 1.2 mm outside the outline, 0.9 mm across, leave a 0.75 mm gap.
  const built = buildModel({ layout: 'brooch', parts: [
    { id: 's', type: 'cabochon', length: 14, width: 10 },
    { type: 'granules', around: 's', offset: 1.2, size: 0.9 },
  ] });
  assert.deepEqual(built.errors, []);
  const p = built.construction.find((e) => e.startsWith('part 2 (granules'));
  assert.ok(p, built.construction.join('; '));
  const mm = Number(p.match(/([0-9.]+) mm/)[1]);
  assert.ok(mm > 0.6 && mm < 0.9, `gap ${mm}`);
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
