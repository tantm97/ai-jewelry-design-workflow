// Threaded constructions: chains, cords and wires that pass through a stone's hole, spacer beads and
// bracelet bands. Everything is built from the stone's hole geometry so a thread always goes through
// the hole and rests on the stone instead of floating.
//
// Stone-local frame (as in parts.js): the stone faces +Z, its centre on the Z axis. A donut's hole
// runs along Z; a bead's hole runs along X. Clock angles: 0 = top (+Y), 90 = right (+X).
import * as THREE from 'three';
import { tube } from './geometry.js';

const DEG = Math.PI / 180;

function mesh(geometry, material) {
  const m = new THREE.Mesh(geometry, material);
  m.castShadow = true;
  m.receiveShadow = true;
  return m;
}

/** Hole facts of a stone record, or null when the stone has no through-hole. */
export function holeOf(stone) {
  if (stone?.hole && typeof stone.hole === 'object') return stone.hole;
  return null;
}

/** Group placed like the stone, so children use stone-local coordinates. */
function follow(stone) {
  const g = new THREE.Group();
  g.position.copy(stone.object.position);
  g.rotation.copy(stone.object.rotation);
  return g;
}

/** Unit direction of a clock angle in the stone plane, and the direction 90° clockwise of it. */
function clockDir(deg) {
  const n = new THREE.Vector2(Math.sin(deg * DEG), Math.cos(deg * DEG));
  return { n, side: new THREE.Vector2(n.y, -n.x) };
}

/**
 * Closed path of a thread of radius `rc` wrapped around the stone's bar at a clock angle: through
 * the hole, over the front face, round the outer rim, back along the back face. `t` shifts the thread
 * sideways along the bar (two strands side by side).
 */
export function barLoop(hole, deg, rc, t = 0) {
  const { n, side } = clockDir(deg);
  const inner = Math.sqrt(Math.max(0, hole.radius ** 2 - t * t)) - rc; // centre line inside the hole
  const outer = Math.sqrt(Math.max(0, hole.outer ** 2 - t * t)) + rc; // centre line outside the rim
  const z0 = hole.z0 - rc, z1 = hole.z0 + hole.depth + rc;
  const r = Math.min(hole.round + rc, (outer - inner) / 2 - 0.01, (z1 - z0) / 2 - 0.01);
  // Rounded rectangle in (radial, z), counter-clockwise starting inside the hole at mid depth.
  const pts2 = [];
  const arc = (cx, cz, a0, a1) => {
    for (let i = 0; i <= 6; i++) {
      const a = a0 + ((a1 - a0) * i) / 6;
      pts2.push([cx + r * Math.cos(a), cz + r * Math.sin(a)]);
    }
  };
  arc(inner + r, z1 - r, Math.PI, Math.PI / 2); // hole edge, front
  arc(outer - r, z1 - r, Math.PI / 2, 0); // rim, front
  arc(outer - r, z0 + r, 0, -Math.PI / 2); // rim, back
  arc(inner + r, z0 + r, -Math.PI / 2, -Math.PI); // hole edge, back
  return pts2.map(([rho, z]) => new THREE.Vector3(n.x * rho + side.x * t, n.y * rho + side.y * t, z));
}

/** Evenly spaced points (about `step` apart) along a polyline; both ends are kept. */
export function resample3(points, step) {
  const at = [0];
  for (let i = 1; i < points.length; i++) at.push(at[i - 1] + points[i].distanceTo(points[i - 1]));
  const len = at[at.length - 1];
  const n = Math.max(1, Math.round(len / step));
  const out = [];
  let k = 1;
  for (let i = 0; i <= n; i++) {
    const s = (len * i) / n;
    while (k < points.length - 1 && at[k] < s) k++;
    const span = at[k] - at[k - 1];
    out.push(points[k - 1].clone().lerp(points[k], span > 0 ? Math.min(1, (s - at[k - 1]) / span) : 0));
  }
  return out;
}

/** Rounds the corners of a polyline: a moving average over `window` mm, both ends kept. */
export function smoothPath(points, step, window) {
  const p = resample3(points, step);
  const w = Math.max(1, Math.round(window / step / 2));
  return p.map((_, i) => {
    const k = Math.min(w, i, p.length - 1 - i); // narrower toward the ends, which stay in place
    const m = new THREE.Vector3();
    for (let j = i - k; j <= i + k; j++) m.add(p[j]);
    return m.divideScalar(2 * k + 1);
  });
}

/** Tangent and a twist-free normal (parallel transport of `hint`) at each point of a path. */
function frames(points, hint) {
  const n = points.length;
  const tangents = points.map((_, i) => points[Math.min(n - 1, i + 1)].clone().sub(points[Math.max(0, i - 1)]).normalize());
  const normals = [];
  let last = hint.clone();
  for (const t of tangents) {
    last = last.clone().addScaledVector(t, -last.dot(t));
    if (last.lengthSq() < 1e-6) last.set(t.y, t.z, t.x).addScaledVector(t, -(t.x * t.y + t.y * t.z + t.z * t.x));
    last.normalize();
    normals.push(last);
  }
  return { tangents, normals };
}

/**
 * Cord swept along dense points. UVs count cord circumferences both ways, so a cord's weave has the
 * same size on every cord however long it is.
 */
export function sweptCord(points, radius, hint, around = 8) {
  const { tangents, normals } = frames(points, hint);
  const pos = [], nor = [], uv = [], index = [];
  const side = new THREE.Vector3(), d = new THREE.Vector3();
  let s = 0;
  points.forEach((p, i) => {
    if (i) s += p.distanceTo(points[i - 1]);
    side.crossVectors(tangents[i], normals[i]);
    for (let j = 0; j <= around; j++) {
      const a = (j / around) * Math.PI * 2;
      d.copy(normals[i]).multiplyScalar(Math.cos(a)).addScaledVector(side, Math.sin(a));
      pos.push(p.x + d.x * radius, p.y + d.y * radius, p.z + d.z * radius);
      nor.push(d.x, d.y, d.z);
      uv.push(s / (2 * Math.PI * radius), j / around);
    }
  });
  const row = around + 1;
  for (let i = 0; i + 1 < points.length; i++) for (let j = 0; j < around; j++) {
    const a = i * row + j, b = a + row;
    index.push(a, a + 1, b, a + 1, b + 1, b);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  g.setIndex(index);
  return g;
}

/** A tube whose UVs count circumferences along its length (see sweptCord). */
export function cordTube(points3, radius, closed = false) {
  const g = tube(points3, radius, closed);
  const turns = new THREE.CatmullRomCurve3(points3, closed, 'centripetal').getLength() / (2 * Math.PI * radius);
  const uv = g.attributes.uv;
  for (let i = 0; i < uv.count; i++) uv.setX(i, uv.getX(i) * turns);
  return g;
}

// Link proportions, as fractions of the link size: ring radius, wire radius, and the distance between
// neighbours when the chain is taut (each link's wire rests against the inside of the next).
const LINKS = {
  cable: { ring: 0.44, wire: 0.15, pitch: 0.58 },
  rope: { ring: 0.44, wire: 0.13, pitch: 0.5 },
  box: { ring: 0.5, wire: 0.14, pitch: 0.58 },
};

/**
 * Chain links along a path (cable, rope or box), as a group. Links are spaced at the taut pitch so
 * that neighbours interlock, and each turns a quarter from the last about a twist-free frame that
 * starts at `hint` (the direction the first link faces).
 */
export function chainLinks(path, link, material, style = 'cable', { hint = new THREE.Vector3(0, 0, 1), closed = false } = {}) {
  const g = new THREE.Group();
  const spec = LINKS[style] ?? LINKS.cable;
  const dense = resample3(path, link * 0.1);
  const len = dense.reduce((sum, p, i) => (i ? sum + p.distanceTo(dense[i - 1]) : 0), 0);
  // An even count closes a ring of alternating links.
  const count = Math.min(1400, Math.max(2, Math.round(len / (link * spec.pitch) / 2) * 2));
  const thick = Math.max(0.1, link * spec.wire);
  const geo = style === 'box'
    ? new THREE.TorusGeometry(link * spec.ring, thick, 4, 4).rotateZ(Math.PI / 4)
    : new THREE.TorusGeometry(link * spec.ring, thick, 8, 20);
  const { tangents, normals } = frames(dense, hint);
  const m4 = new THREE.Matrix4();
  const side = new THREE.Vector3();
  for (let i = 0; i < count + (closed ? 0 : 1); i++) {
    const f = (i / count) * (dense.length - 1);
    const k = Math.min(dense.length - 2, Math.floor(f));
    const m = mesh(geo, material);
    m.position.lerpVectors(dense[k], dense[k + 1], f - k);
    side.crossVectors(normals[k], tangents[k]);
    m.quaternion.setFromRotationMatrix(m4.makeBasis(tangents[k], side, normals[k]));
    m.rotateX(style === 'rope' ? i * 0.7 : (i % 2) * (Math.PI / 2) + 0.2);
    if (style === 'rope') m.scale.set(1, 0.7, 0.7);
    else if (style === 'cable') m.scale.set(1, 1, 0.8); // slightly flattened, as diamond-cut wire
    g.add(m);
  }
  return g;
}

/** Half the width of a chain of this link size: the clearance its centre line needs. */
export function chainRadius(link, style = 'cable') {
  const spec = LINKS[style] ?? LINKS.cable;
  return link * spec.ring + Math.max(0.1, link * spec.wire);
}

/**
 * A hanging strand rising from `from` on one side: it leaves at slope `open` (sideways per mm of
 * height) and steepens toward `steep` over about `reach` mm, as a chain or cord under its own weight.
 */
export function hangStrand(from, side, height, { open, steep, reach, depth = () => from.z }) {
  const pts = [];
  for (let i = 0; i <= 48; i++) {
    const h = height * (i / 48) ** 1.5; // denser at the bend
    const x = steep * h + (open - steep) * reach * (1 - Math.exp(-h / reach));
    pts.push(new THREE.Vector3(from.x + side * x, from.y + h, depth(h)));
  }
  return pts;
}

/**
 * Chain through the hole of a hanging stone. The stone hangs with the top of its hole resting on the
 * chain, which bends round both rounded edges of the hole; one strand rises across the front face, the
 * other behind the stone.
 */
export function chainThrough(stone, opts, material) {
  const hole = holeOf(stone);
  const rc = chainRadius(opts.link, opts.style);
  const g = follow(stone);
  const path = chainThroughPath(hole, rc, opts);
  g.add(chainLinks(path, opts.link, material, opts.style));
  if (opts.length) {
    const closure = addClosure(g, { kind: opts.closure, left: path[0], right: path[path.length - 1], scale: claspScale(opts.link), material });
    g.userData.loop = { length: pathLength(path) + closure.span, closure: closure.at };
  }
  g.userData.noFrame = true;
  return g;
}

/**
 * Centre line of a chain of half-width `rc` through a hole (stone-local), back strand first. With
 * `length` the two strands close over the top and end where the closure joins them.
 */
export function chainThroughPath(hole, rc, { link, side = 'front', length, closure = 'none' }) {
  const zc = hole.z0 + hole.depth / 2;
  const s = side === 'back' ? -1 : 1; // the side the front strand leans to
  const lean = 9; // clock angle where the chain crosses each edge of the hole
  const round = hole.round + rc;
  const bend = [];
  for (let i = 0; i <= 24; i++) {
    const u = i / 24; // 0 = back face, 1 = front face
    const front = u >= 0.5;
    const a = front ? Math.PI - (u - 0.5) * Math.PI : Math.PI + (0.5 - u) * Math.PI;
    const rho = hole.radius + hole.round + round * Math.cos(a);
    const z = (front ? hole.z0 + hole.depth - hole.round : hole.z0 + hole.round) + round * Math.sin(a);
    const { n } = clockDir(s * lean * (2 * u - 1));
    bend.push(new THREE.Vector3(n.x * rho, n.y * rho, z));
  }
  const height = Math.max(60, hole.outer * 5);
  const strand = (from, dir) => hangStrand(from, dir, height, {
    open: 0.62, steep: 0.36, reach: hole.outer * 1.5,
    // Flat against the stone as far as its rim, then easing back to the middle plane.
    depth: (h) => from.z + (zc - from.z) * THREE.MathUtils.smoothstep(h, hole.outer - hole.radius + rc, height),
  });
  let back = strand(bend[0], -s), front = strand(bend[bend.length - 1], s);
  if (length) {
    const ends = closureEnds(closure, claspScale(link));
    [back, front] = closeLoop([
      { strand: back, side: -s, endX: -s < 0 ? ends.left : ends.right, zEnd: zc },
      { strand: front, side: s, endX: s < 0 ? ends.left : ends.right, zEnd: zc },
    ], length - pathLength(bend) - (ends.right - ends.left));
  }
  const path = smoothPath([...back.slice().reverse(), ...bend.slice(1, -1), ...front], link * 0.1, Math.min(link, round));
  // The path runs from the left end of the closure to its right end.
  return length && path[0].x > path[path.length - 1].x ? path.reverse() : path;
}

/** One side of a cord necklace above its last knot, for a stone of radius `outer`. */
export function cordStrand(from, side, outer) {
  return hangStrand(from, side, Math.max(60, outer * 6), { open: 0.95, steep: 0.12, reach: outer * 0.36 });
}

/**
 * Cord folded through the hole (lark's head): two strands wrap the top bar side by side, rise above
 * the stone through beads and `wraps` knots, then part. Without a length they run out of the frame;
 * with one they close over the top into a loop with its closure.
 *
 * opts: thickness, wraps, turns, knot (wrap | flat | snake | button), beads ([{ size, shape, on,
 * material }], materials resolved), length, closure, metal (the clasp's material).
 */
export function cordLoop(stone, opts, material) {
  const hole = holeOf(stone);
  const rc = opts.thickness / 2;
  const g = follow(stone);
  const t = rc * 1.05;
  const zc = hole.z0 + hole.depth / 2;
  const parts = new THREE.Group();
  for (const s of [-1, 1]) parts.add(mesh(cordTube(barLoop(hole, 0, rc, s * t), rc, true), material));
  // Tails: from the top of the rim straight up through the beads and the knots. They part where the
  // last knot lets them go and grow steeper, as a soft cord hangs round a neck.
  const top = hole.outer + rc;
  const turns = opts.turns ?? 3;
  const knot = opts.knot ?? 'wrap';
  const beads = opts.beads ?? [];
  const bundle = t + rc; // half the width of the two strands side by side
  // Stem beads sit on the stone, one above the other.
  let base = top;
  for (const b of beads.filter((x) => x.on === 'stem')) {
    const h = beadHeight(b.shape, b.size);
    const m = mesh(beadGeometry(b.shape, b.size, bundle * 1.03), b.material);
    m.position.set(0, base + rc * 0.15 + h / 2, zc);
    parts.add(m);
    base += rc * 0.15 + h;
  }
  const tube2 = rc * 0.62; // radius of a wrapping turn: the cord is pulled tight in a knot
  const ball = bundle * 1.15 + rc * 0.8; // radius of a button knot
  const knotLen = { wrap: turns * tube2 * 2, flat: turns * rc * 3.2, snake: turns * rc * 3, button: ball * 1.84 }[knot];
  const firstGap = rc * 1.2; // the first knot sits just above the stone or the last bead
  const gapLen = rc * 3;
  const knotsEnd = base + firstGap + opts.wraps * knotLen + Math.max(0, opts.wraps - 1) * gapLen;
  const stemTop = opts.wraps ? knotsEnd - rc * 0.8 : base + rc;
  const strandBeads = beads.filter((x) => x.on === 'strands');
  let loopLength = 0;
  const closing = opts.length ? closureEnds(opts.closure, claspScale(opts.thickness), rc) : null;
  const starts = [-1, 1].map((s) => new THREE.Vector3(s * t, stemTop, zc));
  // Beyond the stem each strand runs out of the picture, or over the top to the closure: not framed.
  let halves = [-1, 1].map((s, i) => cordStrand(starts[i], s, hole.outer));
  if (closing) {
    halves = closeLoop(halves.map((strand, i) => {
      const s = i ? 1 : -1;
      return { strand, side: s, endX: s < 0 ? closing.left : closing.right, zEnd: zc + (opts.closure === 'sliding-knot' ? s * rc * 1.02 : 0) };
    }), opts.length - (closing.right - closing.left) - 2 * (stemTop - top));
    loopLength = pathLength(halves[0]) + pathLength(halves[1]) + 2 * (stemTop - top);
  }
  [-1, 1].forEach((s, i) => {
    parts.add(mesh(cordTube([new THREE.Vector3(s * t, top - rc * 0.5, zc), starts[i]], rc), material));
    const path = halves[i];
    const dense = resample3(closing ? withTail(path, opts.closure, s) : path, rc * 0.5);
    const away = new THREE.Group();
    away.add(mesh(sweptCord(dense, rc, new THREE.Vector3(0, 0, 1), 16), material));
    beadsAlong(away, path, strandBeads, rc, rc * 8);
    away.userData.noFrame = true;
    parts.add(away);
  });
  if (closing) {
    const closure = addClosure(parts, { kind: opts.closure, left: halves[0].at(-1), right: halves[1].at(-1), scale: claspScale(opts.thickness), material: opts.metal, cord: { radius: rc, material } });
    g.userData.loop = { length: loopLength + closure.span, closure: closure.at };
  }
  for (let k = 0; k < opts.wraps; k++) {
    const y0 = base + firstGap + k * (knotLen + gapLen);
    if (knot === 'wrap') {
      // Wrapped knot: tight coils around the pair of strands.
      for (let i = 0; i < turns; i++) {
        // Inner edge of each turn presses 0.1 rc into the strands it binds.
        const ring = mesh(new THREE.TorusGeometry(t + rc + tube2 - rc * 0.1, tube2, 12, 36), material);
        ring.rotation.x = Math.PI / 2;
        ring.position.set(0, y0 + tube2 + i * tube2 * 2, zc);
        parts.add(ring);
      }
    } else if (knot === 'button') {
      parts.add(buttonKnot(new THREE.Vector3(0, y0 + knotLen / 2, zc), bundle * 1.15, rc * 0.8, material));
    } else {
      // A sinnet of square knots tied round the two strands: flat, or as thick as wide (snake).
      const width = knot === 'flat' ? bundle * 3.4 : bundle * 2.7;
      const thick = knot === 'flat' ? rc * 3.8 : bundle * 2.7;
      parts.add(braidedBand([new THREE.Vector3(0, y0, zc), new THREE.Vector3(0, y0 + knotLen, zc)], width, thick, material));
    }
  }
  g.add(parts);
  return g;
}

/** A ball knot (button knot) at `centre`: a core with three bands of cord crossing over it. */
export function buttonKnot(centre, radius, tubeRadius, material) {
  const g = new THREE.Group();
  g.add(mesh(new THREE.SphereGeometry(radius * 0.98, 24, 16), material));
  for (const axis of [[1, 0.35, 0], [-0.5, 0.35, 0.87], [-0.5, 0.35, -0.87]]) {
    const ring = mesh(new THREE.TorusGeometry(radius, tubeRadius, 12, 36), material);
    ring.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), new THREE.Vector3(...axis).normalize());
    g.add(ring);
  }
  g.position.copy(centre);
  return g;
}

/** Length of a polyline (mm). */
export function pathLength(points) {
  let len = 0;
  for (let i = 1; i < points.length; i++) len += points[i].distanceTo(points[i - 1]);
  return len;
}

/** The point at arc length `s` along a polyline, and the direction of the path there. */
export function pointAlong(points, s) {
  let at = 0;
  for (let i = 1; i < points.length; i++) {
    const d = points[i].distanceTo(points[i - 1]);
    if (at + d >= s || i === points.length - 1) {
      const f = d > 0 ? THREE.MathUtils.clamp((s - at) / d, 0, 1) : 0;
      return { point: points[i - 1].clone().lerp(points[i], f), tangent: points[i].clone().sub(points[i - 1]).normalize() };
    }
    at += d;
  }
  return { point: points[0].clone(), tangent: new THREE.Vector3(0, 1, 0) };
}

/**
 * The two halves of a closed strap. Each is its hanging strand (first point at the stone) as far as
 * `keep` mm of height, so that a close-up of the stone does not change, then an arc over the top that
 * ends level at its `endX`, where the closure sits. Both arcs end at the same height, which is solved
 * so that the two halves together measure `total` mm. `halves`: [{ strand, side, endX, zEnd }, …].
 */
export function closeLoop(halves, total, { keep = 40 } = {}) {
  const parts = halves.map(({ strand, side, endX = 0, zEnd }) => {
    const kept = strand.filter((p) => p.y - strand[0].y <= keep);
    const p0 = kept[kept.length - 1];
    const tangent = p0.clone().sub(kept[kept.length - 2]).normalize();
    const arc = (top) => {
      const rise = Math.max(1, top - p0.y);
      // Wider with height, as far as the sides of a neck.
      const w = Math.min(70, Math.abs(p0.x) + rise * 0.3);
      return new THREE.CubicBezierCurve3(
        p0, p0.clone().addScaledVector(tangent, rise * 0.5),
        new THREE.Vector3(side * w, top, zEnd ?? p0.z), new THREE.Vector3(endX, top, zEnd ?? p0.z),
      ).getSpacedPoints(160);
    };
    return { kept, arc, from: p0.y };
  });
  const measure = (top) => parts.reduce((sum, h) => sum + pathLength(h.kept) + pathLength(h.arc(top)), 0);
  let lo = Math.max(...parts.map((h) => h.from)) + 2, hi = lo + 1500;
  for (let i = 0; i < 48; i++) {
    const mid = (lo + hi) / 2;
    if (measure(mid) < total) lo = mid; else hi = mid;
  }
  return parts.map((h) => [...h.kept, ...h.arc((lo + hi) / 2).slice(1)]);
}

// A lobster clasp with its ring, built along +X: the ring's far side is at -left, the swivel's end
// at +right (mm, for scale 1).
const CLASP = { left: 4.3, right: 6.5 };
// A cord's end is glued into a cap this many cord radii long.
const CAP = 4;
// Sliding knot: the two ends run side by side over this length (mm), with tails beyond the knots.
const OVERLAP = 30, TAIL = 6, LEAD = 2; // LEAD: straight cord before the first knot

/** Size of a clasp for a chain link or cord of this size (mm). */
export function claspScale(size) {
  return THREE.MathUtils.clamp(size * 0.6, 0.7, 1.4);
}

/** Where the two halves of a strap end, as x from the middle of the closure (`cordRadius`: end caps). */
export function closureEnds(kind, scale, cordRadius = 0) {
  // The arcs of a sliding knot end level at the outer ends of the overlap; the cords cross it straight.
  if (kind === 'sliding-knot') return { left: -(OVERLAP / 2 + LEAD), right: OVERLAP / 2 + LEAD };
  if (kind !== 'clasp') return { left: 0, right: 0 };
  const cap = cordRadius * CAP * 0.5; // the cord ends half-way inside its cap
  return { left: -CLASP.left * scale - cap, right: CLASP.right * scale + cap };
}

/** A cord half continued across a sliding knot: the overlap and the tail beyond the far knot. */
export function withTail(path, kind, side) {
  if (kind !== 'sliding-knot') return path;
  const end = path[path.length - 1];
  return [...path, end.clone().add(new THREE.Vector3(-side * (OVERLAP + LEAD + TAIL), 0, 0))];
}

/** Lobster clasp and ring along +X about the origin. */
export function claspGroup(material, scale = 1) {
  const g = new THREE.Group();
  const s = scale;
  const ring = mesh(new THREE.TorusGeometry(2 * s, 0.35 * s, 10, 32), material);
  ring.rotation.x = Math.PI / 2;
  ring.position.x = -2.3 * s;
  const body = mesh(new THREE.TorusGeometry(2 * s, 0.55 * s, 12, 40).scale(1.7, 1, 1), material);
  body.position.x = 2.2 * s;
  const trigger = mesh(new THREE.SphereGeometry(0.6 * s, 12, 8), material);
  trigger.position.set(1.2 * s, 2.5 * s, 0);
  const swivel = mesh(new THREE.CylinderGeometry(0.55 * s, 0.55 * s, 1.2 * s, 12).rotateZ(Math.PI / 2), material);
  swivel.position.x = 5.9 * s;
  g.add(ring, body, trigger, swivel);
  return g;
}

/**
 * Adds the closure that joins the two ends of a strap (`left` and `right`, level with each other) and
 * returns the length it adds to the loop and its middle. `cord` ({ radius, material }) is given for a
 * cord, which gets end caps with a clasp and wrapped knots with a sliding knot.
 */
export function addClosure(group, { kind, left, right, scale, material, cord }) {
  const at = left.clone().add(right).multiplyScalar(0.5);
  const span = right.x - left.x;
  const c = new THREE.Group();
  c.userData.closure = kind;
  if (kind === 'clasp') {
    const clasp = claspGroup(material, scale);
    clasp.position.set(left.x + (cord ? cord.radius * CAP * 0.5 : 0) + CLASP.left * scale, at.y, at.z);
    c.add(clasp);
    if (cord) {
      for (const end of [left, right]) {
        const cap = mesh(new THREE.CylinderGeometry(cord.radius * 1.4, cord.radius * 1.4, cord.radius * CAP, 20).rotateZ(Math.PI / 2), material);
        cap.position.copy(end);
        c.add(cap);
      }
    }
  } else if (kind === 'sliding-knot' && cord) {
    // Each end is tied round the other strand: a wrapped knot at each end of the overlap, and a
    // small stopper at the end of each tail.
    const rc = cord.radius, tube2 = rc * 0.62;
    for (const side of [-1, 1]) {
      for (let i = 0; i < 3; i++) {
        const turn = mesh(new THREE.TorusGeometry(rc * 2.02 + tube2 - rc * 0.1, tube2, 12, 36).rotateY(Math.PI / 2), cord.material);
        turn.position.set(at.x + side * (OVERLAP / 2 - tube2 * 2 + i * tube2 * 2), at.y, at.z);
        c.add(turn);
      }
      const stop = mesh(new THREE.SphereGeometry(rc * 1.2, 16, 12), cord.material);
      // The strand from the left ends on the right, in its own plane, and the other way round.
      stop.position.set(at.x + side * (OVERLAP / 2 + TAIL), at.y, (side > 0 ? left : right).z);
      c.add(stop);
    }
  }
  c.userData.noFrame = true;
  group.add(c);
  return { span, at };
}

/** How long a bead is along its bore (mm). */
export function beadHeight(shape, size) {
  return size * ({ round: 1, barrel: 1.24, disc: 0.48 }[shape] ?? 1);
}

/** A bead with a bore of radius `bore` along Y: a solid of revolution, closed through the bore. */
export function beadGeometry(shape, size, bore) {
  const radius = size / 2, half = beadHeight(shape, size) / 2;
  const power = shape === 'barrel' ? 0.4 : 1;
  const profile = [];
  for (let i = 0; i <= 24; i++) {
    const a = -Math.PI / 2 + (Math.PI * i) / 24;
    // A round bead is a sphere with a bore; the others swell from the bore.
    const r = shape === 'round' ? Math.max(bore, radius * Math.cos(a)) : bore + (radius - bore) * Math.abs(Math.cos(a)) ** power;
    profile.push(new THREE.Vector2(r, half * Math.sin(a)));
  }
  profile.push(profile[0].clone()); // back down the bore
  const g = new THREE.LatheGeometry(profile, 40);
  // A lathe's faces follow the order of its profile: turn them outward if they came out inside out.
  const p = g.toNonIndexed().attributes.position;
  let volume = 0;
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
  for (let i = 0; i < p.count; i += 3) volume += a.fromBufferAttribute(p, i).dot(b.fromBufferAttribute(p, i + 1).cross(c.fromBufferAttribute(p, i + 2)));
  if (volume < 0) {
    const index = g.index.array;
    for (let i = 0; i < index.length; i += 3) [index[i + 1], index[i + 2]] = [index[i + 2], index[i + 1]];
    g.computeVertexNormals();
  }
  return g;
}

/** Threads `beads` on a strand, the first `from` mm along it, each turned along the strand. */
export function beadsAlong(group, path, beads, cordRadius, from) {
  let s = from;
  for (const b of beads) {
    const h = beadHeight(b.shape, b.size);
    const { point, tangent } = pointAlong(path, s + h / 2);
    const m = mesh(beadGeometry(b.shape, b.size, cordRadius * 1.08), b.material);
    m.position.copy(point);
    m.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), tangent);
    group.add(m);
    s += h + cordRadius * 8;
  }
}

/**
 * Path of a bracelet thread on one side, in stone-local coordinates: from the inside of the bead
 * over the front face, through the hole and back behind the stone into the bead again. `reach` is
 * the distance of the bead's centre (or of the knot, without a bead) from the stone's centre.
 */
export function sideThread(hole, deg, rc, reach) {
  const { n } = clockDir(deg);
  const zc = hole.z0 + hole.depth / 2;
  const r = hole.round + rc;
  const half = []; // front half, as [rho, z], from the bead to mid hole
  half.push([reach, zc + rc * 0.2], [(reach + hole.outer) / 2, zc + rc * 0.5]);
  const arc = (cx, a0, a1) => {
    for (let i = 0; i <= 8; i++) {
      const a = a0 + ((a1 - a0) * i) / 8;
      half.push([cx + r * Math.cos(a), hole.z0 + hole.depth - hole.round + r * Math.sin(a)]);
    }
  };
  arc(hole.outer - hole.round, Math.PI / 7, Math.PI / 2);
  arc(hole.radius + hole.round, Math.PI / 2, Math.PI);
  const back = half.map(([rho, z]) => [rho, 2 * zc - z]).reverse();
  return [...half, ...back].map(([rho, z]) => new THREE.Vector3(n.x * rho, n.y * rho, z));
}

/**
 * Bracelet thread: on each side (3 and 9 o'clock) a cord or wire loops round the stone's bar through
 * the hole and ends inside a spacer bead next to the rim. Returns the group (stone-local), the points
 * where the band continues (the bead centres) and the bead radius.
 */
export function braceletThread(stone, opts, threadMat, beadMat) {
  const hole = holeOf(stone);
  const rc = opts.thickness / 2;
  const g = follow(stone);
  const zc = hole.z0 + hole.depth / 2;
  const beadR = opts.bead ? opts.bead.size / 2 : 0;
  // The bead touches the rim; the thread slips into it beside the point of contact.
  const reach = hole.outer + (opts.bead ? beadR + rc * 0.2 : rc * 3);
  const ends = [];
  for (const deg of [90, 270]) {
    const { n } = clockDir(deg);
    const end = new THREE.Vector3(n.x * reach, n.y * reach, zc);
    // A bead stone is threaded straight through along X; a donut's bar is wrapped.
    const path = hole.axis === 'x' ? [new THREE.Vector3(0, 0, zc), end] : smoothPath(sideThread(hole, deg, rc, reach), rc * 0.4, rc);
    g.add(mesh(sweptCord(resample3(path, rc * 0.5), rc, new THREE.Vector3(n.y, -n.x, 0), 14), threadMat));
    if (opts.bead) {
      const b = mesh(new THREE.SphereGeometry(beadR, 48, 32), beadMat);
      b.position.copy(end);
      g.add(b);
    }
    ends.push(end);
  }
  return { group: g, ends, beadRadius: beadR };
}

/** Wrist section exponent: a superellipse slightly rounder than an ellipse (the scene's forearm uses it too). */
export const WRIST_EXPONENT = 2.4;

/** Height of the wrist section pushed outward by `d`, at a distance z from its middle. */
export function wristTop(a, b, d, z) {
  let best = -Infinity;
  for (const p of wristSection(a, b, d, 720)) if (Math.abs(p.z - z) < 0.5) best = Math.max(best, p.y);
  return best;
}

/** The wrist section in the YZ plane (x = 0) pushed outward by `d`, as a closed list of points. */
function wristSection(a, b, d, steps) {
  const pts = [];
  const k = WRIST_EXPONENT;
  for (let i = 0; i < steps; i++) {
    const t = (i / steps) * Math.PI * 2;
    const c = Math.cos(t), s = Math.sin(t);
    const y = Math.sign(c) * Math.abs(c) ** (2 / k), z = Math.sign(s) * Math.abs(s) ** (2 / k);
    const ny = (Math.sign(y) * Math.abs(y) ** (k - 1)) / b, nz = (Math.sign(z) * Math.abs(z) ** (k - 1)) / a;
    const l = Math.hypot(ny, nz);
    pts.push(new THREE.Vector3(0, b * y + (d * ny) / l, a * z + (d * nz) / l));
  }
  return pts;
}

/**
 * Band round the wrist from one bead to the other, passing under the wrist, pulled taut: straight from
 * each bead to the skin, then along it. `from` and `to` are world points with x = 0; the wrist has
 * half-width `a` and half-height `b`; `clearance` keeps the band's centre line off the skin.
 */
export function bandPath(from, to, a, b, clearance) {
  // The taut line is the convex hull of the beads and the wrist section.
  const pts = [from, to, ...wristSection(a, b, clearance, 720)].sort((p, q) => p.z - q.z || p.y - q.y);
  const cross = (o, p, q) => (p.z - o.z) * (q.y - o.y) - (p.y - o.y) * (q.z - o.z);
  const chain = (list) => {
    const h = [];
    for (const p of list) {
      while (h.length > 1 && cross(h[h.length - 2], h[h.length - 1], p) <= 0) h.pop();
      h.push(p);
    }
    h.pop();
    return h;
  };
  const hull = [...chain(pts), ...chain(pts.slice().reverse())];
  const i = hull.indexOf(from), j = hull.indexOf(to);
  if (i < 0 || j < 0) throw new Error('the band starts inside the wrist');
  const walk = (s, e) => {
    const out = [];
    for (let k = s; ; k = (k + 1) % hull.length) { out.push(hull[k]); if (k === e) return out; }
  };
  const lowest = (list) => Math.min(...list.map((p) => p.y));
  const one = walk(i, j), two = walk(j, i).reverse();
  return (lowest(one) <= lowest(two) ? one : two).map((p) => p.clone());
}

/** Number and spacing of the half knots of a band along a path, between two beads of radius `inset`. */
export function knotLayout(length, width, thickness, inset) {
  const run = length - 2 * inset;
  const count = Math.max(4, Math.round(run / Math.min(width * 0.25, thickness * 0.5)));
  return { count, pitch: run / count };
}

/**
 * Flat braided (macramé) band along a path: a sinnet of square knots. One cord crosses the front from
 * edge to edge at every half knot, the other crosses behind and loops over the first at the edges,
 * both round a flat core. `lateral` is the across-band direction (the arm axis); the front faces away
 * from that axis. The band leaves each end narrow, from inside a bead of radius `inset`.
 */
export function braidedBand(path, width, thickness, material, { lateral = new THREE.Vector3(1, 0, 0), inset = 0 } = {}) {
  const line = smoothPath(path, 0.1, 1.5);
  let length = 0;
  for (let i = 1; i < line.length; i++) length += line[i].distanceTo(line[i - 1]);
  const { count, pitch } = knotLayout(length, width, thickness, inset);
  const r = pitch * 0.54; // neighbouring turns press against each other
  const a = width / 2 - r, h = thickness / 2 - r;
  const lat = lateral.clone().normalize();
  const { tangents } = frames(line, lat);
  // The faces of the core wind the other way when the path runs against lateral x outward.
  const flipped = new THREE.Vector3().crossVectors(lat, tangents[line.length >> 1]).dot(line[line.length >> 1]) < 0;
  const place = (s, x, y) => {
    const f = THREE.MathUtils.clamp(s / length, 0, 1) * (line.length - 1);
    const k = Math.min(line.length - 2, Math.floor(f));
    const out = new THREE.Vector3().crossVectors(lat, tangents[k]);
    if (flipped) out.negate(); // away from the arm axis
    return line[k].clone().lerp(line[k + 1], f - k).addScaledVector(lat, x).addScaledVector(out, y);
  };
  // Narrow where it comes out of the bead, full width after the first knot.
  const grow = (s) => {
    const d = Math.min(s, length - s) - inset;
    return inset ? THREE.MathUtils.lerp(0.45, 1, THREE.MathUtils.smoothstep(d, 0, pitch * 1.4)) : 1;
  };
  const g = new THREE.Group();
  const per = 12;
  const cords = [[], []];
  for (let i = 0; i <= count * per; i++) {
    const phi = (i / per) * Math.PI;
    const s = inset + (i / per) * pitch;
    const u = Math.sin(Math.cos(phi) * (Math.PI / 2)); // edge to edge, lingering at the edges
    const w = grow(s);
    const arch = Math.sqrt(Math.max(0, 1 - Math.abs(u) ** 3));
    cords[0].push(place(s, a * u * w, h * (arch + 0.15 * (1 - arch)) * w));
    cords[1].push(place(s, -a * u * w, h * (-arch + 0.85 * u ** 6) * w));
  }
  for (const c of cords) g.add(mesh(sweptCord(c, r, lat), material));
  // The core the knots are tied round, from bead centre to bead centre.
  const N = Math.round(length / 0.4), M = 12;
  const pos = [], uv = [], index = [];
  for (let i = 0; i <= N; i++) for (let j = 0; j <= M; j++) {
    const s = (length * i) / N, t = (j / M) * Math.PI * 2;
    const c = Math.cos(t), n = Math.sin(t), w = grow(s);
    const p = place(s, a * 0.95 * w * Math.sign(c) * Math.abs(c) ** 0.5, h * 0.9 * w * Math.sign(n) * Math.abs(n) ** 0.5);
    pos.push(p.x, p.y, p.z);
    uv.push(s / (2 * Math.PI * r), (j / M) * 3);
  }
  for (let i = 0; i < N; i++) for (let j = 0; j < M; j++) {
    const p = i * (M + 1) + j, q = p + M + 1;
    if (flipped) index.push(p, p + 1, q, p + 1, q + 1, q);
    else index.push(p, q, p + 1, p + 1, q, q + 1);
  }
  const core = new THREE.BufferGeometry();
  core.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  core.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  core.setIndex(index);
  core.computeVertexNormals();
  g.add(mesh(core, material));
  return g;
}
