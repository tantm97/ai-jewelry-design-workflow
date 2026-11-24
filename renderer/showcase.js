// Showcase page: path traces one concept in a scene, progressively, in real time, then delivers the
// PNG to jdw over loopback with its one-time token. Query parameters:
//   concept=<id> | spec=<url>   scene=<name>   size=<px>   samples=<n>   token=<one-time token>
// The face of a photo stone is drawn last with the photo's own pixels (unlit, not tone mapped), so
// the user's stone is never relit or recoloured; the path tracer only supplies the light it casts.
import * as THREE from 'three';
import { HDRLoader } from './vendor/HDRLoader.js';
import { WebGLPathTracer, PhysicalCamera } from './vendor/three-gpu-pathtracer.module.js';
import { buildModel, stoneDisclosure } from './build.js';
import { buildScene, SCENES } from './scenes.js';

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

/** Materials the path tracer handles: no clearcoat (renders black in this version), finite attenuation. */
function forPathTracing(root, photoTextures) {
  const faces = []; // { mesh, index, material } photo faces to redraw exactly after tracing
  const convert = (m, mesh, index) => {
    if (m.isMeshBasicMaterial && m.map && photoTextures.has(m.map)) {
      faces.push({ mesh, index, material: m });
      // During tracing the face emits the photo's light so that reflections and bounce light match it.
      return new THREE.MeshStandardMaterial({ color: 0x000000, emissive: 0xffffff, emissiveMap: m.map, roughness: 0.3, alphaTest: m.alphaTest, alphaMap: m.alphaTest > 0 ? m.map : null });
    }
    if (m.isMeshPhysicalMaterial) {
      const c = m.clone();
      if (c.clearcoat > 0) { c.roughness = Math.min(c.roughness, Math.max(0.03, c.clearcoatRoughness)); c.clearcoat = 0; }
      if (!Number.isFinite(c.attenuationDistance)) c.attenuationDistance = 1e4;
      if (m.userData.jade) { c.transmission = Math.min(c.transmission, 0.3); c.attenuationDistance = Math.max(c.attenuationDistance, 8); }
      c.onBeforeCompile = () => {};
      return c;
    }
    return m;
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
    const tex = await loader.loadAsync(s.cutout_url);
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
  built.root.updateMatrixWorld(true);
  const box = new THREE.Box3();
  built.root.traverse((o) => {
    if (!o.isMesh) return;
    for (let p = o; p; p = p.parent) if (p.userData.noFrame) return;
    box.expandByObject(o);
  });
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const stoneBox = new THREE.Box3();
  for (const s of built.stones.values()) stoneBox.expandByObject(s.object);

  const setup = buildScene(sceneName, { box, sphere, layout: built.layout, stoneBox, wrist: built.wrist });
  scene.add(setup.group);
  scene.background = setup.background;

  const hdr = await new HDRLoader().setDataType(THREE.FloatType).loadAsync('./vendor/studio_small_09_1k.hdr');
  hdr.mapping = THREE.EquirectangularReflectionMapping;
  scene.environment = hdr;
  scene.environmentIntensity = setup.envIntensity;
  scene.environmentRotation = new THREE.Euler(0, setup.envRotation, 0);

  const camera = new PhysicalCamera(26, 1, 0.1, 20000);
  const fit = sphere.radius / Math.sin((26 * Math.PI) / 360);
  camera.up.copy(setup.up);
  camera.position.copy(sphere.center).addScaledVector(setup.viewDir, fit * setup.zoom);
  camera.lookAt(sphere.center);
  camera.focusDistance = camera.position.distanceTo(sphere.center);
  // The path tracer reads bokehSize in millimetres of a metre-based scene (it scales by 1e-3);
  // this scene is in millimetres, so the aperture is given ×1000.
  camera.bokehSize = setup.aperture > 0 ? setup.aperture * 1000 : 0;
  camera.updateProjectionMatrix();

  const key = new THREE.DirectionalLight(0xffffff, setup.keyLight);
  key.position.copy(sphere.center).addScaledVector(setup.keyFrom, sphere.radius * 6);
  key.target.position.copy(sphere.center);
  if (setup.keyLight > 0) scene.add(key, key.target);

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
  overlayPhotoFaces(renderer, scene, camera, faces);
  renderer.getContext().finish();
  const blob = await new Promise((r) => renderer.domElement.toBlob(r, 'image/png'));
  console.log(`showcase ${sceneName}: ${reached} samples in ${((performance.now() - t0) / 1000).toFixed(1)} s`);
  await post('/api/showcase/result', blob, 'image/png');
  status('done');
}

main().catch((e) => fail([String(e?.message ?? e)]));
