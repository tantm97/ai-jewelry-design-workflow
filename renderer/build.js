// Turns a concept's model (the design spec) into a three.js object tree. No DOM needed, so the
// node tests can build every example.
import * as THREE from 'three';
import catalog from './parts.json' with { type: 'json' };
import { createMaterials, isMetal } from './materials.js';
import { buildPart, suggestion, FINDING_TYPES, STONE_TYPES, THREAD_TYPES } from './parts.js';
import { arrange } from './layouts.js';
import { checkConstruction } from './check.js';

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
  const MODEL_KEYS = ['layout', 'metal', 'orientation', 'parts'];
  for (const key of Object.keys(model)) {
    if (!MODEL_KEYS.includes(key)) error(`model: unknown key ${key}${suggestion(key, MODEL_KEYS, 'a model has')}`);
  }
  const layout = catalog.layouts.includes(model.layout) ? model.layout : (error(`layout must be one of ${catalog.layouts.join(', ')}`), 'pendant');
  let metal = model.metal ?? 'gold-18k-yellow';
  if (!isMetal(metal)) { error(`metal must be one of ${catalog.metals.join(', ')}`); metal = 'gold-18k-yellow'; }
  const ctx = {
    stones: new Map(),
    material: createMaterials(opts.photos ?? {}, error),
    photos: opts.photos ?? {},
    metal,
    error,
    sources: opts.sources ?? {},
    orientation: model.orientation === 'east-west' ? 'east-west' : 'north-south',
    reads: new Map(), // part type -> the parameter names its builder read (tests compare with the catalogue)
  };
  if (model.orientation !== undefined) {
    if (!['north-south', 'east-west'].includes(model.orientation)) error(`model: orientation must be one of north-south, east-west, got ${JSON.stringify(model.orientation)}`);
    else if (!['ring', 'bangle', 'bracelet'].includes(layout)) error(`model: orientation has no effect with layout ${layout} (rings, bangles and bracelets only); remove it`);
  }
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
    // The part's index rides along without becoming one of its parameters.
    if (FINDING_TYPES.includes(p.type)) { findingParts.push(Object.defineProperty({ ...p }, 'index', { value: i })); return; }
    const obj = buildPart(p, i, ctx);
    if (obj) setting.add(obj);
  });
  const arranged = arrange(layout, setting, findingParts, ctx);
  root.add(arranged.root);
  root.updateMatrixWorld(true);
  const pieces = [];
  setting.children.forEach((o) => pieces.push({ label: o.userData.partLabel ?? 'part', object: o, stone: o.userData.stoneId !== undefined, group: catalog.parts[o.userData.partType]?.group }));
  arranged.root.children.forEach((o) => { if (o.userData.partLabel) pieces.push({ label: o.userData.partLabel, object: o, group: THREAD_TYPES.includes(o.userData.partType) ? 'thread' : 'finding', oneBody: THREAD_TYPES.includes(o.userData.partType) || ['chain', 'cord', 'bracelet-chain'].includes(o.userData.partType) }); });
  // Parts in spec order: the first stone is the main stone.
  const at = (p) => Number(/^part (\d+)/.exec(p.label)?.[1] ?? Infinity);
  pieces.sort((a, b) => at(a) - at(b));
  const construction = opts.check === false ? [] : checkConstruction(pieces);
  return { root, errors, construction, viewKind: arranged.view, stones: ctx.stones, layout, wrist: arranged.root.userData.wrist ?? null, reads: ctx.reads };
}

/**
 * What a concept's stones are made of, for honest captions: the photo sources it uses and the
 * presets that simulate a stone. Only stone parts count; a source of the project that the concept does
 * not use is never named.
 */
export function stoneDisclosure(model) {
  const photos = new Set();
  const presets = new Set();
  const parts = Array.isArray(model?.parts) ? model.parts : [];
  for (const p of parts) {
    if (!p || !STONE_TYPES.includes(p.type)) continue;
    const m = p.material;
    if (m && typeof m === 'object' && typeof m.photo === 'string') photos.add(m.photo);
    else if (typeof m === 'string') presets.add(m);
    else if (m === undefined && p.type !== 'faceted') presets.add('jade-apple-green');
    else if (m === undefined) presets.add('diamond');
  }
  return { photos: [...photos], presets: [...presets] };
}

/** One-line caption note for a render. */
export function captionNote(model) {
  const { photos, presets } = stoneDisclosure(model);
  const parts = [];
  if (photos.length) parts.push(`stone from photo ${photos.join(', ')} · lighting, rim and unseen sides reconstructed`);
  if (presets.length) parts.push(`simulated stone (${presets.join(', ')}) · conceptual visualisation`);
  return parts.length ? parts.join(' · ') : 'conceptual visualisation';
}
