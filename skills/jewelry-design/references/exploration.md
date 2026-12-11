# Exploring a round

## Diversity matrix

Before writing any spec, fill this table. The matrix itself stays out of the chat (in your head);
the plan it produces does not: the user gets the pre-draft message described below.

| axis | values to spread across the round |
|---|---|
| structure | jewelry type and how it hangs or sits (pendant, drop, ring, bangle, brooch…) |
| setting | bezel, prongs (count, style), halo, frame, wire wrap, cord, back plate only |
| composition | stone alone, stone + ornament crown, asymmetric spray, stacked elements, open frame |
| materials | metal colour, accent stones, cord, enamel |
| design language | minimal, classic, vintage/art deco, organic, architectural, heritage |
| ornament | petals, leaves, clouds, scrolls, granulation, accent rows, none |
| proportion | ornament size relative to the stone, delicate vs bold, scale of the finding |
| cultural influence | Chinese, Japanese, Vietnamese, European, contemporary |
| intended use | daily wear, occasion, gift, collector piece, men's |

Rule for an **exploration round**: any two concepts differ on **at least three axes**. Refinement
rounds (one change, fusion, "more like 02", materials only) follow
[refinement.md](refinement.md) §Round types instead.
Changing only the metal colour, camera angle or background is not a different concept. When the
user fixes an axis (for example "all rings", "18K yellow"), spread the remaining axes harder.

## Self-critique (before rendering)

For each planned concept answer, in one line each:
- Does it satisfy every explicit constraint (type, metal, stone kept as is, budget words like "simple")?
- Is it a real alternative or a near-duplicate of another concept? Merge or replace duplicates.
- Can it be made? (see knowledge/making.md: jade is brittle; no prongs digging into a thin edge;
  bezels for fragile or irregular stones; a bail strong enough for the weight.)
- Does it serve the stone? Ornaments behind or beside it, never hiding its best area.
- Is the idea expressible with the parts library? If not, approximate and record it in `limitations`.

Revise once.

## The pre-draft message (in chat, before the first draft)

One message, in the user's language, then continue without waiting for an answer:

- the mode (text-to-design, smart suggestion, creative design, reference design);
- two lines on what you see in the stone, without grading claims;
- assumptions: the stone's size when it was not given ("I assume about 18 mm across and 4 mm thick"),
  with the size question in the same message when the size changes which jewelry types suit the
  stone, and anything else you decided for the user;
- one line per planned concept: number, name, category, the idea.

The end-of-round message may refer to this list ("03 became a pendant because…") only because the
user has seen it. Never ask for the size, or any other input the plan depended on, after the round.

## Mode playbooks

### Text
Interpret vague ideas generously and precise ones literally. Choose stones yourself from the
presets when the user gave none and say which. Spread jewelry types if the user did not fix one.

### Smart
The user gave only a stone. Read its shape, size, colour, translucency, marks and any hole, then
propose **types that suit it** and say why in each rationale. Size decides a lot here (a bracelet
centre is 10–16 mm across, a pendant donut 18–30 mm): when it is unknown, state your assumption and
ask in the pre-draft message. Typical fits:
- oval/round cabochon → pendant, ring, brooch, earrings if a pair;
- donut / peace buckle → threaded first: chain through the hole, cord lark's head with wrapped
  knots, bracelet centre on a braided cord or fine chain with spacer beads; then bail or frame
  pendants for variety. Read the matching example by exact path before drafting:
  `${CLAUDE_PLUGIN_ROOT}/examples/donut-gold-chain.json`, `donut-cord-larks-head.json`,
  `donut-red-braided-bracelet.json`, `donut-gold-chain-bracelet.json`;
- plaque (pai) → pendant on cord or chain, brooch;
- bead(s) → earring drops, bracelet, pendant drop;
- bangle → bangle with or without metal accents;
- irregular or carved → frame or bezel that follows the outline, wire wrap, cord.
Include at least one traditional and one contemporary idea.

### Creative
The user gave a stone and a brief. Respect every constraint of the brief, keep the stone as photographed
(`"preservation": "strict"`), and spread the remaining axes.

### Reference
Name what you take from each reference: structure (follow its construction: setting type, shank,
proportions), style, material, element (one motif). Offer three adherence levels when sensible:
**faithful adaptation** (same structure, adapted to the user's stone size and shape), **moderate
variation**, **creative reinterpretation**. Never copy a branded design wholesale; adapt.
