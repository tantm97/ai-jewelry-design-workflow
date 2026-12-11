// Page script: loads one concept, builds it, frames a view and renders. Query parameters:
//   concept=<id>   fetch /api/concept/<id> from the jdw server
//   spec=<url>     fetch a concept JSON directly (examples, tests)
//   view=front|three-quarter|side|back|top   interactive=1   label=0
import * as THREE from 'three';
import { HDRLoader } from './vendor/HDRLoader.js';
import { OrbitControls } from './vendor/OrbitControls.js';
import { buildModel, stoneDisclosure, captionNote } from './build.js';
import { viewFor, frameOf, framesWhole, fitDistance, pictureSize } from './layouts.js';
import { addLightTent } from './scenes.js';

window.__jdwStarted = true; // the page's watchdog (render.html) reports a script that never got here
const q = new URLSearchParams(location.search);
const view = q.get('view') ?? 'three-quarter';
const interactive = q.get('interactive') === '1';
const showLabel = q.get('label') !== '0';

function showErrors(list) {
  if (!list.length) return;
  const el = document.getElementById('errors');
  el.textContent = `Design spec problems (${list.length}):\n` + list.map((e) => `• ${e}`).join('\n');
  el.style.display = 'block';
}

async function load() {
  const id = q.get('concept');
  const draft = q.get('draft');
  const url = id ? `/api/concept/${encodeURIComponent(id)}` : draft ? `/api/draft/${encodeURIComponent(draft)}` : q.get('spec');
  if (!url) throw new Error('no concept or spec given');
  const res = await fetch(url);
  if (!res.ok) throw new Error(`could not load ${url}: ${res.status}`);
  const data = await res.json();
  // The server sends { concept, sources }; a bare concept file is accepted too.
  return data.concept ? data : { concept: data, sources: {} };
}

async function main() {
  const { concept, sources } = await load();
  const photos = {};
  const loader = new THREE.TextureLoader();
  // Load only the photos this concept uses: the caption must never name another source.
  const used = new Set(stoneDisclosure(concept.model).photos);
  await Promise.all(Object.entries(sources ?? {}).map(async ([sid, s]) => {
    if (!used.has(sid) || !s.cutout_url) return;
    const tex = await loader.loadAsync(s.cutout_url).catch(() => { throw new Error(`could not load the photo of ${sid} (its cut-out is missing or unreadable; add the source again)`); });
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = 8;
    photos[sid] = tex;
  }));

  const built = buildModel(concept.model, { photos, sources });
  const [W, H] = pictureSize(window, interactive);
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
  // Captures render at twice the output size; the browser scales the canvas down (supersampling).
  renderer.setPixelRatio(interactive ? devicePixelRatio : 2);
  renderer.setSize(W, H);
  // Neutral keeps saturated colours (red cord, yellow gold) that AgX washes out.
  renderer.toneMapping = THREE.NeutralToneMapping;
  renderer.toneMappingExposure = 1.0;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  document.body.prepend(renderer.domElement);

  const scene = new THREE.Scene();
  const pmrem = new THREE.PMREMGenerator(renderer);
  // Studio lighting from a CC0 HDRI (Poly Haven, studio_small_09): soft boxes give metal and jade
  // their highlights.
  const hdr = await new HDRLoader().loadAsync('./vendor/studio_small_09_1k.hdr').catch(() => { throw new Error('could not load the studio lighting (renderer/vendor/studio_small_09_1k.hdr)'); });
  hdr.mapping = THREE.EquirectangularReflectionMapping;
  scene.environment = pmrem.fromEquirectangular(hdr).texture;
  // Polished metal reflects a light tent instead of a dark room; stones keep the plain studio light,
  // which a pale jade would lose its shading without.
  const tent = pmrem.fromEquirectangular(addLightTent(hdr, 0.3)).texture;
  built.root.traverse((o) => {
    for (const m of o.isMesh ? [o.material].flat() : []) {
      if (m.metalness === 1) { m.envMap = tent; m.envMapRotation.set(0, 1.2, 0); m.envMapIntensity = m.userData.draftEnv ?? 1; }
    }
  });
  hdr.dispose();
  scene.environmentIntensity = 1.0;
  scene.environmentRotation = new THREE.Euler(0, 1.2, 0);
  scene.add(built.root);

  // Frame everything except chains, cords and hair sticks, which run out of the picture. A bracelet
  // or bangle is shown whole, band included, in the three-quarter and side views.
  const layout = built.layout ?? concept.model?.layout;
  const whole = framesWhole(layout, view);
  const box = frameOf(built.root, { whole });
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const v = viewFor(layout, view);
  const camera = new THREE.PerspectiveCamera(26, W / H, 0.1, 5000);
  // The narrower side of the picture decides the distance (a tall window would clip left and right).
  const margin = (showLabel ? 1.12 : 1.05) * (built.wrist && !whole ? 1.35 : 1);
  camera.up.copy(v.up);
  camera.position.copy(sphere.center).addScaledVector(v.dir, fitDistance(sphere.radius, camera.fov, W / H) * margin);
  camera.lookAt(sphere.center);

  // Soft shadow catcher: behind a hanging piece, under the
  // stone of a band. It never writes depth, so it cannot hide a part of the piece.
  const catcher = new THREE.Mesh(new THREE.PlaneGeometry(sphere.radius * 30, sphere.radius * 30), new THREE.ShadowMaterial({ opacity: 0.16, depthWrite: false }));
  catcher.receiveShadow = true;
  if (v.kind === 'band') { catcher.rotation.x = -Math.PI / 2; catcher.position.y = box.min.y - 0.05; }
  else catcher.position.z = box.min.z - 0.4;
  scene.add(catcher);

  const normal = v.kind === 'band' ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(0, 0, 1);
  const key = new THREE.DirectionalLight(0xffffff, 2.2);
  key.position.copy(sphere.center).addScaledVector(normal, sphere.radius * 4).add(new THREE.Vector3(sphere.radius * 1.6, sphere.radius * 2.2, sphere.radius * 1.2));
  key.target.position.copy(sphere.center);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.radius = 5;
  const sc = key.shadow.camera;
  sc.left = sc.bottom = -sphere.radius * 2.5; sc.right = sc.top = sphere.radius * 2.5; sc.near = 0.1; sc.far = sphere.radius * 20;
  scene.add(key, key.target);
  const fill = new THREE.DirectionalLight(0xfff4e6, 0.3);
  fill.position.copy(sphere.center).add(new THREE.Vector3(-sphere.radius * 3, sphere.radius, sphere.radius * 3));
  scene.add(fill);

  const errors = built.errors;
  const construction = built.construction ?? [];
  showErrors([...errors, ...construction.map((c) => `construction: ${c}`)]);
  if (showLabel) {
    const note = captionNote(concept.model);
    document.getElementById('label').innerHTML = '';
    const left = document.createElement('span');
    const b = document.createElement('b');
    b.textContent = concept.id ?? '';
    left.append(b, ` ${concept.name ?? ''}`);
    const right = document.createElement('span');
    right.textContent = `${view} · ${note}`;
    const caption = document.getElementById('label');
    caption.append(left, right);
    // A band may run behind the caption: the picture fades out under it, so it stays readable.
    Object.assign(caption.style, { paddingTop: '34px', background: 'linear-gradient(rgba(236,232,225,0), rgba(236,232,225,0.94) 30px)' });
  }

  if (interactive) {
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.target.copy(sphere.center);
    controls.enableDamping = true;
    addEventListener('resize', () => {
      // Keep the piece fitted: the distance follows the narrower side of the new window.
      const before = fitDistance(sphere.radius, camera.fov, camera.aspect);
      camera.aspect = innerWidth / innerHeight;
      const offset = camera.position.clone().sub(controls.target).multiplyScalar(fitDistance(sphere.radius, camera.fov, camera.aspect) / before);
      camera.position.copy(controls.target).add(offset);
      camera.updateProjectionMatrix();
      renderer.setSize(innerWidth, innerHeight);
    });
    renderer.setAnimationLoop(() => { controls.update(); renderer.render(scene, camera); });
  } else {
    renderer.render(scene, camera);
  }
  window.__jdw = { errors, construction };
  document.title = errors.length || construction.length ? 'rendered-with-errors' : 'rendered';
  await report(errors, construction);
}

/** When jdw renders (report=1), tell it which spec problems the page found. Without `construction`
 *  the check did not run, which jdw must not take for a pass. */
async function report(errors, construction) {
  if (q.get('report') !== '1') return;
  try {
    await fetch('/api/render-report', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ concept: q.get('concept') ?? `draft-${q.get('draft')}`, view, errors, construction }),
    });
  } catch {
    // jdw then says the report is missing; the error banner is still on the image.
  }
}

main().catch(async (e) => {
  const errors = [e instanceof Error ? e.message : `the page could not be drawn (${e?.type ?? e})`];
  showErrors(errors);
  window.__jdw = { errors };
  document.title = 'failed';
  await report(errors);
});
