---
format: aep.planning-md/3
id: story:a-refusal-for-a-missing-related-row-may-answer-before-the-held-state-branches-of-its-command
kind: story
status: draft
title: A refusal for a missing related row may answer before the held-state branches of its command
summary: The one precedence rule answers a related row's refusal after the held state; declaring it first is ESS-COMMAND-004 and dropping it ESS-COMMAND-005 (downstream reports 2026-11-29 and 2026-11-30, the second with a present row's refusal ahead of when_subject-selected accepting branches; MR-D1 and MR-D3 with the owner)
tags:
- external-request
- issues-2026-11-29
- issues-2026-11-30
relations:
- serves: vision:O2
- informed_by: story:a-refusal-reading-a-related-rows-state-may-answer-before-held-state-branches
- informed_by: story:refusal-above-held-state-branch-validates
- informed_by: story:validation-refuses-an-exists-false-branch-declared-below-a-refusal-it-answers-before
revision: 5
---
## Need

A downstream (a library of specification blocks, 2026-11-29, hardening pass on ess 0.99.17 and `main`) has a command on an entity that holds a stored reference to a second entity. The command has a held-state refusal (a `when_subject:` branch over a stored field of the addressed row) and a refusal for the missing second row (`when_related: {via: <stored field>, exists: false}`), and the author wants the missing row answered first: a command sent for a row whose reference names no row answers "missing", whatever the held state says.

Both orders the author can write are refused (reproduced by the reporter on 0.99.17 and on `main` at `71903756b0`):

- the missing-row refusal declared above the held-state refusal is `ESS-COMMAND-004` (`conflicting_declaration`): the declaration order and the precedence order disagree, because the one precedence rule answers the held state at step 3 and a missing row at step 4 (`docs/design/cross-record-and-stored-field-guards.md` § "The precedence order");
- the missing-row refusal dropped, so that the held-state refusal answers alone, is `ESS-COMMAND-005` (`non_exhaustive_branches`): "a missing row makes every predicate over it unknown", because another branch of the command reads the related row and a missing row decides none of its predicates.

So the command answers the held state first for a row whose related row is missing, and the author has no way to say otherwise.

## Outcome

Open under MR-D1. From the format named under MR-D2, a command may say that a refusal for a missing related row answers before the held-state branches of its command, with the order the one precedence rule gives every other pair unchanged, and the refusal for the pair (`ESS-COMMAND-004`) names the spelling that does it.

## Acceptance

Provisional until MR-D1; for B (the marker):

1. Red first, `crates/specify/ess-domain/tests/held_state_order.rs`: a command with a held-state refusal and a marked `exists: false` branch declared above it validates at the new format, and below it is refused naming the format; today the same declaration is `ESS-COMMAND-004`.
2. The interpreter answers the marked branch first for a row whose reference names no row, and the held-state branch first where the row exists, for every state the held-state branch selects.
3. Synthesis writes both scenarios: one with the related row missing and the held-state guard true (answers "missing"), one with the related row present and the held-state guard true (answers the held state).
4. Generated Rust and Go behaviour, `ess verify diff` and Entity Runtime lowering carry the marker as they carry `before_row: true`, or refuse it by name; none reads the branch at its old step.
5. A document that does not use the marker keeps its IR bytes and its answers at every format.
6. Every new test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A missing related row is a fact about the request that the author wants answered before what the addressed row holds. The reporter's two attempts and their refusals are quoted above; the reporter proposed no syntax.
2. **Class.** Gap by design, in the same place as `story:a-refusal-reading-a-related-rows-state-may-answer-before-held-state-branches` and a different case of it: that story is a refusal that reads a present related row's lifecycle state, whose repair when the ordinary effect is a plain accepting branch (drop `when_subject_state:`, keep `wrong_state:`, declare the refusal above it) RS-D1 A (taken 2026-11-25) names in the help of `ESS-COMMAND-004`. This one is a missing row, and the repair does not carry over: the held-state branch here is a refusal that is not dropped, and the branch that reads the related row makes dropping the missing-row refusal `ESS-COMMAND-005`.
3. **Already expressible?** No in the order wanted, from the two refusals above. A held-state refusal that states "the related row is present" in its own guard is not a form: a `when_subject:` predicate reads the addressed row, not the related one, and a branch has one condition (`when_related:` with `when_subject_state:` on one branch is `conflicting_declaration`, as the story above records).
4. **Fit.** `docs/design/cross-record-and-stored-field-guards.md` states the order: the request alone, existence of the addressed record, the held state, then the rows around it, with the one move from the six steps being "a missing row the input names: step 1 there, step 4 here, after the addressed record's existence and held state, as a stored reference's already was". That move was decided; this request asks for the opposite for a reader who wants the related row's absence to be a request fact. The sibling for an external refusal is `before_row: true`, which places it at step 1 (`story:refusal-above-held-state-branch-validates`, implemented), and the sibling for a related row ahead of input guards was answered by keeping the order (`story:a-related-row-may-answer-before-input-guards`). Targets if built: validation, resolved IR, interpreter, synthesis, Rust and Go behaviour, Entity Runtime lowering, diff, docs.
5. **Second adopter.** A child command refused as "parent missing" before it is refused as "child not in a state that accepts it"; a command on a deployment that must report its missing target before its own paused state.
6. **Cost.** A: a help text and a page. B: a marker on an `exists: false` branch, a step in the precedence table, one step-pair refusal, synthesis, the interpreter, the code targets, Entity Runtime lowering, docs, diff classification, a source format by policy 2. C: the order of the rule changes for every command whose branch reads a row a stored field names; published answers change.
7. **Considered.** The three options of MR-D1.

## Decisions

No default: every option but A changes the order of the one precedence rule, which is the owner's (as RS-D1 was, `decision-blocker:related-state-refusal-and-the-held-state-step`). Nothing is built before the pick.

- **MR-D1, where a missing related row answers.**
  - A: keep the order; the help of `ESS-COMMAND-004` and the `when_related` reference page say that a missing row answers after the held state, and the author who needs the held state to wait moves the check to the implementation (`external:`), unwitnessed. Costs the reporter's order; fails closed (nothing changes).
  - B (recommended): a marker on a `when_related: {via: <stored field>, exists: false}` branch places it after the addressed record's existence and before the held state, as `before_row: true` does for an external refusal. Costs the marker and its pins; narrow, no existing command changes.
  - C: every `exists: false` over a row a stored field names answers before the held state. Costs a changed answer for every command that has both, in a new format.
- **MR-D2, the format (for B and C).** A (recommended): the next source format opens with it (policy 2), or the newest open format if it is still unreleased when this lands. B: no format; costs a document using it reading as refused below the release that added it, with no format to say so.
- Recommended: B, A. The spelling of the marker is not decided here.

## Scope

- cited: `crates/specify/ess-domain/src/command/related_guard.rs` and `command.rs` (the step-pair refusal `ESS-COMMAND-004` and its help; the exhaustiveness refusal `ESS-COMMAND-005`)
- inferred: `crates/specify/ess-compiler/src/ir/precedence.rs`, `crates/verify/ess-conformance/src/synthesize/related_guard.rs`, `crates/verify/ess-conformance/src/interpret/execute.rs`
- cited: `docs/design/cross-record-and-stored-field-guards.md` (§ "The precedence order"), `website/docs/reference/predicates.md`
- tests: `crates/specify/ess-domain/tests/held_state_order.rs`

## Source

A downstream, public, hardening report of 2026-11-29 on ess 0.99.17 and `main` (`71903756b0`): the two refusals above on a command with a held-state refusal and a missing-row refusal.

## Request of 2026-11-30

A downstream specification (2026-11-30) asks for the same order with a refusal that reads a
present related row as well as a missing one, declared ahead of the accepting branches that
`when_subject:` selects by stored fields of the addressed row. Because the order is refused, the
check stays an external read in that specification.

Reproduced on ess 0.99.22 (2026-11-30) with a neutral model at `ess/38`: `demo.work.Account`
(lifecycle `Active -> Suspended`), `demo.work.Item {item_id, owner: AccountId, size: Integer,
path: String}`, and `RouteItem` on `Item`:

```yaml
outcomes:
  - name: owner-missing
    when_related: {via: owner, exists: false}
    error: demo.work.OwnerMissing
  - name: owner-suspended
    when_related: {via: owner, predicate: state == Suspended}
    error: demo.work.OwnerSuspended
  - name: routed-large
    when_subject: {predicate: size > 10}
    updates: demo.work.Item
    instance: item_id
    sets: {path: "\"large\""}
  - name: routed-small
    updates: demo.work.Item
    instance: item_id
    sets: {path: "\"small\""}
```

```console
$ ess specify validate --path model.yaml
  - error[ESS-COMMAND-004]: `routed-large` answers at step 3 of the precedence order and `owner-missing`, declared above it, at step 4; where both hold, the declaration order and the precedence order disagree
  help: declare `routed-large` before `owner-missing`: step 3 answers first in either order
```

With `owner-suspended` declared first the same refusal names it. With `routed-large` declared first,
as the help says, the model validates, and a large item whose owner is suspended or missing is
routed: neither refusal ever answers it. Dropping the `when_subject:` guard, the idiom RS-D1 A
names, removes the selection itself, because no other branch kind selects by a stored field of the
addressed row; RS-D1's own option text foresaw it ("does not serve a command with several
held-state ordinary branches"). The only order-preserving form today is an `external:` refusal
marked `before_row: true`, which answers at step 1 and which the suite does not witness.

Covered by this story, not by a new one: the marker of MR-D1 B is the feature, if it also reaches
the refusal that reads a present row (MR-D3 below).

- **MR-D3 (open, the owner's, decided with MR-D1). What the marker reaches.**
  - A (recommended): every `when_related:` refusal over a row a stored field names, `exists: false`
    and a present row's predicate refusal alike, with one marker and one step. The marked refusals
    answer after the addressed record's existence and before the held state, in declaration order
    among themselves; a marked predicate refusal answers only where the row exists. This reopens
    RS-D1 for that shape only: a command that does not use the marker keeps its answers and its IR
    bytes. Costs one step-pair rule and a second witness kind in synthesis beside B's.
  - B: `exists: false` only. The refusal that reads a present row stays at step 4 under RS-D1 A,
    and this request stays an external read.
  - Recommended A: one marker states "this related-row fact answers before the held state" for
    both facts a related row offers; B would need a second marker for the same order later.

Acceptance, added for MR-D3 A: the reproduction with both refusals marked and declared above
`routed-large` validates at the new format and is refused below it naming that format; the
interpreter answers `owner-missing` for a large item with no owner row, `owner-suspended` for a
large item whose owner is suspended and `routed-large` for one whose owner is active; synthesis
writes each of those three scenarios; every new test runs in 60 s or less.

## Schedule

After 0.99.25 (operator, 2026-11-30), and after the owner's pick of MR-D1 and MR-D3. Among the
requests of the downstream specification of 2026-11-30, ranked: 1–3 its three earlier drafts
(`story:a-bearer-or-api-key-scheme-may-bind-its-credential-by-reference-to-one-actor-and-the-generated-server-authenticates-with-it`,
`story:a-stale-specification-pin-of-a-binding-is-refused-with-the-digest-to-restate-and-says-whether-the-binding-is-otherwise-valid`,
`story:a-generated-server-with-unmet-obligations-names-the-routes-that-would-serve-and-may-start-answering-each-unmet-route-unfinished`);
4 this story; 5 `story:a-command-guard-compares-a-value-with-the-digest-of-several-named-inputs-hex-sha256-tuple-and-the-interpreted`;
6 `story:conform-author-and-run-say-what-they-need-before-reading-nothing`. Rank 4 and 5 move a
check the suite cannot see today into it; rank 6's need is met today by one flag value.

## Owed lines

2026-11-30: the id is owed to the requester. Not sent from the store.
