// Showcase page: path traces one concept in a scene, progressively, in real time, then delivers the
// PNG to jdw over loopback with its one-time token. Query parameters:
//   concept=<id> | spec=<url>   scene=<name>   size=<px>   samples=<n>   token=<one-time token>
// The face of a photo stone is drawn last with the photo's own pixels (unlit, not tone mapped), so
// the user's stone is never relit or recoloured; the path tracer only supplies the light it casts.
import * as THREE from 'three';
import { HDRLoader } from './vendor/HDRLoader.js';
import { WebGLPathTracer, PhysicalCamera } from './vendor/three-gpu-pathtracer.module.js';
import { buildModel, stoneDisclosure } from './build.js';
import { tracedMaterial } from './materials.js';
import { buildScene, cameraPose, addLightTent, SCENES } from './scenes.js';
import { frameOf } from './layouts.js';
import { healSpecks } from './specks.js';

window.__jdwStarted = true; // the page's watchdog (showcase.html) reports a script that never got here
const q = new URLSearchParams(location.search);
const sceneName = q.get('scene') ?? 'studio';
const size = Math.min(2400, Math.max(300, Number(q.get('size') ?? 1200)));
const target = Math.min(4096, Math.max(1, Number(q.get('samples') ?? 256)));
const token = q.get('token');

const status = (t) => { document.title = t; };

async function post(path, body, type) {
  if (!token) return;
  const res = await fetch(`${path}?token=${encodeURIComponent(token)}${path.endsWith('result') ? `&samples=${reached}` : ''}`, {
    method: 'POST', headers: { 'Content-Type': type }, body,
  });
  if (!res.ok) throw new Error(`jdw refused the image: ${res.status}`);
}

let reached = 0;

async function fail(problems) {
  const el = document.getElementById('errors');
  el.textContent = problems.join('\n');
  el.style.display = 'block';
  status('failed');
  window.__jdwReported = true;
  try { await post('/api/showcase/failed', JSON.stringify({ problems }), 'application/json'); } catch { /* jdw reaches its deadline */ }
}

async function load() {
  const id = q.get('concept');
  const url = id ? `/api/concept/${encodeURIComponent(id)}` : q.get('spec');
  if (!url) throw new Error('no concept or spec given');
  const res = await fetch(url);
  if (!res.ok) throw new Error(`could not load ${url}: ${res.status}`);
  const data = await res.json();
  return data.concept ? data : { concept: data, sources: {} };
}

/** Materials the path tracer handles (see tracedMaterial); photo faces are set aside to be redrawn. */
function forPathTracing(root, photoTextures) {
  const faces = []; // { mesh, index, material } photo faces to redraw exactly after tracing
  const convert = (m, mesh, index) => {
    if (m.isMeshBasicMaterial && m.map && photoTextures.has(m.map)) {
      faces.push({ mesh, index, material: m });
      // The band where the photo fades into the lit side: only the side under it is traced.
      if (m.transparent && m.vertexColors) { mesh.visible = false; return m; }
      // During tracing the face emits the photo's light so that reflections and bounce light match it.
      return new THREE.MeshStandardMaterial({ color: 0x000000, emissive: 0xffffff, emissiveMap: m.map, roughness: 0.3, alphaTest: m.alphaTest, alphaMap: m.alphaTest > 0 ? m.map : null });
    }
    return tracedMaterial(m);
  };
  root.traverse((o) => {
    if (!o.isMesh) return;
    o.material = Array.isArray(o.material) ? o.material.map((m, i) => convert(m, o, i)) : convert(o.material, o, -1);
  });
  return faces;
}

/** Redraws photo faces on top of the traced image with the photo's own pixels, depth-tested. */
function overlayPhotoFaces(renderer, scene, camera, faces) {
  if (!faces.length) return;
  for (const f of faces) f.mesh.visible = true;
  const saved = new Map();
  scene.traverse((o) => { if (o.isMesh) saved.set(o, o.material); });
  const bg = scene.background;
  scene.background = null;
  renderer.autoClear = false;
  renderer.clearDepth();
  // Depth of everything (so a chain in front of the face stays in front).
  const depthOnly = new THREE.MeshBasicMaterial({ colorWrite: false });
  scene.traverse((o) => { if (o.isMesh) o.material = Array.isArray(saved.get(o)) ? saved.get(o).map(() => depthOnly) : depthOnly; });
  renderer.render(scene, camera);
  // Then only the faces, unlit and not tone mapped.
  const hidden = new THREE.MeshBasicMaterial({ colorWrite: false, depthWrite: false });
  const faceMeshes = new Set(faces.map((f) => f.mesh));
  scene.traverse((o) => {
    if (!o.isMesh) return;
    if (!faceMeshes.has(o)) { o.visible = false; return; }
    const mats = Array.isArray(saved.get(o)) ? saved.get(o).map(() => hidden) : hidden;
    // The original face material (its shader keeps the fill colour); depth test is less-or-equal,
    // so the face passes against its own depth from the pass above.
    for (const f of faces.filter((x) => x.mesh === o)) {
      if (Array.isArray(mats)) mats[f.index] = f.material; else o.material = f.material;
    }
    if (Array.isArray(mats)) o.material = mats;
  });
  renderer.render(scene, camera);
  scene.background = bg;
}

async function main() {
  if (!SCENES.includes(sceneName)) return fail([`unknown scene ${sceneName}`]);
  status('loading');
  const { concept, sources } = await load();
  const used = new Set(stoneDisclosure(concept.model).photos);
  const photos = {};
  const loader = new THREE.TextureLoader();
  await Promise.all(Object.entries(sources ?? {}).map(async ([sid, s]) => {
    if (!used.has(sid) || !s.cutout_url) return;
    const tex = await loader.loadAsync(s.cutout_url).catch(() => { throw new Error(`could not load the photo of ${sid} (its cut-out is missing or unreadable; add the source again)`); });
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = 8;
    photos[sid] = tex;
  }));
  const built = buildModel(concept.model, { photos, sources });
  if (built.errors.length || built.construction.length) {
    return fail([...built.errors, ...built.construction.map((c) => `construction: ${c}`)]);
  }

  const renderer = new THREE.WebGLRenderer({ antialias: false, preserveDrawingBuffer: true });
  renderer.setPixelRatio(1);
  renderer.setSize(size, size);
  // Neutral keeps saturated colours (red cord, yellow gold) that AgX washes out.
  renderer.toneMapping = THREE.NeutralToneMapping;
  renderer.toneMappingExposure = 1.0;
  document.body.prepend(renderer.domElement);

  const scene = new THREE.Scene();
  scene.add(built.root);
  const box = frameOf(built.root);
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const stoneBox = new THREE.Box3();
  for (const s of built.stones.values()) stoneBox.expandByObject(s.object);

  const setup = buildScene(sceneName, { box, sphere, layout: built.layout, stoneBox, bottom: new THREE.Box3().setFromObject(built.root).min.y, wrist: built.wrist });
  scene.add(setup.group);
  scene.background = setup.background;

  const hdr = await new HDRLoader().setDataType(THREE.FloatType).loadAsync('./vendor/studio_small_09_1k.hdr').catch(() => { throw new Error('could not load the studio lighting (renderer/vendor/studio_small_09_1k.hdr)'); });
  hdr.mapping = THREE.EquirectangularReflectionMapping;
  addLightTent(hdr, setup.tent);
  scene.environment = hdr;
  scene.environmentIntensity = setup.envIntensity;
  scene.environmentRotation = new THREE.Euler(0, setup.envRotation, 0);

  const pose = cameraPose(setup, sphere);
  const camera = new PhysicalCamera(pose.fov, 1, 0.1, 20000);
  camera.up.copy(setup.up);
  camera.position.copy(pose.position);
  camera.lookAt(sphere.center);
  camera.focusDistance = camera.position.distanceTo(sphere.center);
  // The path tracer reads bokehSize in millimetres of a metre-based scene (it scales by 1e-3);
  // this scene is in millimetres, so the aperture is given ×1000.
  camera.bokehSize = setup.aperture > 0 ? setup.aperture * 1000 : 0;
  camera.updateProjectionMatrix();

  // The key light is a soft box: a square as wide as a third of its distance, so shadows have soft
  // edges. `keyLight` is the light it puts on the piece, whatever the distance.
  if (setup.keyLight > 0) {
    const away = sphere.radius * 12, side = away * 0.35;
    const key = new THREE.RectAreaLight(0xffffff, (setup.keyLight * away ** 2) / side ** 2, side, side);
    key.position.copy(sphere.center).addScaledVector(setup.keyFrom, away);
    key.lookAt(sphere.center);
    scene.add(key);
  }

  const photoTextures = new Set(Object.values(photos));
  const faces = forPathTracing(built.root, photoTextures);

  const pt = new WebGLPathTracer(renderer);
  pt.tiles.set(1, 1);
  pt.bounces = 8;
  pt.transmissiveBounces = 12;
  pt.filterGlossyFactor = 0.4;
  pt.dynamicLowRes = false;
  pt.minSamples = 0;
  pt.renderDelay = 0;
  pt.fadeDuration = 0;
  pt.setScene(scene, camera);
  const frame = () => new Promise((r) => requestAnimationFrame(r));
  const t0 = performance.now();
  while (pt.samples < target) {
    pt.renderSample();
    reached = Math.floor(pt.samples);
    if (reached % 8 === 0) status(`tracing ${reached}/${target}`);
    await frame();
  }
  reached = Math.floor(pt.samples);
  const { width, height } = renderer.domElement;
  const copy = () => {
    const c = document.createElement('canvas');
    c.width = width; c.height = height;
    const g = c.getContext('2d', { willReadFrequently: true });
    g.drawImage(renderer.domElement, 0, 0);
    return { c, g, image: g.getImageData(0, 0, width, height) };
  };
  const traced = copy();
  overlayPhotoFaces(renderer, scene, camera, faces);
  renderer.getContext().finish();
  const final = copy();
  if (healSpecks(traced.image.data, final.image.data, width, height)) final.g.putImageData(final.image, 0, 0);
  const blob = await new Promise((r) => final.c.toBlob(r, 'image/png'));
  console.log(`showcase ${sceneName}: ${reached} samples in ${((performance.now() - t0) / 1000).toFixed(1)} s`);
  await post('/api/showcase/result', blob, 'image/png');
  window.__jdwReported = true;
  status('done');
}

main().catch((e) => fail([e instanceof Error ? e.message : `the page could not be drawn (${e?.type ?? e})`]));
