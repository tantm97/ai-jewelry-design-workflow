// Material presets for metals, stones and cords. A material in a spec is a preset name, a photo
// stone ({ "photo": "S1" }) or a custom colour ({ "color": "#c33", "kind": "enamel" }).
import * as THREE from 'three';

// Metals. White metals are bright and told apart by their cast: silver the lightest and neutral,
// platinum cool, white gold slightly warm; rose gold is a pale pink, not copper. `draft` is how much
// of the light tent a draft render lets the metal reflect: a white metal mirrors the tent, so a dim
// tent draws it gunmetal grey.
export const METALS = {
  'gold-18k-yellow': { color: 0xf8da84, roughness: 0.17 },
  'gold-18k-rose': { color: 0xf4c9bb, roughness: 0.17, draft: 1.25 },
  'gold-18k-white': { color: 0xf0eadc, roughness: 0.2, draft: 1.7 },
  'gold-14k-yellow': { color: 0xf0d8a0, roughness: 0.17 },
  'gold-24k': { color: 0xfac84a, roughness: 0.16 },
  platinum: { color: 0xe4e8ee, roughness: 0.2, draft: 1.7 },
  'silver-925': { color: 0xf8f8f6, roughness: 0.22, draft: 1.7 },
  // Stainless steel: a neutral grey, clearly darker than silver.
  'steel-316l': { color: 0xb5b7b9, roughness: 0.24, draft: 1.5 },
};

/** Relative luminance (0 to 1) of an sRGB colour given as 0xrrggbb or '#rrggbb'. */
export function luminance(colour) {
  const c = new THREE.Color(colour); // linear components
  return 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
}

// Jade presets: two colours mixed by noise, plus how much light passes through.
export const JADES = {
  'jade-apple-green': { a: '#1f8a3a', b: '#8fd49a', translucency: 0.35 },
  'jade-imperial-green': { a: '#0b6b2b', b: '#2fae4e', translucency: 0.45 },
  'jade-icy': { a: '#cfe6dc', b: '#eef7f2', translucency: 0.75 },
  'jade-lavender': { a: '#9b83c4', b: '#d6c8ec', translucency: 0.35 },
  'jade-yellow': { a: '#c9a227', b: '#ecd77a', translucency: 0.3 },
  'jade-honey': { a: '#b8742a', b: '#e6b26b', translucency: 0.35 },
  'jade-black': { a: '#0e1410', b: '#2b3a2f', translucency: 0.05 },
  'jade-white': { a: '#e8e6dc', b: '#fbfaf4', translucency: 0.25 },
  'jade-multicolor': { a: '#3f9b55', b: '#bda4dc', translucency: 0.3, c: '#e9d27a' },
  'nephrite-white': { a: '#efe9d8', b: '#fbf8ee', translucency: 0.15 },
  'nephrite-green': { a: '#2d5a32', b: '#4f7d4c', translucency: 0.12 },
};

export const GEMS = {
  diamond: { color: 0xf4f6f8, transmission: 0.82, ior: 2.42, dispersion: 0.6, roughness: 0, attenuation: 0xb8c4cc },
  ruby: { color: 0xd0103a, transmission: 0.85, ior: 1.77, roughness: 0, attenuation: 0x9a0020 },
  sapphire: { color: 0x1d3fbf, transmission: 0.85, ior: 1.77, roughness: 0, attenuation: 0x0a1f8a },
  emerald: { color: 0x0f9a55, transmission: 0.8, ior: 1.58, roughness: 0, attenuation: 0x05603a },
};

const OPAQUE = {
  pearl: { color: 0xf3efe6, roughness: 0.25, sheen: 1, sheenColor: 0xffe9f0, iridescence: 0.6 },
  onyx: { color: 0x0b0b0c, roughness: 0.05, clearcoat: 1 },
  turquoise: { color: 0x3fb8b0, roughness: 0.35 },
  coral: { color: 0xe0583f, roughness: 0.3, clearcoat: 0.5 },
  amber: { color: 0xd88a1c, roughness: 0.1, transmission: 0.5, ior: 1.54, attenuation: 0xa05a00 },
};

// How much the path tracer may lift a dark jade's body colour (see tracedJade).
const TRACED_JADE_LIFT = 2;

/**
 * The colour the path tracer uses for a jade preset's colour `c`. A draft lights jade with a key light,
 * sheen and a little of the scene behind it; the path tracer has only the body colour, which a dark
 * preset (imperial green) leaves nearly black. Every colour of the preset is lifted by the same factor
 * (so its hue and pattern stay), until the lighter of its two main colours is a bright body.
 */
export function tracedJade(c, jade) {
  const lightest = new THREE.Color(jade.b);
  const lift = THREE.MathUtils.clamp(0.9 / Math.max(lightest.r, lightest.g, lightest.b), 1, TRACED_JADE_LIFT);
  const out = new THREE.Color(c).multiplyScalar(lift);
  return out.setRGB(Math.min(1, out.r), Math.min(1, out.g), Math.min(1, out.b));
}
// Share of a jade preset's `translucency` that becomes transmission in a draft.
const JADE_TRANSMISSION = 0.2;

const CORDS = {
  red: 0xc2131f, black: 0x161616, brown: 0x5a3820, gold: 0xc9a34a, green: 0x1f5a35, white: 0xeeeeea,
  wine: 0x6e1423, navy: 0x1b2a4e, coffee: 0x3b2a20, beige: 0xd8c6a4, grey: 0x7d7f82, pink: 0xe49ab0,
  purple: 0x5b3a82, yellow: 0xe6b422, orange: 0xd9641e, teal: 0x1f7a78,
};

// Cord kinds: how the surface is drawn. `weave` is the strength of the woven relief (0 = smooth).
const CORD_KINDS = {
  satin: { roughness: 0.62, specular: 0.6, weave: 0.6, sheen: 0.3, shade: 1 },
  waxed: { roughness: 0.36, specular: 0.85, weave: 0, sheen: 0.1, shade: 0.92 },
  cotton: { roughness: 0.92, specular: 0.25, weave: 0.9, sheen: 0.12, shade: 1 },
  leather: { roughness: 0.74, specular: 0.4, weave: 0, sheen: 0, shade: 0.85 },
};

export function cordKinds() {
  return Object.keys(CORD_KINDS);
}

export function metalNames() {
  return Object.keys(METALS);
}

export function isMetal(name) {
  return typeof name === 'string' && Object.hasOwn(METALS, name);
}

function noiseTexture(colours, seed, size = 256) {
  if (typeof document === 'undefined') return null; // tests run without a DOM
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const g = c.getContext('2d');
  const img = g.createImageData(size, size);
  const rnd = (x, y) => {
    const s = Math.sin(x * 127.1 + y * 311.7 + seed * 74.7) * 43758.5453;
    return s - Math.floor(s);
  };
  const noise = (x, y) => {
    const xi = Math.floor(x), yi = Math.floor(y), xf = x - xi, yf = y - yi;
    const u = xf * xf * (3 - 2 * xf), v = yf * yf * (3 - 2 * yf);
    const a = rnd(xi, yi), b = rnd(xi + 1, yi), c2 = rnd(xi, yi + 1), d = rnd(xi + 1, yi + 1);
    return a + (b - a) * u + (c2 - a) * v + (a - b - c2 + d) * u * v;
  };
  const parse = (hex) => new THREE.Color(hex);
  const [ca, cb, cc] = colours.map(parse);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let f = 0, amp = 0.5, fr = 4 / size;
      for (let o = 0; o < 5; o++) { f += amp * noise(x * fr, y * fr); amp *= 0.5; fr *= 2; }
      const t = Math.min(1, Math.max(0, (f - 0.3) / 0.45));
      let col = ca.clone().lerp(cb, t);
      if (cc) {
        const f2 = noise(x * 6 / size + 9, y * 6 / size + 3);
        if (f2 > 0.62) col = col.lerp(cc, Math.min(1, (f2 - 0.62) * 4));
      }
      const i = (y * size + x) * 4;
      img.data[i] = col.r * 255; img.data[i + 1] = col.g * 255; img.data[i + 2] = col.b * 255; img.data[i + 3] = 255;
    }
  }
  g.putImageData(img, 0, 0);
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = tex.wrapT = THREE.RepeatWrapping;
  return tex;
}

/**
 * Normal map of a woven satin cord: two families of strands crossing over and under. One tile is one
 * circumference square, which is how the cords' UVs count (threads.js).
 */
function cordWeave(size = 128, strands = 4) {
  if (typeof document === 'undefined') return null; // tests run without a DOM
  const height = (x, y) => {
    const u = (((x + size) % size) / size) * strands, v = (((y + size) % size) / size) * strands;
    const p = u + v, q = u - v + strands;
    const over = (Math.floor(p) + Math.floor(q)) % 2 === 0;
    const [across, along] = over ? [p, q] : [q, p];
    return Math.sin(Math.PI * (across % 1)) ** 0.6 * (0.6 + 0.4 * Math.sin(Math.PI * (along % 1)));
  };
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const g = c.getContext('2d');
  const img = g.createImageData(size, size);
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    const n = new THREE.Vector3((height(x - 1, y) - height(x + 1, y)) * 3, (height(x, y + 1) - height(x, y - 1)) * 3, 1).normalize();
    const i = (y * size + x) * 4;
    img.data[i] = 127.5 + n.x * 127.5; img.data[i + 1] = 127.5 + n.y * 127.5; img.data[i + 2] = 127.5 + n.z * 127.5; img.data[i + 3] = 255;
  }
  g.putImageData(img, 0, 0);
  const t = new THREE.CanvasTexture(c);
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.anisotropy = 8;
  return t;
}

/**
 * Colours a material with 3D value noise in object space (millimetres), mixing colour a and b with
 * patches of c: veins and mottling continue round edges instead of streaking like a flat map.
 */
function solidNoise(material, [a, b, c], seed) {
  const ca = new THREE.Color(a), cb = new THREE.Color(b), cc = new THREE.Color(c);
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, { jadeA: { value: ca }, jadeB: { value: cb }, jadeC: { value: cc }, jadeSeed: { value: seed * 7.13 } });
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vJadePos;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvJadePos = position;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>
varying vec3 vJadePos;
uniform vec3 jadeA; uniform vec3 jadeB; uniform vec3 jadeC; uniform float jadeSeed;
float jh(vec3 p) { p = fract(p * 0.3183099 + vec3(0.1, 0.2, 0.3) + jadeSeed); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float jn(vec3 x) {
  vec3 i = floor(x); vec3 f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(jh(i), jh(i + vec3(1,0,0)), f.x), mix(jh(i + vec3(0,1,0)), jh(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(jh(i + vec3(0,0,1)), jh(i + vec3(1,0,1)), f.x), mix(jh(i + vec3(0,1,1)), jh(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float jfbm(vec3 p) { float v = 0.0, a = 0.5; for (int k = 0; k < 5; k++) { v += a * jn(p); p *= 2.03; a *= 0.5; } return v; }`)
      .replace('#include <map_fragment>', `{
  vec3 q = vJadePos * 0.22;
  float t = clamp((jfbm(q) - 0.3) / 0.45, 0.0, 1.0);
  vec3 col = mix(jadeA, jadeB, t);
  float blotch = jn(q * 1.5 + 9.0);
  col = mix(col, jadeC, clamp((blotch - 0.62) * 4.0, 0.0, 1.0));
  diffuseColor.rgb *= col;
}`);
  };
  material.customProgramCacheKey = () => `jade-solid-${a}-${b}-${c}-${seed}`;
}

/**
 * Creates materials for one model. `photos` maps a source id to a loaded texture (or null in tests).
 * Unknown names are reported through `error` and fall back to a neutral grey.
 */
export function createMaterials(photos, error) {
  const cache = new Map();
  let seed = 1;
  let weave = null;

  function metal(name) {
    const m = METALS[name];
    const mat = new THREE.MeshPhysicalMaterial({ color: m.color, metalness: 1, roughness: m.roughness, clearcoat: 0.2 });
    mat.userData.draftEnv = m.draft ?? 1;
    return mat;
  }

  /**
   * A small stone (halo, accent, accent row): bright mirror facets in the gem's colour. At one to
   * three millimetres a transmissive stone is a few pixels that show whatever lies behind it: grey in
   * a draft, black in a path-traced image. Facets that mirror the light read as brilliance in both.
   */
  function melee(name) {
    const tint = new THREE.Color(GEMS[name].color).lerp(new THREE.Color(0xffffff), name === 'diamond' ? 1 : 0.25);
    const mat = new THREE.MeshPhysicalMaterial({ color: tint, metalness: 1, roughness: 0.05, flatShading: true });
    mat.userData.draftEnv = 2.2;
    mat.userData.melee = name;
    return mat;
  }

  function jade(name) {
    const j = JADES[name];
    // The 2D map stays for renderers that cannot run custom shaders (path tracing); the draft
    // renderer colours jade in 3D below so that the colour does not streak along a stone's sides.
    const map = noiseTexture([j.a, j.b, j.c].filter(Boolean), seed++);
    const base = new THREE.Color(j.a).lerp(new THREE.Color(j.b), 0.5);
    // Little transmission: a stone that lets the scene behind it through takes its colour from the
    // scene (white in a draft, dark in a path-traced image) instead of from the preset.
    const m = new THREE.MeshPhysicalMaterial({
      color: map ? 0xffffff : base, map, roughness: 0.07, clearcoat: 1, clearcoatRoughness: 0.04, ior: 1.66,
      transmission: j.translucency * JADE_TRANSMISSION, thickness: 1.5, attenuationColor: base, attenuationDistance: 2,
      sheen: 0.3, sheenColor: new THREE.Color(j.b),
    });
    m.userData.jade = { name, ...j };
    // The colour map of the path-traced image (made when one is traced): the same pattern, lifted.
    const mapSeed = seed - 1;
    m.userData.tracedMap = () => noiseTexture([j.a, j.b, j.c].filter(Boolean).map((c) => `#${tracedJade(c, j).getHexString()}`), mapSeed);
    solidNoise(m, [j.a, j.b, j.c ?? j.b], seed);
    return m;
  }

  function gem(name) {
    const g = GEMS[name];
    return new THREE.MeshPhysicalMaterial({
      color: g.color, metalness: 0, roughness: g.roughness, transmission: g.transmission, ior: g.ior,
      thickness: 1, dispersion: g.dispersion ?? 0, flatShading: true,
      attenuationColor: g.attenuation ? new THREE.Color(g.attenuation) : new THREE.Color(0xffffff),
      attenuationDistance: g.attenuation ? 1.2 : Infinity, specularIntensity: 1,
    });
  }

  function opaque(name) {
    const o = OPAQUE[name];
    return new THREE.MeshPhysicalMaterial({
      color: o.color, roughness: o.roughness, clearcoat: o.clearcoat ?? 0.6, sheen: o.sheen ?? 0,
      sheenColor: new THREE.Color(o.sheenColor ?? 0xffffff), iridescence: o.iridescence ?? 0,
      transmission: o.transmission ?? 0, ior: o.ior ?? 1.5, thickness: 1,
      attenuationColor: new THREE.Color(o.attenuation ?? 0xffffff),
    });
  }

  function photo(id, fill, lit = false, fade = false) {
    if (!Object.hasOwn(photos, id)) {
      error(`photo source ${id} is not a stone source of this project`);
      return new THREE.MeshStandardMaterial({ color: 0x888888 });
    }
    const tex = photos[id];
    if (lit) {
      // Reconstructed parts of a photo stone (edge, bore): the photo's colours, lit as polished stone.
      return new THREE.MeshPhysicalMaterial({ map: tex, roughness: 0.18, clearcoat: 0.6, clearcoatRoughness: 0.08, envMapIntensity: 0.7 });
    }
    if (fill) {
      // On a solid that already has the stone's shape (a donut), nothing is cut away: where the
      // cut-out is transparent (its feathered rim, the hole's edge) the stone's own colour shows.
      const m = new THREE.MeshBasicMaterial({ color: 0xffffff, map: tex, toneMapped: false });
      // Just outside the face the photo fades (vertex alpha) into the lit side drawn under it.
      if (fade) m.setValues({ vertexColors: true, transparent: true, depthWrite: false });
      m.userData.fill = new THREE.Color(fill);
      m.onBeforeCompile = (shader) => {
        shader.uniforms.fillColor = { value: m.userData.fill };
        shader.fragmentShader = shader.fragmentShader
          .replace('#include <common>', '#include <common>\nuniform vec3 fillColor;')
          .replace('#include <map_fragment>', `#ifdef USE_MAP
  vec4 sampledDiffuseColor = texture2D( map, vMapUv );
  diffuseColor.rgb *= mix( fillColor, sampledDiffuseColor.rgb, smoothstep( 0.6, 0.95, sampledDiffuseColor.a ) );
#endif`);
      };
      m.customProgramCacheKey = () => 'photo-fill';
      return m;
    }
    // Strict preservation: the photo already carries the stone's own light and colour, so it is
    // shown as photographed, with no relighting and no tone mapping. Only the stone's unseen sides
    // (reconstructed geometry) differ from the photo.
    return new THREE.MeshBasicMaterial({ color: 0xffffff, map: tex, toneMapped: false, transparent: true, alphaTest: 0.5 });
  }

  /**
   * A cord of one colour and kind. Satin is matte and woven with a faint sheen of its own colour;
   * waxed is smooth with a soft sheen; cotton is dull and coarse; leather is smooth, dull and darker.
   */
  function cord(name, kind) {
    const k = CORD_KINDS[kind];
    const colour = new THREE.Color(CORDS[name]).multiplyScalar(k.shade);
    if (k.weave) weave ??= cordWeave();
    return new THREE.MeshPhysicalMaterial({
      color: colour, roughness: k.roughness, specularIntensity: k.specular,
      normalMap: k.weave ? weave : null, normalScale: new THREE.Vector2(k.weave, k.weave),
      sheen: k.sheen, sheenRoughness: 0.5, sheenColor: colour.clone().lerp(new THREE.Color(0xffffff), 0.2),
    });
  }

  /** Resolve a material spec. `fallback` is used when spec is undefined. */
  return function material(spec, fallback) {
    const s = spec ?? fallback;
    const key = JSON.stringify(s);
    if (cache.has(key)) return cache.get(key);
    let m;
    if (typeof s === 'string') {
      if (Object.hasOwn(METALS, s)) m = metal(s);
      else if (Object.hasOwn(JADES, s)) m = jade(s);
      else if (Object.hasOwn(GEMS, s)) m = gem(s);
      else if (Object.hasOwn(OPAQUE, s)) m = opaque(s);
      else if (s.startsWith('cord-') && Object.hasOwn(CORDS, s.slice(5))) m = cord(s.slice(5), 'satin');
    } else if (s && typeof s === 'object') {
      if (typeof s.melee === 'string' && Object.hasOwn(GEMS, s.melee)) m = melee(s.melee);
      else if (typeof s.cord === 'string' && Object.hasOwn(CORDS, s.cord) && Object.hasOwn(CORD_KINDS, s.kind)) m = cord(s.cord, s.kind);
      else if (typeof s.photo === 'string') m = photo(s.photo, typeof s.fill === 'string' && /^#[0-9a-fA-F]{6}$/.test(s.fill) ? s.fill : null, s.lit === true, s.fade === true);
      else if (typeof s.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(s.color)) {
        const metallic = s.kind === 'metal';
        if (s.kind === 'stone-rim') {
          // A photo stone's edge coloured per vertex from the photo, lit as polished stone.
          m = new THREE.MeshPhysicalMaterial({ vertexColors: true, roughness: 0.16, clearcoat: 0.6, clearcoatRoughness: 0.08, envMapIntensity: 0.6 });
        } else if (s.kind === 'stone') {
          // The unseen sides of a photo stone: its average colour, a little darker than the lit face.
          // Satin rather than glossy: a mirror-like side would show studio reflections the unlit
          // photo face cannot have.
          m = new THREE.MeshPhysicalMaterial({ color: new THREE.Color(s.color).multiplyScalar(0.62), roughness: 0.55, envMapIntensity: 0.35 });
        } else {
          m = new THREE.MeshPhysicalMaterial({ color: s.color, metalness: metallic ? 1 : 0, roughness: metallic ? 0.15 : 0.3, clearcoat: 0.6 });
        }
      }
    }
    if (!m) {
      error(`unknown material ${JSON.stringify(s)}`);
      m = new THREE.MeshStandardMaterial({ color: 0x888888 });
    }
    cache.set(key, m);
    return m;
  };
}

export { CORDS };

/** The material of a small stone: bright facets for a gem preset, the ordinary material otherwise. */
export function meleeSpec(gem) {
  const name = gem ?? 'diamond';
  return typeof name === 'string' && Object.hasOwn(GEMS, name) ? { melee: name } : name;
}

/**
 * The material the path tracer draws in place of `m` (a material made here): no clearcoat (it renders
 * black in this version of the path tracer), finite attenuation, and jade without transmission, so
 * that a preset has the colour of its draft instead of the colour of what lies behind the stone.
 */
export function tracedMaterial(m) {
  if (!m.isMeshPhysicalMaterial) return m;
  const c = m.clone();
  if (c.clearcoat > 0) { c.roughness = Math.min(c.roughness, Math.max(0.03, c.clearcoatRoughness)); c.clearcoat = 0; }
  if (!Number.isFinite(c.attenuationDistance)) c.attenuationDistance = 1e4;
  if (m.userData.jade) {
    c.transmission = 0;
    c.sheen = 0;
    const map = m.userData.tracedMap?.();
    if (map) c.map = map;
    else c.color.copy(tracedJade(new THREE.Color(m.userData.jade.a).lerp(new THREE.Color(m.userData.jade.b), 0.5), m.userData.jade));
  }
  c.onBeforeCompile = () => {};
  return c;
}
