// Showcase scenes: backdrop, surface, wrist form, camera and lights around a built concept. The
// jewelry itself is never changed by a scene. Units are millimetres, like the design spec.
import * as THREE from 'three';
import { WRIST_EXPONENT } from './threads.js';

export const SCENES = ['studio', 'bokeh-blue', 'bokeh-warm', 'suede', 'wrist'];

function rng(seed) {
  let s = seed;
  return () => { s = (s * 16807) % 2147483647; return s / 2147483647; };
}

function matte(color, roughness = 1) {
  return new THREE.MeshStandardMaterial({ color, roughness, metalness: 0 });
}

function glow(color, intensity) {
  return new THREE.MeshStandardMaterial({ color: 0x000000, emissive: new THREE.Color(color), emissiveIntensity: intensity, roughness: 1 });
}

/** Procedural fibre normal map for suede and fabric (a canvas texture, tileable). */
function fibreNormalMap(seed = 3) {
  const n = 256;
  if (typeof document === 'undefined') return null; // tests run without a DOM
  const c = document.createElement('canvas');
  c.width = c.height = n;
  const g = c.getContext('2d');
  const img = g.createImageData(n, n);
  const r = rng(seed);
  const h = new Float32Array(n * n);
  for (let i = 0; i < n * n; i++) h[i] = r();
  // Blur the height a little so the fibres read as nap rather than noise.
  const at = (x, y) => h[((y + n) % n) * n + ((x + n) % n)];
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const dx = (at(x + 1, y) + at(x + 1, y + 1) - at(x - 1, y) - at(x - 1, y - 1)) * 0.25;
    const dy = (at(x, y + 1) + at(x + 1, y + 1) - at(x, y - 1) - at(x - 1, y - 1)) * 0.25;
    const i = (y * n + x) * 4;
    img.data[i] = 128 + dx * 90; img.data[i + 1] = 128 + dy * 90; img.data[i + 2] = 255; img.data[i + 3] = 255;
  }
  g.putImageData(img, 0, 0);
  const t = new THREE.CanvasTexture(c);
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.repeat.set(30, 30);
  return t;
}

const FOV = 26;

/** Where the showcase camera stands: far enough to fit the piece, times the scene's zoom. */
export function cameraPose(setup, sphere) {
  const fit = sphere.radius / Math.sin((FOV * Math.PI) / 360);
  return { fov: FOV, position: sphere.center.clone().addScaledVector(setup.viewDir, fit * setup.zoom) };
}

/**
 * Adds a light tent to an equirectangular HDRI in place: an even white light, stronger from above than
 * from below, so that polished metal reflects light between the studio's soft boxes instead of a dark
 * room. `strength` is the radiance added at the zenith.
 */
export function addLightTent(hdr, strength) {
  const { data, width, height } = hdr.image;
  const half = data instanceof Uint16Array;
  const channels = data.length / (width * height);
  for (let y = 0; y < height; y++) {
    const down = (hdr.flipY ? y + 0.5 : height - y - 0.5) / height; // 0 = zenith, 1 = nadir
    const add = strength * (0.25 + 0.75 * THREE.MathUtils.smoothstep(1 - down, 0.1, 0.75));
    for (let i = y * width * channels, end = i + width * channels; i < end; i += channels) {
      for (let c = 0; c < 3; c++) {
        data[i + c] = half ? THREE.DataUtils.toHalfFloat(Math.min(65000, THREE.DataUtils.fromHalfFloat(data[i + c]) + add)) : data[i + c] + add;
      }
    }
  }
  hdr.needsUpdate = true;
  return hdr;
}

// Painted backdrops, out of focus: a base colour and soft lights { x, y, r, c, a }, in fractions of the
// frame (x right and y down from the centre, 0.5 = the edge). `soft` is how much of a light is edge.
const BACKDROPS = {
  'bokeh-blue': {
    base: '#1b2a74', soft: 0.75,
    lights: [
      { x: -0.35, y: -0.4, r: 0.45, c: '#0c1450', a: 0.9 }, { x: 0.15, y: -0.45, r: 0.4, c: '#2c3c9e', a: 0.7 },
      { x: -0.45, y: 0.35, r: 0.4, c: '#0b1348', a: 0.85 }, { x: 0.42, y: 0.1, r: 0.35, c: '#3a50b8', a: 0.6 },
      { x: 0.08, y: 0.3, r: 0.13, c: '#8c8fb8', a: 0.75 }, { x: 0.28, y: 0.45, r: 0.15, c: '#93a2c8', a: 0.75 },
      { x: 0.5, y: -0.16, r: 0.11, c: '#7d8cc0', a: 0.7 }, { x: 0.45, y: 0.06, r: 0.12, c: '#6c78ae', a: 0.55 },
      { x: -0.12, y: 0.36, r: 0.14, c: '#4d5699', a: 0.6 }, { x: -0.3, y: -0.12, r: 0.16, c: '#2a3da4', a: 0.6 },
      { x: -0.02, y: -0.34, r: 0.12, c: '#4d5fc0', a: 0.5 },
    ],
  },
  'bokeh-warm': {
    base: '#2a1509', soft: 0.6,
    lights: [
      { x: 0.35, y: -0.35, r: 0.4, c: '#5a2c10', a: 0.8 }, { x: -0.4, y: 0.4, r: 0.4, c: '#160a05', a: 0.9 },
      { x: -0.36, y: -0.3, r: 0.13, c: '#ffb84e', a: 0.8 }, { x: -0.18, y: -0.42, r: 0.1, c: '#ffd58a', a: 0.7 },
      { x: 0.38, y: -0.2, r: 0.14, c: '#f29a3a', a: 0.75 }, { x: 0.45, y: 0.25, r: 0.12, c: '#ffcf80', a: 0.65 },
      { x: -0.44, y: 0.14, r: 0.11, c: '#e0802c', a: 0.65 }, { x: 0.22, y: 0.42, r: 0.13, c: '#d8742a', a: 0.6 },
      { x: -0.16, y: 0.42, r: 0.1, c: '#ffb04a', a: 0.55 },
    ],
  },
  // Yellow flowers in a dark room, far behind the wrist.
  wrist: {
    base: '#0e0f12', soft: 0.85,
    lights: [
      { x: -0.48, y: -0.48, r: 0.3, c: '#2a323c', a: 0.8 }, { x: -0.36, y: -0.2, r: 0.2, c: '#1f3216', a: 0.9 },
      { x: -0.45, y: -0.14, r: 0.1, c: '#35502a', a: 0.6 }, { x: -0.41, y: -0.32, r: 0.11, c: '#e8980c', a: 0.95, long: 1.5, turn: 20 },
      { x: -0.3, y: -0.42, r: 0.1, c: '#f7b416', a: 0.95, long: 1.4, turn: 60 }, { x: -0.25, y: -0.34, r: 0.12, c: '#d87406', a: 0.95, long: 1.5, turn: -50 },
      { x: -0.19, y: -0.41, r: 0.1, c: '#f9bb22', a: 0.9, long: 1.5, turn: -25 }, { x: -0.33, y: -0.36, r: 0.07, c: '#ffd23c', a: 0.85, long: 1.6, turn: 35 },
      { x: -0.27, y: -0.28, r: 0.07, c: '#f09c14', a: 0.9, long: 1.5, turn: 80 }, { x: 0.46, y: 0.3, r: 0.25, c: '#1a1a1e', a: 0.9 },
    ],
  },
};

/**
 * A backdrop plane facing the camera, `distance` mm behind the piece. It glows with its own colours,
 * so it looks the same whatever lights the piece.
 */
function backdrop(name, centre, dir, up, cameraDistance, distance) {
  const { base, lights, soft } = BACKDROPS[name];
  const margin = 2; // the plane is twice the frame, so that no edge shows
  let material;
  if (typeof document === 'undefined') material = glow(base, 1); // tests run without a DOM
  else {
    const n = 1024;
    const c = document.createElement('canvas');
    c.width = c.height = n;
    const g = c.getContext('2d');
    g.fillStyle = base;
    g.fillRect(0, 0, n, n);
    for (const l of lights) {
      const x = n * (0.5 + l.x / margin), y = n * (0.5 + l.y / margin), r = (n * l.r) / margin;
      const grad = g.createRadialGradient(0, 0, 0, 0, 0, r);
      const alpha = (v) => l.c + Math.round(255 * v).toString(16).padStart(2, '0');
      grad.addColorStop(0, alpha(l.a));
      for (let i = 0; i <= 8; i++) {
        const u = i / 8;
        grad.addColorStop(1 - soft + soft * u, alpha(l.a * (0.5 + 0.5 * Math.cos(Math.PI * u))));
      }
      g.save(); // `long` stretches a light into a petal, turned by `turn` degrees
      g.translate(x, y);
      g.rotate(((l.turn ?? 0) * Math.PI) / 180);
      g.scale(l.long ?? 1, 1 / (l.long ?? 1));
      g.fillStyle = grad;
      g.fillRect(-r, -r, 2 * r, 2 * r);
      g.restore();
    }
    // A little grain: smooth dark gradients show bands in 8 bits.
    const grain = rng(5), img = g.getImageData(0, 0, n, n);
    for (let i = 0; i < img.data.length; i += 4) {
      const d = (grain() - 0.5) * 5;
      for (let k = 0; k < 3; k++) img.data[i + k] += d;
    }
    g.putImageData(img, 0, 0);
    const map = new THREE.CanvasTexture(c);
    map.colorSpace = THREE.SRGBColorSpace;
    material = new THREE.MeshStandardMaterial({ color: 0x000000, emissive: 0xffffff, emissiveMap: map, roughness: 1 });
  }
  const width = 2 * Math.tan((FOV * Math.PI) / 360) * (cameraDistance + distance) * margin;
  const m = new THREE.Mesh(new THREE.PlaneGeometry(width, width), material);
  m.position.copy(centre).addScaledVector(dir, -distance);
  m.up.copy(up);
  m.lookAt(centre.clone().add(dir.clone().multiplyScalar(cameraDistance)));
  return m;
}

/**
 * @param {string} name scene name
 * @param {{ box: THREE.Box3, sphere: THREE.Sphere, layout: string, stoneBox: THREE.Box3, bottom?: number, wrist: {a:number,b:number}|null }} piece
 * @returns {{ group: THREE.Group, viewDir: THREE.Vector3, up: THREE.Vector3, aperture: number, background: THREE.Color, envIntensity: number, envRotation: number, tent: number, keyLight: number, zoom: number }}
 */
export function buildScene(name, piece) {
  const group = new THREE.Group();
  const { box, sphere } = piece;
  const bottom = piece.bottom ?? box.min.y; // lowest point of the piece, with the band that is not framed
  const R = sphere.radius;
  const centre = sphere.center.clone();
  const band = ['bracelet', 'bangle'].includes(piece.layout);
  const fit = R / Math.sin((FOV * Math.PI) / 360);
  let viewDir = band ? new THREE.Vector3(0.35, 0.85, 0.55) : new THREE.Vector3(0.28, 0.12, 1);
  // A ring is seen from above and beside the finger: the stone's face, its setting and the open band.
  if (piece.layout === 'ring') viewDir = new THREE.Vector3(0.75, 0.75, 0.6);
  const up = new THREE.Vector3(0, 1, 0);
  let aperture = 0;
  let background = new THREE.Color('#efebe5');
  let envIntensity = 1;
  let tent = 0.35; // light added all round, so that metal keeps its colour (addLightTent)
  let keyLight = 1.0;
  let keyFrom = new THREE.Vector3(0.5, 1, 1); // direction the key light comes from
  // Camera distance as a multiple of the distance that just fits the piece: hanging pieces are shown
  // with the stone at about 40 % of the width and the chain or cord rising out of the frame.
  // A ring fills the picture: it spans more than half of the width (the distance that fits its
  // bounding sphere leaves a wide margin round a ring seen from above).
  let zoom = band ? 1.3 : piece.layout === 'ring' ? 0.85 : 1.75;
  const envRotation = 1.2;

  if (name === 'studio') {
    // A seamless sweep: wall behind the piece curving into the floor below it.
    // With an arm in the picture both stay clear of its widest part.
    const arm = band ? piece.wrist : null;
    // A ring stands on the floor (its shadow under it), so the sweep begins to rise only behind it.
    const ring = piece.layout === 'ring';
    const rad = R * 2;
    const wallZ = Math.min(box.min.z - (ring ? rad + R * 0.5 : Math.max(6, R * 1.2)), arm ? -arm.a * 1.6 : Infinity);
    const floorY = arm ? -arm.b * 1.6 : ring ? bottom - 0.02 : band ? bottom - 0.5 : box.min.y - R * 2.5;
    const pts = [];
    for (let i = 0; i <= 24; i++) {
      const a = (Math.PI / 2) * (i / 24);
      pts.push(new THREE.Vector2(wallZ + rad - rad * Math.cos(a), floorY + rad - rad * Math.sin(a)));
    }
    const prof = [new THREE.Vector2(wallZ, floorY + R * 40), ...pts, new THREE.Vector2(wallZ + R * 40, floorY)];
    const geo = new THREE.BufferGeometry();
    const W = R * 60;
    const verts = [];
    for (let i = 0; i < prof.length - 1; i++) {
      const [p, q] = [prof[i], prof[i + 1]];
      verts.push(-W, p.y, p.x, W, p.y, p.x, W, q.y, q.x, -W, p.y, p.x, W, q.y, q.x, -W, q.y, q.x);
    }
    geo.setAttribute('position', new THREE.Float32BufferAttribute(verts, 3));
    geo.computeVertexNormals();
    const sweep = new THREE.Mesh(geo, matte('#f2eee8'));
    sweep.material.side = THREE.DoubleSide;
    sweep.receiveShadow = true;
    group.add(sweep);
    if (band && piece.wrist) group.add(wristForm(piece.wrist, '#f0e6dc', box));
    keyLight = 0; // the HDRI's soft boxes alone: soft shadows, as in a light tent
    envIntensity = 1.25;
  } else if (name === 'bokeh-blue' || name === 'bokeh-warm') {
    background = new THREE.Color(BACKDROPS[name].base);
    aperture = Math.max(1, R * 0.08);
    viewDir.normalize();
    group.add(backdrop(name, centre, viewDir, up, fit * zoom, R * 14));
    envIntensity = 0.9;
    tent = 0.85; // the dark backdrop gives metal nothing to reflect
    if (band && piece.wrist) group.add(wristForm(piece.wrist, SKIN, box));
  } else if (name === 'suede') {
    // The piece stands on a suede surface; a warm wall far behind falls out of focus.
    const floorY = bottom - 0.02; // the lowest point rests on the suede: nothing of the piece is buried
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(R * 80, R * 80), new THREE.MeshStandardMaterial({ color: '#dcc7ae', roughness: 1, normalMap: fibreNormalMap(), normalScale: new THREE.Vector2(0.6, 0.6) }));
    floor.rotation.x = -Math.PI / 2;
    floor.position.y = floorY;
    group.add(floor);
    const wall = new THREE.Mesh(new THREE.PlaneGeometry(R * 80, R * 40), matte('#ead9c6'));
    wall.position.set(centre.x, floorY + R * 10, box.min.z - R * 12);
    group.add(wall);
    if (piece.layout !== 'ring') viewDir = band ? new THREE.Vector3(0.3, 0.7, 0.65) : new THREE.Vector3(0.05, 0.16, 1);
    background = new THREE.Color('#ecdcc9');
    aperture = Math.max(1, R * 0.08);
    keyLight = 0.5;
    keyFrom = new THREE.Vector3(0.2, 1, 0.35); // overhead: a short contact shadow under the stone
  } else if (name === 'wrist') {
    if (!piece.wrist) throw new Error('the wrist scene needs a bracelet or bangle');
    // Seen from above the back of the wrist, the arm crossing the picture from the lower left to the
    // upper right and the band falling away on both sides of the stone.
    viewDir = new THREE.Vector3(0.1, 1, 0.22).normalize();
    up.set(0.64, 0, -0.77);
    zoom = 2.8;
    group.add(wristForm(piece.wrist, SKIN, box));
    background = new THREE.Color(BACKDROPS.wrist.base);
    aperture = 1;
    group.add(backdrop('wrist', centre, viewDir, up, fit * zoom, R * 12));
    // A soft box from the upper right over a dim room: the arm is modelled by light and shade and the
    // light grazes the skin's creases.
    envIntensity = 0.55;
    tent = 0.3;
    keyLight = 3;
    keyFrom = new THREE.Vector3(0.9, 1, -0.75);
  } else {
    throw new Error(`unknown scene ${name}`);
  }
  return { group, viewDir: viewDir.normalize(), up, aperture, background, envIntensity, envRotation, tent, keyLight, keyFrom: keyFrom.normalize(), zoom };
}

const SKIN = '#f0c5b0';
const SKIN_TILE = 25; // mm of skin per texture tile

/**
 * Normal map of skin: small irregular cells between fine creases, a little longer across the arm than
 * along it (tileable).
 */
function skinNormalMap(n = 1024, cells = 34) {
  if (typeof document === 'undefined') return null; // tests run without a DOM
  const r = rng(17);
  const px = new Float32Array(cells * cells), py = new Float32Array(cells * cells), lift = new Float32Array(cells * cells);
  for (let i = 0; i < cells * cells; i++) { px[i] = r(); py[i] = r(); lift[i] = r(); }
  const h = new Float32Array(n * n);
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const u = (x / n) * cells, v = (y / n) * cells, cu = Math.floor(u), cv = Math.floor(v);
    let d1 = 9, d2 = 9, id = 0;
    for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) {
      const k = ((cv + j + cells) % cells) * cells + ((cu + i + cells) % cells);
      const dx = (cu + i + px[k] - u) * 1.15, dy = (cv + j + py[k] - v) * 0.85;
      const d = Math.sqrt(dx * dx + dy * dy);
      if (d < d1) { d2 = d1; d1 = d; id = k; } else if (d < d2) d2 = d;
    }
    h[y * n + x] = Math.min(1, (d2 - d1) * 3) * (0.6 + 0.4 * lift[id]);
  }
  const at = (x, y) => h[((y + n) % n) * n + ((x + n) % n)];
  const c = document.createElement('canvas');
  c.width = c.height = n;
  const g = c.getContext('2d');
  const img = g.createImageData(n, n);
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const i = (y * n + x) * 4;
    img.data[i] = 128 + (at(x - 2, y) - at(x + 2, y)) * 60;
    img.data[i + 1] = 128 + (at(x, y + 2) - at(x, y - 2)) * 60;
    img.data[i + 2] = 240; img.data[i + 3] = 255;
  }
  g.putImageData(img, 0, 0);
  const t = new THREE.CanvasTexture(c);
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  return t;
}

/** Smooth 2D value noise in [0, 1]. */
function noise2(x, y) {
  const hash = (i, j) => { const s = Math.sin(i * 127.1 + j * 311.7) * 43758.5453; return s - Math.floor(s); };
  const i = Math.floor(x), j = Math.floor(y);
  const u = THREE.MathUtils.smoothstep(x - i, 0, 1), v = THREE.MathUtils.smoothstep(y - j, 0, 1);
  const mix = THREE.MathUtils.lerp;
  return mix(mix(hash(i, j), hash(i + 1, j), u), mix(hash(i, j + 1), hash(i + 1, j + 1), u), v);
}

/**
 * A skin-toned forearm round the X axis, the back of the wrist on top under the stone. At the bracelet
 * it has exactly the section the band lies on: `a` (half-width, along Z) by `b` (half-height, along Y).
 * It runs far past the picture on both sides.
 */
function wristForm({ a, b }, colour, box) {
  const cx = (box.min.x + box.max.x) / 2;
  const L0 = -260, L1 = 320, along = 290, around = 160;
  const smooth = THREE.MathUtils.smoothstep;
  const pos = [], uv = [], rgb = [], index = [];
  const tiles = Math.round((Math.PI * (a + b)) / SKIN_TILE); // whole tiles, so that the seam matches
  const blush = new THREE.Color(0.97, 0.72, 0.66), tint = new THREE.Color();
  for (let i = 0; i <= along; i++) {
    const x = L0 + ((L1 - L0) * i) / along;
    // Wider toward the elbow (+X) and, less, toward the hand.
    const grow = x >= 0 ? 1 + 0.4 * smooth(x, 0, 120) : 1 + 0.22 * smooth(-x, 0, 80);
    for (let j = 0; j <= around; j++) {
      const t = Math.PI + (j / around) * Math.PI * 2; // the seam runs under the arm
      const c = Math.cos(t), s = Math.sin(t);
      const k = WRIST_EXPONENT; // same section as the band path
      // The wrist bone: a low bump beside the bracelet, a little redder.
      const top = Math.atan2(s, c);
      const bone = Math.exp(-(((x + 24) / 8) ** 2) - ((top - 0.75) / 0.28) ** 2);
      const yy = (b * grow + 1.4 * bone) * Math.sign(c) * Math.abs(c) ** (2 / k);
      const zz = (a * grow + 1.4 * bone) * Math.sign(s) * Math.abs(s) ** (2 / k);
      pos.push(cx + x, yy, zz);
      uv.push(x / SKIN_TILE, (j / around) * tiles);
      const red = Math.min(1, 0.55 * bone + 0.5 * noise2(x / 16 + 50, (j / around) * 10) ** 2 + 0.12 * noise2(x / 4 + 90, (j / around) * 40));
      tint.setRGB(1, 1, 1).lerp(blush, red);
      rgb.push(tint.r, tint.g, tint.b, 1); // RGBA: the path tracer draws 3-component colours black
    }
  }
  const row = around + 1;
  for (let i = 0; i < along; i++) for (let j = 0; j < around; j++) {
    const p0 = i * row + j, q0 = p0 + row;
    index.push(p0, p0 + 1, q0, p0 + 1, q0 + 1, q0);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(rgb, 4));
  geo.setIndex(index);
  geo.computeVertexNormals();
  const skin = new THREE.MeshPhysicalMaterial({
    color: colour, vertexColors: true, roughness: 0.42, specularIntensity: 1,
    sheen: 0.3, sheenColor: new THREE.Color('#ffcfbd'), sheenRoughness: 0.6,
    normalMap: skinNormalMap(), normalScale: new THREE.Vector2(0.6, 0.6),
  });
  const m = new THREE.Mesh(geo, skin);
  m.name = 'arm';
  m.receiveShadow = true;
  return m;
}
