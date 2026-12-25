// Layouts place the setting (stones, settings, ornaments) and build the findings: bail, chain,
// cord, ring shank, bangle, bracelet, earring hook, stud post, brooch pin, hair stick.
import * as THREE from 'three';
import { tube, bandGeometry } from './geometry.js';
import { reader, finishPart, THREAD_TYPES } from './parts.js';
import {
  holeOf, chainThrough, cordLoop, braceletThread, bandPath, braidedBand, chainLinks, chainRadius, cordStrand, cordTube, hangStrand,
  resample3, wristTop, addClosure, beadGeometry, beadsAlong, claspGroup, claspScale, closeLoop, closureEnds, pathLength, pointAlong,
  sweptCord, withTail,
} from './threads.js';
import catalog from './parts.json' with { type: 'json' };
import { minDistance } from './check.js';
import { metalNames } from './materials.js';

// Reach of a clasp either side of its middle (mm at scale 1): see claspGroup.
const CLASP_SPAN = { left: 4.3, right: 6.5 };

const DEFAULT_FINDINGS = {
  pendant: ['bail'],
  necklace: ['bail', 'chain'],
  charm: ['jump-ring'],
  ring: ['ring-shank'],
  earring: ['earring-hook'],
  bracelet: ['bracelet-chain'],
  bangle: ['bangle-band'],
  brooch: ['brooch-pin'],
  'hair-pin': ['hair-stick'],
};

// Where the camera looks from for each view; "band" layouts wear the stone on top (+Y).
const VIEWS = {
  hanging: {
    front: { dir: [0, 0, 1], up: [0, 1, 0] },
    'three-quarter': { dir: [0.5, 0.28, 0.85], up: [0, 1, 0] },
    side: { dir: [1, 0.05, 0], up: [0, 1, 0] },
    back: { dir: [0, 0, -1], up: [0, 1, 0] },
    top: { dir: [0, 1, 0.2], up: [0, 0, -1] },
    whole: { dir: [0, 0, 1], up: [0, 1, 0] },
  },
  // The loop of a band lies in the YZ plane (the finger or wrist runs along X). `front` looks at the
  // stone from its long side, low and a little along the band, so that the loop reads as an open ring;
  // `top` looks straight down on the stone; `side` looks through the loop.
  band: {
    front: { dir: [0.42, 0.34, 1], up: [0, 1, 0] },
    'three-quarter': { dir: [0.85, 0.6, 0.75], up: [0, 1, 0] },
    side: { dir: [1, 0.08, 0.02], up: [0, 1, 0] },
    back: { dir: [0, -1, 0.15], up: [1, 0, 0] },
    top: { dir: [0, 1, 0.12], up: [1, 0, 0] },
    whole: { dir: [0.85, 0.6, 0.75], up: [0, 1, 0] },
  },
};

export function viewFor(layout, view) {
  const kind = ['ring', 'bangle', 'bracelet'].includes(layout) ? 'band' : 'hanging';
  const v = VIEWS[kind][view] ?? VIEWS[kind]['three-quarter'];
  return { kind, dir: new THREE.Vector3(...v.dir).normalize(), up: new THREE.Vector3(...v.up) };
}

/**
 * The box a picture of a built piece frames: without the chains, cords and sticks that run out of it.
 * With `whole`, everything: the band of a threaded bracelet too.
 */
export function frameOf(root, { whole = false } = {}) {
  root.updateMatrixWorld(true);
  const box = new THREE.Box3();
  root.traverse((o) => {
    if (!o.isMesh) return;
    if (!whole) for (let p = o; p; p = p.parent) if (p.userData.noFrame) return;
    box.expandByObject(o);
  });
  if (box.isEmpty()) box.set(new THREE.Vector3(-10, -10, -10), new THREE.Vector3(10, 10, 10));
  return box;
}

/**
 * Draft views that show the piece whole: `whole` for every layout (strap and closure included), and
 * the three-quarter and side views of a bracelet or bangle. The others show the stone close up.
 */
export function framesWhole(layout, view) {
  return view === 'whole' || (['bracelet', 'bangle'].includes(layout) && ['three-quarter', 'side'].includes(view));
}

/**
 * Camera distance at which a sphere of `radius` fits a picture of this vertical field of view (degrees)
 * and aspect (width / height): the narrower of the two fields of view decides.
 */
export function fitDistance(radius, fov, aspect = 1) {
  const vertical = (fov * Math.PI) / 360;
  const horizontal = Math.atan(Math.tan(vertical) * aspect);
  return radius / Math.sin(Math.min(vertical, horizontal));
}

/**
 * Size of the picture in CSS pixels. A headless browser's viewport is shorter than its window while
 * the page runs, but the screenshot shows the whole window: a capture is drawn for the window, or the
 * piece would end in a straight cut above the caption.
 */
export function pictureSize(win, interactive) {
  if (interactive) return [win.innerWidth, win.innerHeight];
  return [Math.max(win.innerWidth, win.outerWidth || 0), Math.max(win.innerHeight, win.outerHeight || 0)];
}

function mesh(geometry, material) {
  const m = new THREE.Mesh(geometry, material);
  m.castShadow = true;
  m.receiveShadow = true;
  return m;
}

/** One side of a chain hanging from the bail: it parts at the bail and grows steeper. */
function strandPath(top, spread, side) {
  const height = spread * 3;
  return hangStrand(top, side, height, { open: 0.7, steep: 0.26, reach: spread * 0.5, depth: (h) => top.z - (2 * h) / height });
}

const findings = {};

/**
 * Where a top finding (bail, jump ring, hook) attaches: the highest surface point of the piece on its
 * vertical axis (x = 0), found by casting rays straight down at several depths. Falls back to the top of
 * the bounding box when nothing is on the axis.
 */
function topAnchor(setting, box) {
  const ray = new THREE.Raycaster();
  let best = null;
  const meshes = [];
  setting.updateMatrixWorld(true);
  setting.traverse((o) => { if (o.isMesh) meshes.push(o); });
  for (let i = 0; i <= 8; i++) {
    const z = box.min.z + ((box.max.z - box.min.z) * i) / 8;
    ray.set(new THREE.Vector3(0, box.max.y + 5, z), new THREE.Vector3(0, -1, 0));
    const hit = ray.intersectObjects(meshes, false)[0];
    if (hit && (!best || hit.point.y > best.y)) best = hit.point.clone();
  }
  return best ?? new THREE.Vector3(0, box.max.y, (box.max.z + box.min.z) / 2);
}

findings.bail = (r, ctx, box, out) => {
  const style = r.str('style', 'loop', ['loop', 'tube', 'v']);
  const size = r.num('size', Math.max(3, (box.max.x - box.min.x) * 0.18), 1, 30);
  const mat = ctx.material(r.raw('material'), ctx.metal);
  const t = Math.max(0.5, size * 0.16);
  const anchor = out.anchor;
  const zc = anchor.z;
  // Sink the bail's foot slightly into the part it hangs from so the two are joined.
  const topY = anchor.y - Math.min(0.3, t * 0.3);
  const g = new THREE.Group();
  if (style === 'tube') {
    const tb = mesh(new THREE.CylinderGeometry(size * 0.38, size * 0.38, size * 1.1, 32, 1, true), mat);
    tb.rotation.z = Math.PI / 2;
    tb.position.set(0, topY + size * 0.45, zc);
    tb.material.side = THREE.DoubleSide;
    g.add(tb);
    // The foot stands on the piece (topY is already a little inside it) and reaches into the tube.
    g.add(mesh(new THREE.BoxGeometry(size * 0.5, size * 0.5, t), mat).translateY(topY + size * 0.25).translateZ(zc));
    out.hang = new THREE.Vector3(0, topY + size * 0.85, zc);
  } else if (style === 'v') {
    const pts = [new THREE.Vector3(-size * 0.35, topY - size * 0.1, zc), new THREE.Vector3(0, topY + size * 0.9, zc + size * 0.15), new THREE.Vector3(size * 0.35, topY - size * 0.1, zc)];
    g.add(mesh(tube(pts, t * 0.6), mat));
    out.hang = new THREE.Vector3(0, topY + size * 0.9, zc);
  } else {
    const ring = mesh(new THREE.TorusGeometry(size / 2, t / 2, 16, 48), mat);
    ring.rotation.y = Math.PI / 2;
    ring.position.set(0, topY + size / 2 + t * 0.3, zc);
    g.add(ring);
    const neck = mesh(new THREE.CylinderGeometry(t * 0.55, t * 0.7, t * 1.6, 16), mat);
    neck.position.set(0, topY + t * 0.2, zc);
    g.add(neck);
    out.hang = new THREE.Vector3(0, topY + size + t * 0.3, zc);
  }
  return g;
};

findings['jump-ring'] = (r, ctx, box, out) => {
  const size = r.num('size', 4, 1, 20);
  const t = r.num('thickness', 0.7, 0.2, 3);
  const zc = out.anchor.z;
  const top = out.anchor.y;
  const ring = mesh(new THREE.TorusGeometry(size / 2, t / 2, 12, 40), ctx.material(r.raw('material'), ctx.metal));
  ring.position.set(0, top + size / 2 - t, zc);
  out.hang = new THREE.Vector3(0, top + size - t, zc);
  return ring;
};

/** The material of a cord of a colour and kind (satin is the plain cord preset). */
function cordSpec(color, kind) {
  return kind === 'satin' ? `cord-${color}` : { cord: color, kind };
}

/**
 * A strap's worn length (mm) and closure. Without a length the strap runs out of the picture and a
 * closure cannot be drawn: asking for one is an error.
 */
function strapOf(r, lbl, ctx, closures) {
  const length = r.num('length', undefined, 350, 900);
  const given = r.raw('closure') !== undefined;
  const closure = r.str('closure', closures[0], closures);
  if (given && length === undefined) ctx.error(`${lbl}: closure needs length (the worn length of the strap in mm)`);
  return { length, closure };
}

/** The beads threaded on a cord of this thickness, checked: each { size, shape, on, material }. */
function beadsOf(r, lbl, ctx, thickness, stem) {
  const raw = r.raw('beads');
  if (raw === undefined) return [];
  if (!Array.isArray(raw) || raw.length > 12) { ctx.error(`${lbl}: beads must be a list of at most 12 beads`); return []; }
  return raw.flatMap((b, i) => {
    const bl = `${lbl}: bead ${i + 1}`;
    if (!b || typeof b !== 'object' || Array.isArray(b)) { ctx.error(`${bl}: must be { "size": mm, "material": name, "shape": round|barrel|disc, "on": stem|strands }`); return []; }
    const br = reader(b, bl, ctx.error);
    const size = br.num('size', 5, 1.5, 20);
    const shape = br.str('shape', 'round', ['round', 'barrel', 'disc']);
    const on = br.str('on', stem ? 'stem' : 'strands', stem ? ['stem', 'strands'] : ['strands']);
    const material = ctx.material(br.raw('material'), ctx.metal);
    finishPart(b, br, bl, ctx, 'cord bead', ['size', 'material', 'shape', 'on']);
    // The bore takes the cord with room to spare: both strands on the stem, one on a strand.
    const need = (on === 'stem' ? 3 : 1.5) * thickness;
    if (size < need) {
      ctx.error(`${bl}: ${size} mm is too small for ${on === 'stem' ? `two ${thickness} mm strands` : `a ${thickness} mm cord`} (at least ${need} mm)`);
      return [];
    }
    return [{ size, shape, on, material }];
  });
}

findings.chain = (r, ctx, box, out) => {
  const style = r.str('style', 'cable', ['cable', 'rope', 'box']);
  const link = r.num('link', 1.8, 0.5, 12);
  const strap = strapOf(r, out.label, ctx, ['clasp', 'none']);
  const top = out.hang ?? new THREE.Vector3(0, box.max.y, 0);
  const spread = Math.max(20, box.max.x - box.min.x);
  const mat = ctx.material(r.raw('material'), ctx.metal);
  const g = new THREE.Group();
  if (strap.length === undefined) {
    [-1, 1].forEach((side) => g.add(chainLinks(strandPath(top, spread, side), link, mat, style)));
  } else {
    const scale = claspScale(link);
    const ends = closureEnds(strap.closure, scale);
    const halves = closeLoop([-1, 1].map((side) => ({ strand: strandPath(top, spread, side), side, endX: side < 0 ? ends.left : ends.right })), strap.length - (ends.right - ends.left));
    halves.forEach((path) => g.add(chainLinks(path, link, mat, style)));
    const closure = addClosure(g, { kind: strap.closure, left: halves[0].at(-1), right: halves[1].at(-1), scale, material: mat });
    g.userData.loop = { length: pathLength(halves[0]) + pathLength(halves[1]) + closure.span, closure: closure.at };
  }
  g.userData.noFrame = true;
  return g;
};

findings.cord = (r, ctx, box, out) => {
  const thickness = r.num('thickness', 1.5, 0.3, 8);
  const color = r.str('color', 'red', catalog.cords.colours);
  const kind = r.str('kind', 'satin', catalog.cords.kinds);
  const knots = r.int('knots', 2, 0, 8);
  const strap = strapOf(r, out.label, ctx, ['sliding-knot', 'clasp', 'none']);
  const beads = beadsOf(r, out.label, ctx, thickness, false);
  const top = out.hang ?? new THREE.Vector3(0, box.max.y, 0);
  const spread = Math.max(20, box.max.x - box.min.x);
  const mat = ctx.material(cordSpec(color, kind));
  const rc = thickness / 2;
  const ends = strap.length === undefined ? null : closureEnds(strap.closure, claspScale(thickness), rc);
  const g = new THREE.Group();
  const strands = [-1, 1].map((side) => cordStrand(top, side, spread * 0.6));
  const halves = ends
    ? closeLoop(strands.map((strand, i) => {
      const side = i ? 1 : -1;
      return { strand, side, endX: side < 0 ? ends.left : ends.right, zEnd: top.z + (strap.closure === 'sliding-knot' ? side * rc * 1.02 : 0) };
    }), strap.length - (ends.right - ends.left))
    : strands;
  [-1, 1].forEach((side, i) => {
    const path = halves[i];
    if (ends) g.add(mesh(sweptCord(resample3(withTail(path, strap.closure, side), rc * 0.5), rc, new THREE.Vector3(0, 0, 1), 16), mat));
    else g.add(mesh(cordTube(path, rc), mat));
    const curve = new THREE.CatmullRomCurve3(strands[i]);
    const along = curve.getLength();
    const at = (k) => Math.min(0.9, 0.1 + k * 0.12);
    for (let k = 1; k <= knots; k++) {
      const knot = mesh(new THREE.SphereGeometry(thickness * 1.1, 16, 12), mat);
      knot.position.copy(ends ? pointAlong(path, at(k) * along).point : curve.getPointAt(at(k)));
      g.add(knot);
    }
    // Beads follow the last knot.
    beadsAlong(g, path, beads, rc, (knots ? at(knots) * along : 0) + rc * 8);
  });
  if (ends) {
    const closure = addClosure(g, { kind: strap.closure, left: halves[0].at(-1), right: halves[1].at(-1), scale: claspScale(thickness), material: ctx.material(ctx.metal), cord: { radius: rc, material: mat } });
    g.userData.loop = { length: pathLength(halves[0]) + pathLength(halves[1]) + closure.span, closure: closure.at };
  }
  g.userData.noFrame = true;
  return g;
};

function band(r, ctx, defaults) {
  const inner = r.num('inner', defaults.inner, 8, 90);
  const width = r.num('width', defaults.width, 0.8, 40);
  const thickness = r.num('thickness', defaults.thickness, 0.6, 20);
  const profile = r.str('profile', 'comfort', ['comfort', 'flat', 'knife']);
  const taper = r.num('taper', 1, 0.5, 3);
  const split = r.bool('split', false);
  const mat = ctx.material(r.raw('material'), ctx.metal);
  const top = (a) => Math.max(0, Math.cos(a)) ** 2;
  const g = new THREE.Group();
  if (split) {
    [-1, 1].forEach((side) => g.add(mesh(bandGeometry(inner, (a) => ({ width: width * 0.5, thickness, shift: side * width * (0.27 + 0.6 * top(a)) }), profile), mat)));
  } else {
    g.add(mesh(bandGeometry(inner, (a) => ({ width: width * (1 + (taper - 1) * top(a)), thickness }), profile), mat));
  }
  return { group: g, outer: inner / 2 + thickness };
}

findings['ring-shank'] = (r, ctx, box, out) => {
  const b = band(r, ctx, { inner: 17, width: 2.2, thickness: 1.7 });
  out.bandTop = b.outer;
  return b.group;
};

findings['bangle-band'] = (r, ctx, box, out) => {
  const b = band(r, ctx, { inner: 58, width: 10, thickness: 7 });
  out.bandTop = b.outer;
  return b.group;
};

findings['bracelet-chain'] = (r, ctx, box, out) => {
  const inner = r.num('inner', 56, 30, 90);
  const link = r.num('link', 2.5, 0.8, 12);
  const style = r.str('style', 'cable', ['cable', 'rope', 'box']);
  const pts = [];
  for (let i = 0; i < 64; i++) {
    const a = (i / 64) * Math.PI * 2;
    pts.push(new THREE.Vector3(0, Math.cos(a) * inner / 2, Math.sin(a) * inner / 2));
  }
  pts.push(pts[0].clone());
  out.bandTop = inner / 2 + link * 0.5;
  return chainLinks(pts, link, ctx.material(r.raw('material'), ctx.metal), style, { hint: new THREE.Vector3(0, 1, 0), closed: true });
};

findings['earring-hook'] = (r, ctx, box, out) => {
  const size = r.num('size', 14, 5, 40);
  const zc = out.anchor.z;
  const y = out.anchor.y;
  // A small ring joins the hook to the top of the piece.
  const join = 1.4;
  const pts = [
    new THREE.Vector3(0, y + join * 2 - 0.3, zc),
    new THREE.Vector3(0, y + size * 0.35, zc),
    new THREE.Vector3(0, y + size * 0.8, zc - size * 0.12),
    new THREE.Vector3(0, y + size * 0.85, zc - size * 0.45),
    new THREE.Vector3(0, y + size * 0.55, zc - size * 0.7),
    new THREE.Vector3(0, y + size * 0.2, zc - size * 0.75),
  ];
  const mat = ctx.material(r.raw('material'), ctx.metal);
  const g = new THREE.Group();
  g.add(mesh(tube(pts, 0.4), mat));
  const ring = mesh(new THREE.TorusGeometry(join, 0.35, 10, 28), mat);
  ring.rotation.y = Math.PI / 2;
  ring.position.set(0, y + join - 0.35, zc);
  g.add(ring);
  const ball = mesh(new THREE.SphereGeometry(0.9, 16, 12), mat);
  ball.position.copy(pts[1]);
  g.add(ball);
  return g;
};

/**
 * Where a finding behind the piece (stud post) meets it: the first surface a ray from behind hits on
 * the axis through (x, y). Null when nothing is there (the hole of a donut, an open frame).
 */
function backAnchor(setting, box, x, y) {
  const meshes = [];
  setting.updateMatrixWorld(true);
  setting.traverse((o) => { if (o.isMesh) meshes.push(o); });
  const ray = new THREE.Raycaster(new THREE.Vector3(x, y, box.min.z - 5), new THREE.Vector3(0, 0, 1));
  return ray.intersectObjects(meshes, false)[0]?.point ?? null;
}

findings['stud-post'] = (r, ctx, box, out) => {
  const length = r.num('length', 10, 4, 20);
  const mat = ctx.material(r.raw('material'), ctx.metal);
  const x = (box.max.x + box.min.x) / 2, y = (box.max.y + box.min.y) / 2;
  // The post starts just inside the back of the piece on its axis (the stone's back inside a bezel),
  // with a small pad as on a real stud.
  const z = (out.setting ? backAnchor(out.setting, box, x, y)?.z : undefined) ?? box.min.z;
  const g = new THREE.Group();
  const post = mesh(new THREE.CylinderGeometry(0.4, 0.4, length, 12), mat);
  post.rotation.x = Math.PI / 2;
  post.position.set(x, y, z + 0.15 - length / 2);
  const pad = mesh(new THREE.CylinderGeometry(1.1, 1.1, 0.35, 24), mat);
  pad.rotation.x = Math.PI / 2;
  pad.position.set(x, y, z + 0.15 - 0.175);
  g.add(post, pad);
  return g;
};

findings['brooch-pin'] = (r, ctx, box, out) => {
  const length = r.num('length', Math.max(10, (box.max.x - box.min.x) * 0.7), 6, 120);
  const mat = ctx.material(r.raw('material'), ctx.metal);
  const y = (box.max.y + box.min.y) / 2 + (box.max.y - box.min.y) * 0.15;
  // The hinge and the catch each stand on the back of the piece where they are (the stone's back or
  // its setting), found by a ray from behind; the pin runs between them, clear of the back.
  const ends = [-length / 2, length / 2];
  const backs = ends.map((x) => (out.setting ? backAnchor(out.setting, box, x, y)?.z : undefined) ?? box.min.z);
  const z = Math.min(...backs, box.min.z) - 1;
  const g = new THREE.Group();
  const pin = mesh(new THREE.CylinderGeometry(0.45, 0.2, length, 12), mat);
  pin.rotation.z = Math.PI / 2;
  pin.position.set(0, y, z);
  g.add(pin);
  const foot = (x, radius) => {
    const h = backs[x < 0 ? 0 : 1] + 0.15 - z;
    const post = mesh(new THREE.CylinderGeometry(radius, radius, h, 16), mat);
    post.rotation.x = Math.PI / 2;
    post.position.set(x, y, z + h / 2);
    g.add(post);
  };
  const coil = mesh(new THREE.TorusGeometry(0.75, 0.4, 10, 24), mat);
  coil.rotation.y = Math.PI / 2;
  coil.position.set(-length / 2, y, z);
  g.add(coil);
  foot(-length / 2 + 0.1, 0.5);
  const catchBox = mesh(new THREE.BoxGeometry(2.4, 2.4, 1.6), mat);
  catchBox.position.set(length / 2, y, z + 0.2);
  g.add(catchBox);
  foot(length / 2, 0.6);
  return g;
};

findings['hair-stick'] = (r, ctx, box) => {
  const length = r.num('length', 110, 30, 220);
  const stick = mesh(new THREE.CylinderGeometry(1.4, 0.5, length, 20), ctx.material(r.raw('material'), ctx.metal));
  // The stick runs down behind the piece from its centre.
  const cy = (box.max.y + box.min.y) / 2;
  stick.position.set(0, cy - length / 2, box.min.z - 1.25); // its head (radius 1.4) is let into the back
  stick.userData.noFrame = true;
  return stick;
};

// Findings of one group do the same job: a piece takes one of them.
const GROUPS = [['earring-hook', 'stud-post'], ['bail', 'jump-ring'], ['chain', 'cord']];
const BANDS = ['ring-shank', 'bangle-band', 'bracelet-chain'];
const article = (type) => (/^[aeiou]/.test(type) ? `an ${type}` : `a ${type}`);

/**
 * The findings to build: the spec's own, each type once and one per group (anything more is a spec
 * error, never dropped silently), plus the layout's defaults for the groups the spec left empty.
 */
function chooseFindings(layout, findingParts, ctx) {
  const chosen = [];
  for (const p of findingParts) {
    const lbl = label(p, layout);
    const twin = chosen.find((c) => c.type === p.type);
    if (twin) { ctx.error(`${lbl}: ${p.type} is given twice (part ${twin.index + 1} and part ${p.index + 1}); a piece takes one`); continue; }
    const group = GROUPS.find((g) => g.includes(p.type));
    const rival = group && chosen.find((c) => group.includes(c.type));
    if (rival) { ctx.error(`${lbl}: a piece takes ${article(group[0])} or ${article(group[1])}, not both (part ${rival.index + 1} is ${article(rival.type)})`); continue; }
    chosen.push(p);
  }
  // A thread through the stone replaces the layout's default bail, chain or bracelet chain.
  if (chosen.some((p) => THREAD_TYPES.includes(p.type))) return chosen;
  const defaults = [];
  for (const type of DEFAULT_FINDINGS[layout] ?? []) {
    const group = GROUPS.find((g) => g.includes(type)) ?? [type];
    if (!chosen.some((c) => group.includes(c.type))) defaults.push({ type });
  }
  return [...defaults, ...chosen];
}

/**
 * Arrange the setting and add findings. Returns the root group and the view kind.
 * `findingParts` are the spec's finding entries; defaults for the layout fill the rest.
 */
export function arrange(layout, setting, findingParts, ctx) {
  const root = new THREE.Group();
  const isBand = ['ring', 'bangle', 'bracelet'].includes(layout);
  const wanted = chooseFindings(layout, findingParts, ctx);
  if (wanted.some((p) => THREAD_TYPES.includes(p.type))) return arrangeThreaded(layout, setting, wanted, ctx, root);
  // Bail and jump ring first: chains and cords hang from them.
  const order = wanted.slice().sort((a, b) => ['bail', 'jump-ring'].includes(b.type) - ['bail', 'jump-ring'].includes(a.type));

  const pivot = new THREE.Group();
  pivot.add(setting);
  root.add(pivot);
  const out = { setting };
  const build = (p, box) => {
    const lbl = label(p, layout);
    const r = reader(p, lbl, ctx.error);
    out.label = lbl;
    const obj = findings[p.type](r, ctx, box, out);
    obj.userData.partLabel = lbl;
    obj.userData.partType = p.type;
    finishPart(p, r, lbl, ctx);
    root.add(obj);
    return obj;
  };

  if (isBand) {
    const bandPart = order.find((p) => BANDS.includes(p.type));
    const others = order.filter((p) => p !== bandPart);
    if (bandPart) out.band = build(bandPart, new THREE.Box3());
    // Stone faces +Y on top of the band, its length along the finger (X) unless east-west.
    const box = new THREE.Box3().setFromObject(setting);
    const eastWest = ctx.orientation === 'east-west';
    // Order YXZ applies X first (face +Z turns to +Y), then Y (length turns along X).
    pivot.rotation.set(-Math.PI / 2, eastWest ? 0 : Math.PI / 2, 0, 'YXZ');
    pivot.position.y = (out.bandTop ?? 0) - 0.35 - (setting.children.length && !box.isEmpty() ? box.min.z : 0);
    // Settle the setting onto the band: a split or curved band can leave the basket in the air.
    if (out.band && setting.children.length) {
      for (let i = 0; i < 4; i++) {
        root.updateMatrixWorld(true);
        const d = minDistance(setting, out.band, 6);
        if (!(d > 0.05) || !Number.isFinite(d)) break;
        pivot.position.y -= d + 0.03;
      }
    }
    others.forEach((p) => ctx.error(`${label(p, layout)}: not used with layout ${layout}`));
    return { root, view: 'band' };
  }

  const box = new THREE.Box3().setFromObject(setting);
  if (box.isEmpty()) box.set(new THREE.Vector3(-5, -5, -1), new THREE.Vector3(5, 5, 1));
  out.anchor = topAnchor(setting, box);
  for (const p of order) {
    if (!Object.hasOwn(findings, p.type) || BANDS.includes(p.type)) {
      ctx.error(`${label(p, layout)}: not used with layout ${layout}`);
      continue;
    }
    build(p, box);
  }
  return { root, view: 'hanging' };
}

function label(p, layout) {
  return p.index === undefined ? `${p.type} (added by the ${layout} layout)` : `part ${p.index + 1} (${p.type})`;
}

/** The stone a thread goes through: `around`, else the first stone with a hole. */
function threadStone(p, r, ctx, lbl) {
  const around = r.raw('around');
  const stone = around !== undefined ? ctx.stones.get(around) : ([...ctx.stones.values()].find((s) => holeOf(s)) ?? [...ctx.stones.values()][0]);
  if (!stone) { ctx.error(`${lbl}: around must name a stone defined earlier`); return null; }
  if (!holeOf(stone)) { ctx.error(`${lbl}: ${p.type} needs a stone with a hole (donut, bead, or a photo stone with a hole)`); return null; }
  return stone;
}

/** Wrist half-width and half-height (mm) for a band of equivalent inner diameter `inner`. */
export function wristOf(inner) {
  return { a: (inner / 2) * 1.12, b: (inner / 2) * 0.86 };
}

function arrangeThreaded(layout, setting, parts, ctx, root) {
  const pivot = new THREE.Group();
  pivot.add(setting);
  root.add(pivot);
  const hanging = ['pendant', 'necklace', 'charm'].includes(layout);
  const forLayout = {
    'chain-through': hanging, 'cord-loop': hanging,
    'bracelet-thread': layout === 'bracelet', 'braided-band': layout === 'bracelet', 'chain-band': layout === 'bracelet',
  };
  const usable = [];
  for (const p of parts) {
    const lbl = label(p, layout);
    if (!THREAD_TYPES.includes(p.type) || !forLayout[p.type]) {
      ctx.error(`${lbl}: not used with layout ${layout} together with a thread through the stone`);
      continue;
    }
    usable.push(p);
  }
  const add = (obj, lbl, p) => { obj.userData.partLabel = lbl; obj.userData.partType = p.type; root.add(obj); };

  if (hanging) {
    for (const p of usable) {
      const lbl = label(p, layout);
      const r = reader(p, lbl, ctx.error);
      const stone = threadStone(p, r, ctx, lbl);
      if (!stone) continue;
      if (p.type === 'chain-through') {
        const opts = { style: r.str('style', 'cable', ['cable', 'rope', 'box']), link: r.num('link', 1.2, 0.4, 8), side: r.str('side', 'front', ['front', 'back']), ...strapOf(r, lbl, ctx, ['clasp', 'none']) };
        add(chainThrough(stone, opts, ctx.material(r.raw('material'), ctx.metal)), lbl, p);
      } else {
        const color = r.str('color', 'black', catalog.cords.colours);
        const kind = r.str('kind', 'satin', catalog.cords.kinds);
        const thickness = r.num('thickness', 1.5, 0.4, 5);
        const opts = {
          thickness, wraps: r.int('wraps', 2, 0, 4), turns: r.int('turns', 3, 1, 8), knot: r.str('knot', 'wrap', ['wrap', 'flat', 'snake', 'button']),
          beads: beadsOf(r, lbl, ctx, thickness, true), ...strapOf(r, lbl, ctx, ['sliding-knot', 'clasp', 'none']), metal: ctx.material(ctx.metal),
        };
        add(cordLoop(stone, opts, ctx.material(cordSpec(color, kind))), lbl, p);
      }
      finishPart(p, r, lbl, ctx);
    }
    return { root, view: 'hanging' };
  }

  // Bracelet: the stone lies face up on the back of the wrist; the thread runs round the wrist.
  const thread = usable.find((p) => p.type === 'bracelet-thread');
  const bandPart = usable.find((p) => p.type === 'braided-band' || p.type === 'chain-band') ?? { type: 'chain-band' };
  if (!thread) {
    ctx.error(`${label(bandPart, layout)}: a bracelet band around a stone needs a bracelet-thread through the stone`);
    return { root, view: 'band' };
  }
  const tl = label(thread, layout);
  const tr = reader(thread, tl, ctx.error);
  const stone = threadStone(thread, tr, ctx, tl);
  if (!stone) return { root, view: 'band' };
  const bl = label(bandPart, layout);
  const br = reader(bandPart, bl, ctx.error);
  const inner = br.num('inner', 56, 40, 80);
  const { a, b } = wristOf(inner);
  const eastWest = ctx.orientation === 'east-west';
  pivot.rotation.set(-Math.PI / 2, eastWest ? 0 : Math.PI / 2, 0, 'YXZ');
  root.updateMatrixWorld(true);
  const sbox = new THREE.Box3().setFromObject(stone.object);
  pivot.position.y = b + 0.3 - sbox.min.y;

  const tmat = tr.str('material', 'cord-red', [...catalog.cords.colours.map((c) => `cord-${c}`), ...metalNames()]);
  const isWire = !tmat.startsWith('cord-');
  const opts = { thickness: tr.num('thickness', isWire ? 0.6 : 0.8, 0.2, 3) };
  const bead = tr.raw('bead');
  if (bead !== undefined) {
    if (!bead || typeof bead !== 'object' || Array.isArray(bead)) ctx.error(`${tl}: bead must be { "size": mm, "material": name }`);
    else {
      const bdr = reader(bead, `${tl} bead`, ctx.error);
      opts.bead = { size: bdr.num('size', 3.5, 1, 12) };
      opts.beadMaterial = bdr.raw('material') ?? ctx.metal;
      finishPart(bead, bdr, `${tl} bead`, ctx, 'bracelet-thread bead', ['size', 'material']);
    }
  }
  const built = braceletThread(stone, opts, ctx.material(tmat, ctx.metal), ctx.material(opts.beadMaterial, ctx.metal));
  const holder = new THREE.Group();
  holder.rotation.copy(pivot.rotation);
  holder.add(built.group);
  const place = () => {
    holder.position.copy(pivot.position);
    root.updateMatrixWorld(true);
    return built.ends.map((e) => built.group.localToWorld(e.clone()).setX(0));
  };
  add(holder, tl, thread);
  finishPart(thread, tr, tl, ctx);
  let ends = place();

  // The band's centre line runs `clear` above the skin. A band thicker than the stone is tall
  // lifts the stone, as it would on an arm, rather than cutting into the wrist.
  const startAt = (clear) => {
    const lift = Math.max(...ends.map((e) => wristTop(a, b, clear, e.z) + 0.05 - e.y));
    if (lift > 0) { pivot.position.y += lift; ends = place(); }
    return bandPath(ends[0], ends[1], a, b, clear);
  };
  // A closure sits under the wrist, at the lowest point of the band. A clasp parts the band there;
  // a sliding knot is a sleeve over it with two tails.
  const closure = br.str('closure', 'none', ['sliding-knot', 'clasp', 'none']);
  const parted = (line, before, after) => {
    const dense = resample3(line, 0.1);
    const low = dense.reduce((best, p, i) => (p.y < dense[best].y ? i : best), 0);
    const tangent = dense[Math.min(dense.length - 1, low + 5)].clone().sub(dense[Math.max(0, low - 5)]).normalize();
    return { dense, low, tangent, first: dense.slice(0, Math.max(2, low - Math.round(before / 0.1) + 1)), second: dense.slice(Math.min(dense.length - 2, low + Math.round(after / 0.1))) };
  };
  // Turns an object built along +X to lie along the band at its lowest point, its top away from the wrist.
  const under = (obj, at, tangent) => {
    const down = new THREE.Vector3(0, -1, 0).addScaledVector(tangent, tangent.y).normalize();
    obj.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(tangent, down, new THREE.Vector3().crossVectors(tangent, down)));
    obj.position.copy(at);
    return obj;
  };
  // A stretch of the band's line (dense points, 0.1 mm apart) moved sideways along the arm by `shift`.
  const alongside = (dense, from, to, shift) => {
    const pts = [];
    const step = from <= to ? 8 : -8;
    for (let i = from; step > 0 ? i <= to : i >= to; i += step) pts.push(dense[THREE.MathUtils.clamp(i, 0, dense.length - 1)].clone().setX(shift));
    return pts;
  };
  let band;
  let closed = null;
  if (bandPart.type === 'braided-band') {
    const color = br.str('color', 'red', catalog.cords.colours);
    const kind = br.str('kind', 'satin', catalog.cords.kinds);
    const width = br.num('width', 4, 1.5, 12);
    const th = br.num('thickness', 2, 0.8, 5);
    const mat = ctx.material(cordSpec(color, kind));
    const line = startAt(th / 2 + 0.2);
    if (closure === 'none') band = braidedBand(line, width, th, mat, { inset: built.beadRadius });
    else {
      band = new THREE.Group();
      const scale = claspScale(width * 0.4);
      const capLen = 3;
      const cut = closure === 'clasp' ? parted(line, CLASP_SPAN.left * scale + capLen / 2, CLASP_SPAN.right * scale + capLen / 2) : parted(line, 0, 0);
      closed = cut.dense[cut.low].clone();
      if (closure === 'clasp') {
        const metal = ctx.material(ctx.metal);
        // Each half narrows into an end cap, as a cord glued into a cap does.
        for (const half of [cut.first, cut.second]) band.add(braidedBand(half, width, th, mat, { inset: built.beadRadius }));
        for (const end of [cut.first.at(-1), cut.second[0]]) {
          band.add(under(mesh(new THREE.CylinderGeometry(Math.max(width * 0.3, th * 0.6), Math.max(width * 0.3, th * 0.6), capLen, 20).rotateZ(Math.PI / 2), metal), end, cut.tangent));
        }
        band.add(under(claspGroup(metal, scale), closed, cut.tangent));
      } else {
        band.add(braidedBand(line, width, th, mat, { inset: built.beadRadius }));
        // The sleeve: a wider knotted section over the two ends, which slide inside it.
        const reach = Math.round(7 / 0.1);
        const sleeve = cut.dense.slice(Math.max(0, cut.low - reach), cut.low + reach + 1);
        band.add(braidedBand(sleeve, width * 1.35, th * 1.5, mat));
        // The two tails come out of opposite ends of the sleeve and lie along the band, one on each
        // side of it, so nothing hangs below the sleeve (the piece can rest on a surface).
        const r0 = Math.max(0.4, th * 0.3);
        for (const dir of [-1, 1]) {
          const tail = alongside(cut.dense, cut.low + dir * (reach - 20), cut.low + dir * (reach + 130), dir * (width * 0.5 + r0 * 0.9));
          band.add(mesh(cordTube(tail, r0), mat));
          const stop = mesh(new THREE.SphereGeometry(r0 * 1.7, 16, 12), mat);
          stop.position.copy(tail.at(-1));
          band.add(stop);
        }
      }
    }
  } else {
    const style = br.str('style', 'cable', ['cable', 'rope', 'box']);
    const link = br.num('link', 1.6, 0.6, 6);
    const mat = ctx.material(br.raw('material'), ctx.metal);
    const path = resample3(startAt(chainRadius(link, style) + 0.05), 0.1);
    // The first link hooks into the bead instead of starting at its centre.
    const skip = Math.round((built.beadRadius + link * 0.3) / 0.1);
    const line = path.slice(skip, path.length - skip);
    if (closure === 'none') band = chainLinks(line, link, mat, style, { hint: new THREE.Vector3(0, 1, 0) });
    else {
      band = new THREE.Group();
      const scale = claspScale(link);
      const cut = closure === 'clasp' ? parted(line, CLASP_SPAN.left * scale, CLASP_SPAN.right * scale) : parted(line, 0, 0);
      closed = cut.dense[cut.low].clone();
      if (closure === 'clasp') {
        for (const half of [cut.first, cut.second]) band.add(chainLinks(half, link, mat, style, { hint: new THREE.Vector3(0, 1, 0) }));
        band.add(under(claspGroup(mat, scale), closed, cut.tangent));
      } else {
        band.add(chainLinks(line, link, mat, style, { hint: new THREE.Vector3(0, 1, 0) }));
        // A slider bead over both ends of the chain, each end hanging from it with a small ball.
        const size = link * 2.6;
        band.add(under(mesh(beadGeometry('barrel', size, chainRadius(link, style) * 1.05).rotateZ(Math.PI / 2), mat), closed, cut.tangent));
        // The two ends of the chain run on from the slider along the band, one on each side of it,
        // each ending in a small ball.
        const off = chainRadius(link, style) * 1.9;
        for (const dir of [-1, 1]) {
          const tail = alongside(cut.dense, cut.low + dir * 10, cut.low + dir * 140, dir * off);
          band.add(chainLinks(tail, link * 0.8, mat, style, { hint: new THREE.Vector3(0, 1, 0) }));
          const stop = mesh(new THREE.SphereGeometry(link * 0.6, 16, 12), mat);
          stop.position.copy(tail.at(-1));
          band.add(stop);
        }
      }
    }
  }
  if (closed) band.userData.closure = { kind: closure, at: closed };
  band.userData.noFrame = true;
  add(band, bl, bandPart);
  finishPart(bandPart, br, bl, ctx);
  root.userData.wrist = { a, b };
  return { root, view: 'band' };
}
