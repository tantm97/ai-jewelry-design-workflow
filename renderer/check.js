// Construction check: every part must touch the stone or a part already joined to it. Parts are
// sampled on their surface (area-weighted points) and compared through a spatial hash, so the check
// runs in the page and in node without extra libraries.
import * as THREE from 'three';

const TOUCH = 0.1; // mm
const MAX_POINTS = 6000;
const MIN_POINTS = 200;

/** Area-weighted surface samples of every mesh under `obj`, in world coordinates. */
function samplePart(obj) {
  obj.updateMatrixWorld(true);
  const tri = []; // flat x,y,z for a, b, c per triangle
  const areas = [];
  let area = 0;
  const v = new THREE.Vector3();
  obj.traverse((o) => {
    if (!o.isMesh || !o.geometry?.attributes?.position) return;
    const pos = o.geometry.attributes.position;
    const idx = o.geometry.index;
    const n = idx ? idx.count : pos.count;
    const world = new Float32Array(pos.count * 3);
    for (let i = 0; i < pos.count; i++) {
      v.fromBufferAttribute(pos, i).applyMatrix4(o.matrixWorld);
      world[i * 3] = v.x; world[i * 3 + 1] = v.y; world[i * 3 + 2] = v.z;
    }
    for (let i = 0; i + 2 < n; i += 3) {
      const ia = (idx ? idx.getX(i) : i) * 3, ib = (idx ? idx.getX(i + 1) : i + 1) * 3, ic = (idx ? idx.getX(i + 2) : i + 2) * 3;
      const ux = world[ib] - world[ia], uy = world[ib + 1] - world[ia + 1], uz = world[ib + 2] - world[ia + 2];
      const wx = world[ic] - world[ia], wy = world[ic + 1] - world[ia + 1], wz = world[ic + 2] - world[ia + 2];
      const cx = uy * wz - uz * wy, cy = uz * wx - ux * wz, cz = ux * wy - uy * wx;
      const ar = 0.5 * Math.sqrt(cx * cx + cy * cy + cz * cz);
      if (!(ar > 0) || !Number.isFinite(ar)) continue;
      tri.push(world[ia], world[ia + 1], world[ia + 2], world[ib], world[ib + 1], world[ib + 2], world[ic], world[ic + 1], world[ic + 2]);
      areas.push(ar);
      area += ar;
    }
  });
  if (!areas.length) return { points: [], spacing: 0 };
  const target = Math.min(MAX_POINTS, Math.max(MIN_POINTS, Math.round(area / 0.02)));
  const points = [];
  let carry = 0;
  let seed = 1;
  const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  // Corners only for small triangles, area-weighted interior points for all: keeps the count bounded.
  const cornerLimit = MAX_POINTS * 2;
  for (let k = 0; k < areas.length; k++) {
    const o = k * 9;
    if (areas.length * 3 <= cornerLimit) {
      points.push([tri[o], tri[o + 1], tri[o + 2]], [tri[o + 3], tri[o + 4], tri[o + 5]], [tri[o + 6], tri[o + 7], tri[o + 8]]);
    }
    carry += (areas[k] / area) * target;
    while (carry >= 1) {
      carry -= 1;
      let u = rnd(), w = rnd();
      if (u + w > 1) { u = 1 - u; w = 1 - w; }
      points.push([0, 1, 2].map((d) => tri[o + d] + (tri[o + 3 + d] - tri[o + d]) * u + (tri[o + 6 + d] - tri[o + d]) * w));
    }
  }
  return { points, spacing: Math.sqrt(area / target) };
}

function hashOf(points, cell) {
  const map = new Map();
  for (const p of points) {
    const k = `${Math.floor(p[0] / cell)},${Math.floor(p[1] / cell)},${Math.floor(p[2] / cell)}`;
    let list = map.get(k);
    if (!list) map.set(k, (list = []));
    list.push(p);
  }
  return map;
}

/** Smallest distance between two sampled parts, searched within `limit` mm (Infinity if further). */
function gap(pa, pb, limit) {
  const cell = Math.max(limit, 0.05);
  const hb = hashOf(pb.points, cell);
  let best = Infinity;
  for (const p of pa.points) {
    const x = Math.floor(p[0] / cell), y = Math.floor(p[1] / cell), z = Math.floor(p[2] / cell);
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) for (let dz = -1; dz <= 1; dz++) {
      const list = hb.get(`${x + dx},${y + dy},${z + dz}`);
      if (!list) continue;
      for (const q of list) {
        const dx2 = p[0] - q[0], dy2 = p[1] - q[1], dz2 = p[2] - q[2];
        const d = dx2 * dx2 + dy2 * dy2 + dz2 * dz2;
        if (d < best) best = d;
      }
    }
  }
  return Math.sqrt(best);
}

function boxGap(a, b) {
  const dx = Math.max(0, a.min.x - b.max.x, b.min.x - a.max.x);
  const dy = Math.max(0, a.min.y - b.max.y, b.min.y - a.max.y);
  const dz = Math.max(0, a.min.z - b.max.z, b.min.z - a.max.z);
  return Math.hypot(dx, dy, dz);
}

/**
 * @param {{label: string, object: THREE.Object3D, stone?: boolean}[]} parts
 * @returns {string[]} one problem per part not joined to a stone, with its gap in mm
 */
export function checkConstruction(parts) {
  const items = parts.map((p) => {
    const s = samplePart(p.object);
    const box = new THREE.Box3();
    for (const q of s.points) box.expandByPoint(new THREE.Vector3(q[0], q[1], q[2]));
    return { ...p, ...s, box };
  }).filter((p) => p.points.length);
  if (!items.some((p) => p.stone)) return [];
  const joined = new Set(items.filter((p) => p.stone));
  const tol = (a, b) => TOUCH + 0.5 * (a.spacing + b.spacing);
  let grew = true;
  while (grew) {
    grew = false;
    for (const p of items) {
      if (joined.has(p)) continue;
      for (const q of joined) {
        const t = tol(p, q);
        if (boxGap(p.box, q.box) > t) continue;
        if (gap(p, q, t) <= t) { joined.add(p); grew = true; break; }
      }
    }
  }
  const problems = [];
  for (const p of items) {
    if (joined.has(p)) continue;
    // Report the distance to the nearest joined part (searching up to 50 mm).
    let best = Infinity;
    for (const q of joined) {
      const bg = boxGap(p.box, q.box);
      if (bg > 50 || bg > best) continue;
      best = Math.min(best, gap(p, q, Math.max(1, bg + 1)));
    }
    const mm = Number.isFinite(best) ? `${best.toFixed(2)} mm from the piece` : 'far from the piece';
    problems.push(`${p.label}: does not touch the piece (${mm})`);
  }
  return problems;
}

/** Smallest sampled distance between two objects (mm), searched up to `limit`. */
export function minDistance(a, b, limit = 20) {
  const pa = samplePart(a), pb = samplePart(b);
  if (!pa.points.length || !pb.points.length) return Infinity;
  return gap(pa, pb, limit);
}
