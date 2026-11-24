// Material presets for metals, stones and cords. A material in a spec is a preset name, a photo
// stone ({ "photo": "S1" }) or a custom colour ({ "color": "#c33", "kind": "enamel" }).
import * as THREE from 'three';

const METALS = {
  'gold-18k-yellow': { color: 0xe9bd62, roughness: 0.15 },
  'gold-18k-rose': { color: 0xeaa58a, roughness: 0.16 },
  'gold-18k-white': { color: 0xdedcd6, roughness: 0.13 },
  'gold-14k-yellow': { color: 0xe2c07a, roughness: 0.16 },
  'gold-24k': { color: 0xf3bf3a, roughness: 0.14 },
  platinum: { color: 0xd5d6d6, roughness: 0.12 },
  'silver-925': { color: 0xebebeb, roughness: 0.18 },
};

// Jade presets: two colours mixed by noise, plus how much light passes through.
const JADES = {
  'jade-apple-green': { a: '#1f8a3a', b: '#8fd49a', translucency: 0.35 },
  'jade-imperial-green': { a: '#0b6b2b', b: '#2fae4e', translucency: 0.45 },
  'jade-icy': { a: '#dfeee8', b: '#f7fbf9', translucency: 0.75 },
  'jade-lavender': { a: '#9b83c4', b: '#d6c8ec', translucency: 0.35 },
  'jade-yellow': { a: '#c9a227', b: '#ecd77a', translucency: 0.3 },
  'jade-honey': { a: '#b8742a', b: '#e6b26b', translucency: 0.35 },
  'jade-black': { a: '#0e1410', b: '#2b3a2f', translucency: 0.05 },
  'jade-white': { a: '#e8e6dc', b: '#fbfaf4', translucency: 0.25 },
  'jade-multicolor': { a: '#3f9b55', b: '#bda4dc', translucency: 0.3, c: '#e9d27a' },
  'nephrite-white': { a: '#efe9d8', b: '#fbf8ee', translucency: 0.15 },
  'nephrite-green': { a: '#2d5a32', b: '#4f7d4c', translucency: 0.12 },
};

const GEMS = {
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

const CORDS = { red: 0xb3121f, black: 0x161616, brown: 0x5a3820, gold: 0xc9a34a, green: 0x1f5a35, white: 0xeeeeea };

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
 * Creates materials for one model. `photos` maps a source id to a loaded texture (or null in tests).
 * Unknown names are reported through `error` and fall back to a neutral grey.
 */
export function createMaterials(photos, error) {
  const cache = new Map();
  let seed = 1;

  function metal(name) {
    const m = METALS[name];
    return new THREE.MeshPhysicalMaterial({ color: m.color, metalness: 1, roughness: m.roughness, clearcoat: 0.2 });
  }

  function jade(name) {
    const j = JADES[name];
    const map = noiseTexture([j.a, j.b, j.c].filter(Boolean), seed++);
    const base = new THREE.Color(j.a).lerp(new THREE.Color(j.b), 0.5);
    return new THREE.MeshPhysicalMaterial({
      color: map ? 0xffffff : base, map, roughness: 0.07, clearcoat: 1, clearcoatRoughness: 0.04, ior: 1.66,
      transmission: j.translucency * 0.6, thickness: 1.5, attenuationColor: base, attenuationDistance: 2,
      sheen: 0.3, sheenColor: new THREE.Color(j.b),
    });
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

  function photo(id) {
    if (!Object.hasOwn(photos, id)) {
      error(`photo source ${id} is not a stone source of this project`);
      return new THREE.MeshStandardMaterial({ color: 0x888888 });
    }
    const tex = photos[id];
    // Strict preservation: the photo already carries the stone's own light and colour, so it is
    // shown as photographed, with no relighting and no tone mapping. Only the stone's unseen sides
    // (reconstructed geometry) differ from the photo.
    return new THREE.MeshBasicMaterial({ color: 0xffffff, map: tex, toneMapped: false, transparent: true, alphaTest: 0.5 });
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
      else if (s.startsWith('cord-') && Object.hasOwn(CORDS, s.slice(5))) {
        m = new THREE.MeshStandardMaterial({ color: CORDS[s.slice(5)], roughness: 0.85 });
      }
    } else if (s && typeof s === 'object') {
      if (typeof s.photo === 'string') m = photo(s.photo);
      else if (typeof s.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(s.color)) {
        const metallic = s.kind === 'metal';
        m = new THREE.MeshPhysicalMaterial({ color: s.color, metalness: metallic ? 1 : 0, roughness: metallic ? 0.15 : 0.3, clearcoat: 0.6 });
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
