import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import * as THREE from 'three';
import { buildModel, catalog } from '../renderer/build.js';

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
