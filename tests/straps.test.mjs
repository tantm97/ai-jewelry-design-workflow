// Straps: worn length and closures, knot styles, beads on cords, cord colours and kinds, steel.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { buildModel, catalog } from '../renderer/build.js';
import { frameOf, framesWhole, viewFor } from '../renderer/layouts.js';
import { createMaterials, cordKinds, luminance, CORDS, METALS } from '../renderer/materials.js';
import { beadGeometry, claspGroup } from '../renderer/threads.js';

const donut = { id: 'd', type: 'donut', outer: 25, inner: 6, thickness: 4.5 };
const small = { id: 'd', type: 'donut', outer: 14, inner: 4, thickness: 3.5 };
const cab = { id: 's', type: 'cabochon' };

const corded = (cord = {}, stone = donut) => buildModel({ layout: 'necklace', metal: 'silver-925', parts: [stone, { type: 'cord-loop', thickness: 1.5, ...cord }] });

function partOf(built, type) {
  let found = null;
  built.root.traverse((o) => { if (o.userData.partLabel?.includes(`(${type})`)) found = o; });
  assert.ok(found, type);
  return found;
}

/** The object that carries a strap's loop facts (its length and where the closure sits). */
function loopOf(part) {
  let found = null;
  part.traverse((o) => { if (o.userData.loop) found = o; });
  assert.ok(found, 'the strap is closed into a loop');
  return found;
}

function closureOf(part) {
  let found = null;
  part.traverse((o) => { if (typeof o.userData.closure === 'string') found = o; });
  return found;
}

const inside = (o, group) => {
  for (let p = o; p; p = p.parent) if (p === group) return true;
  return false;
};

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

const metalMeshes = (object) => {
  const out = [];
  object.traverse((o) => { if (o.isMesh && o.material.metalness === 1) out.push(o); });
  return out;
};

function volume(geometry) {
  const g = geometry.index ? geometry.toNonIndexed() : geometry;
  const p = g.attributes.position;
  const [a, b, c] = [0, 1, 2].map(() => new THREE.Vector3());
  let v = 0;
  for (let i = 0; i < p.count; i += 3) v += a.fromBufferAttribute(p, i).dot(b.fromBufferAttribute(p, i + 1).cross(c.fromBufferAttribute(p, i + 2))) / 6;
  return v;
}

test('the cord colours and kinds of the catalogue are the ones the materials know', () => {
  assert.deepEqual(Object.keys(CORDS), catalog.cords.colours);
  assert.deepEqual(cordKinds(), catalog.cords.kinds);
  assert.equal(catalog.cords.colours.length, 16);
  for (const color of catalog.cords.colours) {
    for (const kind of catalog.cords.kinds) {
      const built = corded({ color, kind });
      assert.deepEqual(built.errors, [], `${color} ${kind}`);
    }
  }
});

test('a satin cord is the cord it was; a waxed cord is smoother and has no weave', () => {
  const material = createMaterials({}, (e) => assert.fail(e));
  const satin = material('cord-navy'), waxed = material({ cord: 'navy', kind: 'waxed' });
  assert.equal(satin.roughness, 0.62);
  assert.ok(waxed.roughness < satin.roughness);
  assert.equal(waxed.normalMap, null);
  assert.ok(luminance(waxed.color.getHex()) < 0.05 && waxed.color.b > waxed.color.r, 'navy is a dark blue');
});

test('an unknown cord colour or kind is a spec error that lists the choices', () => {
  const built = buildModel({ layout: 'pendant', parts: [cab, { type: 'cord', color: 'lime', kind: 'silk' }] });
  const colour = built.errors.find((e) => e.includes('color'));
  for (const c of catalog.cords.colours) assert.ok(colour.includes(c), `${c} is not listed`);
  assert.ok(built.errors.some((e) => e.includes('kind') && e.includes('satin, waxed, cotton, leather')));
});

test('stainless steel is a neutral grey, darker than silver', () => {
  assert.ok(catalog.metals.includes('steel-316l'));
  const steel = new THREE.Color(METALS['steel-316l'].color), silver = METALS['silver-925'].color;
  assert.ok(luminance(METALS['steel-316l'].color) < luminance(silver) * 0.7);
  assert.ok(Math.max(steel.r, steel.g, steel.b) - Math.min(steel.r, steel.g, steel.b) < 0.04, 'no colour cast');
  const built = buildModel({ layout: 'pendant', metal: 'steel-316l', parts: [cab, { type: 'bezel', around: 's' }] });
  assert.deepEqual(built.errors, []);
});

test('a length closes a cord or a chain into a loop of that length', () => {
  const bezel = { type: 'bezel', around: 's' };
  const cases = [
    ['cord-loop', { layout: 'necklace', parts: [donut, { type: 'cord-loop', length: 600 }] }, 600],
    ['cord-loop', { layout: 'necklace', parts: [donut, { type: 'cord-loop', length: 600, closure: 'clasp' }] }, 600],
    ['chain-through', { layout: 'necklace', parts: [donut, { type: 'chain-through', length: 450 }] }, 450],
    ['chain-through', { layout: 'necklace', parts: [donut, { type: 'chain-through', length: 450, side: 'back', closure: 'none' }] }, 450],
    ['chain', { layout: 'necklace', parts: [cab, bezel, { type: 'chain', length: 500 }] }, 500],
    ['cord', { layout: 'pendant', parts: [cab, bezel, { type: 'cord', length: 700, closure: 'none' }] }, 700],
    ['cord', { layout: 'pendant', parts: [cab, bezel, { type: 'cord', length: 350 }] }, 350],
    ['chain', { layout: 'necklace', parts: [cab, bezel, { type: 'chain', length: 900, link: 1.2 }] }, 900],
  ];
  for (const [type, model, length] of cases) {
    const built = buildModel(model);
    assert.deepEqual(built.errors, [], type);
    assert.deepEqual(built.construction, [], type);
    built.root.updateMatrixWorld(true);
    const carrier = loopOf(partOf(built, type));
    const loop = carrier.userData.loop;
    assert.ok(Math.abs(loop.length - length) < length * 0.03, `${type}: the loop measures ${loop.length} mm, asked ${length}`);
    // The strap itself is that long: a loop of this length is between a third and a half of it tall.
    const box = new THREE.Box3().setFromObject(partOf(built, type));
    const tall = box.max.y - box.min.y;
    assert.ok(tall > length * 0.3 && tall < length * 0.5, `${type} ${length}: the loop is ${tall} mm tall`);
    const at = carrier.localToWorld(loop.closure.clone());
    assert.ok(Math.abs(at.y - box.max.y) < 6, `${type}: the closure is ${box.max.y - at.y} mm below the top of the loop`);
    assert.ok(Math.abs(at.x) < 3, `${type}: the closure is opposite the stone`);
  }
});

test('a close-up frames the stone the same with and without a length', () => {
  for (const type of ['cord-loop', 'chain-through']) {
    const open = buildModel({ layout: 'necklace', parts: [donut, { type }] });
    const closed = buildModel({ layout: 'necklace', parts: [donut, { type, length: 600 }] });
    const a = frameOf(open.root), b = frameOf(closed.root);
    assert.ok(a.min.distanceTo(b.min) < 1e-6 && a.max.distanceTo(b.max) < 1e-6, `${type}: the frame changed`);
  }
});

test('a length out of range and a closure without a length are spec errors', () => {
  const short = buildModel({ layout: 'necklace', parts: [cab, { type: 'chain', length: 200 }] });
  assert.ok(short.errors.some((e) => e.includes('length must be a number from 350 to 900')), String(short.errors));
  const open = buildModel({ layout: 'necklace', parts: [donut, { type: 'chain-through', closure: 'clasp' }] });
  assert.ok(open.errors.some((e) => e.includes('closure needs length')), String(open.errors));
  const knot = buildModel({ layout: 'necklace', parts: [cab, { type: 'chain', length: 450, closure: 'sliding-knot' }] });
  assert.ok(knot.errors.some((e) => e.includes('closure') && e.includes('one of clasp, none')), String(knot.errors));
});

test('a cord closes with a double sliding knot by default: two wrapped knots opposite the stone', () => {
  const built = corded({ length: 600 });
  built.root.updateMatrixWorld(true);
  const part = partOf(built, 'cord-loop');
  const closure = closureOf(part);
  assert.equal(closure.userData.closure, 'sliding-knot');
  const turns = [];
  closure.traverse((o) => { if (o.geometry?.type === 'TorusGeometry') turns.push(o.getWorldPosition(new THREE.Vector3())); });
  assert.equal(turns.length, 6, 'two knots of three turns');
  assert.equal(turns.filter((p) => p.x < 0).length, 3);
  assert.equal(turns.filter((p) => p.x > 0).length, 3);
  // Each knot binds both strands: two cords pass through every turn, one in front of the other.
  const cord = vertices(part, (o) => !inside(o, closure));
  for (const p of turns) {
    const through = cord.filter((v) => Math.abs(v.x - p.x) < 0.4 && Math.abs(v.y - p.y) < 1.2);
    assert.ok(through.some((v) => v.z > p.z + 0.6) && through.some((v) => v.z < p.z - 0.6), 'a knot does not hold both strands');
  }
});

test('a clasp joins both ends of a chain and of a cord', () => {
  for (const [type, part] of [['chain-through', { type: 'chain-through', length: 450 }], ['cord-loop', { type: 'cord-loop', length: 600, closure: 'clasp' }]]) {
    const built = buildModel({ layout: 'necklace', parts: [donut, part] });
    assert.deepEqual(built.errors, []);
    built.root.updateMatrixWorld(true);
    const strap = partOf(built, type);
    const closure = closureOf(strap);
    assert.equal(closure.userData.closure, 'clasp');
    assert.ok(metalMeshes(closure).length >= 4, 'ring, body, trigger and swivel');
    const box = new THREE.Box3().setFromObject(closure);
    const centre = box.getCenter(new THREE.Vector3());
    const near = vertices(strap, (o) => !inside(o, closure)).filter((v) => v.distanceTo(centre) < 14);
    // Each end of the strap reaches into, or touches, its side of the closure.
    const gap = (side) => Math.min(...near.filter((v) => Math.sign(v.x - centre.x) === side).map((v) => Math.max(0, side * (v.x - (side < 0 ? box.min.x : box.max.x)))));
    assert.ok(gap(-1) < 0.1 && gap(1) < 0.1, `${type}: gaps ${gap(-1)} and ${gap(1)} mm between strap and clasp`);
  }
});

test('the clasp and every bead shape are closed solids that face outward', () => {
  for (const shape of ['round', 'barrel', 'disc']) assert.ok(volume(beadGeometry(shape, 6, 1.6)) > 0, shape);
  claspGroup(new THREE.MeshStandardMaterial()).traverse((o) => { if (o.isMesh) assert.ok(volume(o.geometry) > 0, o.geometry.type); });
});

test('a bracelet band closes under the wrist with a clasp or a sliding knot', () => {
  for (const bandType of ['braided-band', 'chain-band']) {
    const parts = (band) => [small, { type: 'bracelet-thread', bead: { size: 3.5 } }, { type: bandType, ...band }];
    const plain = buildModel({ layout: 'bracelet', parts: parts({}) });
    const lowest = new THREE.Box3().setFromObject(partOf(plain, bandType)).min.y;
    for (const closure of ['clasp', 'sliding-knot']) {
      const built = buildModel({ layout: 'bracelet', parts: parts({ closure }) });
      assert.deepEqual(built.errors, [], `${bandType} ${closure}`);
      assert.deepEqual(built.construction, [], `${bandType} ${closure}`);
      const band = partOf(built, bandType);
      assert.equal(band.userData.closure.kind, closure);
      assert.ok(Math.abs(band.userData.closure.at.y - lowest) < 3, `${bandType} ${closure}: the closure is ${band.userData.closure.at.y - lowest} mm above the lowest point`);
      assert.ok(Math.abs(band.userData.closure.at.z) < 4, 'under the middle of the wrist');
      assert.ok(vertices(band).length > vertices(partOf(plain, bandType)).length * 0.9, 'the band is still there');
      // Nothing hangs from the closure: the bracelet can rest on a surface without floating on its tails.
      const below = lowest - new THREE.Box3().setFromObject(band).min.y;
      assert.ok(below < 2.6, `${bandType} ${closure}: the closure reaches ${below} mm below the band`);
    }
  }
});

test('knot styles bind both strands; an unknown one is a spec error', () => {
  const widthAbove = (built) => {
    const part = partOf(built, 'cord-loop');
    const stem = vertices(part, (o) => { for (let p = o; p; p = p.parent) if (p.userData.noFrame) return false; return true; }).filter((v) => v.y > 12.5 + 1.5);
    return Math.max(...stem.map((v) => Math.abs(v.x))) * 2;
  };
  const strands = widthAbove(corded({ wraps: 0 }));
  for (const knot of ['wrap', 'flat', 'snake', 'button']) {
    const built = corded({ knot, wraps: 1 });
    assert.deepEqual(built.errors, [], knot);
    assert.deepEqual(built.construction, [], knot);
    assert.ok(widthAbove(built) > strands + 0.5, `${knot}: the knot is no wider than the two strands`);
  }
  assert.ok(widthAbove(corded({ knot: 'flat', wraps: 1 })) > widthAbove(corded({ knot: 'snake', wraps: 1 })), 'a flat knot is wider than a snake knot');
  const bad = corded({ knot: 'bow' });
  assert.ok(bad.errors.some((e) => e.includes('knot') && e.includes('one of wrap, flat, snake, button')), String(bad.errors));
});

test('a stem bead sits between the stone and the first knot with both strands through it', () => {
  const plain = corded({ wraps: 1 });
  const built = corded({ wraps: 1, beads: [{ size: 6, material: 'silver-925' }] });
  assert.deepEqual(built.errors, []);
  assert.deepEqual(built.construction, []);
  const beads = metalMeshes(partOf(built, 'cord-loop'));
  assert.equal(beads.length, 1);
  const at = beads[0].getWorldPosition(new THREE.Vector3());
  assert.ok(Math.abs(at.x) < 1e-6, 'on the axis of the two strands');
  assert.ok(at.y > 12.5 && at.y < 12.5 + 1.5 + 6, `the bead's centre is at ${at.y}`);
  // The knot moved up by the bead's height.
  const knotY = (b) => Math.min(...vertices(partOf(b, 'cord-loop'), (o) => o.geometry.type === 'TorusGeometry').map((v) => v.y));
  assert.ok(knotY(built) - knotY(plain) > 5);
  // The bore is wider than the two strands (3.15 mm across) and the bead is closed round it.
  const inner = Math.min(...vertices(beads[0]).map((v) => Math.hypot(v.x - at.x, v.z - at.z)));
  assert.ok(inner > 1.5 * 1.05 && inner < 2, `bore radius ${inner}`);
});

test('strand beads are threaded on each strand, in order, with the cord through their centres', () => {
  const beads = [{ size: 4, material: 'silver-925', on: 'strands' }, { size: 5, shape: 'barrel', material: 'gold-18k-yellow', on: 'strands' }];
  const onBail = { layout: 'pendant', parts: [cab, { type: 'bezel', around: 's' }, { type: 'cord', thickness: 1.5, knots: 1, beads: beads.map(({ size, shape, material }) => ({ size, shape, material })) }] };
  for (const [type, built] of [['cord-loop', corded({ beads })], ['cord', buildModel(onBail)]]) {
    assert.deepEqual(built.errors, [], type);
    assert.deepEqual(built.construction, [], type);
    const strap = partOf(built, type);
    const found = metalMeshes(strap).filter((o) => o.geometry.type === 'LatheGeometry');
    assert.equal(found.length, 4, `${type}: two beads on each strand`);
    const cord = vertices(strap, (o) => o.material.metalness !== 1);
    for (const b of found) {
      const at = b.getWorldPosition(new THREE.Vector3());
      const d = Math.min(...cord.map((v) => v.distanceTo(at)));
      assert.ok(d < 0.75 + 0.35, `${type}: the cord passes ${d} mm from a bead's centre`);
    }
  }
});

test('a bead too small for the cord, too many beads and a stem bead on a plain cord are spec errors', () => {
  const small3 = corded({ beads: [{ size: 3 }] });
  assert.ok(small3.errors.some((e) => e.includes('bead 1: 3 mm is too small for two 1.5 mm strands (at least 4.5 mm)')), String(small3.errors));
  const thin = corded({ beads: [{ size: 2, on: 'strands' }] });
  assert.ok(thin.errors.some((e) => e.includes('bead 1: 2 mm is too small for a 1.5 mm cord (at least 2.25 mm)')), String(thin.errors));
  const many = corded({ beads: Array.from({ length: 13 }, () => ({ size: 6 })) });
  assert.ok(many.errors.some((e) => e.includes('at most 12 beads')));
  const stem = buildModel({ layout: 'pendant', parts: [cab, { type: 'cord', beads: [{ size: 6, on: 'stem' }] }] });
  assert.ok(stem.errors.some((e) => e.includes('bead 1') && e.includes('on must be one of strands')), String(stem.errors));
  const typo = corded({ beads: [{ size: 6, colour: 'red' }] });
  assert.ok(typo.errors.some((e) => e.includes('bead 1') && e.includes('unknown parameter colour')), String(typo.errors));
});

test('the whole view frames the strap and its closure in every layout', () => {
  for (const layout of ['necklace', 'pendant', 'ring', 'bracelet', 'earring']) assert.ok(framesWhole(layout, 'whole'), layout);
  assert.ok(catalog.views.includes('whole'));
  assert.deepEqual(viewFor('necklace', 'whole').dir.toArray(), [0, 0, 1]);
  const built = corded({ length: 600 });
  built.root.updateMatrixWorld(true);
  const close = frameOf(built.root), whole = frameOf(built.root, { whole: true });
  assert.ok(vertices(built.root).every((v) => whole.containsPoint(v)));
  const closure = vertices(closureOf(partOf(built, 'cord-loop')));
  assert.ok(closure.length > 0 && closure.every((v) => whole.containsPoint(v)) && !closure.some((v) => close.containsPoint(v)), 'only the whole view holds the closure');
});

test('a long closed chain keeps interlocking links', () => {
  const built = buildModel({ layout: 'necklace', parts: [donut, { type: 'chain-through', length: 900, link: 1.2 }] });
  assert.deepEqual(built.errors, []);
  const strap = partOf(built, 'chain-through');
  const closure = closureOf(strap);
  const links = [];
  strap.traverse((o) => { if (o.geometry?.type === 'TorusGeometry' && !inside(o, closure)) links.push(o.position); });
  const gaps = links.slice(1).map((p, i) => p.distanceTo(links[i]));
  const mean = gaps.reduce((a, b) => a + b, 0) / gaps.length;
  // Taut pitch of a 1.2 mm cable link is 0.70 mm; a chain stretched by the link cap would be looser.
  assert.ok(mean < 1.2 * 0.58 * 1.08, `links are ${mean} mm apart (${links.length} links)`);
});

test('a photo donut is built the same with a length, beads and a closure', () => {
  const sources = { S1: { aspect: 1, length_mm: 25, width_mm: 25, colour: '#3a8f5a', uv_box: [0, 0, 1, 1], outline: null, hole: { ratio: 0.24 } } };
  const model = (extra) => ({ layout: 'necklace', parts: [{ id: 'd', type: 'donut', material: { photo: 'S1' } }, { type: 'cord-loop', ...extra }] });
  const plain = buildModel(model({}), { photos: { S1: null }, sources });
  const full = buildModel(model({ length: 600, knot: 'flat', beads: [{ size: 6 }], closure: 'clasp' }), { photos: { S1: null }, sources });
  assert.deepEqual(full.errors, plain.errors);
  const stone = (b) => { let s = null; b.root.traverse((o) => { if (o.userData.stoneId !== undefined) s = o; }); return s; };
  const a = vertices(stone(plain)), c = vertices(stone(full));
  assert.ok(a.length > 0);
  assert.equal(a.length, c.length);
  assert.ok(a.every((v, i) => v.distanceTo(c[i]) < 1e-9), 'the stone is built the same');
});
