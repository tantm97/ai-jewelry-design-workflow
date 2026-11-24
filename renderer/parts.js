// Builders for stone, setting and ornament parts. Each builder reads its parameters through a
// checked reader, reports bad values through ctx.error, and returns an Object3D in the setting's
// coordinates (millimetres, the stone faces +Z). Findings are built in layouts.js.
import * as THREE from 'three';
import {
  outline, offset, atClock, bounds2, shapeOf, planarUV, domeGeometry, facetedGeometry, tube,
  leafGeometry, spiralPoints, perimeter, resample, normalAt,
} from './geometry.js';

const DEG = Math.PI / 180;

/** Checked parameter reader for one part. */
export function reader(part, label, error) {
  return {
    num(name, def, min, max) {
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
      const v = part[name];
      if (v === undefined) return def;
      if (typeof v !== 'string' || (allowed && !allowed.includes(v))) {
        error(`${label}: ${name} must be one of ${allowed.join(', ')}, got ${JSON.stringify(v)}`);
        return def;
      }
      return v;
    },
    bool(name, def) {
      const v = part[name];
      if (v === undefined) return def;
      if (typeof v !== 'boolean') { error(`${label}: ${name} must be true or false`); return def; }
      return v;
    },
    vec(name) {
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

const builders = {};

builders.cabochon = (part, r, ctx) => {
  const { length, width, src } = stoneSize(part, r, ctx, 18, NaN);
  const shape = stoneShape(part, r, src);
  const height = r.num('height', src?.height_mm ?? Math.min(length, width) * 0.4, 0.3, 100);
  const pts = outline(shape === 'round' ? 'oval' : shape, shape === 'round' ? width : width, shape === 'round' ? width : length, 128, src?.outline);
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

builders.donut = (part, r, ctx) => {
  const photo = part.material && typeof part.material === 'object' ? part.material.photo : null;
  const src = photo && Object.hasOwn(ctx.sources, photo) ? ctx.sources[photo] : null;
  const outer = r.num('outer', src?.length_mm ?? 30, 2, 300);
  const inner = r.num('inner', src?.hole_ratio ? outer * src.hole_ratio : outer * 0.36, 0.5, outer * 0.9);
  const thickness = r.num('thickness', 6, 0.5, 60);
  const round = Math.min(thickness * 0.4, (outer - inner) / 4);
  const pts = outline('round', outer, outer, 160);
  const hole = outline('round', inner, inner, 96);
  const g = new THREE.ExtrudeGeometry(shapeOf(offset(pts, -round), offset(hole, round)), { depth: Math.max(0.01, thickness - 2 * round), bevelEnabled: true, bevelThickness: round, bevelSize: round, bevelSegments: 10, curveSegments: 64 });
  g.translate(0, 0, round);
  planarUV(g, bounds2(pts), src?.uv_box);
  // A photo donut shows the photo on its faces; the sides (never photographed) take the stone's
  // average colour instead of stretched edge pixels.
  const fill = src?.colour ?? '#5f8f6a';
  let m;
  if (src) {
    const { front, rest } = splitByFacing(g);
    m = new THREE.Group();
    m.add(mesh(front, ctx.material({ photo, fill })), mesh(rest, ctx.material({ color: fill, kind: 'stone' })));
  } else {
    m = mesh(g, ctx.material(part.material, 'jade-apple-green'));
  }
  return registerStone(ctx, part, m, {
    outline: pts, width: outer, length: outer, back: 0, girdle: thickness / 2, top: thickness, kind: 'donut',
    hole: { axis: 'z', radius: inner / 2, outer: outer / 2, depth: thickness, z0: 0, round },
  });
};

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
  const id = part.around ?? [...ctx.stones.keys()][0];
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

builders.bezel = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const thickness = r.num('thickness', 0.8, 0.2, 6);
  const height = r.num('height', (s.girdle - s.back) + (s.top - s.girdle) * 0.3 + 0.6, 0.3, 60);
  const base = s.back - 0.6;
  const g = follow(s);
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
  const make = (deg) => {
    const { point: p, normal: n } = atClock(s.outline, deg);
    const at = (d, z) => new THREE.Vector3(p.x + n.x * d, p.y + n.y * d, z);
    const pts = [at(t * 0.9, baseZ), at(t * 0.75, s.girdle - 0.2), at(t * 0.3, s.girdle + (tipZ - s.girdle) * 0.5), at(-t * 0.5, tipZ)];
    g.add(mesh(tube(pts, t / 2), mat));
    const tip = mesh(new THREE.SphereGeometry(style === 'round' ? t * 0.62 : t * 0.5, 20, 14), mat);
    tip.position.copy(pts[3]);
    if (style === 'claw') tip.scale.set(1, 1, 0.6);
    g.add(tip);
  };
  for (let i = 0; i < count; i++) {
    const deg = start + (i * 360) / count;
    if (style === 'double') { make(deg - 4); make(deg + 4); } else make(deg);
  }
  // Basket rail joining the prong bases.
  const rail = offset(s.outline, t * 0.85).map((p) => new THREE.Vector3(p.x, p.y, baseZ + 0.6));
  g.add(mesh(tube(resample(rail.map((v) => new THREE.Vector2(v.x, v.y)), 96).map((v) => new THREE.Vector3(v.x, v.y, baseZ + 0.6)), t * 0.38, true), mat));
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
  const gemMat = ctx.material(part.gem, 'diamond');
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
  g.add(wall(offset(s.outline, gap + size + 0.3), offset(s.outline, gap), z - size * 0.6, size * 0.55, mat, 0.08));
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
    // Flat ornaments sit just behind the girdle; stones (accents) on it.
    const defZ = onGirdle ? s.girdle : s.girdle - Math.min(1, (s.girdle - s.back) * 0.5);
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
      holder.position.set(q.x, q.y, s.back - 0.3 + row * 0.35);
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
  const arc = [];
  for (let i = 0; i <= 20; i++) {
    const a = Math.PI * (i / 20);
    arc.push(new THREE.Vector3(size * 0.5 - Math.cos(a) * size * 0.5, size * 0.15 + Math.sin(a) * size * 0.42, 0));
  }
  [left, right, arc].forEach((pts) => g.add(mesh(tube(pts, t / 2), mat)));
  g.rotation.z = -Math.PI / 2;
  g.position.x = 0;
  return placeOrnament(part, r, ctx, label, g, 0);
};

builders.scroll = (part, r, ctx, label) => {
  const size = r.num('size', 6, 1, 60);
  const turns = r.num('turns', 1.6, 0.5, 4);
  const t = r.num('thickness', Math.max(0.35, size * 0.07), 0.15, 4);
  const obj = mesh(tube(spiralPoints(size, turns).map((p) => new THREE.Vector3(-p.x - size, p.y, p.z)), t / 2), metalOf(part, ctx));
  return placeOrnament(part, r, ctx, label, obj, 0);
};

builders.granules = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const size = r.num('size', 0.9, 0.2, 6);
  const off = r.num('offset', 1.2, -10, 40);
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
  const obj = accentStone(size, ctx.material(part.gem, 'diamond'), metalOf(part, ctx));
  obj.position.x = size / 2;
  return placeOrnament(part, r, ctx, label, obj, 0.1, true);
};

builders['accent-row'] = (part, r, ctx, label) => {
  const s = around(part, r, ctx, label); if (!s) return null;
  const size = r.num('size', 1.5, 0.5, 10);
  const from = r.num('from', -45, -360, 360);
  const to = r.num('to', 45, -360, 360);
  const gap = r.num('gap', 0.5, -5, 30);
  const path = offset(s.outline, gap + size / 2);
  const span = Math.abs(to - from);
  const count = r.int('count', Math.max(2, Math.round((perimeter(path) * span) / 360 / (size * 1.15))), 1, 200);
  const g = follow(s);
  const gemMat = ctx.material(part.gem, 'diamond');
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
  const obj = build(part, r, ctx, label);
  if (obj && STONE_TYPES.includes(part.type)) applyTransform(obj, r);
  if (obj) obj.userData.partLabel = label;
  return obj;
}
