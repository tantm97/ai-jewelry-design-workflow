# Feedback, refinement and fusion

## Reading feedback

Feedback comes from the gallery (added to your context as "[jewelry-design] The user sent
feedback…") or from chat. It holds the shortlist, approvals (final), rejections, per-design comments,
product photo requests and a note for the round. Text marked "shortened" names the file with the
rest: read it. Restate the feedback in one or two lines so the user sees you understood, then act.

What each thing means:

- **Shortlist** (designs marked "Shortlist" in the gallery; older feedback calls them "selected"): the
  designs the user wants to keep looking at. It is not an instruction. Confirm it and ask one question:
  refine, fuse, make product photos, or approve? Skip the question when a comment or the note already
  says what to do.
- **Approved with a comment** ("approve 03, but a thinner bail"): the approved design stays exactly
  as it is. Make the variant as a new concept with the approved one as parent, say which design is
  the approved one, and ask whether to approve the variant instead. Never record that yourself.
- **Rejected**: not revisited unless the user asks. Approving a design the user rejected in the
  gallery needs their explicit word, then `jdw decide <p> --approve <id> --overturn`.
- **Bare numbers** ("02", "mẫu 04"): the latest round. If that number also exists in an earlier
  round the user looked at in this conversation and the words do not settle it, ask which.
- **Two feedbacks delivered together**: the later adds to the earlier; where they disagree on the
  same design, the later wins.
- **"done", "xong", "ok" after gallery feedback**: the message carries no instruction of its own; the
  feedback is the instruction. On its own, without feedback, it is not an approval.
- **Chat approval** ("approve R2-03", "chốt mẫu 03"): `jdw decide <p> --approve R2-03`, with `--note`
  for the user's words. A liking ("I love 03") is not an approval.

## Round types

Decide the type first; it sets how many concepts the round has and what may differ. Tell the
reviewer the type.

| Type | The user says | Concepts | What differs |
|---|---|---|---|
| exploration | a new brief, "other ideas", "show me rings instead" | N (default 6) | at least three axes between any two (exploration.md) |
| targeted change | "thinner bail on 02", "04 more minimal" | 1 | only what was asked; every other choice of the parent stays |
| fusion | "mounting of 02 with the petals of 05" | 1 faithful fusion + up to 2 alternates | the alternates resolve the fusion differently (which design is the base, proportion); each names every parent |
| more like this | "more like 02", "six variations of 02" | N (default 6) | what defines the parent stays; only the axes the user left open are spread |
| materials only | "02 in white gold", "try a black cord" | 1 per material asked | material fields only; geometry identical, so the user compares like with like |

- Several requests in one feedback make one round holding each request's concepts (a targeted change
  to 02 and a fusion of 03 and 05: up to 4 concepts).
- Do not pad a round to six, and do not add ideas nobody asked for. Offer them in one line instead.
- A number the user gives ("three versions") overrides the count.
- When it is unclear whether the user wants one change or a family of variants, make the one change
  and offer the variants.

## Rules

1. **Approved concepts are final.** Never edit them. Views they lack and product photos of them are
   fine. A variation of an approved design is a new concept with it as a parent.
2. **Keep what was praised, change what was asked.**
3. **One round per iteration**, created when its concepts are ready (SKILL.md step 5):
   `jdw round new <p> --from <round> --request "<the feedback in one sentence>"`. The pre-draft
   message is one or two lines here: the round type and what each concept will change.
4. **Parents**: every concept of a `--from` round lists its `parents`. `--from` is the round of the
   base structure; parents may come from any round. A fusion lists all of them and states, in
   `rationale`, which element came from which ("mounting from R1-02, petals from R1-05, proportions
   from R1-08").
5. **Back to an earlier round**: branch with `--from <that round>` and its concepts as parents.
6. **Extra views** of a design: render `front`, `side`, `back` (and `top` for rings) of the same
   concept; they are reconstructions, not new designs.
7. **The stone's size arrived** (`jdw source set <p> S1 --size ... --size-measured`): shown concepts
   keep their geometry. Say which ones the real size changes and offer them again as new concepts
   with the old ones as parents.

## Product photo requests

1. Render the requested designs and scenes only, with the commands given, joined with `;` in one
   background Bash call so they run one after the other: two renders at once share one GPU and both
   get slower. More than 4 images in one request: state the total time (about 2 minutes each) and
   confirm before starting.
2. A request says nothing about which design the user prefers: record no decision, start no new round
   unless the same feedback also asks for changes.
3. Do the rest of the feedback meanwhile. When the images are done, check them (up to 4 yourself
   against the checklist in SKILL.md §Showcase images; a larger batch with the
   `jewelry-design:visual-reviewer`) and tell the user; do not ask them to reload the gallery.
4. A failed image: read the reason in the command's output, retry once, then report it.
5. `jdw feedback <p>` lists under `open_photo_requests` the photos asked for and not finished, for
   example after a closed session. Ask before rendering old ones.

## Fusion recipe

1. List each requested element and its source concept.
2. Take the base structure (layout, stone part, setting) from the concept the user named for
   structure, or the one with the most requested elements.
3. Add the borrowed parts with their parameters, adjusted to the base stone's size.
4. Check conflicts (two settings on one stone, ornaments covering the stone) and resolve them in
   favour of the user's explicit words; note the resolution in `limitations`.
5. The first concept is the faithful fusion: nothing added that was not asked. An alternate is worth
   making only when the fusion has a real fork (either design could be the base; the borrowed
   element at two scales); say in its `rationale` how it differs from the faithful one.
