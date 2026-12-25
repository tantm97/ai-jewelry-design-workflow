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
  "components": [{ "item": "K3", "quantity": 2, "use": "spacer either side of the stone" }],
  "custom_work": ["Silver bezel for the 20 x 15 mm oval, made to the stone."],
  "preservation": "strict | creative",
  "parents": ["R1-02", "R1-05"],
  "model": { ... }
}
```

Required: name, category, style, rationale, complexity, model. Card texts use the project's language.
`id`, `round` and `created` are added by `jdw`.

- `parents` must be existing concept ids, from any round. Every concept of a round created with
  `--from` has them; a fusion lists all its parents and says in `rationale` which element came from
  which.
- `preservation`: a model with a photo stone defaults to `strict`. `"strict"` without a photo stone
  is refused by `jdw concept add`; `"creative"` is for a preset stone that reinterprets the user's
  stone, and only when the user allowed it.
- `limitations` holds what the user must know to choose: an assumed stone size ("stone size assumed:
  18 mm across, 4 mm thick"), a known issue the review left, what the draft renderer cannot show
  (small diamonds drawn grey, no carving). A renderer limit is written here; it never changes the
  materials or the structure of the design.
- `components`: the maker's catalogue items this design uses (`jdw catalog list`), at most 40:
  `item` (the id), `quantity` (1–99, default 1), `use` (what it is for, at most 200 characters).
  `jdw concept add` refuses an item that is not in the catalogue or is retired, and stores the item's
  name, kind, material and size with the concept, so the design does not change when the catalogue
  does. Draw the item at its size in the model.
- `custom_work`: one line per metal part that is not a catalogue item and must be made for this
  piece. A design with neither field is accepted; the design sheet then says nothing was recorded.
- `jdw concept add` also refuses a draft that repeats a concept already in the round.

## Model

```json
"model": {
  "layout": "ring",
  "metal": "gold-18k-yellow",
  "orientation": "north-south",
  "parts": [ { "id": "stone", "type": "cabochon", ... }, { "type": "bezel", "around": "stone" } ]
}
```

A model has these four keys and no others. Nothing is ignored: an unknown key, a parameter a part does
not read, or a value outside its list is a spec error (`model: unknown key metals; did you mean
metal?`, `part 2 (bezel): unknown parameter hieght; did you mean height?`).

- **layout**: `pendant`, `necklace` (pendant + chain), `charm`, `ring`, `earring` (one of the pair),
  `bracelet`, `bangle`, `brooch`, `hair-pin`. The layout adds its default finding when the parts have
  none of the same kind: pendant → bail; necklace → bail and chain; charm → jump ring; ring → shank;
  earring → hook; bracelet → bracelet chain; bangle → band; brooch → pin; hair-pin → stick.
- **One finding of each kind.** A piece takes an `earring-hook` **or** a `stud-post`, a `bail` **or** a
  `jump-ring`, a `chain` **or** a `cord`: giving one replaces the layout's default of that kind
  (a `stud-post` earring has no hook, a necklace with a `cord` has no chain). Two of one kind, or the
  same finding twice, is a spec error.
- **metal**: default metal for every metal part: `gold-18k-yellow`, `gold-18k-rose`,
  `gold-18k-white`, `gold-14k-yellow`, `gold-24k`, `platinum`, `silver-925`, `steel-316l` (stainless steel).
- **orientation** (`ring`, `bangle`, `bracelet` only; an error on other layouts): `north-south`
  (stone length along the finger, default) or `east-west`.
- **Units**: millimetres. X right, Y up, Z towards the viewer. A stone faces +Z with its length
  along Y. Angles on an outline are clock positions in degrees: 0 = 12 o'clock (top), 90 = 3 o'clock,
  clockwise.
- Order matters: define a stone before the parts that go `around` it. The **first stone is the main
  stone**: the construction check starts from it.
- `"material"` is accepted by every part except `cord`, `cord-loop` and `braided-band` (their colour
  is `color`); metal parts default to `model.metal`.
- `"position": [x, y, z]` and `"rotation": [rx, ry, rz]` (degrees) are accepted by stones, and by
  `leaf`, `cloud`, `scroll` and `accent`: these four are placed either `around` a stone (with `angle`,
  `offset`, `z`; `rotation` turns them in place) or, when the model has no stone or the part gives
  `position` and no `around`, at `position`. With `around`, `position` is an error. Settings, `petals`,
  `granules`, `accent-row` and findings follow their stone or the layout and take neither.

## Materials

- Metals: as above. In drafts and showcases platinum is a cool white, white gold a slightly warm
  white, silver the lightest; rose gold is a pale pink; stainless steel is a neutral grey, clearly
  darker than silver.
- Stone presets: `jade-apple-green`, `jade-imperial-green`, `jade-icy`, `jade-lavender`,
  `jade-yellow`, `jade-honey`, `jade-black`, `jade-white`, `jade-multicolor`, `nephrite-white`,
  `nephrite-green`, `diamond`, `ruby`, `sapphire`, `emerald`, `pearl`, `onyx`, `turquoise`, `coral`,
  `amber`. Small stones (`halo`, `accent`, `accent-row`) are drawn as bright facets in the gem's colour.
- **The user's stone**: `{"photo": "S1"}` (a source added with role `stone`). The photo's own pixels
  are shown on the front; size defaults to the measured size (`--size`) or the photo's aspect.
  Shape defaults to `photo` (the photo's outline). A **photo donut** (`"type": "donut", "material":
  {"photo": "S1"}`) takes `outer` from the size and `inner` from the hole the cut-out found; its face
  shows the photo. On every photo stone the rim, sides and back are reconstructed in the colours of the
  photo's edge; leave `shape` out, because a shape unlike the photographed stone has corners without photo.
- Custom colour: `{"color": "#7a1f2b", "kind": "enamel"}` (or `"kind": "metal"`).
- Cords: sixteen colours: `red`, `black`, `brown`, `gold`, `green`, `white`, `wine`, `navy`, `coffee`,
  `beige`, `grey`, `pink`, `purple`, `yellow`, `orange`, `teal` (the `color` of `cord`, `cord-loop`,
  `braided-band`; `cord-<colour>` as the `material` of `bracelet-thread`). Four kinds (`kind`): `satin`
  (woven, faint sheen), `waxed` (smooth, soft sheen), `cotton` (dull, coarse), `leather` (smooth, dull,
  darker).

## Parts

Defaults in brackets. "Around" parts take `around: "<stone id>"` (default: the first stone). The tables
list every parameter a part reads; anything else is a spec error.

### Stones

| type | parameters |
|---|---|
| `cabochon` | `shape` oval\|round\|pear\|marquise\|cushion\|rectangle\|octagon\|photo [oval, photo for a photo stone] · `length` [18] · `width` [= length for round] · `height` [0.4 × smaller side] |
| `plaque` | flat tablet (pai). `shape` [rectangle] · `length` [40] · `width` [26] · `thickness` [5] · `corner` (edge rounding) |
| `donut` | peace buckle / bi. `outer` [30] · `inner` [0.36 × outer] · `thickness` [6] |
| `bead` | drilled side to side. `diameter` [10] · `hole` (bore diameter, for threads) [0.14 × diameter, at most 1.2] |
| `faceted` | `cut` round\|oval\|pear\|marquise\|cushion\|emerald\|princess [round] · `width` [6] · `length` · `depth` [0.6 × smaller side] · material [diamond] |

### Settings (around a stone)

| type | parameters |
|---|---|
| `bezel` | `thickness` [0.8] · `height` (wall height from the back) |
| `back-plate` | `thickness` [0.7] · `margin` [0.6] |
| `prongs` | `count` [4; 6 for round faceted] · `style` claw\|round\|double [claw] · `thickness` · `start` (clock angle of the first prong) [45 for 4] |
| `halo` | small stones on a metal seat that reaches the stone. `stone_size` [1.3] · `gap` (stone edge to the small stones) [0.35] · `gem` [diamond] |
| `frame` | open outline at a distance. `offset` [2] · `width` [1] · `thickness` [1] (joined by 4 bars) |
| `wire-wrap` | `wires` [3] · `thickness` [0.7] |

### Ornaments

| type | parameters |
|---|---|
| `petals` | lotus or flower crown behind the stone. `count` [12] · `length` · `width` · `tilt` (degrees up) [15] · `rows` 1–3 · `offset` |
| `leaf` | `angle` (clock) · `offset` [-0.5] · `z` · `length` [8] · `width` · `tilt` [10] |
| `cloud` | ruyi cloud scroll. `angle` · `offset` [-0.4] · `z` · `size` [8] · `thickness` |
| `scroll` | filigree spiral curling outward from the stone. `angle` · `offset` [-0.3] · `z` · `size` [6] · `turns` [1.6] · `thickness` |
| `granules` | metal beads along the outline, each overlapping the stone's edge by default. `offset` [0.4 × size] · `size` [0.9] · `count` · `z` |
| `accent` | one small faceted stone. `angle` · `offset` [0] · `z` · `size` [2] · `gem` [diamond] |
| `accent-row` | small stones along an arc. `from`, `to` (clock degrees) [-45, 45] · `size` [1.5] · `gap` [0.15] · `count` · `gem` [diamond] |

`offset` is the distance from the stone's outline (negative = under the stone's edge). `leaf`, `cloud`
and `scroll` sit just behind the stone's girdle so they never cover the stone; `z` overrides the depth
(for example to meet a `frame`, which lies on the girdle).

### Findings (placed by the layout)

| type | parameters |
|---|---|
| `bail` | `style` loop\|tube\|v [loop] · `size` |
| `jump-ring` | `size` [4] · `thickness` [0.7] |
| `chain` | `style` cable\|rope\|box [cable] · `link` [1.8] · `length` (worn length, 350–900) · `closure` clasp\|none [clasp] |
| `cord` | `color` [red] · `kind` satin\|waxed\|cotton\|leather [satin] · `thickness` [1.5] · `knots` [2] · `beads` (on the strands, see Straps) · `length` (350–900) · `closure` sliding-knot\|clasp\|none [sliding-knot] |
| `ring-shank` | `inner` diameter [17 ≈ US 6.5] · `width` [2.2] · `thickness` [1.7] · `profile` comfort\|flat\|knife · `taper` (top width × ) [1] · `split` [false] |
| `bangle-band` | `inner` [58] · `width` [10] · `thickness` [7] · `profile` · `taper` · `split` · material (a stone preset makes an all-jade bangle) |
| `bracelet-chain` | `inner` [56] · `link` [2.5] · `style` cable\|rope\|box [cable] |
| `earring-hook` | `size` [14] |
| `stud-post` | post with a small pad on the back of the piece; replaces the hook. `length` [10] |
| `brooch-pin` | `length` |
| `hair-stick` | `length` [110] |

### Threads (stones with a hole: `donut`, `bead`, a photo donut)

A thread replaces the layout's bail, chain or bracelet chain. It is built through the stone's hole, so
it always passes through it and rests on the stone. Threads take `around` (default: the first stone
with a hole).

| type | layouts | parameters |
|---|---|---|
| `chain-through` | pendant, necklace, charm | `style` cable\|rope\|box [cable] · `link` [1.2] · `side` front\|back (the strand that crosses the face) · `length` (350–900) · `closure` clasp\|none [clasp] |
| `cord-loop` | pendant, necklace, charm | lark's head through the hole. `color` [black] · `kind` satin\|waxed\|cotton\|leather [satin] · `thickness` [1.5] · `knot` wrap\|flat\|snake\|button [wrap] · `wraps` (number of knots above, 0–4) [2] · `turns` per knot [3] · `beads` (see Straps) · `length` (350–900) · `closure` sliding-knot\|clasp\|none [sliding-knot] |
| `bracelet-thread` | bracelet | cord or wire round each side bar to a spacer bead. `material` `cord-<colour>` or a metal [cord-red] · `thickness` [0.8 cord, 0.6 wire] · `bead` {`size` [3.5], `material` [model metal]} |
| `braided-band` | bracelet | flat macramé band from bead to bead round the wrist. `color` [red] · `kind` satin\|waxed\|cotton\|leather [satin] · `width` [4] · `thickness` [2] · `inner` (wrist) [56] · `closure` sliding-knot\|clasp\|none [none] |
| `chain-band` | bracelet | fine chain from bead to bead. `style` · `link` [1.6] · `inner` [56] · `closure` sliding-knot (a slider bead)\|clasp\|none [none] |

A thread on a stone without a hole is a spec error. Bracelet stones should be small (10–16 mm across, 3–4 mm thick); pendant donuts 18–30 mm, 4–6 mm thick.

### Straps: length, closure, knots, beads

A strap is what the piece is worn on: `cord`, `cord-loop`, `chain`, `chain-through`, and the bracelet
bands. **Every strap you add states how it is worn**: `jdw concept add` refuses a `cord`, `cord-loop`,
`chain` or `chain-through` without `length`, and a `necklace` layout without one of them (the chain the
layout would add by itself has no length).

- **`length`** (mm, 350–900): the worn length, measured round the whole loop. Usual lengths: 400 choker,
  450 at the collarbone, 500–550 below it, 600–700 on the chest (cords are usually 600–700 and
  adjustable). With a length the strap closes into a loop of that length; the close-up views do not
  change (the strap still leaves the picture) and `--view whole` shows the whole loop with its closure.
- **`closure`**, drawn opposite the stone. On a cord: `sliding-knot` (the default: the two ends overlap
  and each is tied round the other strand, so the length adjusts), `clasp` (end caps and a lobster
  clasp) or `none` (an endless loop that goes over the head: at least 600). On a chain: `clasp` (the
  default) or `none`. A `closure` without a `length` is a spec error.
- **Bracelet bands** take `closure` too, drawn under the wrist: `sliding-knot` (a knotted sleeve over
  both ends on a `braided-band`, a slider bead on a `chain-band`), `clasp`, or `none` (the default: say
  in `manufacturing` how it closes, or give one). `inner` is the wrist: the circumference divided by
  3.14 (a 160 mm wrist is 51, a 176 mm wrist 56).
- **`knot`** on a `cord-loop`: `wrap` (the cord wrapped round the two strands), `flat` (a short macramé
  sinnet of square knots, wider than the strands), `snake` (a round sinnet), `button` (one ball knot).
  `wraps` is how many knots, `turns` how long each is. Knots are drawn as knotted sections, not tied
  strand by strand: name the knot in `features`.
- **`beads`** on a `cord-loop` or `cord`: at most 12, each `{ "size": 6, "material": "silver-925",
  "shape": "round" | "barrel" | "disc", "on": "stem" | "strands" }`. `stem` (the default on a
  `cord-loop`, not available on a `cord`): on both strands between the stone and the knots, stacked in
  the order given. `strands`: one on each strand above the knots. A bead needs a bore for the cord:
  at least 3 × the cord's thickness on the stem (two strands), 1.5 × on a strand; a smaller one is a
  spec error. Material defaults to the model's metal; a stone preset makes a stone bead.

## Construction check

`jdw preview` lists construction problems as `construction`, and `jdw concept add` refuses such drafts
(and drafts never previewed). The check measures the real distance between the parts' surfaces:

- **Joined.** Every part must touch the main stone (the first stone; without a stone, the first part)
  or a part joined to it, within 0.1 mm: `part 4 (cloud): does not touch the piece (0.27 mm from the
  piece)`. A second stone needs something that holds it (a bezel that touches the rest, a frame, a
  shared back plate).
- **Body by body.** Each separate body of a part must be joined: every granule, every stone of an
  accent row. `part 6 (granules): 82 of its 99 bodies do not touch the piece (0.20 mm to 0.43 mm from
  the piece)`. The links of one chain count as one body.
- **Not sunk.** An ornament or finding must not lie inside a stone: reported when most of a body is
  inside the stone or it reaches more than 1 mm into it: `part 3 (granules): sunk into the stone (…)`.
  Settings (bezel, prongs, halo, back plate, wire wrap, frame) and threads may overlap their stone.

Fix by moving the part (`offset`, `angle`, `z`) or adding what joins it. Typical cases: ornaments
outside a `frame` need `"z"` at the frame's height and an `offset` that reaches the frame's outer edge;
`petals` and `wire-wrap` on a `bead` or `faceted` stone and a `cloud` on a `faceted` stone need a
setting to stand on (they do not reach the stone by themselves).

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

More examples, in `${CLAUDE_PLUGIN_ROOT}/examples/`. Read the one you need by its exact path; do not
list the folder (listing it is blocked in a user's session).

| file | what it shows |
|---|---|
| `lotus-necklace.json` | necklace: bezel-set cabochon, petal crown, bail and chain |
| `wrapped-pendant.json` | pendant: wire-wrapped cabochon on a cord |
| `peace-buckle-cord.json` | pendant: donut hung from a bail on a cord |
| `donut-gold-chain.json` | necklace: chain threaded through a donut's hole (`chain-through`) |
| `donut-cord-larks-head.json` | necklace: donut on a cord in a lark's head (`cord-loop`), 600 mm with a sliding knot |
| `donut-cord-sliding-knot.json` | necklace: cord with a silver bead on the stem, a flat knot, beads on the strands and a sliding knot |
| `donut-red-braided-bracelet.json` | bracelet: donut centre, cord to spacer beads, braided band (`bracelet-thread`, `braided-band`) |
| `donut-gold-chain-bracelet.json` | bracelet: donut centre, wire to spacer beads, chain band (`bracelet-thread`, `chain-band`) with a clasp |
| `donut-steel-clasp-bracelet.json` | bracelet: the same in stainless steel, stock chain, beads and clasp |
| `halo-ring.json` | ring: prongs, halo, ring shank |
| `drop-earring.json` | earring: bead drop with an accent on a hook |
| `icy-bangle.json` | bangle: a plain bangle band |
| `cloud-brooch.json` | brooch: plaque on a back plate with frame, clouds, scrolls and granules |
| `leaf-hairpin.json` | hair pin: bezel-set cabochon with leaves on a hair stick |
