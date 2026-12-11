// Builders for stone, setting and ornament parts. Each builder reads its parameters through a
// checked reader, reports bad values through ctx.error, and returns an Object3D in the setting's
// coordinates (millimetres, the stone faces +Z). Findings are built in layouts.js.
import * as THREE from 'three';
import catalog from './parts.json' with { type: 'json' };
import { meleeSpec } from './materials.js';
import {
  outline, offset, atClock, bounds2, shapeOf, planarUV, domeGeometry, facetedGeometry, tube,
  leafGeometry, spiralPoints, perimeter, resample, normalAt, ringSurface, ringSlice, domeRings, slabRings,
} from './geometry.js';

const DEG = Math.PI / 180;

/** Edit distance between two short words, a swap of neighbouring letters counting once ("hieght"). */
function editDistance(a, b) {
  const d = Array.from({ length: a.length + 1 }, (_, i) => Array.from({ length: b.length + 1 }, (_, j) => (i === 0 ? j : j === 0 ? i : 0)));
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
    }
  }
  return d[a.length][b.length];
}

/** "; did you mean x?" for the nearest of `known` within two edits, else the list of what is taken. */
export function suggestion(word, known, what) {
  let best = null, bestD = 3;
  for (const k of known) {
    const d = editDistance(String(word).toLowerCase(), k.toLowerCase());
    if (d < bestD && d < String(word).length) { best = k; bestD = d; }
  }
  if (best) return `; did you mean ${best}?`;
  return known.length ? ` (${what}: ${known.join(', ')})` : '';
}

/** Checked parameter reader for one part. It records every key it is asked for (`read`). */
export function reader(part, label, error) {
  const read = new Set(['type', 'id']);
  return {
    read,
    /** The raw value of a key that is checked elsewhere (material, gem, around, bead). */
    raw(name) {
      read.add(name);
      return part[name];
    },
    num(name, def, min, max) {
      read.add(name);
      const v = part[name];
      if (v === undefined) return def;
      if (typeof v !== 'number' || !Number.isFinite(v) || v < min || v > max) {
        error(`${label}: ${name} must be a number from ${min} to ${max}, got ${JSON.stringify(v)}`);
        return def;
      }
      return v;
    },
    int(name, def, min, max) {
      const v = this.num(name, def, min, max);
      return Math.round(v);
    },
    str(name, def, allowed) {
      read.add(name);
      const v = part[name];
      if (v === undefined) return def;
      if (typeof v !== 'string' || (allowed && !allowed.includes(v))) {
        error(`${label}: ${name} must be ${allowed ? `one of ${allowed.join(', ')}` : 'a string'}, got ${JSON.stringify(v)}`);
        return def;
      }
      return v;
    },
    bool(name, def) {
      read.add(name);
      const v = part[name];
      if (v === undefined) return def;
      if (typeof v !== 'boolean') { error(`${label}: ${name} must be true or false`); return def; }
      return v;
    },
    vec(name) {
      read.add(name);
      const v = part[name];
      if (v === undefined) return null;
      if (!Array.isArray(v) || v.length !== 3 || !v.every((x) => typeof x === 'number' && Number.isFinite(x) && Math.abs(x) <= 500)) {
        error(`${label}: ${name} must be [x, y, z] in mm (or degrees), each within ±500`);
        return null;
      }
      return new THREE.Vector3(...v);
    },
  };
}

/**
 * After a part is built: reports every key of the part that nothing read, and records the keys read
 * for its type in `ctx.reads`. A key the catalogue lists for the type but that this placement did not
 * read (position on a leaf placed around a stone) is "not used"; any other key is unknown.
 */
export function finishPart(part, r, label, ctx, type = part.type, known = catalog.parts[type]?.params ?? []) {
  if (ctx.reads) {
    const set = ctx.reads.get(type) ?? new Set();
    r.read.forEach((k) => { if (k !== 'type' && k !== 'id') set.add(k); });
    ctx.reads.set(type, set);
  }
  for (const key of Object.keys(part)) {
    if (r.read.has(key)) continue;
    if (known.includes(key)) ctx.error(`${label}: ${key} is not used in this placement (it has no effect; remove it)`);
    else ctx.error(`${label}: unknown parameter ${key}${suggestion(key, known, `${type} reads`)}`);
  }
}

function mesh(geometry, material) {
  const m = new THREE.Mesh(geometry, material);
  m.castShadow = true;
  m.receiveShadow = true;
  return m;
}

function applyTransform(obj, r) {
  const pos = r.vec('position');
  const rot = r.vec('rotation');
  if (pos) obj.position.add(pos);
  if (rot) obj.rotation.set(rot.x * DEG, rot.y * DEG, rot.z * DEG);
}

// ---------- stones ----------

const CUT_SHAPE = { round: 'round', oval: 'oval', pear: 'pear', marquise: 'marquise', cushion: 'cushion', emerald: 'octagon', princess: 'rectangle' };

function stoneSize(part, r, ctx, defLength, defWidth) {
  const photo = part.material && typeof part.material === 'object' ? part.material.photo : null;
  const src = photo && Object.hasOwn(ctx.sources, photo) ? ctx.sources[photo] : null;
  let length = r.num('length', NaN, 0.5, 300);
  let width = r.num('width', NaN, 0.5, 300);
  if (src && (Number.isNaN(length) || Number.isNaN(width))) {
    const aspect = src.aspect || 1; // width / length
    if (Number.isNaN(length) && Number.isNaN(width)) {
      length = src.length_mm ?? defLength;
      width = src.width_mm ?? length * aspect;
    } else if (Number.isNaN(length)) length = width / aspect;
    else width = length * aspect;
  }
  if (Number.isNaN(length)) length = defLength;
  if (Number.isNaN(width)) width = Number.isNaN(defWidth) ? length : defWidth;
  return { length, width, src };
}

function stoneShape(part, r, src) {
  const def = src ? 'photo' : 'oval';
  const shape = r.str('shape', def, ['oval', 'round', 'pear', 'marquise', 'cushion', 'rectangle', 'octagon', 'photo']);
  return shape;
}

function registerStone(ctx, part, obj, record) {
  const id = part.id ?? `stone${ctx.stones.size + 1}`;
  record.object = obj;
  ctx.stones.set(id, record);
  obj.userData.stoneId = id;
  return obj;
}

/** A photo with a hole keeps the flat cut-out treatment, whose alpha cuts the hole. */
const solidPhoto = (src) => src && !src.hole_ratio;

const builders = {};

/**
 * A photo stone as a rounded solid. The face shows the photo as photographed (unlit, planar); the side
 * and back were never photographed: they take the colour of the photo's rim at the same outline point
 * and are lit as polished stone. Between the two the photo fades out over the side.
 */
function photoSolid(part, src, ctx, solid, pts, width, length) {
  const { photo } = part.material;
  const { rings, face, fade, back, caps } = solid;
  const n = pts.length;
  const box = new THREE.Box2(new THREE.Vector2(-width / 2, -length / 2), new THREE.Vector2(width / 2, length / 2));
  const g = planarUV(ringSurface(rings, caps), box, src.uv_box);
  const fill = src.colour ?? '#5f8f6a';
  const count = g.attributes.position.count;

  const fadeGeo = ringSlice(g.clone().setAttribute('color', new THREE.BufferAttribute(Float32Array.from({ length: count * 4 }, (_, k) => {
    if (k % 4 < 3) return 1;
    const t = Math.min(1, Math.max(0, (Math.floor((k >> 2) / n) - face) / (fade - face)));
    return 1 - t * t * (3 - 2 * t);
  }), 4)), n, face, fade);

  // Side: every ring looks up the photo at the same outline point, 8 % inside the rim.
  const rim = pts.map((p) => p.clone().multiplyScalar(0.92));
  const sideGeo = g.clone();
  const flat = new THREE.BufferGeometry();
  flat.setAttribute('position', new THREE.Float32BufferAttribute(Array.from({ length: count }, (_, i) => [rim[i % n].x, rim[i % n].y, 0]).flat(), 3));
  sideGeo.setAttribute('uv', planarUV(flat, box, src.uv_box).attributes.uv);
  const colours = rimColours(ctx.photos?.[photo]?.image, src.uv_box, pts, box);
  if (colours) {
    const col = new Float32Array(count * 4);
    for (let i = 0; i < count; i++) {
      const ring = Math.floor(i / n);
      const c = ring > back ? colours.mean
        : colours.near[i % n].clone().lerp(colours.far[i % n], Math.min(1, Math.max(0, (ring - face) / (back - face))));
      col.set([c.r, c.g, c.b, 1], i * 4);
    }
    sideGeo.setAttribute('color', new THREE.BufferAttribute(col, 4));
  }
  const m = new THREE.Group();
  const over = mesh(fadeGeo, ctx.material({ photo, fill, fade: true }));
  over.castShadow = over.receiveShadow = false;
  over.userData.overlay = true; // drawn over the side under it: not a surface of its own (construction check)
  m.add(
    mesh(ringSlice(g, n, -1, face), ctx.material({ photo, fill })),
    mesh(ringSlice(sideGeo, n, face, null), ctx.material(colours ? { color: fill, kind: 'stone-rim' } : { photo, fill, lit: true })),
    over,
  );
  return m;
}

builders.cabochon = (part, r, ctx) => {
  const { length, width, src } = stoneSize(part, r, ctx, 18, NaN);
  const shape = stoneShape(part, r, src);
  const height = r.num('height', src?.height_mm ?? Math.min(length, width) * 0.4, 0.3, 100);
  const pts = outline(shape === 'round' ? 'oval' : shape, shape === 'round' ? width : width, shape === 'round' ? width : length, 128, src?.outline);
  if (solidPhoto(src)) {
    const solid = domeRings(pts, height, height * 0.08);
    const len = shape === 'round' ? width : length;
    return registerStone(ctx, part, photoSolid(part, src, ctx, solid, pts, width, len), { outline: pts, width, length: len, back: -height * 0.08, girdle: 0, top: height, kind: 'cabochon', surface: solid.surface, rimZ: solid.rimZ });
  }
  const g = domeGeometry(pts, height, height * 0.08);
  planarUV(g, bounds2(pts), src?.uv_box);
  const m = mesh(g, ctx.material(part.material, 'jade-apple-green'));
  return registerStone(ctx, part, m, { outline: pts, width, length: shape === 'round' ? width : length, back: -height * 0.08, girdle: 0, top: height, kind: 'cabochon' });
};

builders.plaque = (part, r, ctx) => {
  const { length, width, src } = stoneSize(part, r, ctx, 40, 26);
  const shape = r.str('shape', src ? 'photo' : 'rectangle', ['oval', 'round', 'pear', 'marquise', 'cushion', 'rectangle', 'octagon', 'photo']);
  const thickness = r.num('thickness', 5, 0.5, 60);
  const corner = r.num('corner', Math.min(thickness * 0.35, 2), 0, 20);
  const pts = outline(shape, width, length, 160, src?.outline);
  if (solidPhoto(src)) {
    const solid = slabRings(pts, thickness, corner);
    return registerStone(ctx, part, photoSolid(part, src, ctx, solid, pts, width, length), { outline: pts, width, length, back: 0, girdle: thickness / 2, top: thickness, kind: 'plaque', surface: solid.surface, rimZ: solid.rimZ });
  }
  const inner = offset(pts, -corner);
  const g = new THREE.ExtrudeGeometry(shapeOf(inner), { depth: Math.max(0.01, thickness - 2 * corner), bevelEnabled: corner > 0, bevelThickness: corner, bevelSize: corner, bevelSegments: 8, curveSegments: 48 });
  g.translate(0, 0, corner);
  planarUV(g, bounds2(pts), src?.uv_box);
  const m = mesh(g, ctx.material(part.material, 'jade-apple-green'));
  return registerStone(ctx, part, m, { outline: pts, width, length, back: 0, girdle: thickness / 2, top: thickness, kind: 'plaque' });
};

/**
 * Splits a non-indexed geometry in two: triangles facing the viewer (the photographed side, including
 * the gently rounded front edge) and everything else. Separate meshes rather than material groups, so
 * every renderer (raster or path traced) keeps the photo on the face only.
 */
function splitByFacing(g) {
  const pos = g.attributes.position;
  const keep = { front: [], rest: [] };
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
  const n = new THREE.Vector3();
  for (let i = 0; i + 2 < pos.count; i += 3) {
    a.fromBufferAttribute(pos, i); b.fromBufferAttribute(pos, i + 1); c.fromBufferAttribute(pos, i + 2);
    n.subVectors(c, b).cross(new THREE.Vector3().subVectors(a, b)).normalize();
    // Steep faces would stretch the photo's outermost ring (edge glare, background fringe).
    (n.z > 0.55 ? keep.front : keep.rest).push(i, i + 1, i + 2);
  }
  const part = (list) => {
    const out = new THREE.BufferGeometry();
    for (const [name, attr] of Object.entries(g.attributes)) {
      const arr = new attr.array.constructor(list.length * attr.itemSize);
      list.forEach((v, k) => { for (let d = 0; d < attr.itemSize; d++) arr[k * attr.itemSize + d] = attr.array[v * attr.itemSize + d]; });
      out.setAttribute(name, new THREE.BufferAttribute(arr, attr.itemSize, attr.normalized));
    }
    return out;
  };
  return { front: part(keep.front), rest: part(keep.rest) };
}

/**
 * Donut (peace buckle, bi) by revolving its bar section about Z: a rounded rectangle from the hole to
 * the rim, the faces slightly domed. Returns the geometry; z runs from 0 (back) to `thickness`.
 */
function donutGeometry(outer, inner, thickness, round, segments = 160) {
  const R = outer / 2, h = inner / 2, T = thickness, c = round;
  const dome = T * 0.02;
  const prof = [];
  const arc = (cx, cz, a0, a1, n = 10) => {
    for (let i = 0; i <= n; i++) {
      const a = a0 + ((a1 - a0) * i) / n;
      prof.push(new THREE.Vector2(cx + c * Math.cos(a), cz + c * Math.sin(a)));
    }
  };
  const face = (z0, sign) => {
    // Gently domed face between the two corners (highest mid-bar).
    for (let i = 1; i < 12; i++) {
      const u = i / 12;
      const x = h + c + (R - h - 2 * c) * u;
      prof.push(new THREE.Vector2(x, z0 + sign * dome * Math.sin(Math.PI * u)));
    }
  };
  // Counter-clockwise in (radius, z) starting on the hole wall: hole wall up, front face out, rim
  // down, back face in.
  arc(h + c, T - c, Math.PI, Math.PI / 2);
  face(T, 1);
  arc(R - c, T - c, Math.PI / 2, 0);
  arc(R - c, c, 0, -Math.PI / 2);
  for (let i = 11; i >= 1; i--) {
    const u = i / 12;
    prof.push(new THREE.Vector2(h + c + (R - h - 2 * c) * u, -dome * Math.sin(Math.PI * u)));
  }
  arc(h + c, c, -Math.PI / 2, -Math.PI);
  prof.push(prof[0].clone());
  const g = new THREE.LatheGeometry(prof.reverse(), segments);
  g.rotateX(Math.PI / 2); // lathe axis Y -> Z; profile height becomes z
  return g.toNonIndexed();
}

builders.donut = (part, r, ctx) => {
  const photo = part.material && typeof part.material === 'object' ? part.material.photo : null;
  const src = photo && Object.hasOwn(ctx.sources, photo) ? ctx.sources[photo] : null;
  const outer = r.num('outer', src?.length_mm ?? 30, 2, 300);
  const inner = r.num('inner', src?.hole_ratio ? outer * src.hole_ratio : outer * 0.36, 0.5, outer * 0.9);
  const thickness = r.num('thickness', 6, 0.5, 60);
  const round = Math.min(thickness * 0.45, ((outer - inner) / 2) * 0.45);
  const pts = outline('round', outer, outer, 160);
  const g = donutGeometry(outer, inner, thickness, round);
  const box = bounds2(pts);
  planarUV(g, box, src?.uv_box);
  const fill = src?.colour ?? '#5f8f6a';
  let m;
  if (src) {
    // The face shows the photo as photographed (unlit). The rounded edge and the bore were never
    // photographed: they take, at each angle, the photo's own colour just inside the rim or just
    // outside the hole, and are lit like polished stone.
    const { front, rest } = splitByFacing(g);
    m = new THREE.Group();
    const img = ctx.photos?.[photo]?.image;
    const ringFrom = ringSampler(img, src.uv_box);
    if (ringFrom) {
      // Browser: per-angle colours averaged over a band of the photo (glare excluded) → smooth edge.
      vertexRimColours(rest, outer / 2, inner / 2, ringFrom);
      m.add(mesh(front, ctx.material({ photo, fill })), mesh(rest, ctx.material({ color: fill, kind: 'stone-rim' })));
    } else {
      rimUV(rest, outer / 2, inner / 2, box, src.uv_box);
      m.add(mesh(front, ctx.material({ photo, fill })), mesh(rest, ctx.material({ photo, fill, lit: true })));
    }
  } else {
    m = mesh(g, ctx.material(part.material, 'jade-apple-green'));
  }
  return registerStone(ctx, part, m, {
    outline: pts, width: outer, length: outer, back: 0, girdle: thickness / 2, top: thickness, kind: 'donut',
    hole: { axis: 'z', radius: inner / 2, outer: outer / 2, depth: thickness, z0: 0, round },
  });
};

/** The pixels of a decoded image ({ data, width, height }, RGBA), or null without one (tests). */
function imagePixels(image) {
  if (!image || typeof document === 'undefined' || !image.width) return null;
  const c = document.createElement('canvas');
  c.width = image.width; c.height = image.height;
  const g = c.getContext('2d', { willReadFrequently: true });
  g.drawImage(image, 0, 0);
  return g.getImageData(0, 0, c.width, c.height);
}

/**
 * The photo's colour just inside the rim (80 to 94 % of the way out) at each outline point, without its
 * brightest fifth (glare): `near` smoothed a little along the outline, `far` widely, `mean` over all.
 * Linear colours; null without a decoded image.
 */
function rimColours(image, uvBox, pts, box) {
  const img = imagePixels(image);
  if (!img) return null;
  const [l, t, r, b] = Array.isArray(uvBox) ? uvBox : [0, 0, 1, 1];
  const size = box.getSize(new THREE.Vector2());
  const n = pts.length;
  const samples = pts.map((p) => {
    const px = [];
    for (let k = 0; k < 8; k++) {
      const f = 0.8 + 0.02 * k;
      const x = Math.round((l + (r - l) * ((p.x * f - box.min.x) / size.x)) * img.width - 0.5);
      const y = Math.round((t + (b - t) * ((box.max.y - p.y * f) / size.y)) * img.height - 0.5);
      const i = (y * img.width + x) * 4;
      if (x >= 0 && y >= 0 && x < img.width && y < img.height && img.data[i + 3] >= 200) px.push([img.data[i], img.data[i + 1], img.data[i + 2]]);
    }
    return px;
  });
  if (!samples.some((px) => px.length)) return null;
  const average = (px) => {
    px.sort((p, q) => (p[0] + p[1] + p[2]) - (q[0] + q[1] + q[2]));
    const keep = px.slice(0, Math.ceil(px.length * 0.8));
    const [cr, cg, cb] = [0, 1, 2].map((d) => keep.reduce((s, p) => s + p[d], 0) / keep.length / 255);
    return new THREE.Color().setRGB(cr, cg, cb, THREE.SRGBColorSpace);
  };
  const mean = average(samples.flat());
  const local = samples.map((_, i) => {
    const px = [-2, -1, 0, 1, 2].flatMap((d) => samples[(i + d + n) % n]);
    return px.length ? average(px) : mean;
  });
  const smooth = (sigma) => local.map((_, i) => {
    const c = new THREE.Color(0, 0, 0);
    const reach = Math.ceil(sigma * 2.5);
    let sum = 0;
    for (let d = -reach; d <= reach; d++) {
      const w = Math.exp(-(d * d) / (2 * sigma * sigma)), q = local[(((i + d) % n) + n) % n];
      c.r += q.r * w; c.g += q.g * w; c.b += q.b * w; sum += w;
    }
    return c.multiplyScalar(1 / sum);
  });
  return { near: smooth(n * 0.015), far: smooth(n * 0.06), mean };
}

/**
 * Samples a photo stone's colours on rings: returns (fromFrac, toFrac, angle) => THREE.Color (linear),
 * averaging the band between the two radii (fractions of the stone's half-size) over a small angular
 * window and dropping its brightest fifth (specular glare). Null without a decoded image (tests).
 */
function ringSampler(image, uvBox) {
  const c = imagePixels(image);
  if (!c) return null;
  const { data } = c;
  const [l, t, r, b] = Array.isArray(uvBox) ? uvBox : [0, 0, 1, 1];
  const cx = ((l + r) / 2) * c.width, cy = ((t + b) / 2) * c.height;
  const hx = ((r - l) / 2) * c.width, hy = ((b - t) / 2) * c.height;
  const cache = new Map();
  return (f0, f1, angle) => {
    const key = `${f0}:${f1}:${Math.round(angle * 60)}`;
    if (cache.has(key)) return cache.get(key);
    const px = [];
    for (let k = 0; k < 9; k++) {
      const a = angle + (k - 4) * 0.02;
      for (let j = 0; j < 8; j++) {
        const f = f0 + ((f1 - f0) * j) / 7;
        const x = Math.round(cx + Math.cos(a) * f * hx), y = Math.round(cy - Math.sin(a) * f * hy);
        if (x < 0 || y < 0 || x >= c.width || y >= c.height) continue;
        const i = (y * c.width + x) * 4;
        if (data[i + 3] < 200) continue;
        px.push([data[i], data[i + 1], data[i + 2]]);
      }
    }
    px.sort((p, q) => (p[0] + p[1] + p[2]) - (q[0] + q[1] + q[2]));
    const keep = px.slice(0, Math.max(1, Math.floor(px.length * 0.8)));
    const avg = keep.reduce((s2, p) => [s2[0] + p[0], s2[1] + p[1], s2[2] + p[2]], [0, 0, 0]).map((v) => v / keep.length / 255);
    const col = new THREE.Color().setRGB(avg[0], avg[1], avg[2], THREE.SRGBColorSpace);
    cache.set(key, col);
    return col;
  };
}

/**
 * How far a point at radius `rho` of a donut (hole radius h, outer radius R) is from the hole towards
 * the rim, 0 to 1: the bore and its rounded edge are 0, the rim and its edge 1, and the back between
 * them changes smoothly (a hard switch at mid-bar drew a sawtooth ring along the triangles there).
 */
export function barBlend(rho, R, h) {
  return THREE.MathUtils.smoothstep((rho - h) / Math.max(1e-6, R - h), 0.2, 0.8);
}

/** Vertex colours for a donut's edge (outer band of the photo), bore (band round the hole) and back. */
export function vertexRimColours(g, R, h, ringFrom) {
  const pos = g.attributes.position;
  // RGBA (itemSize 4): the path tracer's geometry merge mishandles 3-component colours (they come out
  // black); raster rendering reads either.
  const col = new Float32Array(pos.count * 4);
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i);
    const rho = Math.hypot(x, y);
    const a = Math.atan2(y, x);
    const inner = ringFrom(Math.min(0.95, (h / R) * 1.15), Math.min(0.98, (h / R) * 1.6), a);
    const c = inner.clone().lerp(ringFrom(0.72, 0.92, a), barBlend(rho, R, h));
    col[i * 4] = c.r; col[i * 4 + 1] = c.g; col[i * 4 + 2] = c.b; col[i * 4 + 3] = 1;
  }
  g.setAttribute('color', new THREE.BufferAttribute(col, 4));
}

/** UVs for a donut's edge and bore: the photo at the same angle, 6 % inside the rim or 12 % outside the hole. */
function rimUV(g, R, h, box, imageBox) {
  const pos = g.attributes.position;
  const tmp = new THREE.BufferGeometry();
  const sampled = new Float32Array(pos.count * 3);
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i);
    const rho = Math.hypot(x, y) || 1;
    const target = THREE.MathUtils.lerp(Math.min(h * 1.12, (R + h) / 2), R * 0.94, barBlend(rho, R, h));
    sampled[i * 3] = (x / rho) * target;
    sampled[i * 3 + 1] = (y / rho) * target;
  }
  tmp.setAttribute('position', new THREE.BufferAttribute(sampled, 3));
  planarUV(tmp, box, imageBox);
  g.setAttribute('uv', tmp.attributes.uv);
}

builders.bead = (part, r, ctx) => {
  const d = r.num('diameter', 10, 1, 60);
  const g = new THREE.SphereGeometry(d / 2, 64, 48);
  const pts = outline('round', d, d, 96);
  planarUV(g, bounds2(pts));
  const m = mesh(g, ctx.material(part.material, 'jade-apple-green'));
  // Beads are drilled through along X (side to side).
  const hd = r.num('hole', Math.min(1.2, d * 0.14), 0.3, d * 0.6);
  return registerStone(ctx, part, m, {
    outline: pts, width: d, length: d, back: -d / 2, girdle: 0, top: d / 2, kind: 'bead',
    hole: { axis: 'x', radius: hd / 2, outer: d / 2, depth: d, z0: -d / 2, round: 0 },
  });
};

builders.faceted = (part, r, ctx) => {
  const cut = r.str('cut', 'round', Object.keys(CUT_SHAPE));
  const width = r.num('width', 6, 0.5, 100);
  const length = cut === 'round' || cut === 'princess' ? r.num('length', width, 0.5, 100) : r.num('length', width * 1.35, 0.5, 100);
  const depth = r.num('depth', Math.min(width, length) * 0.6, 0.3, 100);
  const pts = outline(CUT_SHAPE[cut], width, length, 128);
  const facets = cut === 'princess' || cut === 'emerald' ? 8 : 16;
  const crown = depth * 0.3, pavilion = depth * 0.7;
  const g = facetedGeometry(pts, crown, pavilion, facets);
  const m = mesh(g, ctx.material(part.material, 'diamond'));
  return registerStone(ctx, part, m, { outline: pts, width, length, back: -pavilion, girdle: 0, top: crown, kind: 'faceted' });
};

// ---------- parts around a stone ----------

function around(part, r, ctx, label) {
  const id = r.raw('around') ?? [...ctx.stones.keys()][0];
  const stone = id !== undefined ? ctx.stones.get(id) : undefined;
  if (!stone) {
    ctx.error(`${label}: around must name a stone defined earlier${id ? `, ${id} is not one` : ''}`);
    return null;
  }
  return stone;
}

/** Group that follows the stone's position and rotation. */
function follow(stone) {
  const g = new THREE.Group();
  g.position.copy(stone.object.position);
  g.rotation.copy(stone.object.rotation);
  return g;
}

function metalOf(part, ctx) {
  return ctx.material(part.material, ctx.metal);
}

function wall(outer, inner, z0, height, material, bevel = 0.12) {
  const g = new THREE.ExtrudeGeometry(shapeOf(outer, inner), { depth: Math.max(0.01, height - 2 * bevel), bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 3, curveSegments: 64 });
  g.translate(0, 0, z0 + bevel);
  return mesh(g, material);
}

/** Bezel wall round a stone with a known surface: upright to the girdle, then closing onto the stone. */
function lipGeometry(s, thickness, base, topZ) {
  const gap = 0.03;
  const closeTo = Math.max(s.rimZ, s.girdle + (s.top - s.girdle) * 0.5); // a higher wall stands upright from here
  const inner = (z) => offset(s.surface(Math.min(Math.max(z, s.girdle), closeTo)), gap);
  // The wall thins to 70 % at a lip that closes over the stone.
  const tipW = topZ > s.girdle ? thickness * 0.7 : thickness;
  const r = Math.min(tipW / 2, (topZ - base) * 0.45);
  const lipZ = topZ - r;
  const width = (z) => thickness + (tipW - thickness) * Math.min(1, Math.max(0, (z - s.girdle) / Math.max(0.01, lipZ - s.girdle)));
  const outer = (z) => offset(inner(z), width(z));
  const at = (pts, z) => pts.map((p) => new THREE.Vector3(p.x, p.y, z));
  const heights = [base + 0.08];
  for (let i = 0; i <= 10; i++) {
    const z = Math.min(s.girdle, lipZ) + (Math.max(0, lipZ - s.girdle) * i) / 10;
    if (z > heights[heights.length - 1] + 0.01) heights.push(z);
  }
  const rings = heights.map((z) => at(inner(z), z));
  const [a, b] = [inner(lipZ), outer(lipZ)];
  for (let i = 1; i < 10; i++) {
    const t = (i / 10) * Math.PI;
    rings.push(at(a.map((p, k) => p.clone().lerp(b[k], (1 - Math.cos(t)) / 2)), lipZ + r * Math.sin(t)));
  }
  heights.slice().reverse().forEach((z) => rings.push(at(outer(z), z)));
  const foot = inner(base);
  rings.push(at(offset(foot, thickness - 0.08), base), at(offset(foot, 0.08), base));
  return ringSurface(rings);
}

builders.bezel = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const thickness = r.num('thickness', 0.8, 0.2, 6);
  const height = r.num('height', (s.rimZ ?? s.girdle + (s.top - s.girdle) * 0.3) - s.back + 0.6, 0.3, 60);
  const base = s.back - 0.6;
  const g = follow(s);
  if (s.surface) {
    g.add(mesh(lipGeometry(s, thickness, base, base + height), metalOf(part, ctx)));
    return g;
  }
  g.add(wall(offset(s.outline, thickness + 0.05), offset(s.outline, 0.05), base, height, metalOf(part, ctx)));
  return g;
};

builders['back-plate'] = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const thickness = r.num('thickness', 0.7, 0.2, 6);
  const margin = r.num('margin', 0.6, -5, 20);
  const g = follow(s);
  const geo = new THREE.ExtrudeGeometry(shapeOf(offset(s.outline, margin)), { depth: thickness, bevelEnabled: true, bevelThickness: 0.1, bevelSize: 0.1, bevelSegments: 2, curveSegments: 64 });
  geo.translate(0, 0, s.back - thickness - 0.05);
  g.add(mesh(geo, metalOf(part, ctx)));
  return g;
};

builders.prongs = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const count = r.int('count', s.kind === 'faceted' && s.width === s.length ? 6 : 4, 2, 12);
  const style = r.str('style', 'claw', ['claw', 'round', 'double']);
  const t = r.num('thickness', Math.max(0.5, Math.min(s.width, s.length) * 0.06), 0.2, 4);
  const start = r.num('start', count === 4 ? 45 : 0, -360, 360);
  const mat = metalOf(part, ctx);
  const g = follow(s);
  const tipZ = s.girdle + (s.top - s.girdle) * 0.3;
  const baseZ = s.back - 1.5;
  // Where the stone's surface is known the prongs rise from a smaller base rail, follow the stone's
  // side, pressed slightly in, and bend over its edge.
  const foot = 1 - Math.min(0.4, 4 / Math.min(s.width, s.length));
  const onSurface = (index, n) => {
    const at = (d, z) => { const p = s.surface(z)[index]; return new THREE.Vector3(p.x + n.x * d, p.y + n.y * d, z); };
    const high = s.kind === 'plaque' ? s.rimZ + (s.top - s.rimZ) * 0.4 : s.rimZ;
    const b = s.outline[index];
    const path = [new THREE.Vector3(b.x * foot, b.y * foot, baseZ), at(t * 0.42, s.girdle)];
    for (const u of [0.35, 0.65, 0.85]) path.push(at(t * (0.42 - 0.1 * u), s.girdle + (high - s.girdle) * u));
    path.push(at(0, high + t * 0.25));
    return path;
  };
  const make = (deg) => {
    const { index, point: p, normal: n } = atClock(s.outline, deg);
    const at = (d, z) => new THREE.Vector3(p.x + n.x * d, p.y + n.y * d, z);
    const pts = s.surface ? onSurface(index, n) : [at(t * 0.9, baseZ), at(t * 0.75, s.girdle - 0.2), at(t * 0.3, s.girdle + (tipZ - s.girdle) * 0.5), at(-t * 0.5, tipZ)];
    g.add(mesh(tube(pts, t / 2), mat));
    const tip = mesh(new THREE.SphereGeometry(style === 'round' ? t * 0.62 : t * 0.5, 20, 14), mat);
    tip.position.copy(pts[pts.length - 1]);
    if (style === 'claw') tip.scale.set(1, 1, 0.6);
    g.add(tip);
  };
  for (let i = 0; i < count; i++) {
    const deg = start + (i * 360) / count;
    if (style === 'double') { make(deg - 4); make(deg + 4); } else make(deg);
  }
  // Basket rail joining the prong bases.
  const rail = (pts, z) => g.add(mesh(tube(resample(pts, 96).map((v) => new THREE.Vector3(v.x, v.y, z)), t * 0.38, true), mat));
  if (s.surface) {
    const scaled = (k) => s.outline.map((p) => p.clone().multiplyScalar(k));
    rail(scaled(foot), baseZ);
    // Seat touching the stone's back near its edge, where the prongs cross it.
    const seatZ = s.back - t * 0.3;
    rail(scaled(foot + ((1 - foot) * (seatZ - baseZ)) / (s.girdle - baseZ)), seatZ);
  } else rail(offset(s.outline, t * 0.85), baseZ + 0.6);
  return g;
};

function smallStone(size, material, facets = 12) {
  const pts = outline('round', size, size, 48);
  return mesh(facetedGeometry(pts, size * 0.18, size * 0.42, facets), material);
}

builders.halo = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const size = r.num('stone_size', 1.3, 0.5, 6);
  const gap = r.num('gap', 0.35, 0, 10);
  const gemMat = ctx.material(meleeSpec(r.raw('gem')));
  const mat = metalOf(part, ctx);
  const path = offset(s.outline, gap + size / 2 + 0.1);
  const count = Math.max(6, Math.floor(perimeter(path) / (size * 1.1)));
  const pts = resample(path, count);
  const g = follow(s);
  const z = s.girdle + 0.1;
  pts.forEach((p) => {
    const st = smallStone(size, gemMat);
    st.position.set(p.x, p.y, z);
    g.add(st);
  });
  // The seat reaches the stone's edge, so the halo is joined to the stone it surrounds.
  g.add(wall(offset(s.outline, gap + size + 0.3), offset(s.outline, 0.03), z - size * 0.6, size * 0.55, mat, 0.08));
  return g;
};

builders.frame = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const off = r.num('offset', 2, 0, 40);
  const width = r.num('width', 1, 0.2, 20);
  const thickness = r.num('thickness', 1, 0.2, 10);
  const mat = metalOf(part, ctx);
  const g = follow(s);
  const z0 = s.girdle - thickness / 2;
  g.add(wall(offset(s.outline, off + width), offset(s.outline, off), z0, thickness, mat));
  if (off > 0.3) {
    [0, 90, 180, 270].forEach((deg) => {
      const { point: p, normal: n } = atClock(s.outline, deg);
      const a = new THREE.Vector3(p.x, p.y, z0 + thickness / 2);
      const b = new THREE.Vector3(p.x + n.x * (off + 0.2), p.y + n.y * (off + 0.2), z0 + thickness / 2);
      g.add(mesh(tube([a, a.clone().lerp(b, 0.5), b], Math.min(width, thickness) * 0.4), mat));
    });
  }
  return g;
};

builders['wire-wrap'] = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const wires = r.int('wires', 3, 1, 8);
  const t = r.num('thickness', 0.7, 0.2, 3);
  const mat = metalOf(part, ctx);
  const g = follow(s);
  const ring = resample(offset(s.outline, t / 2), 120).map((p) => new THREE.Vector3(p.x, p.y, s.girdle));
  g.add(mesh(tube(ring, t / 2, true), mat));
  for (let k = 0; k < wires; k++) {
    const deg = 20 + (k * 140) / Math.max(1, wires - 1);
    const a = atClock(s.outline, deg).point, b = atClock(s.outline, deg + 180).point;
    [1, -1].forEach((side) => {
      const pts = [];
      for (let i = 0; i <= 24; i++) {
        const u = i / 24;
        const p = a.clone().lerp(b, u);
        const lift = Math.sqrt(Math.max(0, 1 - (2 * u - 1) ** 2));
        const z = side > 0 ? s.girdle + (s.top - s.girdle) * lift + t / 2 : s.back - t / 2 - lift * 0.2;
        pts.push(new THREE.Vector3(p.x, p.y, z));
      }
      g.add(mesh(tube(pts, t / 2), mat));
    });
  }
  return g;
};

// ---------- ornaments ----------

/** Place an ornament at a clock angle on the stone outline (pointing outward) or at a position. */
function placeOrnament(part, r, ctx, label, obj, defaultOffset = 0, onGirdle = false) {
  const g = new THREE.Group();
  g.add(obj);
  if (part.around !== undefined || (part.position === undefined && ctx.stones.size > 0)) {
    const s = around(part, r, ctx, label);
    if (!s) return null;
    const deg = r.num('angle', 0, -360, 360);
    const off = r.num('offset', defaultOffset, -50, 100);
    const { point: p, normal: n } = atClock(s.outline, deg);
    const holder = follow(s);
    // Flat ornaments sit just behind the girdle, where the stone is still at its full outline; stones
    // (accents) on it.
    const defZ = onGirdle ? s.girdle : s.girdle - Math.min(0.3, (s.girdle - s.back) * 0.5);
    g.position.set(p.x + n.x * off, p.y + n.y * off, r.num('z', defZ, -100, 100));
    g.rotation.z = Math.atan2(n.y, n.x);
    holder.add(g);
    const rot = r.vec('rotation');
    if (rot) obj.rotation.set(rot.x * DEG, rot.y * DEG, rot.z * DEG);
    // Centre the ornament across the normal: its own middle sits on the clock angle.
    g.updateMatrixWorld(true);
    const inG = new THREE.Box3();
    obj.updateMatrixWorld(true);
    obj.traverse((o) => {
      if (!o.isMesh) return;
      o.geometry.computeBoundingBox();
      inG.union(o.geometry.boundingBox.clone().applyMatrix4(new THREE.Matrix4().copy(g.matrixWorld).invert().multiply(o.matrixWorld)));
    });
    if (!inG.isEmpty()) obj.position.y -= (inG.min.y + inG.max.y) / 2;
    return holder;
  }
  applyTransform(g, r);
  return g;
}

builders.petals = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const count = r.int('count', 12, 3, 48);
  const length = r.num('length', Math.min(s.width, s.length) * 0.4, 0.5, 80);
  const width = r.num('width', length * 0.42, 0.3, 40);
  const tilt = r.num('tilt', 15, -60, 80);
  const rows = r.int('rows', 1, 1, 3);
  const off = r.num('offset', -Math.min(length * 0.2, 1.2), -20, 30);
  const mat = metalOf(part, ctx);
  const g = follow(s);
  for (let row = 0; row < rows; row++) {
    const len = length * (1 - 0.24 * row);
    const geo = leafGeometry(len, width * (1 - 0.15 * row), Math.max(0.35, width * 0.12));
    // Odd rows sit between the petals of the row before.
    const ring = resample(offset(s.outline, off - row * 0.4), count * 2);
    ring.filter((_, j) => j % 2 === row % 2).forEach((q) => {
      const idx = s.outline.reduce((best, v, j) => (v.distanceToSquared(q) < s.outline[best].distanceToSquared(q) ? j : best), 0);
      const n = normalAt(s.outline, idx);
      const holder = new THREE.Group();
      // A donut's back curves away at its rim: the petals are let a little further into it.
      holder.position.set(q.x, q.y, s.back - 0.15 + Math.min(0.45, (s.hole?.round ?? 0) * 0.17) + row * 0.35);
      holder.rotation.z = Math.atan2(n.y, n.x);
      const petal = mesh(geo, mat);
      petal.rotation.y = -(tilt + row * 12) * DEG;
      holder.add(petal);
      g.add(holder);
    });
  }
  return g;
};

builders.leaf = (part, r, ctx, label) => {
  const length = r.num('length', 8, 0.5, 80);
  const width = r.num('width', length * 0.45, 0.3, 40);
  const tilt = r.num('tilt', 10, -80, 80);
  const leaf = mesh(leafGeometry(length, width, Math.max(0.35, width * 0.1)), metalOf(part, ctx));
  leaf.rotation.y = -tilt * DEG;
  // Central vein.
  leaf.add(mesh(tube([new THREE.Vector3(0.2, 0, 0.25), new THREE.Vector3(length * 0.5, 0, 0.35), new THREE.Vector3(length * 0.92, 0, 0.3)], Math.max(0.12, width * 0.03)), metalOf(part, ctx)));
  return placeOrnament(part, r, ctx, label, leaf, -0.5);
};

builders.cloud = (part, r, ctx, label) => {
  const size = r.num('size', 8, 1, 80);
  const t = r.num('thickness', Math.max(0.4, size * 0.08), 0.15, 5);
  const mat = metalOf(part, ctx);
  const g = new THREE.Group();
  // Ruyi cloud: two scrolls curling inward joined by a crown arc.
  const left = spiralPoints(size * 0.5, 1.25).map((p) => new THREE.Vector3(p.x + size * 0.5, p.y + size * 0.15, 0));
  const right = left.map((p) => new THREE.Vector3(-p.x + size * 1.0, p.y, 0));
  // The crown springs from the outermost point of each scroll (0.415 × size from the middle).
  const arc = [];
  for (let i = 0; i <= 20; i++) {
    const a = Math.PI * (i / 20);
    arc.push(new THREE.Vector3(size * 0.5 - Math.cos(a) * size * 0.415, size * 0.15 + Math.sin(a) * size * 0.42, 0));
  }
  [left, right, arc].forEach((pts) => g.add(mesh(tube(pts, t / 2), mat)));
  g.rotation.z = -Math.PI / 2;
  g.position.x = 0;
  return placeOrnament(part, r, ctx, label, g, -0.4);
};

builders.scroll = (part, r, ctx, label) => {
  const size = r.num('size', 6, 1, 60);
  const turns = r.num('turns', 1.6, 0.5, 4);
  const t = r.num('thickness', Math.max(0.35, size * 0.07), 0.15, 4);
  // The spiral starts on the stone and curls outward, like the other ornaments.
  const obj = mesh(tube(spiralPoints(size, turns).map((p) => new THREE.Vector3(-p.x, p.y, p.z)), t / 2), metalOf(part, ctx));
  return placeOrnament(part, r, ctx, label, obj, -0.3);
};

builders.granules = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const size = r.num('size', 0.9, 0.2, 6);
  // By default each bead overlaps the stone's edge a little, so that it is joined to it.
  const off = r.num('offset', size * 0.4, -10, 40);
  const path = offset(s.outline, off);
  const count = r.int('count', Math.max(8, Math.floor(perimeter(path) / (size * 1.6))), 3, 400);
  const mat = metalOf(part, ctx);
  const g = follow(s);
  const geo = new THREE.SphereGeometry(size / 2, 16, 12);
  resample(path, count).forEach((p) => {
    const b = mesh(geo, mat);
    b.position.set(p.x, p.y, r.num('z', s.girdle, -100, 100));
    g.add(b);
  });
  return g;
};

function accentStone(size, gemMat, metalMat) {
  const g = new THREE.Group();
  const st = smallStone(size, gemMat);
  st.position.z = size * 0.25;
  g.add(st);
  const cup = new THREE.Mesh(new THREE.TorusGeometry(size / 2 + 0.12, Math.max(0.12, size * 0.1), 10, 32), metalMat);
  cup.position.z = size * 0.22;
  g.add(cup);
  return g;
}

builders.accent = (part, r, ctx, label) => {
  const size = r.num('size', 2, 0.5, 15);
  const obj = accentStone(size, ctx.material(meleeSpec(r.raw('gem'))), metalOf(part, ctx));
  obj.position.x = size / 2;
  return placeOrnament(part, r, ctx, label, obj, 0, true);
};

builders['accent-row'] = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const size = r.num('size', 1.5, 0.5, 10);
  const from = r.num('from', -45, -360, 360);
  const to = r.num('to', 45, -360, 360);
  const gap = r.num('gap', 0.15, -5, 30);
  const path = offset(s.outline, gap + size / 2);
  const span = Math.abs(to - from);
  const count = r.int('count', Math.max(2, Math.round((perimeter(path) * span) / 360 / (size * 1.15))), 1, 200);
  const g = follow(s);
  const gemMat = ctx.material(meleeSpec(r.raw('gem')));
  const mat = metalOf(part, ctx);
  for (let i = 0; i < count; i++) {
    const deg = count === 1 ? from : from + ((to - from) * i) / (count - 1);
    const { index } = atClock(s.outline, deg);
    const p = path[index];
    const st = accentStone(size, gemMat, mat);
    st.position.set(p.x, p.y, s.girdle - size * 0.2);
    g.add(st);
  }
  return g;
};

export const STONE_TYPES = ['cabochon', 'plaque', 'donut', 'bead', 'faceted'];
export const THREAD_TYPES = ['chain-through', 'cord-loop', 'bracelet-thread', 'braided-band', 'chain-band'];
export const FINDING_TYPES = ['bail', 'jump-ring', 'chain', 'cord', 'ring-shank', 'bangle-band', 'bracelet-chain', 'earring-hook', 'stud-post', 'brooch-pin', 'hair-stick', ...THREAD_TYPES];

/** Build one non-finding part; returns the object or null. */
export function buildPart(part, index, ctx) {
  const label = `part ${index + 1} (${part.type}${part.id ? ` "${part.id}"` : ''})`;
  const build = Object.hasOwn(builders, part.type) ? builders[part.type] : null;
  if (!build) {
    ctx.error(`${label}: unknown part type`);
    return null;
  }
  const r = reader(part, label, ctx.error);
  r.raw('material'); // every builder resolves its material through ctx.material, which checks it
  const obj = build(part, r, ctx, label);
  if (obj && STONE_TYPES.includes(part.type)) applyTransform(obj, r);
  if (obj) {
    obj.userData.partLabel = label;
    obj.userData.partType = part.type;
    finishPart(part, r, label, ctx);
  }
  return obj;
}
