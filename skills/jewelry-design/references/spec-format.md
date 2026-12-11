# Design spec format

One JSON file per concept. `jdw` checks the card and the model envelope; the renderer checks each
part's parameters and reports problems as `spec_errors` (and on the image).

## Card

```json
{
  "name": "Lotus Bloom Necklace",
  "category": "necklace",
  "style": "modern Asian, botanical",
  "materials": ["18K yellow gold", "the client's apple-green jadeite cabochon"],
  "stone_shapes": ["oval cabochon"],
  "rationale": "Why this design suits the stone and the brief (2-4 sentences).",
  "features": ["double petal crown behind the stone", "closed bezel"],
  "complexity": "low | medium | high",
  "manufacturing": ["Conceptual construction notes: how it would be made and held together."],
  "limitations": ["Assumptions, approximations of the render, unknowns."],
  "preservation": "strict | creative",
  "parents": ["R1-02", "R1-05"],
  "model": { ... }
}
```

Required: name, category, style, rationale, complexity, model. Card texts use the project's language.
`parents` must be existing concept ids. `id`, `round` and `created` are added by `jdw`.

## Model

```json
"model": {
  "layout": "pendant",
  "metal": "gold-18k-yellow",
  "orientation": "north-south",
  "parts": [ { "id": "stone", "type": "cabochon", ... }, { "type": "bezel", "around": "stone" } ]
}
```

- **layout**: `pendant`, `necklace` (pendant + chain), `charm`, `ring`, `earring` (one of the pair),
  `bracelet`, `bangle`, `brooch`, `hair-pin`. The layout adds its default finding (bail, chain,
  shank, hook, pin…) when the parts do not include one.
- **metal**: default metal for every metal part: `gold-18k-yellow`, `gold-18k-rose`,
  `gold-18k-white`, `gold-14k-yellow`, `gold-24k`, `platinum`, `silver-925`.
- **orientation** (rings, bangles): `north-south` (stone length along the finger, default) or
  `east-west`.
- **Units**: millimetres. X right, Y up, Z towards the viewer. A stone faces +Z with its length
  along Y. Angles on an outline are clock positions in degrees: 0 = 12 o'clock (top), 90 = 3 o'clock,
  clockwise.
- Order matters: define a stone before the parts that go `around` it.
- Any part accepts `"material"` (metal parts default to `model.metal`). Stones and ornaments accept
  `"position": [x, y, z]` and `"rotation": [rx, ry, rz]` (degrees) to override placement.

## Materials

- Metals: as above.
- Stone presets: `jade-apple-green`, `jade-imperial-green`, `jade-icy`, `jade-lavender`,
  `jade-yellow`, `jade-honey`, `jade-black`, `jade-white`, `jade-multicolor`, `nephrite-white`,
  `nephrite-green`, `diamond`, `ruby`, `sapphire`, `emerald`, `pearl`, `onyx`, `turquoise`, `coral`,
  `amber`.
- **The user's stone**: `{"photo": "S1"}` (a source added with role `stone`). The photo's own pixels
  are shown on the front; size defaults to the measured size (`--size`) or the photo's aspect.
  Shape defaults to `photo` (the photo's outline). A **photo donut** (`"type": "donut", "material":
  {"photo": "S1"}`) takes `outer` from the size and `inner` from the hole the cut-out found; its face
  shows the photo. On every photo stone the rim, sides and back are reconstructed in the colours of the
  photo's edge; leave `shape` out, because a shape unlike the photographed stone has corners without photo.
- Custom colour: `{"color": "#7a1f2b", "kind": "enamel"}` (or `"kind": "metal"`).
- Cords: `cord-red`, `cord-black`, `cord-brown`, `cord-gold`, `cord-green`, `cord-white` (via the
  `cord` part's `color`).

## Parts

Defaults in brackets. "Around" parts take `around: "<stone id>"` (default: the first stone).

### Stones

| type | parameters |
|---|---|
| `cabochon` | `shape` oval\|round\|pear\|marquise\|cushion\|rectangle\|octagon\|photo [oval, photo for a photo stone] · `length` [18] · `width` [= length for round] · `height` [0.4 × smaller side] |
| `plaque` | flat tablet (pai). `shape` [rectangle] · `length` [40] · `width` [26] · `thickness` [5] · `corner` (edge rounding) |
| `donut` | peace buckle / bi. `outer` [30] · `inner` [0.36 × outer] · `thickness` [6] |
| `bead` | `diameter` [10] |
| `faceted` | `cut` round\|oval\|pear\|marquise\|cushion\|emerald\|princess [round] · `width` [6] · `length` · `depth` [0.6 × smaller side] · material [diamond] |

### Settings (around a stone)

| type | parameters |
|---|---|
| `bezel` | `thickness` [0.8] · `height` (wall height from the back) |
| `back-plate` | `thickness` [0.7] · `margin` [0.6] |
| `prongs` | `count` [4; 6 for round faceted] · `style` claw\|round\|double [claw] · `thickness` · `start` (clock angle of the first prong) [45 for 4] |
| `halo` | `stone_size` [1.3] · `gap` [0.35] · `gem` [diamond] |
| `frame` | open outline at a distance. `offset` [2] · `width` [1] · `thickness` [1] (joined by 4 bars) |
| `wire-wrap` | `wires` [3] · `thickness` [0.7] |

### Ornaments

| type | parameters |
|---|---|
| `petals` | lotus or flower crown behind the stone. `count` [12] · `length` · `width` · `tilt` (degrees up) [15] · `rows` 1–3 · `offset` |
| `leaf` | `angle` (clock) · `offset` · `length` [8] · `width` · `tilt`; or `position` + `rotation` |
| `cloud` | ruyi cloud scroll. `angle` · `offset` · `size` [8] · `thickness` |
| `scroll` | filigree spiral. `angle` · `offset` · `size` [6] · `turns` [1.6] · `thickness` |
| `granules` | metal beads along the outline. `offset` [1.2] · `size` [0.9] · `count` |
| `accent` | one small faceted stone. `angle` · `offset` · `size` [2] · `gem` [diamond] |
| `accent-row` | small stones along an arc. `from`, `to` (clock degrees) [-45, 45] · `size` [1.5] · `gap` · `count` · `gem` |

Ornaments sit just behind the stone's girdle so they never cover the stone; `"z"` overrides depth.

### Findings (placed by the layout)

| type | parameters |
|---|---|
| `bail` | `style` loop\|tube\|v [loop] · `size` |
| `jump-ring` | `size` [4] · `thickness` [0.7] |
| `chain` | `style` cable\|rope\|box [cable] · `link` [1.8] (runs out of frame) |
| `cord` | `color` red\|black\|brown\|gold\|green\|white [red] · `thickness` [1.5] · `knots` [2] |
| `ring-shank` | `inner` diameter [17 ≈ US 6.5] · `width` [2.2] · `thickness` [1.7] · `profile` comfort\|flat\|knife · `taper` (top width × ) [1] · `split` [false] |
| `bangle-band` | `inner` [58] · `width` [10] · `thickness` [7] · `profile` · material (a stone preset makes an all-jade bangle) |
| `bracelet-chain` | `inner` [56] · `link` [2.5] |
| `earring-hook` | `size` [14] |
| `stud-post` | `length` [10] |
| `brooch-pin` | `length` |
| `hair-stick` | `length` [110] |

### Threads (stones with a hole: `donut`, `bead`, a photo donut)

A thread replaces the layout's bail, chain or bracelet chain. It is built through the stone's hole, so
it always passes through it and rests on the stone.

| type | layouts | parameters |
|---|---|---|
| `chain-through` | pendant, necklace, charm | `style` cable\|rope\|box [cable] · `link` [1.2] · `side` front\|back (the strand that crosses the face) |
| `cord-loop` | pendant, necklace, charm | lark's head through the hole. `color` [black] · `thickness` [1.5] · `wraps` (wrapped knots above, 0–4) [2] · `turns` per knot [3] |
| `bracelet-thread` | bracelet | cord or wire round each side bar to a spacer bead. `material` `cord-<colour>` or a metal [cord-red] · `thickness` [0.8 cord, 0.6 wire] · `bead` {`size` [3.5], `material` [model metal]} |
| `braided-band` | bracelet | flat macramé band from bead to bead round the wrist. `color` [red] · `width` [4] · `thickness` [2] · `inner` (wrist) [56] |
| `chain-band` | bracelet | fine chain from bead to bead. `style` · `link` [1.6] · `inner` [56] |

A thread on a stone without a hole is a spec error. Bracelet stones should be small (10–16 mm across, 3–4 mm thick); pendant donuts 18–30 mm, 4–6 mm thick.

## Construction check

Every part must touch the stone or a part joined to it (within 0.1 mm). `jdw preview` lists each part
that does not as `construction`, with its gap in mm, and `jdw concept add` refuses such drafts (and
drafts never previewed). Fix by moving the part (`offset`, `angle`, `z`) or adding what joins it.

## Example

```json
{
  "name": "Halo Ring", "category": "ring", "style": "classic luxury",
  "materials": ["platinum", "diamonds", "the client's jadeite"], "stone_shapes": ["oval cabochon"],
  "rationale": "A diamond halo frames the stone; a split shank opens toward the setting.",
  "features": ["four claw prongs", "pavé halo", "split shank"], "complexity": "high",
  "manufacturing": ["Claw tips stay within the lower third of the dome."],
  "limitations": ["Melee count is indicative."], "preservation": "strict",
  "model": { "layout": "ring", "metal": "platinum", "parts": [
    { "id": "stone", "type": "cabochon", "material": { "photo": "S1" }, "length": 11, "width": 8.5, "height": 4 },
    { "type": "prongs", "around": "stone", "count": 4 },
    { "type": "halo", "around": "stone", "stone_size": 1.3 },
    { "type": "ring-shank", "split": true }
  ] }
}
```

More in `${CLAUDE_PLUGIN_ROOT}/examples/`.
