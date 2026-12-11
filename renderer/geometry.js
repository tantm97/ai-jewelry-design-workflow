// Geometry helpers: stone outlines, offsets, placement on an outline, and mesh builders.
// Units are millimetres. X right, Y up, Z towards the viewer; a stone faces +Z.
import * as THREE from 'three';

export const SHAPES = ['oval', 'round', 'pear', 'marquise', 'cushion', 'rectangle', 'octagon', 'photo'];

/**
 * Closed outline (counter-clockwise, starting at +X) of a stone shape, `n` points, centred.
 * `photoOutline` is a list of [x, y] in [-0.5, 0.5] (y up) for shape "photo".
 */
export function outline(shape, width, length, n = 128, photoOutline = null) {
  const pts = [];
  const a = width / 2, b = length / 2;
  const superellipse = (e) => {
    for (let i = 0; i < n; i++) {
      const t = (i / n) * Math.PI * 2, c = Math.cos(t), s = Math.sin(t);
      pts.push(new THREE.Vector2(a * Math.sign(c) * Math.abs(c) ** (2 / e), b * Math.sign(s) * Math.abs(s) ** (2 / e)));
    }
  };
  switch (shape) {
    case 'oval':
    case 'round':
      superellipse(2);
      break;
    case 'cushion':
      superellipse(3.2);
      break;
    case 'rectangle':
      superellipse(9);
      break;
    case 'octagon': {
      const cut = Math.min(a, b) * 0.32;
      const poly = [[a, b - cut], [a - cut, b], [-a + cut, b], [-a, b - cut], [-a, -b + cut], [-a + cut, -b], [a - cut, -b], [a, -b + cut]];
      return resample(poly.map(([x, y]) => new THREE.Vector2(x, y)), n, true);
    }
    case 'marquise':
      for (let i = 0; i < n; i++) {
        const t = (i / n) * Math.PI * 2, c = Math.cos(t);
        pts.push(new THREE.Vector2(a * Math.sign(c) * c * c, b * Math.sin(t)));
      }
      break;
    case 'pear':
      for (let i = 0; i < n; i++) {
        const t = (i / n) * Math.PI * 2, c = Math.cos(t), s = Math.sin(t);
        const x = s > 0 ? a * Math.sign(c) * c * c : a * c;
        pts.push(new THREE.Vector2(x, b * s));
      }
      break;
    case 'photo': {
      if (!Array.isArray(photoOutline) || photoOutline.length < 8) return outline('oval', width, length, n);
      const raw = smoothOutline(photoOutline).map(([x, y]) => new THREE.Vector2(x * width, y * length));
      if (THREE.ShapeUtils.isClockWise(raw)) raw.reverse();
      // Start at the point closest to +X so angles behave like the other shapes.
      let start = 0;
      raw.forEach((p, i) => { if (Math.atan2(p.y, p.x) ** 2 < Math.atan2(raw[start].y, raw[start].x) ** 2) start = i; });
      return resample(raw.slice(start).concat(raw.slice(0, start)), n, true);
    }
    default:
      superellipse(2);
  }
  return pts;
}

/**
 * Removes the pixel steps of a traced outline ([x, y] in stone-size units): Taubin smoothing (does not
 * shrink), no point moved more than 0.6 % of the stone's size so that real corners stay.
 */
export function smoothOutline(points, limit = 0.006) {
  const n = points.length;
  let cur = points.map(([x, y]) => [x, y]);
  for (let k = 0; k < 40; k++) {
    const f = k % 2 ? -0.53 : 0.5;
    cur = cur.map((p, i) => {
      const a = cur[(i - 1 + n) % n], b = cur[(i + 1) % n];
      return [0, 1].map((d) => p[d] + f * ((a[d] + b[d]) / 2 - p[d]));
    });
  }
  return cur.map((p, i) => {
    const dx = p[0] - points[i][0], dy = p[1] - points[i][1];
    const s = Math.min(1, limit / (Math.hypot(dx, dy) || 1));
    return [points[i][0] + dx * s, points[i][1] + dy * s];
  });
}

/** Points spaced evenly along a closed polyline. */
export function resample(points, n, closed = true) {
  const segs = [];
  let total = 0;
  const count = closed ? points.length : points.length - 1;
  for (let i = 0; i < count; i++) {
    const p = points[i], q = points[(i + 1) % points.length];
    const len = p.distanceTo(q);
    segs.push([p, q, len]);
    total += len;
  }
  const out = [];
  let seg = 0, acc = 0;
  for (let k = 0; k < n; k++) {
    const target = (k / n) * total;
    while (seg < segs.length - 1 && acc + segs[seg][2] < target) { acc += segs[seg][2]; seg++; }
    const [p, q, len] = segs[seg];
    const t = len > 0 ? (target - acc) / len : 0;
    out.push(p.clone().lerp(q, Math.min(1, Math.max(0, t))));
  }
  return out;
}

export function perimeter(points) {
  let s = 0;
  for (let i = 0; i < points.length; i++) s += points[i].distanceTo(points[(i + 1) % points.length]);
  return s;
}

/** Outward unit normal at point i of a counter-clockwise outline. */
export function normalAt(points, i) {
  const n = points.length;
  const prev = points[(i - 1 + n) % n], next = points[(i + 1) % n];
  const t = next.clone().sub(prev).normalize();
  return new THREE.Vector2(t.y, -t.x);
}

export function offset(points, d) {
  return points.map((p, i) => p.clone().add(normalAt(points, i).multiplyScalar(d)));
}

/**
 * The outline point at a clock angle: 0 = 12 o'clock (top, +Y), 90 = 3 o'clock (+X), clockwise.
 */
export function atClock(points, deg) {
  const rad = (deg * Math.PI) / 180;
  const want = new THREE.Vector2(Math.sin(rad), Math.cos(rad));
  let best = 0, bestDot = -Infinity;
  points.forEach((p, i) => {
    const d = p.clone().normalize().dot(want);
    if (d > bestDot) { bestDot = d; best = i; }
  });
  return { index: best, point: points[best].clone(), normal: normalAt(points, best) };
}

export function bounds2(points) {
  const box = new THREE.Box2();
  points.forEach((p) => box.expandByPoint(p));
  return box;
}

export function shapeOf(points, hole = null) {
  const s = new THREE.Shape(points);
  if (hole) s.holes.push(new THREE.Path(hole.slice().reverse()));
  return s;
}

/** Planar UVs over the given box in the XY plane (front projection). */
export function planarUV(geometry, box, imageBox = null) {
  const pos = geometry.attributes.position;
  const uv = new Float32Array(pos.count * 2);
  const w = box.max.x - box.min.x || 1, h = box.max.y - box.min.y || 1;
  // imageBox: where the stone sits in the texture, [left, top, right, bottom] as image fractions.
  const [l, t, r, b] = Array.isArray(imageBox) && imageBox.length === 4 && imageBox.every(Number.isFinite) ? imageBox : [0, 0, 1, 1];
  for (let i = 0; i < pos.count; i++) {
    const u = (pos.getX(i) - box.min.x) / w;
    const v = (pos.getY(i) - box.min.y) / h;
    uv[i * 2] = l + u * (r - l);
    uv[i * 2 + 1] = (1 - b) + v * (b - t);
  }
  geometry.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  return geometry;
}

/** Dome over an outline: girdle at z = 0, apex at z = height, a short edge down to z = -edge. */
export function domeGeometry(points, height, edge, rings = 28) {
  const n = points.length;
  const verts = [];
  const idx = [];
  // Ring 0: bottom edge; ring 1: girdle; rings 2..: dome; last vertex: apex.
  points.forEach((p) => verts.push(p.x, p.y, -edge));
  for (let r = 0; r < rings; r++) {
    const phi = (r / rings) * (Math.PI / 2);
    const s = Math.cos(phi), z = height * Math.sin(phi);
    points.forEach((p) => verts.push(p.x * s, p.y * s, z));
  }
  const apex = verts.length / 3;
  verts.push(0, 0, height);
  const ringCount = rings + 1;
  for (let r = 0; r < ringCount - 1; r++) {
    for (let i = 0; i < n; i++) {
      const a = r * n + i, b = r * n + ((i + 1) % n), c = (r + 1) * n + i, d = (r + 1) * n + ((i + 1) % n);
      idx.push(a, b, d, a, d, c);
    }
  }
  const last = (ringCount - 1) * n;
  for (let i = 0; i < n; i++) idx.push(last + i, last + ((i + 1) % n), apex);
  // Flat back.
  const back = verts.length / 3;
  verts.push(0, 0, -edge);
  for (let i = 0; i < n; i++) idx.push((i + 1) % n, i, back);
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(verts, 3));
  g.setIndex(idx);
  g.computeVertexNormals();
  return g;
}

/**
 * Surface through closed rings of the same length, listed from the top centre outwards and down (so it
 * faces outwards). With `caps` ([top, back] points) it is a closed solid; without, the last ring joins
 * the first (a wall round a stone). Normals are smooth over the whole.
 */
export function ringSurface(rings, caps = null) {
  const n = rings[0].length, m = rings.length;
  const verts = rings.flat().concat(caps ?? []);
  const idx = [];
  const band = (a, b) => {
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n;
      idx.push(a * n + i, b * n + i, b * n + j, a * n + i, b * n + j, a * n + j);
    }
  };
  if (caps) for (let i = 0; i < n; i++) idx.push(m * n, i, (i + 1) % n);
  for (let k = 0; k + 1 < m; k++) band(k, k + 1);
  if (caps) for (let i = 0; i < n; i++) idx.push(m * n + 1, (m - 1) * n + ((i + 1) % n), (m - 1) * n + i);
  else band(m - 1, 0);
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(verts.flatMap((v) => [v.x, v.y, v.z]), 3));
  g.setIndex(idx);
  g.computeVertexNormals();
  return g;
}

/** The part of a capped ringSurface between two rings (`from` -1: the top centre; `to` null: the back). */
export function ringSlice(g, n, from, to) {
  const at = (ring) => 3 * n + ring * 6 * n;
  const part = new THREE.BufferGeometry();
  for (const [name, attr] of Object.entries(g.attributes)) part.setAttribute(name, attr);
  part.setIndex([...g.index.array.slice(from < 0 ? 0 : at(from), to === null ? undefined : at(to))]);
  return part.toNonIndexed();
}

const lift = (points, z) => points.map((p) => new THREE.Vector3(p.x, p.y, z));

/** Smallest distance from the centre to the outline's tangents: where a solid over it is steepest. */
function inradius(points) {
  const size = bounds2(points).getSize(new THREE.Vector2());
  const least = Math.min(...points.map((p, i) => p.dot(normalAt(points, i))));
  return Math.max(least, Math.min(size.x, size.y) * 0.25);
}

/**
 * Rings of a domed stone: the dome of domeGeometry with a rounded lower edge. `face` is the last ring
 * that turns towards the viewer enough to carry a photo (n·z >= 0.45 at its steepest point), `fade` the
 * ring where the photo has faded out; `surface(z)` is the stone's outline at a height, `rimZ` the height
 * of the `face` ring (how far a setting may reach up without covering the face).
 */
export function domeRings(points, height, edge) {
  const scaled = (s) => points.map((p) => p.clone().multiplyScalar(s));
  const q = (1.985 * inradius(points)) / height;
  const sFace = Math.min(0.95, q / Math.hypot(1, q));
  const sFade = sFace + (1 - sFace) * 0.85;
  const phis = [];
  const span = (a, b, n) => { for (let i = 1; i <= n; i++) phis.push(a + ((b - a) * i) / n); };
  const [pFace, pFade] = [Math.acos(sFace), Math.acos(sFade)];
  span(Math.PI / 2, pFace, 18);
  const face = phis.length - 1;
  span(pFace, pFade, 8);
  const fade = phis.length - 1;
  span(pFade, 0, 8);
  const rings = phis.map((a) => lift(scaled(Math.cos(a)), height * Math.sin(a)));
  for (let i = 1; i <= 6; i++) {
    const a = (i / 6) * (Math.PI / 2);
    rings.push(lift(offset(points, -edge * (1 - Math.cos(a))), -edge * Math.sin(a)));
  }
  const back = rings.length - 1;
  rings.push(rings[back].map((v) => new THREE.Vector3(v.x * 0.5, v.y * 0.5, v.z)));
  return {
    rings, face, fade, back, rimZ: rings[face][0].z, caps: [new THREE.Vector3(0, 0, height), new THREE.Vector3(0, 0, -edge)],
    surface: (z) => (z <= 0 ? points : scaled(Math.sqrt(Math.max(0, 1 - (z / height) ** 2)))),
  };
}

/** Rings of a flat stone with quarter-round edges (radius `corner`) and a face domed by 2 %; see domeRings. */
export function slabRings(points, thickness, corner) {
  const dome = thickness * 0.02;
  const c = Math.max(0.02, Math.min(corner, (thickness - dome) * 0.49, inradius(points) * 0.45));
  const top = thickness - dome;
  const inset = (a) => offset(points, -c * (1 - Math.sin(a)));
  const flat = inset(0);
  const rings = [];
  for (let i = 1; i <= 10; i++) rings.push(lift(flat.map((p) => p.clone().multiplyScalar(i / 10)), thickness - dome * (i / 10) ** 2));
  const arc = (a0, a1, n) => {
    for (let i = 1; i <= n; i++) {
      const a = a0 + ((a1 - a0) * i) / n;
      rings.push(lift(inset(a), a <= Math.PI / 2 ? top - c + c * Math.cos(a) : c + c * Math.cos(a)));
    }
    return rings.length - 1;
  };
  const face = arc(0, Math.PI / 4, 5);
  const fade = arc(Math.PI / 4, Math.PI * 0.47, 6);
  arc(Math.PI * 0.47, Math.PI / 2, 2);
  rings.push(lift(points, c));
  const back = arc(Math.PI / 2, Math.PI, 8);
  rings.push(lift(flat.map((p) => p.clone().multiplyScalar(0.5)), 0));
  return {
    rings, face, fade, back, rimZ: rings[face][0].z, caps: [new THREE.Vector3(0, 0, thickness), new THREE.Vector3(0, 0, 0)],
    surface: (z) => {
      const d = Math.min(c, Math.max(0, z - (top - c), c - z));
      return offset(points, -(c - Math.sqrt(c * c - d * d)));
    },
  };
}

/** Faceted gem over an outline: table at z = crown, girdle at 0, culet at -pavilion. */
export function facetedGeometry(points, crown, pavilion, facets = 16) {
  const ring = resample(points, facets, true);
  const verts = [];
  const tri = (a, b, c) => verts.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
  const v3 = (p, z, s = 1) => new THREE.Vector3(p.x * s, p.y * s, z);
  const table = new THREE.Vector3(0, 0, crown);
  const culet = new THREE.Vector3(0, 0, -pavilion);
  const girdleTop = crown * 0.04;
  for (let i = 0; i < facets; i++) {
    const p = ring[i], q = ring[(i + 1) % facets];
    const tp = v3(p, crown, 0.56), tq = v3(q, crown, 0.56);
    const gp = v3(p, girdleTop), gq = v3(q, girdleTop), bp = v3(p, -girdleTop), bq = v3(q, -girdleTop);
    tri(table, tp, tq);
    tri(tp, gp, gq); tri(tp, gq, tq);
    tri(gp, bp, bq); tri(gp, bq, gq);
    tri(bp, culet, bq);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(verts, 3));
  g.computeVertexNormals();
  return g;
}

/** Tube along 3D points. */
export function tube(points3, radius, closed = false, segments = null) {
  const curve = new THREE.CatmullRomCurve3(points3, closed, 'centripetal');
  const seg = segments ?? Math.max(16, Math.round(curve.getLength() / Math.max(radius, 0.2)) * 2);
  return new THREE.TubeGeometry(curve, Math.min(seg, 600), radius, 12, closed);
}

/**
 * Band swept around the X axis (a ring or bangle): circle of radius `inner/2` in the YZ plane.
 * `profile(a)` returns { width, thickness } for the angle a (0 = top, +Y).
 * kind: comfort | flat | knife.
 */
export function bandGeometry(inner, profile, kind = 'comfort', steps = 160) {
  const across = 14;
  const R = inner / 2;
  const verts = [];
  const idx = [];
  const section = (u) => {
    // u in [0, 1) around the cross-section; returns [x (across width), r (radial outward)] in unit box.
    const t = u * Math.PI * 2;
    const c = Math.cos(t), s = Math.sin(t);
    if (kind === 'flat') return [0.5 * Math.sign(c) * Math.abs(c) ** 0.25, 0.5 + 0.5 * Math.sign(s) * Math.abs(s) ** 0.25];
    if (kind === 'knife') return [0.5 * c * (1 - 0.6 * Math.max(0, s)), 0.5 + 0.5 * s];
    return [0.5 * Math.sign(c) * Math.abs(c) ** 0.55, 0.5 + 0.5 * Math.sign(s) * Math.abs(s) ** 0.55];
  };
  for (let k = 0; k < steps; k++) {
    const a = (k / steps) * Math.PI * 2;
    const { width, thickness, shift = 0 } = profile(a);
    for (let j = 0; j < across; j++) {
      const [x, r] = section(j / across);
      const rad = R + r * thickness;
      verts.push(x * width + shift, Math.cos(a) * rad, Math.sin(a) * rad);
    }
  }
  for (let k = 0; k < steps; k++) {
    for (let j = 0; j < across; j++) {
      const a = k * across + j, b = k * across + ((j + 1) % across);
      const c = ((k + 1) % steps) * across + j, d = ((k + 1) % steps) * across + ((j + 1) % across);
      idx.push(a, d, c, a, b, d); // facing outwards: a path tracer shows an inside-out band black
    }
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(verts, 3));
  g.setIndex(idx);
  g.computeVertexNormals();
  return g;
}

/** Pointed leaf or petal lying in the XY plane, base at the origin, tip along +X. */
export function leafGeometry(length, width, thickness = 0.35) {
  const s = new THREE.Shape();
  s.moveTo(0, 0);
  s.bezierCurveTo(length * 0.25, width * 0.62, length * 0.7, width * 0.55, length, 0);
  s.bezierCurveTo(length * 0.7, -width * 0.55, length * 0.25, -width * 0.62, 0, 0);
  const bevel = Math.min(thickness * 0.6, width * 0.2);
  const g = new THREE.ExtrudeGeometry(s, { depth: thickness * 0.4, bevelEnabled: true, bevelThickness: thickness * 0.3, bevelSize: bevel, bevelSegments: 5, curveSegments: 28 });
  g.translate(0, 0, -thickness * 0.2);
  // Cup the petal: lift the sides and the tip a little.
  const pos = g.attributes.position;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i);
    const lift = (Math.abs(y) / (width * 0.5)) ** 2 * width * 0.18 + (x / length) ** 2 * length * 0.06;
    pos.setZ(i, pos.getZ(i) + lift);
  }
  g.computeVertexNormals();
  return g;
}

/** Spiral (scroll) in the XY plane, starting at the origin. */
export function spiralPoints(size, turns, steps = 80) {
  const pts = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const ang = t * turns * Math.PI * 2;
    const r = (size / 2) * (1 - t * 0.85);
    pts.push(new THREE.Vector3(Math.cos(ang) * r - size / 2, Math.sin(ang) * r, 0));
  }
  return pts;
}
