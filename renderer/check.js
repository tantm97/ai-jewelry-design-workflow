// Construction check: every part must touch the main stone or a part already joined to it, body by
// body, and no ornament or finding may be sunk into a stone. Distances are exact, between the parts'
// triangles, found through a bounding-volume hierarchy per mesh that is built only for meshes whose
// boxes come within reach of another. Runs in the page and in node without extra libraries.
import * as THREE from 'three';

/** Two surfaces this close (mm) are joined. */
export const TOUCH = 0.1;
/** An ornament or finding reaching deeper than this into a stone (mm) is sunk into it… */
export const SUNK_DEPTH = 1;
/** …and so is one with at least this share of its surface inside the stone. */
export const SUNK_SHARE = 0.6;
const LEAF = 6;

// ---------- distances between primitives (squared, on plain numbers) ----------

/** Squared distance between segments p1q1 and p2q2 (Ericson, Real-Time Collision Detection 5.1.9). */
function segSeg2(p1x, p1y, p1z, q1x, q1y, q1z, p2x, p2y, p2z, q2x, q2y, q2z) {
  const d1x = q1x - p1x, d1y = q1y - p1y, d1z = q1z - p1z;
  const d2x = q2x - p2x, d2y = q2y - p2y, d2z = q2z - p2z;
  const rx = p1x - p2x, ry = p1y - p2y, rz = p1z - p2z;
  const a = d1x * d1x + d1y * d1y + d1z * d1z, e = d2x * d2x + d2y * d2y + d2z * d2z;
  const f = d2x * rx + d2y * ry + d2z * rz;
  let s = 0, t = 0;
  const EPS = 1e-18;
  if (a <= EPS && e <= EPS) return rx * rx + ry * ry + rz * rz;
  if (a <= EPS) t = Math.min(1, Math.max(0, f / e));
  else {
    const c = d1x * rx + d1y * ry + d1z * rz;
    if (e <= EPS) s = Math.min(1, Math.max(0, -c / a));
    else {
      const b = d1x * d2x + d1y * d2y + d1z * d2z, den = a * e - b * b;
      if (den > EPS) s = Math.min(1, Math.max(0, (b * f - c * e) / den));
      t = (b * s + f) / e;
      if (t < 0) { t = 0; s = Math.min(1, Math.max(0, -c / a)); } else if (t > 1) { t = 1; s = Math.min(1, Math.max(0, (b - c) / a)); }
    }
  }
  const x = rx + d1x * s - d2x * t, y = ry + d1y * s - d2y * t, z = rz + d1z * s - d2z * t;
  return x * x + y * y + z * z;
}

/** Squared distance from point p to triangle abc (Ericson 5.1.5). */
function pointTri2(px, py, pz, ax, ay, az, bx, by, bz, cx, cy, cz) {
  const abx = bx - ax, aby = by - ay, abz = bz - az, acx = cx - ax, acy = cy - ay, acz = cz - az;
  const apx = px - ax, apy = py - ay, apz = pz - az;
  const d1 = abx * apx + aby * apy + abz * apz, d2 = acx * apx + acy * apy + acz * apz;
  let qx, qy, qz;
  if (d1 <= 0 && d2 <= 0) { qx = ax; qy = ay; qz = az; } else {
    const bpx = px - bx, bpy = py - by, bpz = pz - bz;
    const d3 = abx * bpx + aby * bpy + abz * bpz, d4 = acx * bpx + acy * bpy + acz * bpz;
    if (d3 >= 0 && d4 <= d3) { qx = bx; qy = by; qz = bz; } else {
      const vc = d1 * d4 - d3 * d2;
      if (vc <= 0 && d1 >= 0 && d3 <= 0) { const v = d1 / (d1 - d3); qx = ax + abx * v; qy = ay + aby * v; qz = az + abz * v; } else {
        const cpx = px - cx, cpy = py - cy, cpz = pz - cz;
        const d5 = abx * cpx + aby * cpy + abz * cpz, d6 = acx * cpx + acy * cpy + acz * cpz;
        if (d6 >= 0 && d5 <= d6) { qx = cx; qy = cy; qz = cz; } else {
          const vb = d5 * d2 - d1 * d6;
          if (vb <= 0 && d2 >= 0 && d6 <= 0) { const w = d2 / (d2 - d6); qx = ax + acx * w; qy = ay + acy * w; qz = az + acz * w; } else {
            const va = d3 * d6 - d5 * d4;
            if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) {
              const w = (d4 - d3) / (d4 - d3 + (d5 - d6));
              qx = bx + (cx - bx) * w; qy = by + (cy - by) * w; qz = bz + (cz - bz) * w;
            } else {
              const den = va + vb + vc;
              if (!(den > 0)) { qx = ax; qy = ay; qz = az; } else {
                const v = vb / den, w = vc / den;
                qx = ax + abx * v + acx * w; qy = ay + aby * v + acy * w; qz = az + abz * v + acz * w;
              }
            }
          }
        }
      }
    }
  }
  const x = px - qx, y = py - qy, z = pz - qz;
  return x * x + y * y + z * z;
}

/** Does segment pq pass through triangle abc? (Möller–Trumbore, both directions.) */
function segHitsTri(px, py, pz, qx, qy, qz, ax, ay, az, bx, by, bz, cx, cy, cz) {
  const dx = qx - px, dy = qy - py, dz = qz - pz;
  const e1x = bx - ax, e1y = by - ay, e1z = bz - az, e2x = cx - ax, e2y = cy - ay, e2z = cz - az;
  const hx = dy * e2z - dz * e2y, hy = dz * e2x - dx * e2z, hz = dx * e2y - dy * e2x;
  const det = e1x * hx + e1y * hy + e1z * hz;
  if (det > -1e-14 && det < 1e-14) return false;
  const inv = 1 / det;
  const sx = px - ax, sy = py - ay, sz = pz - az;
  const u = (sx * hx + sy * hy + sz * hz) * inv;
  if (u < 0 || u > 1) return false;
  const qx2 = sy * e1z - sz * e1y, qy2 = sz * e1x - sx * e1z, qz2 = sx * e1y - sy * e1x;
  const v = (dx * qx2 + dy * qy2 + dz * qz2) * inv;
  if (v < 0 || u + v > 1) return false;
  const t = (e2x * qx2 + e2y * qy2 + e2z * qz2) * inv;
  return t >= 0 && t <= 1;
}

/** Squared distance between triangle i of A and triangle j of B (0 when they cross). */
function triTri2(A, i, B, j) {
  const a = A, b = B;
  let best = Infinity;
  for (let e = 0; e < 3; e++) {
    const p = i + e * 3, q = i + ((e + 1) % 3) * 3;
    for (let g = 0; g < 3; g++) {
      const r = j + g * 3, s = j + ((g + 1) % 3) * 3;
      const d = segSeg2(a[p], a[p + 1], a[p + 2], a[q], a[q + 1], a[q + 2], b[r], b[r + 1], b[r + 2], b[s], b[s + 1], b[s + 2]);
      if (d < best) best = d;
    }
  }
  if (best === 0) return 0;
  for (let e = 0; e < 3; e++) {
    const p = i + e * 3, r = j + e * 3;
    let d = pointTri2(a[p], a[p + 1], a[p + 2], b[j], b[j + 1], b[j + 2], b[j + 3], b[j + 4], b[j + 5], b[j + 6], b[j + 7], b[j + 8]);
    if (d < best) best = d;
    d = pointTri2(b[r], b[r + 1], b[r + 2], a[i], a[i + 1], a[i + 2], a[i + 3], a[i + 4], a[i + 5], a[i + 6], a[i + 7], a[i + 8]);
    if (d < best) best = d;
  }
  // An edge through the other's face: the triangles cross although no vertex or edge is near.
  for (let e = 0; e < 3; e++) {
    const p = i + e * 3, q = i + ((e + 1) % 3) * 3, r = j + e * 3, s = j + ((e + 1) % 3) * 3;
    if (segHitsTri(a[p], a[p + 1], a[p + 2], a[q], a[q + 1], a[q + 2], b[j], b[j + 1], b[j + 2], b[j + 3], b[j + 4], b[j + 5], b[j + 6], b[j + 7], b[j + 8])) return 0;
    if (segHitsTri(b[r], b[r + 1], b[r + 2], b[s], b[s + 1], b[s + 2], a[i], a[i + 1], a[i + 2], a[i + 3], a[i + 4], a[i + 5], a[i + 6], a[i + 7], a[i + 8])) return 0;
  }
  return best;
}

// ---------- one mesh: its world box, and lazily its triangles and their hierarchy ----------

const corner = new THREE.Vector3();

class Soup {
  constructor(mesh) {
    this.mesh = mesh;
    const g = mesh.geometry;
    if (!g.boundingBox) g.computeBoundingBox();
    this.box = g.boundingBox.clone().applyMatrix4(mesh.matrixWorld);
    this.tri = null;
    this.root = null;
    this.area = null;
  }

  /** World triangles, 9 numbers each; degenerate ones are dropped. */
  triangles() {
    if (this.tri) return this.tri;
    const { geometry: g, matrixWorld: m } = this.mesh;
    const pos = g.attributes.position, idx = g.index;
    const world = new Float64Array(pos.count * 3);
    for (let i = 0; i < pos.count; i++) {
      corner.fromBufferAttribute(pos, i).applyMatrix4(m);
      world[i * 3] = corner.x; world[i * 3 + 1] = corner.y; world[i * 3 + 2] = corner.z;
    }
    const n = idx ? idx.count : pos.count;
    const out = new Float64Array(Math.floor(n / 3) * 9);
    const areas = [];
    let k = 0, total = 0;
    for (let i = 0; i + 2 < n; i += 3) {
      const ia = (idx ? idx.getX(i) : i) * 3, ib = (idx ? idx.getX(i + 1) : i + 1) * 3, ic = (idx ? idx.getX(i + 2) : i + 2) * 3;
      const ux = world[ib] - world[ia], uy = world[ib + 1] - world[ia + 1], uz = world[ib + 2] - world[ia + 2];
      const wx = world[ic] - world[ia], wy = world[ic + 1] - world[ia + 1], wz = world[ic + 2] - world[ia + 2];
      const cx = uy * wz - uz * wy, cy = uz * wx - ux * wz, cz = ux * wy - uy * wx;
      const ar = 0.5 * Math.sqrt(cx * cx + cy * cy + cz * cz);
      if (!(ar > 1e-12) || !Number.isFinite(ar)) continue;
      for (let d = 0; d < 3; d++) { out[k + d] = world[ia + d]; out[k + 3 + d] = world[ib + d]; out[k + 6 + d] = world[ic + d]; }
      k += 9;
      areas.push(ar);
      total += ar;
    }
    this.tri = out.subarray(0, k);
    // Each triangle's own box (min x, y, z, max x, y, z), to skip pairs that cannot be near.
    const tb = new Float64Array((k / 9) * 6);
    for (let i = 0; i < k; i += 9) {
      const o = (i / 9) * 6;
      for (let d = 0; d < 3; d++) {
        tb[o + d] = Math.min(out[i + d], out[i + 3 + d], out[i + 6 + d]);
        tb[o + 3 + d] = Math.max(out[i + d], out[i + 3 + d], out[i + 6 + d]);
      }
    }
    this.triBox = tb;
    this.areas = areas;
    this.area = total;
    return this.tri;
  }

  /** Hierarchy of boxes over the triangles: nodes { min, max, left, right } or leaves { min, max, items }. */
  bvh() {
    if (this.root) return this.root;
    const t = this.triangles();
    const count = t.length / 9;
    const order = new Uint32Array(count);
    const cen = new Float64Array(count * 3);
    for (let i = 0; i < count; i++) {
      order[i] = i;
      for (let d = 0; d < 3; d++) cen[i * 3 + d] = (t[i * 9 + d] + t[i * 9 + 3 + d] + t[i * 9 + 6 + d]) / 3;
    }
    const build = (lo, hi) => {
      const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
      for (let i = lo; i < hi; i++) {
        const o = order[i] * 9;
        for (let v = 0; v < 9; v++) { const d = v % 3, x = t[o + v]; if (x < min[d]) min[d] = x; if (x > max[d]) max[d] = x; }
      }
      if (hi - lo <= LEAF) return { min, max, items: Array.from(order.subarray(lo, hi), (i) => i * 9) };
      const axis = max[0] - min[0] > max[1] - min[1] ? (max[0] - min[0] > max[2] - min[2] ? 0 : 2) : (max[1] - min[1] > max[2] - min[2] ? 1 : 2);
      // Split at the middle of the box; halve by count when that leaves one side empty.
      const cut = (min[axis] + max[axis]) / 2;
      let mid = lo;
      for (let i = lo; i < hi; i++) {
        if (cen[order[i] * 3 + axis] < cut) { const swap = order[i]; order[i] = order[mid]; order[mid++] = swap; }
      }
      if (mid === lo || mid === hi) mid = (lo + hi) >> 1;
      return { min, max, left: build(lo, mid), right: build(mid, hi) };
    };
    this.root = count ? build(0, count) : { min: [0, 0, 0], max: [0, 0, 0], items: [] };
    return this.root;
  }
}

function nodeGap2(a, b) {
  let s = 0;
  for (let d = 0; d < 3; d++) {
    const g = Math.max(0, a.min[d] - b.max[d], b.min[d] - a.max[d]);
    s += g * g;
  }
  return s;
}

/**
 * Squared distance between two meshes' triangles, searched below `best2`; returns as soon as a pair
 * within `stop2` is found (enough to know that they touch).
 */
function soupGap2(A, B, best2, stop2) {
  const ta = A.triangles(), tb = B.triangles();
  if (!ta.length || !tb.length) return best2;
  const ba = A.triBox, bb = B.triBox;
  let best = best2;
  const walk = (a, b) => {
    if (best <= stop2 || nodeGap2(a, b) >= best) return;
    if (a.items && b.items) {
      for (const i of a.items) for (const j of b.items) {
        const p = (i / 9) * 6, q = (j / 9) * 6;
        const gx = Math.max(0, ba[p] - bb[q + 3], bb[q] - ba[p + 3]), gy = Math.max(0, ba[p + 1] - bb[q + 4], bb[q + 1] - ba[p + 4]), gz = Math.max(0, ba[p + 2] - bb[q + 5], bb[q + 2] - ba[p + 5]);
        if (gx * gx + gy * gy + gz * gz >= best) continue;
        const d = triTri2(ta, i, tb, j);
        if (d < best) { best = d; if (best <= stop2) return; }
      }
      return;
    }
    // Split the larger node; visit the nearer child first so that `best` shrinks early.
    const splitA = !a.items && (b.items || (a.max[0] - a.min[0]) + (a.max[1] - a.min[1]) + (a.max[2] - a.min[2]) >= (b.max[0] - b.min[0]) + (b.max[1] - b.min[1]) + (b.max[2] - b.min[2]));
    const [l, r] = splitA ? [a.left, a.right] : [b.left, b.right];
    const gl = splitA ? nodeGap2(l, b) : nodeGap2(a, l), gr = splitA ? nodeGap2(r, b) : nodeGap2(a, r);
    const first = gl <= gr ? l : r, second = gl <= gr ? r : l;
    if (splitA) { walk(first, b); walk(second, b); } else { walk(a, first); walk(a, second); }
  };
  walk(A.bvh(), B.bvh());
  return best;
}

function boxGap(a, b) {
  const dx = Math.max(0, a.min.x - b.max.x, b.min.x - a.max.x);
  const dy = Math.max(0, a.min.y - b.max.y, b.min.y - a.max.y);
  const dz = Math.max(0, a.min.z - b.max.z, b.min.z - a.max.z);
  return Math.hypot(dx, dy, dz);
}

/** Distance between two bodies (lists of meshes), searched below `limit`; early out at `stop`. */
function bodyGap(a, b, limit, stop = 0) {
  let best2 = limit * limit;
  const stop2 = stop * stop;
  const pairs = [];
  for (const sa of a.soups) for (const sb of b.soups) {
    const g = boxGap(sa.box, sb.box);
    if (g * g < best2) pairs.push([g, sa, sb]);
  }
  pairs.sort((p, q) => p[0] - q[0]);
  for (const [g, sa, sb] of pairs) {
    if (g * g >= best2) break;
    best2 = soupGap2(sa, sb, best2, stop2);
    if (best2 <= stop2) break;
  }
  return best2 < limit * limit ? Math.sqrt(best2) : Infinity;
}

// ---------- inside a stone ----------

/** Is the point inside the closed surface made of these meshes? (Crossings of a ray towards +Z.) */
function inside(soups, px, py, pz) {
  let crossings = 0;
  for (const s of soups) {
    if (px < s.box.min.x || px > s.box.max.x || py < s.box.min.y || py > s.box.max.y || pz > s.box.max.z) continue;
    const t = s.triangles();
    const walk = (n) => {
      if (px < n.min[0] || px > n.max[0] || py < n.min[1] || py > n.max[1] || pz > n.max[2]) return;
      if (!n.items) { walk(n.left); walk(n.right); return; }
      for (const i of n.items) {
        const ax = t[i] - px, ay = t[i + 1] - py, bx = t[i + 3] - px, by = t[i + 4] - py, cx = t[i + 6] - px, cy = t[i + 7] - py;
        const w0 = bx * cy - by * cx, w1 = cx * ay - cy * ax, w2 = ax * by - ay * bx;
        if (!((w0 > 0 && w1 > 0 && w2 > 0) || (w0 < 0 && w1 < 0 && w2 < 0))) continue;
        const z = (w0 * t[i + 2] + w1 * t[i + 5] + w2 * t[i + 8]) / (w0 + w1 + w2);
        if (z > pz) crossings++;
      }
    };
    walk(s.bvh());
  }
  return crossings % 2 === 1;
}

/** Distance from a point to the nearest triangle of these meshes, searched below `limit`. */
function depthAt(soups, px, py, pz, limit) {
  let best = limit * limit;
  for (const s of soups) {
    const t = s.triangles();
    const walk = (n) => {
      let g = 0;
      const p = [px, py, pz];
      for (let d = 0; d < 3; d++) { const v = Math.max(0, n.min[d] - p[d], p[d] - n.max[d]); g += v * v; }
      if (g >= best) return;
      if (!n.items) { walk(n.left); walk(n.right); return; }
      for (const i of n.items) {
        const d = pointTri2(px, py, pz, t[i], t[i + 1], t[i + 2], t[i + 3], t[i + 4], t[i + 5], t[i + 6], t[i + 7], t[i + 8]);
        if (d < best) best = d;
      }
    };
    walk(s.bvh());
  }
  return Math.sqrt(best);
}

/** Area-weighted points on a body's surface (deterministic). */
function surfacePoints(body, count) {
  const out = [];
  let seed = 7;
  const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  const total = body.soups.reduce((s, q) => { q.triangles(); return s + q.area; }, 0);
  if (!(total > 0)) return out;
  let carry = 0.5;
  for (const s of body.soups) {
    const t = s.triangles();
    for (let k = 0; k < s.areas.length; k++) {
      carry += (s.areas[k] / total) * count;
      while (carry >= 1) {
        carry -= 1;
        let u = rnd(), w = rnd();
        if (u + w > 1) { u = 1 - u; w = 1 - w; }
        const o = k * 9;
        out.push([0, 1, 2].map((d) => t[o + d] + (t[o + 3 + d] - t[o + d]) * u + (t[o + 6 + d] - t[o + d]) * w));
      }
    }
  }
  return out;
}

/** How far a body is sunk into a stone: the share of its surface inside and the greatest depth (mm). */
function sunkInto(body, stone) {
  if (!body.box.intersectsBox(stone.box)) return { share: 0, depth: 0 };
  const pts = surfacePoints(body, 160);
  let inCount = 0, depth = 0;
  for (const [x, y, z] of pts) {
    if (!stone.box.containsPoint(corner.set(x, y, z)) || !inside(stone.soups, x, y, z)) continue;
    inCount++;
    depth = Math.max(depth, depthAt(stone.soups, x, y, z, 50));
  }
  return { share: pts.length ? inCount / pts.length : 0, depth };
}

// ---------- parts and bodies ----------

/** The meshes of an object as bodies: one body per mesh, or one for all of them. */
function bodiesOf(object, oneBody) {
  object.updateMatrixWorld(true);
  const soups = [];
  object.traverse((o) => {
    if (!o.isMesh || !o.geometry?.attributes?.position || o.userData.overlay) return;
    soups.push(new Soup(o));
  });
  const body = (list) => ({ soups: list, box: list.reduce((b, s) => b.union(s.box), new THREE.Box3()) });
  if (!soups.length) return [];
  return oneBody ? [body(soups)] : soups.map((s) => body([s]));
}

const mm = (v) => v.toFixed(2);

/**
 * @param {{label: string, object: THREE.Object3D, stone?: boolean, group?: string, oneBody?: boolean}[]} parts
 *   in spec order. `group` is the part's catalogue group (stone, setting, ornament, finding, thread);
 *   ornaments and findings must not be sunk into a stone. `oneBody` parts (chains, cords, threads)
 *   count as a whole.
 * @returns {string[]} one problem per part that is not joined to the piece or is sunk into a stone
 */
export function checkConstruction(parts) {
  const items = parts.map((p) => ({ ...p, bodies: bodiesOf(p.object, p.oneBody || p.stone) })).filter((p) => p.bodies.length);
  if (!items.length) return [];
  // The piece grows from the main stone (the first), or from the first part when there is no stone.
  const seed = items.find((p) => p.stone) ?? items[0];
  const size = (b) => b.box.getSize(corner).length();
  const first = seed.bodies.reduce((a, b) => (size(b) > size(a) ? b : a));
  const all = items.flatMap((p) => p.bodies.map((b) => Object.assign(b, { part: p })));
  const joined = new Set([first]);
  const queue = [first];
  while (queue.length) {
    const q = queue.pop();
    for (const b of all) {
      if (joined.has(b) || boxGap(b.box, q.box) > TOUCH) continue;
      if (bodyGap(b, q, TOUCH * 1.0000001 + 1e-9, TOUCH) <= TOUCH) { joined.add(b); queue.push(b); }
    }
  }
  const problems = [];
  const stones = items.filter((p) => p.stone).map((p) => p.bodies[0]);
  for (const p of items) {
    const loose = p.bodies.filter((b) => !joined.has(b));
    if (loose.length) {
      // Distance of each loose body to the nearest joined one (searching up to 50 mm).
      let lo = Infinity, hi = 0;
      const near = [...joined].map((q) => q);
      for (const b of loose) {
        let best = 50;
        const order = near.map((q) => [boxGap(b.box, q.box), q]).filter((e) => e[0] < best).sort((x, y) => x[0] - y[0]);
        for (const [g, q] of order) {
          if (g >= best) break;
          best = Math.min(best, bodyGap(b, q, best));
        }
        lo = Math.min(lo, best);
        hi = Math.max(hi, best);
      }
      const far = (v) => (v < 50 ? `${mm(v)} mm` : 'more than 50 mm');
      // A part that floats as a whole: its nearest point. Some bodies of a part: the range of their gaps.
      const whole = loose.length === p.bodies.length;
      const gap = lo >= 50 ? 'far from the piece' : whole || far(lo) === far(hi) ? `${far(lo)} from the piece` : `${far(lo)} to ${far(hi)} from the piece`;
      problems.push(whole
        ? `${p.label}: does not touch the piece (${gap})`
        : `${p.label}: ${loose.length} of its ${p.bodies.length} bodies do not touch the piece (${gap})`);
    }
    if (p.group !== 'ornament' && p.group !== 'finding') continue;
    let worst = null, count = 0;
    for (const b of p.bodies) {
      let sunk = null;
      for (const s of stones) {
        const r = sunkInto(b, s);
        if ((r.depth > SUNK_DEPTH || (r.share >= SUNK_SHARE && r.depth > TOUCH)) && (!sunk || r.depth > sunk.depth)) sunk = r;
      }
      if (!sunk) continue;
      count++;
      if (!worst || sunk.depth > worst.depth) worst = sunk;
    }
    if (worst) {
      const which = p.bodies.length > 1 ? `${count} of its ${p.bodies.length} bodies are` : 'it is';
      problems.push(`${p.label}: sunk into the stone (${which} up to ${mm(worst.depth)} mm deep, ${Math.round(worst.share * 100)} % inside); move it out or behind the stone`);
    }
  }
  return problems;
}

/** Smallest distance between the surfaces of two objects (mm, 0 when they cross), searched up to `limit`. */
export function minDistance(a, b, limit = 20) {
  const [pa] = bodiesOf(a, true), [pb] = bodiesOf(b, true);
  if (!pa || !pb) return Infinity;
  return bodyGap(pa, pb, limit);
}
