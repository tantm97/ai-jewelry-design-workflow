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

/** Out-of-focus lights far behind the piece, spread over the frame. */
function bokehField(group, centre, dir, up, right, distance, colours, count, seed) {
  const r = rng(seed);
  for (let i = 0; i < count; i++) {
    const c = colours[Math.floor(r() * colours.length)];
    const s = new THREE.Mesh(new THREE.SphereGeometry(4 + r() * 10, 16, 12), glow(c.color, c.intensity * (0.5 + r())));
    const spread = distance * 0.55;
    s.position.copy(centre)
      .addScaledVector(dir, -distance * (0.85 + r() * 0.3))
      .addScaledVector(right, (r() - 0.5) * 2 * spread)
      .addScaledVector(up, (r() - 0.5) * 2 * spread);
    group.add(s);
  }
}

/**
 * @param {string} name scene name
 * @param {{ box: THREE.Box3, sphere: THREE.Sphere, layout: string, stoneBox: THREE.Box3, wrist: {a:number,b:number}|null }} piece
 * @returns {{ group: THREE.Group, viewDir: THREE.Vector3, up: THREE.Vector3, aperture: number, background: THREE.Color, envIntensity: number, envRotation: number, keyLight: number, zoom: number }}
 */
export function buildScene(name, piece) {
  const group = new THREE.Group();
  const { box, sphere, stoneBox } = piece;
  const R = sphere.radius;
  const centre = sphere.center.clone();
  const band = ['bracelet', 'bangle'].includes(piece.layout);
  let viewDir = band ? new THREE.Vector3(0.35, 0.85, 0.55) : new THREE.Vector3(0.28, 0.12, 1);
  const up = new THREE.Vector3(0, 1, 0);
  let aperture = 0;
  let background = new THREE.Color('#efebe5');
  let envIntensity = 1;
  let keyLight = 1.0;
  let keyFrom = new THREE.Vector3(0.5, 1, 1); // direction the key light comes from
  // Camera distance as a multiple of the distance that just fits the piece: hanging pieces are shown
  // with the stone at about 40 % of the width and the chain or cord rising out of the frame.
  let zoom = band ? 1.3 : 1.75;
  const envRotation = 1.2;

  if (name === 'studio') {
    // A seamless sweep: wall behind the piece curving into the floor below it.
    const wallZ = box.min.z - Math.max(6, R * 1.2);
    const floorY = band ? box.min.y - 0.5 : box.min.y - R * 2.5;
    const curve = new THREE.Shape();
    const rad = R * 2;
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
    const blue = name === 'bokeh-blue';
    background = new THREE.Color(blue ? '#0c1a4a' : '#1c120c');
    aperture = Math.max(1.5, R * 0.18);
    const dist = R * 14;
    const right = new THREE.Vector3().crossVectors(up, viewDir).normalize();
    const camUp = new THREE.Vector3().crossVectors(viewDir, right).normalize();
    // Backdrop plane behind the lights, facing the camera.
    const back = new THREE.Mesh(new THREE.PlaneGeometry(dist * 6, dist * 6), glow(blue ? '#18307a' : '#2a1608', 0.6));
    back.position.copy(centre).addScaledVector(viewDir, -dist * 1.4);
    back.lookAt(centre);
    group.add(back);
    const colours = blue
      ? [{ color: '#4f74d6', intensity: 1.2 }, { color: '#9db4ff', intensity: 1.4 }, { color: '#2a4bb5', intensity: 1.0 }]
      : [{ color: '#ffb340', intensity: 1.6 }, { color: '#ffd27a', intensity: 1.4 }, { color: '#e07a2a', intensity: 1.1 }];
    bokehField(group, centre, viewDir, camUp, right, dist, colours, 28, blue ? 11 : 29);
    envIntensity = 0.8;
    if (band && piece.wrist) group.add(wristForm(piece.wrist, '#e9b9a3', box));
  } else if (name === 'suede') {
    // The piece stands on a suede surface; a warm wall far behind falls out of focus.
    const floorY = stoneBox.min.y - 0.02; // the stone rests on the suede
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(R * 80, R * 80), new THREE.MeshStandardMaterial({ color: '#dcc7ae', roughness: 1, normalMap: fibreNormalMap(), normalScale: new THREE.Vector2(0.6, 0.6) }));
    floor.rotation.x = -Math.PI / 2;
    floor.position.y = floorY;
    group.add(floor);
    const wall = new THREE.Mesh(new THREE.PlaneGeometry(R * 80, R * 40), matte('#ead9c6'));
    wall.position.set(centre.x, floorY + R * 10, box.min.z - R * 12);
    group.add(wall);
    viewDir = band ? new THREE.Vector3(0.3, 0.7, 0.65) : new THREE.Vector3(0.05, 0.16, 1);
    background = new THREE.Color('#ecdcc9');
    aperture = Math.max(1, R * 0.08);
    keyLight = 0.5;
    keyFrom = new THREE.Vector3(0.2, 1, 0.35); // overhead: a short contact shadow under the stone
  } else if (name === 'wrist') {
    if (!piece.wrist) throw new Error('the wrist scene needs a bracelet or bangle');
    group.add(wristForm(piece.wrist, '#e9b9a3', box));
    background = new THREE.Color('#140d0a');
    aperture = Math.max(3, R * 0.25); // flowers far behind fall well out of focus
    const dist = R * 9;
    const right = new THREE.Vector3().crossVectors(up, viewDir).normalize();
    const camUp = new THREE.Vector3().crossVectors(viewDir, right).normalize();
    bokehField(group, centre, viewDir, camUp, right, dist, [{ color: '#ffb340', intensity: 1.5 }, { color: '#ffd27a', intensity: 1.2 }, { color: '#e8892c', intensity: 1.0 }], 22, 41);
    viewDir = new THREE.Vector3(0.75, 0.62, 0.45);
    keyLight = 1.1;
    zoom = 2.7; // show the forearm's curve and the band running round it
  } else {
    throw new Error(`unknown scene ${name}`);
  }
  return { group, viewDir: viewDir.normalize(), up, aperture, background, envIntensity, envRotation, keyLight, keyFrom: keyFrom.normalize(), zoom };
}

/**
 * A skin-toned wrist form around the X axis (the arm), its back on top under the stone. Elliptical
 * section `a` (half-width, along Z) by `b` (half-height, along Y), slightly tapering toward the hand.
 */
function wristForm({ a, b }, colour, box) {
  // A forearm: at the bracelet exactly the wrist section (the band hugs it), growing toward the elbow
  // (+X) by about 30 % over 120 mm and slightly toward the hand; the top a little rounder than an
  // ellipse so it reads as an arm, not a slab.
  const cx = (box.min.x + box.max.x) / 2;
  const L0 = -70, L1 = 150, along = 90, around = 128;
  const pos = [];
  const index = [];
  for (let i = 0; i <= along; i++) {
    const x = L0 + ((L1 - L0) * i) / along;
    const grow = x >= 0 ? 1 + 0.3 * Math.min(1, x / 120) ** 1.3 : 1 + 0.06 * Math.min(1, -x / 60);
    for (let j = 0; j < around; j++) {
      const t = (j / around) * Math.PI * 2;
      const c = Math.cos(t), s = Math.sin(t);
      const k = WRIST_EXPONENT; // same section as the band path
      const yy = b * grow * Math.sign(c) * Math.abs(c) ** (2 / k);
      const zz = a * grow * Math.sign(s) * Math.abs(s) ** (2 / k);
      pos.push(cx + x, yy, zz);
    }
  }
  for (let i = 0; i < along; i++) for (let j = 0; j < around; j++) {
    const p0 = i * around + j, p1 = i * around + ((j + 1) % around), q0 = p0 + around, q1 = p1 + around;
    index.push(p0, p1, q0, p1, q1, q0);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setIndex(index);
  geo.computeVertexNormals();
  const uv = new Float32Array((along + 1) * around * 2);
  for (let i = 0; i <= along; i++) for (let j = 0; j < around; j++) {
    uv[(i * around + j) * 2] = i / along; uv[(i * around + j) * 2 + 1] = j / around;
  }
  geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  const skinBump = fibreNormalMap(7);
  skinBump.repeat.set(40, 60);
  const skin = new THREE.MeshPhysicalMaterial({
    color: colour, roughness: 0.6, sheen: 0.5, sheenColor: new THREE.Color('#ffd9c8'), sheenRoughness: 0.6,
    normalMap: skinBump, normalScale: new THREE.Vector2(0.25, 0.25),
  });
  const m = new THREE.Mesh(geo, skin);
  m.receiveShadow = true;
  return m;
}
