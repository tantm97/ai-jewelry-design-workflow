// Turns a concept's model (the design spec) into a three.js object tree. No DOM needed, so the
// node tests can build every example.
import * as THREE from 'three';
import catalog from './parts.json' with { type: 'json' };
import { createMaterials, isMetal } from './materials.js';
import { buildPart, FINDING_TYPES } from './parts.js';
import { arrange } from './layouts.js';

export { catalog };

/**
 * @param {object} model  concept.model
 * @param {{photos?: Record<string, THREE.Texture|null>, sources?: Record<string, object>}} opts
 * @returns {{ root: THREE.Group, errors: string[], viewKind: string, stones: Map<string, object> }}
 */
export function buildModel(model, opts = {}) {
  const errors = [];
  const error = (m) => errors.push(m);
  const root = new THREE.Group();
  if (!model || typeof model !== 'object' || Array.isArray(model)) {
    error('model must be an object with layout and parts');
    return { root, errors, viewKind: 'hanging', stones: new Map() };
  }
  const layout = catalog.layouts.includes(model.layout) ? model.layout : (error(`layout must be one of ${catalog.layouts.join(', ')}`), 'pendant');
  let metal = model.metal ?? 'gold-18k-yellow';
  if (!isMetal(metal)) { error(`metal must be one of ${catalog.metals.join(', ')}`); metal = 'gold-18k-yellow'; }
  const ctx = {
    stones: new Map(),
    material: createMaterials(opts.photos ?? {}, error),
    metal,
    error,
    sources: opts.sources ?? {},
    orientation: model.orientation === 'east-west' ? 'east-west' : 'north-south',
  };
  const parts = Array.isArray(model.parts) ? model.parts : (error('parts must be a list'), []);
  const setting = new THREE.Group();
  const findingParts = [];
  const ids = new Set();
  parts.forEach((p, i) => {
    if (!p || typeof p !== 'object' || typeof p.type !== 'string') { error(`part ${i + 1}: needs a type`); return; }
    if (p.id !== undefined) {
      if (typeof p.id !== 'string' || ids.has(p.id)) error(`part ${i + 1}: id must be a unique string`);
      ids.add(p.id);
    }
    if (FINDING_TYPES.includes(p.type)) { findingParts.push(p); return; }
    const obj = buildPart(p, i, ctx);
    if (obj) setting.add(obj);
  });
  const arranged = arrange(layout, setting, findingParts, ctx);
  root.add(arranged.root);
  return { root, errors, viewKind: arranged.view, stones: ctx.stones, layout };
}
