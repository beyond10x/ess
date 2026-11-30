---
format: aep.planning-md/3
id: story:a-view-order-key-every-creation-sets-from-the-caller-ties-two-rows-one-caller-creates
kind: story
status: draft
title: A view's order key that every creation sets from the caller or a literal ties two rows one caller creates
summary: 'An earlier order key set from {caller: ...} leaves the later keys ESS-SYNTH-001 unpinned (0.99.14 to 0.99.22; downstream report 2026-11-30)'
tags:
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-synthesis
- informed_by: story:a-tie-breaking-sort-key-is-pinned-by-a-synthesized-tie
- informed_by: story:a-caller-guard-over-a-stored-field-is-witnessed-where-the-creating-command-also-refuses-a-duplicate-across-rows
revision: 1
---
## Need

A downstream report (2026-11-30, ess 0.99.14, worked around): in a model whose actor has a caller
attribute, commands guarded on that attribute against a stored row are refused `ESS-SYNTH-001`.

Reproduced on a neutral model on ess 0.99.14 and 0.99.22 (`ess/37`): the model of
`story:a-caller-guard-over-a-stored-field-is-witnessed-where-the-creating-command-also-refuses-a-duplicate-across-rows`,
with the ranked view ordered first by the field its one creating command sets from the caller:

```yaml
views:
  - name: repro.notes.NotesByRank
    source: repro.notes.Note
    consistency: read_your_writes
    order_by: [account_id asc, rank asc]
```

```text
refused: refusal[ESS-SYNTH-001]: outcome repro.notes.CloseNote/closed has a scenario `repro.notes.CloseNote/outcome/closed` that leaves a key of a view's order unpinned by a tie
  the order of `repro.notes.NotesByRank` by `rank` is not pinned by a tie: no creating command writes an earlier key of the view's order from its input, so no scenario arranges two rows that agree on it
```

Four such refusals, one per scenario that reads the view. Every two rows one caller creates agree on
`account_id`, so the tie is reached by sending both creations as one caller; synthesis does send every
command of a scenario as one caller (`docs/design/caller-values.md` § Synthesis, step 2, where
`{caller: …}` becomes a literal under an assignment).

## Outcome

An earlier key of a view's order that every creating command sets from the caller, or from a literal,
counts as tied for two rows one caller creates: the scenario's `ranked` expectation pins the later key,
and no `ESS-SYNTH-001` names it. A key set from the caller by one creator and from an input by another
is tied the way an input key is.

## Acceptance

1. A neutral model committed under `.engineering/repro/<this story>/` (the view above on the model of
   the sibling story): the base refuses `ESS-SYNTH-001` naming `rank`.
2. Red first, in an existing `ess-conformance` test binary: synthesis writes a `ranked` expectation
   over two rows with one `account_id` and different `rank`, with no `ESS-SYNTH-001`; the interpreted
   target passes; an `order-flip` mutant on `rank` is killed.
3. The same with the earlier key set from a literal in the creating outcome's `sets:`.
4. A model whose earlier key is set from an input keeps its suite bytes; the byte-pin targets of
   `AGENTS.md` § Gate stay green or name this story beside a re-pin.
5. Every new test runs in 60 s or less.

## Fit review

1. **Need.** A ranked view whose first key is the owning account (a list of every account's rows,
   grouped by account) must still have its later keys checked.
2. **Class.** Gap in synthesis: the tie rule counts only a key a creation writes from an input
   (`crates/verify/ess-conformance/src/synthesize/ordered_head.rs`, `Steering::steerable`, which
   matches `ResolvedPayloadValue::InputField` only; refusal text at `ordered_head.rs:300`).
3. **Already expressible?** Only by writing the key from an input, which changes the contract
   (the account would come from the request, not the credential), or by an authored scenario.
4. **Fit.** Same rule as `story:a-tie-breaking-sort-key-is-pinned-by-a-synthesized-tie` and
   `story:an-order-flip-on-a-key-no-tie-reaches-is-unwitnessed`; the sibling for a minted identity is
   `story:a-selector-rows-test-over-a-related-entity-whose-tie-key-is-a-minted-identity-is-arranged-by-the-identity-its-creator-answers`.
   No vocabulary; synthesis only.
5. **Second adopter.** An audit log ordered by `tenant_id, recorded_at`, the tenant set from the
   caller.
6. **Cost.** No format or IR change; suites that refused gain a `ranked` check.
7. **Considered.** (a) Change nothing: the later keys of such views stay unchecked. (b) Count a
   caller- or literal-set key as tied (chosen). (c) Send two callers to differ on the key: tests the
   earlier key, which the identity tie-break already covers.

## Decisions

Accept, as a generic limit of synthesis.
