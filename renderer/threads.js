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

/** Chain links along a path (cable, rope or box), as a group. */
export function chainLinks(path, link, material, style = 'cable') {
  const g = new THREE.Group();
  const curve = new THREE.CatmullRomCurve3(path, false, 'centripetal');
  const len = curve.getLength();
  const count = Math.min(600, Math.max(2, Math.floor(len / (link * 0.8))));
  const thick = Math.max(0.12, link * (style === 'box' ? 0.14 : 0.12));
  const geo = style === 'box'
    ? new THREE.TorusGeometry(link * 0.5, thick, 4, 4).rotateZ(Math.PI / 4)
    : new THREE.TorusGeometry(link * 0.45, thick, 8, 18);
  for (let i = 0; i <= count; i++) {
    const tt = i / count;
    const m = mesh(geo, material);
    m.position.copy(curve.getPointAt(tt));
    m.quaternion.setFromUnitVectors(new THREE.Vector3(1, 0, 0), curve.getTangentAt(tt));
    m.rotateX((style === 'rope' ? i * 0.7 : i % 2) * (Math.PI / 2));
    if (style === 'rope') m.scale.set(1, 0.7, 0.7);
    g.add(m);
  }
  return g;
}

/** Half the width of a chain of this link size: the clearance its centre line needs. */
export function chainRadius(link, style = 'cable') {
  return link * (style === 'box' ? 0.5 : 0.45) + Math.max(0.12, link * (style === 'box' ? 0.14 : 0.12));
}

/** Upward strand from a start point, curving out of the frame on one side. */
function upStrand(from, side, spread, zEnd) {
  const pts = [from.clone()];
  for (let i = 1; i <= 14; i++) {
    const u = i / 14;
    pts.push(new THREE.Vector3(
      from.x + side * (u * spread * 0.25 + u * u * spread * 0.7),
      from.y + u * spread * 1.5,
      from.z + (zEnd - from.z) * Math.min(1, u * 2),
    ));
  }
  return pts;
}

/**
 * Chain through the hole of a hanging stone. The stone hangs with the top of its hole resting on the
 * chain; one strand rises across the front face, the other behind the stone.
 */
export function chainThrough(stone, opts, material) {
  const hole = holeOf(stone);
  const rc = chainRadius(opts.link, opts.style);
  const g = follow(stone);
  const zc = hole.z0 + hole.depth / 2;
  const spread = Math.max(20, hole.outer * 2);
  const frontDeg = opts.side === 'back' ? -28 : 28;
  const strand = (deg, front) => {
    const { n } = clockDir(deg);
    const zf = front ? hole.z0 + hole.depth + rc : hole.z0 - rc;
    const pts = [
      new THREE.Vector3(0, hole.radius - rc, zc),
      new THREE.Vector3(n.x * (hole.radius - rc * 0.3), n.y * (hole.radius - rc * 0.3), front ? zf - rc * 0.6 : zf + rc * 0.6),
      new THREE.Vector3(n.x * (hole.radius + hole.round + 0.2), n.y * (hole.radius + hole.round + 0.2), zf),
      new THREE.Vector3(n.x * (hole.outer - hole.round), n.y * (hole.outer - hole.round), zf),
      new THREE.Vector3(n.x * (hole.outer + rc * 0.4), n.y * (hole.outer + rc * 0.4), front ? zf - hole.round * 0.6 : zf + hole.round * 0.6),
    ];
    const up = upStrand(pts[pts.length - 1], Math.sign(n.x) || 1, spread, zc);
    return [...pts, ...up.slice(1)];
  };
  g.add(chainLinks(strand(frontDeg, true), opts.link, material, opts.style));
  g.add(chainLinks(strand(-frontDeg, false), opts.link, material, opts.style));
  g.userData.noFrame = true;
  return g;
}

/**
 * Cord folded through the hole (lark's head): two strands wrap the top bar side by side, rise above
 * the stone through `wraps` wrapped knots, then part and run out of the frame.
 */
export function cordLoop(stone, opts, material) {
  const hole = holeOf(stone);
  const rc = opts.thickness / 2;
  const g = follow(stone);
  const t = rc * 1.05;
  const zc = hole.z0 + hole.depth / 2;
  const spread = Math.max(20, hole.outer * 2);
  const parts = new THREE.Group();
  for (const s of [-1, 1]) parts.add(mesh(tube(barLoop(hole, 0, rc, s * t), rc, true), material));
  // Tails: from the top of the rim straight up through the knots.
  const top = hole.outer + rc;
  const knotLen = rc * 9;
  const gapLen = rc * 6;
  const knotsEnd = top + gapLen + opts.wraps * (knotLen + gapLen);
  for (const s of [-1, 1]) {
    const start = new THREE.Vector3(s * t, top - rc * 0.5, zc);
    const end = new THREE.Vector3(s * t, knotsEnd, zc);
    parts.add(mesh(tube([start, end], rc), material));
    // Beyond the knots the strands run out of the picture: not framed.
    const away = mesh(tube(upStrand(end.clone().setY(end.y - rc), s, spread, zc), rc), material);
    away.userData.noFrame = true;
    parts.add(away);
  }
  // Wrapped knots: tight coils around the pair of strands.
  for (let k = 0; k < opts.wraps; k++) {
    const y0 = top + gapLen + k * (knotLen + gapLen);
    const turns = 5;
    for (let i = 0; i < turns; i++) {
      // Inner edge of each turn presses 0.1 rc into the strands it binds.
      const ring = mesh(new THREE.TorusGeometry(t + rc * 1.8, rc * 0.92, 10, 32), material);
      ring.rotation.x = Math.PI / 2;
      // Barrel shape: middle turns slightly fuller.
      const bulge = 1 + 0.12 * Math.sin((Math.PI * (i + 0.5)) / turns);
      ring.scale.set(bulge, bulge, 1);
      ring.position.set(0, y0 + rc + (i * (knotLen - 2 * rc)) / (turns - 1), zc);
      parts.add(ring);
    }
  }
  g.add(parts);
  return g;
}

/** Path of a bracelet thread on one side: round the side bar, then out to the spacer bead. */
export function sideThread(stone, deg, rc) {
  const hole = holeOf(stone);
  return barLoop(hole, deg, rc, 0);
}

/**
 * Bracelet thread: on each side (3 and 9 o'clock) a cord or wire loops round the stone's bar through
 * the hole and runs out to a spacer bead touching the rim. Returns the group (stone-local) and the
 * bead centres in stone-local coordinates, where the band continues.
 */
export function braceletThread(stone, opts, threadMat, beadMat) {
  const hole = holeOf(stone);
  const rc = opts.thickness / 2;
  const g = follow(stone);
  const zc = hole.z0 + hole.depth / 2;
  const ends = [];
  for (const deg of [90, 270]) {
    const { n } = clockDir(deg);
    if (hole.axis === 'x') {
      // A bead is threaded straight through: the thread crosses it along X.
      g.add(mesh(tube([new THREE.Vector3(0, 0, zc), new THREE.Vector3(n.x * (hole.outer + 0.2), 0, zc)], rc), threadMat));
    } else {
      g.add(mesh(tube(barLoop(hole, deg, rc, 0), rc, true), threadMat));
    }
    const beadR = opts.bead ? opts.bead.size / 2 : 0;
    const beadC = new THREE.Vector3(n.x * (hole.outer + beadR + rc * 0.2), n.y * (hole.outer + beadR + rc * 0.2), zc);
    // The thread leaves the rim and runs through the bead to the band beyond it.
    const out = new THREE.Vector3(n.x * (hole.outer + 2 * beadR + rc * 3), n.y * (hole.outer + 2 * beadR + rc * 3), zc);
    g.add(mesh(tube([new THREE.Vector3(n.x * (hole.outer + rc * 0.5), n.y * (hole.outer + rc * 0.5), zc), out], rc), threadMat));
    if (opts.bead) {
      const b = mesh(new THREE.SphereGeometry(beadR, 32, 24), beadMat);
      b.position.copy(beadC);
      g.add(b);
    }
    ends.push(out);
  }
  return { group: g, ends };
}

/** Points along an ellipse arc in the YZ plane (x = 0), from angle a0 to a1 (0 = top, +Y). */
function ellipseArc(a, b, a0, a1, steps) {
  const pts = [];
  for (let i = 0; i <= steps; i++) {
    const t = a0 + ((a1 - a0) * i) / steps;
    pts.push(new THREE.Vector3(0, b * Math.cos(t), a * Math.sin(t)));
  }
  return pts;
}

/**
 * Band around the wrist from one bead end to the other, passing under the wrist. `from` and `to` are
 * world points (the thread ends); the band follows an ellipse of half-width `a` and half-height `b`.
 */
export function bandPath(from, to, a, b) {
  const angleOf = (p) => Math.atan2(p.z / a, p.y / b);
  let a0 = angleOf(from), a1 = angleOf(to);
  // Go the long way round (under the wrist), not across the top under the stone.
  if (a1 < a0) [a0, a1] = [a1, a0];
  const forward = a1 - a0;
  const pts = forward < Math.PI ? ellipseArc(a, b, a1 + 0.12, a0 + 2 * Math.PI - 0.12, 120) : ellipseArc(a, b, a0 + 0.12, a1 - 0.12, 120);
  const first = from.distanceTo(pts[0]) < to.distanceTo(pts[0]) ? from : to;
  const last = first === from ? to : from;
  return [first.clone(), ...pts, last.clone()];
}

/**
 * Flat braided (macramé) band along a path: `strands` cords zig-zag across the width and over and
 * under each other. `lateral` is the across-band direction (the arm axis).
 */
export function braidedBand(path, width, thickness, material, lateral = new THREE.Vector3(1, 0, 0), strands = 4) {
  const g = new THREE.Group();
  const curve = new THREE.CatmullRomCurve3(path, false, 'centripetal');
  const len = curve.getLength();
  const pitch = width * 0.9;
  const steps = Math.min(1600, Math.max(40, Math.round((len / pitch) * 12)));
  const rc = Math.min(thickness / 2, width / (strands * 1.6));
  for (let k = 0; k < strands; k++) {
    const pts = [];
    for (let i = 0; i <= steps; i++) {
      const u = i / steps;
      const p = curve.getPointAt(u);
      const tan = curve.getTangentAt(u);
      const normal = new THREE.Vector3().crossVectors(tan, lateral).normalize();
      const phase = (u * len) / pitch + k / strands;
      const tri = 2 * Math.abs(2 * (phase - Math.floor(phase + 0.5))) - 1; // -1..1 triangle wave
      const over = Math.sin(phase * Math.PI * 2) * (thickness / 2 - rc);
      pts.push(p.clone().addScaledVector(lateral, (tri * (width / 2 - rc))).addScaledVector(normal, over));
    }
    g.add(mesh(tube(pts, rc, false, Math.min(1800, steps * 2)), material));
  }
  return g;
}
