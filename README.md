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

Claude asks once whether you prefer English or Tiếng Việt, tells you what it sees in your stone and
which concepts it plans (six by default; 4, 8, 12 or any number on request), then renders them, has
them reviewed, and opens the gallery. In the gallery: open a design, rotate it in 3D, compare up to
four, shortlist, approve, reject, comment, then press **Send to Claude** (**Gửi cho Claude** in a
Vietnamese project) and type anything in Claude Code: your feedback arrives with your message. The
gallery asks you to confirm an approval and shows a banner until your feedback has reached Claude.

What you ask for decides the next round: a new brief gives a new set of distinct concepts; one change
("thinner bail on 02") gives that one design with only that change; a fusion gives one faithful
fusion and at most two alternates; "more like 02" gives variations of 02; other materials give the
same shape in those materials. A shortlist is not an instruction: Claude asks what to do with it.
An approved design never changes; a change to it is a new design. After an approval Claude offers to
export the design package (in your language, with the stone data and your decisions).

Every concept is a complete piece (chain, cord or band included) whose parts all touch: a part that
would float is caught before you see it. A stone with a hole (donut, bi, bead) is threaded: a chain
through the hole, a cord in a lark's head with knots and beads, or a bracelet cord or wire to gold
spacer beads. A cord or chain has its worn length and its closure (a sliding knot, a clasp), in gold,
silver, platinum or stainless steel; the `whole` view shows the piece with its closure.

**Showcase images.** For the designs you pick, Claude can make path-traced product photos on your
machine: studio, blue or warm bokeh, suede surface, or on a wrist (bracelets). About 2 minutes per
image at 1200 px on an Apple M1 Pro; they appear in the gallery and in the export. Your stone's face
keeps the photo's own pixels. Ask in the chat, or open a design in the gallery, pick scenes under
**Product photos** (up to 8 images at a time), press **Send to Claude** and type anything in Claude Code.
The gallery shows which images are waiting, being rendered, done or failed, and adds them as they finish.

**Your components.** Tell Claude what the workshop has (mounts, spacer beads, charms, clasps, cords,
chains), with sizes and a photo if you like: Claude records them with `jdw catalog add`, shared by all
your projects. Designs then use those parts where they fit and say which parts must be made specially;
the exported design sheet lists both for the craftsman, with the component photos.

**Stone photos.** Everyday photos work: a stone in your hand, or one of several on paper. Claude points
at the stone, `jdw` finds its exact edge in the photo, and Claude checks the outline before using it.
When stones touch each other the edge between them is often unclear; Claude says so and may ask for a
photo with the stone apart. The best results still come from a plain, evenly lit background, the whole
stone in frame, straight from the front. Give its size (for example "22 x 17 x 7 mm") if you know it:
otherwise Claude assumes one, says so, and marks it as assumed on every design. Only `jdw` processes
your photo; the original file is never edited.

## Settings

- **Fewer permission prompts (optional, your choice).** Claude Code asks before each `jdw` command.
  To allow them all in one project, add `"Bash(jdw:*)"` to `permissions.allow` in that project's
  `.claude/settings.json`. The plugin and Claude never write that file for you.
- `JDW_PROJECTS=<folder>`: where projects are kept (default `./jewelry-projects` in the folder Claude
  Code runs in).
- `JDW_BROWSER=<path>`: the browser used for rendering, when the one you want is not found by itself.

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
jewelry-projects/catalog/         your components: index.json and photos/ (shared by all projects)
jewelry-projects/<project>/
  project.json, events.jsonl      project and its full history
  sources/                        your original images (unchanged) and stone cut-outs
  drafts/round-<n>/, drafts/previews/   concept drafts and their preview images, before a round is added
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
claude plugin validate .                       # the plugin manifest, skill and agent
claude --plugin-dir .                          # try the plugin from this checkout
```

`JDW_PLUGIN_ROOT=<checkout>` makes `jdw` read the renderer and gallery files from disk instead of
the copies embedded in the binary (the development override).

## Licence

Apache-2.0. Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
