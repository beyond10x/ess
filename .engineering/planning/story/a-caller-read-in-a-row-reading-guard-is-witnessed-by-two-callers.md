---
format: aep.planning-md/3
id: story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers
kind: story
status: active
title: A caller read in a row-reading guard is witnessed by two callers
tags:
- zero-open-issues
refs:
- provider: github
  reference: beyond10x/ess#636
- provider: github
  reference: beyond10x/ess#638
relations:
- decomposes: epic:zero-open-issues-2026-11
- depends_on: story:caller-attributes-are-readable-in-a-when-related-predicate
- serves: vision:O2
scope:
- confidence: cited
  path: crates/verify/ess-conformance/src/interpret/execute/row_set.rs
- confidence: inferred
  path: crates/verify/ess-conformance/src/interpret/execute/set_effects.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/caller.rs
- confidence: inferred
  path: crates/verify/ess-conformance/src/synthesize/caller/arranged.rs
- confidence: inferred
  path: crates/verify/ess-conformance/src/synthesize/related_guard.rs
- confidence: inferred
  path: crates/verify/ess-conformance/src/synthesize/row_set.rs
- confidence: inferred
  path: crates/verify/ess-conformance/tests/caller_values.rs
revision: 9
transitions:
- {from: "draft", to: "proposed", at: "2026-11-10T00:37:46Z", actor: "human:timo", revision: 6, decided_on: {"recorded":{"review_outcome":1}}}
- {from: "proposed", to: "active", at: "2026-11-10T00:37:47Z", actor: "human:timo", revision: 7, decided_on: {"recorded":{"review_outcome":1}}}
---
## Need

Once a related-row predicate, a row-set `where:`/`forall:` or a set effect's `where:` may read
`caller.<attribute>` (`story:caller-attributes-are-readable-in-a-when-related-predicate`), the suite
must witness it from both sides, as it does for `when_subject` (`docs/design/caller-values.md`
§ Synthesis): one caller arranges the row, a second caller whose attribute differs sends the
command. Today synthesis writes the caller's literal into `when:` and `when_subject` guards only and
leaves a related or row-set predicate untouched ("The related row is another entity's, which reads
no caller", `crates/verify/ess-conformance/src/synthesize/caller.rs:1163-1169`), and the interpreter
evaluates a row-set or set-effect selection with no caller
(`crates/verify/ess-conformance/src/interpret/execute/row_set.rs:199`).

Minimal model: the `example.g.Bind` command of the parent story (`missing` / `elsewhere` / `bound`),
`example.g.Open` creating the `Parent` with `account_id: {caller: account_id}`.

## Acceptance

- `ess verify conform synthesize` on the minimal model reports 0 refusals and writes
  `example.g.Bind/outcome/elsewhere`, whose steps send `example.g.Open` as the first caller and
  `example.g.Bind` as the second and expect `example.g.ParentNotFound`, and
  `example.g.Bind/outcome/bound`, which sends both as one caller and expects `example.g.Bound`.
- The same holds with `elsewhere` written as a row-set guard over `account_id == caller.account_id`
  and as a set effect `instances: {where: account_id == caller.account_id}`: the scenario arranges
  one row per caller and the effect changes only the sender's row.
- `ess verify conform run --target interpreted` passes every scenario of the three models; a mutant
  interpreter that evaluates the predicate with no caller (or with the first caller fixed) fails the
  `elsewhere` scenario.

## Scope

- cited: crates/verify/ess-conformance/src/synthesize/caller.rs
- cited: crates/verify/ess-conformance/src/interpret/execute/row_set.rs
- inferred: crates/verify/ess-conformance/src/interpret/execute/set_effects.rs
- inferred: crates/verify/ess-conformance/src/synthesize/caller/arranged.rs
- inferred: crates/verify/ess-conformance/src/synthesize/related_guard.rs
- inferred: crates/verify/ess-conformance/src/synthesize/row_set.rs
- inferred: crates/verify/ess-conformance/tests/caller_values.rs
confidence: medium

## Fit review

1. **Need.** A caller read in a row-reading guard must be checked by the suite, or a target that
   ignores the caller passes. Reproduction: the parent story's model; today it does not validate
   (triage run, ESS-COMMAND-003), so there is nothing to synthesize yet.
2. **Class.** Gap, following the parent story; without it the parent would admit a construct the
   suite does not check (`.agents/skills/assessing-external-requests/SKILL.md`, red flag "a target
   would silently ignore the new construct").
3. **Already expressible?** No: `write_predicate` is applied to `Related`/`RelatedSet` input guards
   only (`synthesize/caller.rs:1163-1169`).
4. **Fit.** Same grid R column as the parent. Reuses the two-caller assignment and the swapped run
   (`docs/design/caller-values.md` § Synthesis, steps 1-3); no new scenario id family.
5. **Second adopter.** The ticket-queue example of the parent story needs the same witness.
6. **Cost.** No source or suite format (suite/26 `caller` exists); synthesis output for models
   without the construct keeps its bytes.
7. **Alternatives.** (a) Leave synthesis as is and require an authored scenario: rejected, the
   figure would be checked only where an adopter writes it. (b) A new caller-specific scenario
   family: rejected, the existing assignment already produces the two-caller arrangement.
   (c) Rewrite the related and row-set predicates under the assignment, as `when_subject` is: chosen.

## Decisions

accept, redesigned: as the parent story; this story carries its synthesis and interpreter half.

## Source

github:beyond10x/ess#636

## Schedule

Scheduled for release **0.99.25** (2026-11-30, the operator on the owner's word relayed by the operator session, 00:18 CET), with the two other caller-attribute stories: `story:caller-attributes-are-readable-in-a-when-related-predicate` (validate and compile), `story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers` (synthesis) and `story:generated-targets-answer-a-caller-read-in-a-row-reading-guard` (generated servers), built in that order, one commit each.

The adopter need: delegated session control. Who may stop or restart a session is checked against the caller's attribute on a related row, so the adopter's specification waits on a caller read inside a row-reading guard. On 2026-11-29 (23:56 CET) the operator first placed these stories at the head of the first feature wave after 0.99.25; on 2026-11-30 (00:18 CET) the adopter's project was put first and they moved into 0.99.25 itself, ahead of `story:an-input-keeps-missing-and-null-apart` (now 0.99.26).

Implementation started 2026-11-30 on branch `feat/caller-row-guards`. A release number is a target, not a promise: if 0.99.25 ships without this story, this section is changed with the reason.
