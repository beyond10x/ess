---
format: aep.planning-md/3
id: story:a-comparison-over-an-optional-field-a-row-holds-absent-is-decided-or-named-by-validate-and-not-left-unknown-for-the-interpreter-to-refuse
kind: story
status: draft
title: A comparison over an Optional field a row holds absent is decided or named by validate, and not left Unknown for the interpreter to refuse
summary: A comparison over an absent Optional is Unknown in a row-set selector, a related predicate, a subject predicate and an affects filter while defined() reads False; validate accepts it and the interpreter answers Unsupported
tags:
- downstream-report
- gap
- issues-2026-11-26
relations:
- serves: vision:O2
- informed_by: story:an-absent-optional-under-false-and-unknown-is-arranged
revision: 12
---
## Need

A comparison over an `Optional` field that a row holds absent (written `{cleared: true}`) is Unknown in a row-set selector, a related predicate, a subject predicate and an `affects:` filter, while `defined()` on the same field reads False. `ess specify validate` accepts the guard, and the interpreter answers `Unsupported` for every input that meets such a row.

Reduction (downstream gap 25, read from source, not run): an entity with an `Optional` link field `parent`; a command whose row-set selector reads `where: {all: [parent == input.parent, name == input.name, state == Open]}`; one stored row holds `parent` absent. `validate` exits 0. Any input of that command that reaches the row-set read makes the row's membership Unknown, and the interpreter answers `Unsupported` for it.

Wanted (the reporter's): the comparison reads False against an observed absence, or `validate` names the guard.

## What main does today (origin/main 14248d409e)

- A comparison with an operand that resolves to no value is Unknown: `crates/specify/ess-primitives/src/predicate.rs:2231-2245` (`evaluate_compare`, `left.resolve(facts)` returning `None` gives `Truth::Unknown`).
- That is the documented rule, with its idiom: "`evaluate_compare` answers `Unknown` when an operand does not resolve ... an unknown fact selects no branch and never the default ... An author who wants `None` to select something writes `not defined(field)`. No new refusal" (`docs/design/cross-record-and-stored-field-guards.md:185-188`). Also `docs/design/expression-family-source22.md:525` (absent, unobserved or `null` text: comparisons are Unknown) and `docs/design/review-expression-typechecking.md:98` ("Optional scalar absent keeps Defined False and comparison Unknown").
- Known absence is a separate notion where the history checker holds it: `docs/design/generated-history-values.md:79` (`Cleared`: known absence) and `:41` (`observed_presence`, so `defined` is Unknown only where presence is unobserved). `docs/design/explorer-optional-unknown.md:19-21` keeps known absence known through payload comparison and view comparison. Neither makes a comparison with a known-absent operand False.
- A row the selector leaves Unknown stays a possible member, "never dropped", and a read it leaves undecided decides nothing: `crates/verify/ess-conformance/src/interpret/execute/row_set.rs:5-8`; `Selected::Unknown` becomes `Undetermined::Undecidable` at `:252`, and an ordered head with an unknown member is undecidable at `:286-293`. `docs/design/filtered-related-reads.md:52-55` ("Unknown rows are retained as possible members, never dropped"). A view filter with an Unknown answer is `unsupported` at `crates/verify/ess-conformance/src/interpret/views.rs:214,223`.
- `validate` has no check that a comparison over an `Optional` field in those four positions meets a presence test: the finite prover "declines `Optional` paths" (`cross-record-and-stored-field-guards.md:187-188`).
- `--strict-requires` does not touch guards: it refuses a newer release than the one a specification pins (`crates/edge/ess-cli/src/requires.rs:1-22,120`). It was named in the report only as the flag the check ran under.
- Store search (`Unknown`, `absent`, `cleared`, `defined(`, `strict-requires`): `story:an-absent-optional-under-false-and-unknown-is-arranged` and `story:a-plain-comparison-beside-an-input-presence-test-is-witnessed` (synthesis arranges an absent Optional for the False and Unknown cases), `story:an-absent-payload-read-is-claimed-absent-in-either-spelling-not-as-null`, `story:a-branch-may-clear-the-field-it-owns` and `story:a-view-member-an-outcome-clears-is-claimed-by-the-suite-and-published-by-the-interpreted-target-in-the-member`. None changes what a comparison with an absent operand answers or asks `validate` to name it.

## Decisions

Open, lettered. Recommended: B.

- A: a comparison with an observed absence reads False. Cost: a change of meaning, so a new source format (the next open one) and no change below it; `!=` and `not (f == x)` over an absent field become True where they are Unknown today, which contradicts the page above; every target reads it (Rust, Go, TypeScript, the interpreter, synthesis, `ess verify diff`); an unobserved absence stays Unknown, so the interpreter must tell the two apart (the `observed_presence` seam of `generated-history-values.md`). Fails open: a row holding an absence is silently not selected.
- B: `validate` names such a guard. A comparison over an `Optional` field in a row-set selector, a related predicate, a subject predicate or an `affects:` filter, with no presence test of the same path in the same conjunction, is refused (a warning below the format that admits the refusal), and the refusal's hint names the idiom `defined(f) and f == x` (the conjunction is False where `f` is absent and the comparison Unknown, by the Kleene rule the evaluator already applies: to be shown by a test). Cost: refuses documents that validate today, so it is format-gated; it over-refuses where every writer sets the field, unless the finite prover is used to waive it. Fails closed.
- C: both. A decides the semantics, B names the guard below the format that carries A.

- D160 = B (the operator session, 2026-11-26): `validate` names a guard whose comparison over an `Optional` field can meet an absent value without a `defined()` guard, and prints the `defined(f) and f == x` form; the three-valued meaning is unchanged. A refusal from `ess/38`, a warning below it; on the formats of `main` a warning. Built on pull request 842 (open).

## Acceptance

- The reduction above: on main `validate` exits 0 and the interpreted suite answers `Unsupported`; the red test pins both.
- Under A: the same model runs, the row with the absent field is not selected, and `validate` exits 0; `!=` over an absent field and an unobserved absence keep their documented answers in the cases the format does not change.
- Under B: `validate` exits non-zero on the reduction naming the field, the position and the idiom; the guard with `defined(parent) and` in front validates and the interpreted suite decides it; a field no writer leaves absent validates unchanged.
- Under every option: below the new format the answers and the IR bytes of existing documents do not move; `docs/design/cross-record-and-stored-field-guards.md` and `website/docs/reference/predicates.md` state the rule.

## Fit review

1. Need: a row holding a known absence must neither stall the interpreter nor be a hidden trap in a selector; proposed by the reporter, as the first wanted form, a comparison reading False.
2. Class: gap in what `validate` says (a guard the interpreter can never decide is accepted); the Unknown answer itself is documented behaviour, not a defect.
3. Already expressible: yes for the guard (`defined(f) and f == x`, the page's own idiom); not for the author learning it, because nothing names it.
4. Fit: grid R (what can be read where) puts the same Optional read in four positions, so one rule serves all four, not one (`docs/design/language-grids.md`).
5. A second adopter: a line item with an `Optional` category, selected by a command matching `category == input.category`.
6. Cost: B adds no key and no code if an existing code is reused, and is format-gated; A adds a meaning and every target pays.
7. Considered: change nothing (rejected: an accepted guard that cannot run); A; B; C.

## Scope

- `crates/specify/ess-primitives/src/predicate.rs`, `crates/specify/ess-domain/src/command/row_set.rs`, `related_guard.rs`, `subject_fact.rs` (checks of the four positions).
- `docs/design/cross-record-and-stored-field-guards.md`, `website/docs/reference/predicates.md`.

## Status

Pull request 842 (https://github.com/beyond10x/ess/pull/842) is open and not delivered (2026-11-27): red test `f016bb9345` and fix `90b61d2a6a`; a refusal from `ess/38`, a warning below. Not in any release.

## A view filter, where the targets disagree (2026-11-28)

A further site of the same Unknown, where the targets disagree (checked read-only on `main` at `3dc2eabde1`, 2026-11-28, after a downstream asked whether "unknown is never silently false" holds for view filters):

- The interpreter answers a view whose `filter:` is Unknown on a row as unsupported: `crates/verify/ess-conformance/src/interpret/views.rs:214` and `:223` (`Truth::Unknown => return Err(unsupported())`). Two cases hide the row instead: an absent text operand (`:210`) and a path through a reference that names no row (`:211-213`, from `ess/28`).
- The generated Rust query keeps a row only where the filter is `Some(true)`, so Unknown hides it: `crates/generate/ess-synth/src/rust/behaviour/query.rs:110-112` ("false or unknown hides it", `retain(|held| … == Some(true))`). The Go query does the same (`crates/generate/ess-synth/src/go/behaviour/query.rs:5`, `:146`). This has been so since 0.46.0 ("a false or unknown filter drops it").
- `docs/design/conditional-aggregate-measures.md` (Need: "fails on Unknown"; and "Unknown is never silently false") states the interpreter's rule for a view's filter and its measure conditions.

So over a row whose filter compares an absent `Optional` field, the interpreter refuses the read and a generated server answers the rows without it. The view filter is one more site for this story's decision: decided or named by `validate`, as for the other sites, and where a generated query still meets Unknown it answers as the interpreter does (undetermined), not by hiding the row. The acceptance gains one case: a view filter over an absent `Optional` field, the same verdict from the interpreter and the Rust and Go queries.

## Delivery

0.99.18 is in release (2026-11-29): prepared as pull request 857 (`release/0.99.18`, preparation commit `660e0a0661`, gate 6/6 on 2026-11-29 04:26 CET); the tag does not exist yet and the release is not published when this was written (2026-11-29 06:30 CET). Its CHANGELOG: `ess specify validate` names a comparison over an `Optional` stored field that a row may hold absent, in a row-set selector, a related predicate, a `when_subject:` predicate or an `affects:` filter, with no `defined(<field>)` beside it; from `ess/38` it is refused as `missing_declaration`, below it a warning, and the answers and IR bytes do not move.

0.99.18 is released (2026-11-29 08:23 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.18 with four archives and `SHA256SUMS`, authored by the organization bot. Pull request 857 was merged as `ed2a5f51c4` and the tag was pushed on that commit. The line above that says the release is in preparation states what was true before this one.

## A view filter, the requesting runtime's own case (2026-11-29)

Requester input (a runtime that follows ESS's validation and interpreter, 2026-11-29): a view filter `<field> == param.<field>`, where `<field>` is an `Optional` field and a row holds no value, is refused by the interpreter, and the model's author asks for "absent never matches". This is the view-filter site of the story above, read through a requester's own case and run on the 0.99.22 release binary (no build) on a neutral model: an entity with an `Optional<String>` field, three views over it with a `String` parameter, and one authored scenario that creates one row with the value and one without and reads each view with the value.

| View filter | `validate` | Interpreted run, row with the field absent |
|---|---|---|
| `tag == param.tag` | exit 0, valid, no warning | `unsupported`: `ESS-CF-TARGET: cannot expose interpreted view: the model does not determine a complete typed view observation` (7 passed, 1 unsupported) |
| `all: [defined(tag), tag == param.tag]` | exit 0, valid | passed: the absent row is not a member, the row with the value is the one row read |
| `all: [tag == param.tag, defined(tag)]` | exit 0, valid | passed: the same, so the order inside `all:` does not matter (a false term decides the conjunction; Unknown does not) |

What this adds to the story, not decided here:

- The form that says "absent never matches" exists today and is the page's own idiom (`defined(f)` beside the comparison, `docs/design/cross-record-and-stored-field-guards.md:185-188`). Nothing names it to the author of a view filter: `validate` exits 0 on the plain form with no warning, and the answer the author meets is `unsupported` from the interpreter, where a generated Rust or Go query hides the row (`crates/generate/ess-synth/src/rust/behaviour/query.rs:110-112`, the Go query beside it, per the section above).
- D160 = B (a refusal from `ess/38`, a warning below it) covers a row-set selector, a related predicate, a `when_subject:` predicate and an `affects:` filter. It does not name a view filter, so on 0.99.22 the plain view filter above gets no warning. The view filter is the fifth site of the same decision and needs the same naming: decided or named by `validate`, with the `defined(f) and f == x` form in its hint.
- The requester's wanted outcome is satisfied by the idiom alone, so under D160 = B nothing about the meaning of an absent comparison changes for them; their choice is between writing the idiom and waiting for A.

The requester's own wording of the need is the first line of this section; their proposal is not a syntax (no key is asked for).

## Owed lines

The id of this story and of its section of 2026-11-29 (a view filter over an absent Optional, the requesting runtime's own case) is owed to the requesting runtime, with the two answers: the plain filter is refused by the interpreter and hides the row in generated Rust and Go, and `all: [defined(f), f == param.f]` gives "absent never matches". Not sent from the store.

Owed to the requesting runtime of a uniqueness guard over an omitted `Optional` input (2026-11-29): the id is owed to the requester, this story (draft; D160 = B released in 0.99.18 for the stored operand; the input operand in its section "An Optional input operand in a uniqueness guard (2026-11-29)", open under AI-D1, not scheduled), with the answer: on 0.99.22 the interpreter answers `unsupported`, "the guard of `<Command>/taken` is Unknown over this input", which is the correct three-valued answer; the form that decides today is `when: defined(input.<f>)` on the refusal beside `where: {all: [defined(<f>), <f> == input.<f>]}`. Not sent from the store.

## An Optional input operand in a uniqueness guard (2026-11-29)

Requester input (a runtime that follows ESS's validation and interpreter, 2026-11-29): a uniqueness guard reading an omitted `Optional` input answers 501 "undecidable" until the author adds `defined(input.<f>)`. Assessed with `.agents/skills/assessing-external-requests/SKILL.md`. Run on the 0.99.22 release binary (no build) on a neutral model: an entity with `name: String` and `handle: Optional<String>`; a creating command with `handle: Optional<String>` copied into the row; a refusal `taken` before the creating branch; and one authored scenario that opens a row with `handle: alpha`, then opens a second with `handle` left out and expects the creating branch.

| `taken` guard | `validate` | synthesized | authored run (input left out, a row holds a handle) |
|---|---|---|---|
| `when_related: {entity: E, where: handle == input.handle, exists: true}` at `ess/38` | refused, `ESS-COMMAND-005` (D160): "compares `handle`, an Optional field of `E` a row may hold absent, … with no `defined(handle)` beside it", help "`defined(handle) and handle == input.handle`" | — | — |
| the same at `ess/37` | exit 0, the same text as a warning | 2 scenarios | `unsupported` |
| `where: {all: [defined(handle), handle == input.handle]}` (the D160 hint), `ess/38` and `ess/37` | exit 0, no warning | 2 scenarios, 0 refusals | `unsupported` |
| `where: {all: [defined(handle), defined(input.handle), handle == input.handle]}` | exit 0 | 1 scenario, 1 refusal (below) | passed |
| `when: defined(input.handle)` beside `when_related` with the D160 hint form | exit 0 | 2 scenarios, 0 refusals | passed (3 of 3) |
| `defined(input.handle)` without `defined(handle)` (in `where:` or in `when:`) at `ess/38` | refused, the D160 text | — | — |

The interpreter's answer, quoted (the `ess/38` hint form): `unsupported <domain>/authored/…: ESS-CF-TARGET: cannot expose invoking `<Command>`: the guard of `<Command>/taken` is Unknown over this input: RelatedSet { selection: ResolvedRowSelection { entity: EntityHandle(QualifiedName(<Entity>)), filter: All([Defined(FactPath(handle)), Compare { left: Fact(FactPath(handle)), op: Eq, right: Fact(FactPath(input.handle)), kind: Value }]), reads: [] }, test: Exists(true), input: None }`. The text is `Undetermined::Undecidable` (`crates/verify/ess-conformance/src/interpret/execute.rs:350`, "the guard of `{outcome}` is Unknown over this input: {guard}"), which prints the IR's debug form.

The refusal of the in-selector form, quoted: `refusal[ESS-SYNTH-001]: outcome <Command>/opened has no scenario …/outcome/opened`, "no witness: `<Command>/opened: `taken` is not decidedly passed over: its row set is True` is `row set`, which has no arrangement of rows the declared commands produce on which the rows its selector selects take this branch". `validate` accepts that form and synthesis then refuses the creating branch; it is the class of `story:a-plain-comparison-beside-an-input-presence-test-is-witnessed` (an input presence test inside a row guard), recorded there.

Findings:

1. **The answer is correct.** An absent input compared with a stored value is Unknown, by the documented rule (`docs/design/cross-record-and-stored-field-guards.md:185-188`; `evaluate_compare`, `crates/specify/ess-primitives/src/predicate.rs:2231-2245`). `defined(handle)` is True on the row holding `alpha`, so the conjunction is Unknown, the row is a possible member, and `exists: true` is undecided (`crates/verify/ess-conformance/src/interpret/execute/row_set.rs:252`). A runtime that answers 501 here mirrors the interpreter. Reading it False would be D160's rejected option A.
2. **The uniqueness guard is one of the four sites.** `when_related: {entity, where, exists}` is a row-set selector, the first site of D160 = B (`crates/specify/ess-domain/src/command/absent_comparison.rs:5-11`). What D160 does not cover is the other operand: the check walks only the entity's stored fields (`absent_comparison.rs:151-166`, the `optional` closure reads `entity.fields`), so an `Optional` input operand is never named, and its own hint, `defined(handle) and handle == input.handle`, is still Unknown when `input.handle` is absent. `validate` exits 0 on a guard the interpreter cannot decide for an input the command admits, which is this story's need on the input side.
3. **Synthesis does not show it.** No synthesized scenario sends the input left out while a row holds a value (2 scenarios on the hint form, both pass), so a suite stays green while the interpreter refuses the authored run.
4. **The refusal text names no form.** It prints the guard's debug form and not the comparison, the operand that is absent, or `defined(input.handle)`.

What this adds to the story, under D160 = B (the same decision, a further operand; not a new meaning):

- `validate` names, in the same four positions and a view filter, a comparison one of whose operands is an `Optional` input (`input.<f>` of type `Optional<T>`, or a path whose route may be absent) with no `defined(input.<f>)` in a conjunction around it, in the branch's own `when:`, or `not defined(input.<f>)` in a disjunction around it; a warning below the format that refuses it, a refusal from it, as D160 is gated. Where both operands may be absent the hint names both tests; where the input is the only one, it names `when: defined(input.<f>)`, the form that synthesizes today.
- The interpreter's undecidable answer names the comparison, the absent operand and the `defined()` form instead of the debug form of the guard.
- Synthesis writes, for such a guard, the run with the input left out against a row holding a value, and requires the branch the guard then decides.

**AI-D1, the format of the input-side refusal** (open; default A).
- A (recommended): a warning at every format now, a refusal from the newest open format when it lands (policy 2), as D160 was gated; the answers and IR bytes do not move. Fails closed from that format.
- B: a refusal at `ess/38` at once. Refuses `ess/38` documents that validate on 0.99.18 to 0.99.22; a released format would change what it admits.
- C: the message and the synthesized run only, no `validate` finding. Leaves a guard `validate` accepts and the interpreter cannot decide.

Acceptance rows added: on the neutral model above, the hint form at the refusing format is refused naming `input.handle` and `when: defined(input.handle)`, below it warned; `when: defined(input.handle)` beside the hint form validates, synthesizes a run with the input left out against a held row, and the interpreter passes it; the interpreter's undecidable text on the plain form names `handle == input.handle` and `defined(input.handle)`; every new test runs in 60 s or less.

## Decisions taken (2026-11-29)

**AI-D1 = A**, taken on 2026-11-29 (23:43 CET) under the operator's word, by the standard the owner set that day: "whats the cleaner change, not the faster one - i need clean stuff, and correct stuff". A comparison with an `Optional` input operand and no `defined(input.<f>)` around it is warned at every format now, and refused from the newest open format when it lands (policy 2), as D160 was gated. The answers and the IR bytes do not move. No release is scheduled for it.
