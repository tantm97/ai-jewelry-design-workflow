# ai-jewelry-design-workflow

A jewelry design studio inside [Claude Code](https://code.claude.com). Describe an idea, or show
Claude a photo of **your own stone** (jadeite and jade first, any gemstone works), and get several
genuinely different design concepts, each rendered in 3D on your machine. Compare them in a local
gallery, pick, comment, combine, refine, approve, and export a design package.

- **Claude is the only AI.** No image model to download, no paid image API. Claude designs each
  concept as a parametric 3D description; your browser renders it.
- **Your stone stays your stone.** A stone from a photo is shown with the photo's own pixels, never
  "beautified". Unseen sides are reconstructed and labelled as such.
- **Local and private.** Photos, designs and the gallery stay on your computer.
- **Works on** macOS (Apple Silicon and Intel), Windows and Linux. Needs Chrome, Edge, Chromium
  or Brave for rendering.

## Install

In Claude Code:

```
/plugin marketplace add tantm97/ai-jewelry-design-workflow
/plugin install jewelry-design@ai-jewelry-design-workflow
```

The first time Claude runs `jdw`, the plugin downloads the `jdw` binary for your platform from this
repository's releases and checks its SHA-256. Nothing else to install.

## Use

Just talk to Claude:

> Design an elegant pendant inspired by lotus flowers, apple-green jadeite in 18K yellow gold.

> Here is my jadeite cabochon (paste or drag in the photo). What could I make with it?

> Use this cabochon to design six 18K gold rings: minimalist, vintage and luxury.

> I like 02 and 05. Use the mounting from 02 and the petals from 05, six new concepts.

> Make necklaces and bracelets with this jade donut, then product photos of the ones I pick.

Claude asks once whether you prefer English or Tiếng Việt, plans six concepts by default
(4, 8, 12 or any number on request), renders them, has them reviewed, and opens the gallery. In the
gallery: open a design, rotate it in 3D, compare up to four, select, approve, reject, comment, then
**Send to Claude** and type anything in Claude Code: your feedback arrives with your message.

Every concept is a complete piece (chain, cord or band included) whose parts all touch: a part that
would float is caught before you see it. A stone with a hole (donut, bi, bead) is threaded: a chain
through the hole, a cord in a lark's head with wrapped knots, or a bracelet cord or wire to gold
spacer beads.

**Showcase images.** For the designs you pick, Claude can make path-traced product photos on your
machine: studio, blue or warm bokeh, suede surface, or on a wrist (bracelets). About 2 minutes per
image at 1200 px on an Apple M1 Pro; they appear in the gallery and in the export. Your stone's face
keeps the photo's own pixels. Ask in the chat, or open a design in the gallery, pick scenes under
**Product photos** (up to 8 images at a time), press **Send to Claude** and type anything in Claude Code.
The gallery shows which images are waiting, being rendered, done or failed, and adds them as they finish.

**Stone photos.** Everyday photos work: a stone in your hand, or one of several on paper. Claude points
at the stone, `jdw` finds its exact edge in the photo, and Claude checks the outline before using it.
When stones touch each other the edge between them is often unclear; Claude says so and may ask for a
photo with the stone apart. The best results still come from a plain, evenly lit background, the whole
stone in frame, straight from the front. Give its size (for example "22 x 17 x 7 mm") if you know it.

## What it is not

Renders are conceptual visualisations, not CAD models or manufacturing drawings. Dimensions are
indicative. Nothing here judges a stone's authenticity, treatment or quality; ask a gem laboratory.
The parts library covers stones, bezels, prongs, halos, frames, wire wraps, petals, leaves, clouds,
scrolls, granulation, accent stones, bails, chains, cords, ring shanks, bangles, earring hooks,
brooch pins, hair sticks, and threads through a stone's hole (chain, lark's head cord, bracelet
cord or wire with spacer beads, braided and chain bands); intricate carving and figurative work are
approximated.

## Projects on disk

```
jewelry-projects/<project>/
  project.json, events.jsonl      project and its full history
  sources/                        your original images (unchanged) and stone cut-outs
  rounds/<n>/concepts/            one JSON per concept (never overwritten)
  rounds/<n>/renders/             PNG renders
  rounds/<n>/showcase/            product images (PNG + a JSON note each, never overwritten)
  rounds/<n>/feedback/            what you sent from the gallery
  exports/<time>/                 design packages
```

## Development

```
cd native && cargo build                       # the jdw binary (Rust 1.100.0, pinned)
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
npm test                                       # renderer tests (Node.js 22+, dev only)
claude --plugin-dir .                          # try the plugin from this checkout
```

`JDW_PLUGIN_ROOT=<checkout>` makes `jdw` read the renderer and gallery files from disk instead of
the copies embedded in the binary. `JDW_BROWSER` points rendering at a specific browser.

## Licence

Apache-2.0. Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
