# Feedback, refinement and fusion

## Reading feedback

Feedback comes from the gallery (added to your context as "[jewelry-design] The user sent
feedback…") or from chat. It holds selections, approvals (final), rejections, per-design comments
and a note for the round. Restate it in one or two lines so the user sees you understood, then act.

## Rules

1. **Approved concepts are final.** Never edit or re-render them. Variations of an approved design are
   new concepts with it as a parent.
2. **Keep what was praised, change what was asked.** If the user says "thinner bail on 02", every
   other choice of 02 stays.
3. **One round per iteration**: `jdw round new <p> --from <previous round> --request "<the feedback in one sentence>"`.
4. **Parents**: every refined concept lists its parents. A fusion lists all of them and states, in
   `rationale`, which element came from which ("mounting from R1-02, petals from R1-05, proportions
   from R1-08").
5. **Diversity still applies** inside the new constraints: six refinements of one design differ in
   the unconstrained axes, not in noise.
6. **Back to an earlier round**: branch with `--from <that round>` and its concepts as parents.
7. **Rejected concepts** are not revisited unless the user asks.
8. **Materials or colours only**: change the material fields; keep geometry identical so the user
   can compare like with like.
9. **Extra views** of selected designs: render `front`, `side`, `back` (and `top` for rings) of the
   same concept; they are reconstructions, not new designs.

## Fusion recipe

1. List each requested element and its source concept.
2. Take the base structure (layout, stone part, setting) from the concept the user named for
   structure, or the one with the most requested elements.
3. Add the borrowed parts with their parameters, adjusted to the base stone's size.
4. Check conflicts (two settings on one stone, ornaments covering the stone) and resolve them in
   favour of the user's explicit words; note the resolution in `limitations`.
