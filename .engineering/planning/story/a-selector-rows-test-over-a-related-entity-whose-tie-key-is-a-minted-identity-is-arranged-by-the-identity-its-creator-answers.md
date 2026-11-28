---
format: aep.planning-md/3
id: story:a-selector-rows-test-over-a-related-entity-whose-tie-key-is-a-minted-identity-is-arranged-by-the-identity-its-creator-answers
kind: story
status: draft
title: A selector's rows test over a related entity whose tie key is a minted identity is arranged by the identity its creator answers
summary: A rows test over an entity tied by an identity its creating command mints is refused ESS-SYNTH-001 as unarranged, with a help text that names no repair (26 outcomes of one downstream command, 2026-11-28)
tags:
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:related-rows-quantifier-in-a-selector
- informed_by: story:a-row-set-guard-that-selects-its-entity-s-row-by-identity-from-the-input-is-witnessed-on-both-sides-the
- informed_by: story:an-order-flip-on-a-key-no-tie-reaches-is-unwitnessed
revision: 1
---
## Need

A downstream control-plane specification (2026-11-28, ess 0.99.2, the specification of one command P over a request R and a cluster C) has 26 outcomes of P refused `ESS-SYNTH-001` by synthesis. Every one carries the same reason:

```text
no witness: `<P>/<outcome>: the rows of `<K>` related to a candidate are not arranged: no creating command writes `<k>` from its input` is `row set`, which the related rows of a selector's test are not arranged; only this branch is refused
help: give the field a type that has a finite value, or drop it from the command's input
```

`K` is an entity whose rows a selector of P tests for each candidate (`exists: {in: {entity: K}, as, that}` in a row-set `where:`), and `k` is the key tying a `K` row to the candidate. The reason is the arrangement's rule in `crates/verify/ess-conformance/src/synthesize/row_set/related_rows.rs` (`untied`): a tie key is arranged only where some creating command of `K` writes it from an input, and `ordered_head::steerable` answers false for an identity (the key `k` is the identity of `K`, which the creating command publishes as `{generated: true}`). The help text asks for a finite-valued type or for dropping the field from the command's input, which is no repair for a minted identity.

The same report holds 10 outcomes refused `ESS-SYNTH-003` in four groups; they are on `story:a-synthesized-scenario-whose-setup-its-own-model-refuses-is-written-with-the-rows-its-guards-relate-or-refused-by-synthesis`.

Not reproduced with a neutral model here: the refusal text is the downstream's, from its run on 0.99.2, and the code that writes it is unchanged on main. A neutral model is part of the Acceptance.

## Outcome

A rows test over an entity whose tie key is an identity its creating command mints is arranged: synthesis creates the `K` rows first, captures the identity each creation answers with, and sends it where the candidate's field must equal it, as a row-set guard that selects by identity does (`story:a-row-set-guard-that-selects-its-entity-s-row-by-identity-from-the-input-is-witnessed-on-both-sides-the`). Where it still cannot be arranged, the refusal names the cause (a minted identity no later step can send) and a repair that fits it.

## Acceptance

1. A neutral model, committed under `.engineering/repro/<this story>/`: a selector with a rows test over `K` tied by `K`'s minted identity; `ess verify conform synthesize` on the base refuses it `ESS-SYNTH-001`.
2. Red first, `crates/verify/ess-conformance/tests/related_rows_quantifier.rs` (existing binary): the model's branch gets a scenario, and the interpreted target passes it (a test that sends a candidate whose `K` rows fail the test, so a target that ignores the test is caught).
3. The refusal that remains (a minted identity that cannot be captured) names the cause and a repair, not "give the field a type that has a finite value".
4. Every new test runs in 60 s or less; the model's synthesis time is reported before and after.

## Fit review

1. **Need.** A selector tests, for each candidate, rows of another entity tied to it by that entity's identity, and the identity is minted. 26 outcomes of one command lose their scenarios. The downstream proposed nothing.
2. **Class.** *Gap*, and a wrong repair in the refusal: `untied` knows the steerable keys only, and an identity never is.
3. **Already expressible?** No for the model's author without changing the contract: a creating command that takes the identity from its input (`instance: <input>`) is steerable, and changes how every caller creates `K` rows.
4. **Fit.** The capture of a minted identity exists for the row set selected by identity (`a_minted_identity_is_sent_as_the_captured_row` in the story above) and for later events (`story:a-later-event-of-a-creating-outcome-carries-the-minted-identity`); `story:related-rows-quantifier-in-a-selector` built the rows test and the tie arrangement. Siblings: `story:an-order-flip-on-a-key-no-tie-reaches-is-unwitnessed` (the same `steerable` rule, for a ranked view's keys). Targets: synthesis only; the interpreter and the generated targets already evaluate the test.
5. **Second adopter.** Ownership by identity in a policy model: a quota held by a minted-identity account row, tested per candidate project.
6. **Cost.** A capture step in the arrangement of a rows test and the tie it writes; no format, suite or IR change (suites that today refuse gain scenarios).
7. **Considered.** (a) Change nothing, fix the help text only. (b) Capture the minted identity and send it where the candidate must equal it (recommended). (c) Refuse by name and ask for `instance: <input>` on the creator. Cost: a contract change for every caller of the creator.

## Decisions

Accept, as a generic limit of synthesis.

- **MI-D1, the extent.** A: capture and send, with the help text fixed for what remains (recommended). B: the help text only. Cost: 26 outcomes stay without scenarios.
- **MI-D2, a pinned suite that moves.** A: a model that gains scenarios changes its suite bytes, named in the CHANGELOG (recommended: refusals become scenarios). B: a switch that keeps the old inventory. Cost: a flag for refusals.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/verify/ess-conformance/src/synthesize/row_set/related_rows.rs` (`untied`, the `UNTIED` reason; the tie)
- cited: `crates/verify/ess-conformance/src/synthesize/ordered_head.rs` (`steerable`, `is_identity`)
- inferred: `crates/verify/ess-conformance/src/synthesize/row_set.rs` and the capture used by the identity row-set guard
- tests: `crates/verify/ess-conformance/tests/related_rows_quantifier.rs` (existing binary)

## Source

A downstream control-plane specification, report of 2026-11-28 on ess 0.99.2 (one command, 26 refusals).
