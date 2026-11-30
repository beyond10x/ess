---
format: aep.planning-md/3
id: story:a-view-field-over-an-optional-read-may-be-declared-required-where-the-view-s-filter-shows-only-rows-that-hold-it
kind: story
status: draft
title: A view field over an Optional read may be declared required where the view's filter shows only rows that hold it
summary: A view whose filter shows a row only when a read field is set still types the field Optional, stored or through a reference (ESS-VIEW-002), so the command fed from it takes Optional and refuses a missing value itself (downstream report, 2026-11-29)
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:a-view-filter-follows-a-reference
- informed_by: story:a-comparison-over-an-optional-field-a-row-holds-absent-is-decided-or-named-by-validate-and-not-left-unknown-for-the-interpreter-to-refuse
- informed_by: story:a-component-declares-level-and-time-steps-that-validate-checks-and-the-interpreter-runs
revision: 1
---
## Need

A downstream (a library of specification blocks, 2026-11-29, ess 0.99.18, format `ess/38`) has a view that reads a field of the row a reference names, and a filter that shows a row only when that field is set. The view's field is still `Optional`, and every command fed from it takes the value as `Optional` and has to refuse a missing one itself, although the view can never answer a row without it.

Minimal reproduction, run on the released 0.99.18 binary on a neutral model (a `Ticket` with a `desk_id` reference to a `Desk` that has a `label`):

```yaml
views:
  - name: relstate.desk.LabelledTickets
    source: relstate.desk.Ticket
    consistency: read_your_writes
    fields:
      - {name: ticket_id, type: relstate.desk.TicketId}
      - name: desk_label
        type: String
        field: {related: {via: desk_id, field: label}}
    filter: desk_id.label != ""
```

`ess specify validate` refuses it: `type_mismatch` (`ESS-VIEW-002`), "`desk_label` reads `relstate.desk.Desk.label` through `desk_id`, which is absent where the reference is or names no row; `desk_label` is `String`, which cannot be left absent (hint: declare `desk_label` as `Optional<String>`)". The comparison in `filter:` is unknown where the field is absent, and `website/docs/guides/specify/views.md` ("A view reads the row a reference names") says "a row whose filter is unknown is not shown", so the answered rows all hold the value. The same document with `Optional<String>` validates.

The same shape without a reference: a view that projects a stored `Optional<String>` field under `String` is refused `type_mismatch` too (`queue.job.PendingJobs` projects `note` as String, but the entity declares it as Optional<String>), also when the view's filter is `all: [state == Waiting, defined(note)]`. So the gap is the one rule: a view's field type never learns what its own filter proves.

The reporter's spelling is none; the workaround it uses is the input of the fed command taken as `Optional` and a refusal branch for the missing value in the command.

## Outcome

Open under VN-D1. A view field over an `Optional` read (a stored `Optional<T>` field, or a field read through a reference) may be declared `T` where the view's filter holds only for rows that carry the value; `validate` decides that from the filter, the compiled view and every target publish the field as required, and a command fed from it takes a required input.

## Acceptance

Provisional until VN-D1; for A (the filter narrows):

1. Red first, in `crates/specify/ess-domain/tests/` (the file that holds the `ESS-VIEW-002` cases): at the newest open format the view above validates with `desk_label: String`, and so does a stored `Optional<String>` field projected as `String` under `all: [state == Waiting, defined(note)]`. Each of these stays refused `type_mismatch`: the same field with a filter that does not require it (`filter: state == Open`), a filter that holds it only under `any:` or `not:`, and a filter that tests another field. Below the format the view is refused as before, its hint naming the format.
2. The rule is the one `a-not-defined-branch-narrows-an-optional-in-later-branches` uses for `defined`, and the one the comparison story decides for an absent operand (`story:a-comparison-over-an-optional-field-a-row-holds-absent-is-decided-or-named-by-validate-and-not-left-unknown-for-the-interpreter-to-refuse`); a conjunct counts only where it is `defined(x)` or a comparison of `x` that is false when `x` is absent. The refusal names the conjunct that is missing.
3. A level step (`story:a-component-declares-level-and-time-steps-that-validate-checks-and-the-interpreter-runs`) over such a view fills a required command input from the field (the type rule of its D2), so a command no longer needs an `Optional` input and a refusal branch only to receive it.
4. The interpreted view returns the field present on every row, and a row the field is absent for is not shown; synthesis witnesses a row with the value (shown, field present) and one without (not shown). Generated Rust, Go and TypeScript publish the field as required and omit the row where the field is absent; the OpenAPI response lists the member as required; `ess verify diff` reports a field turned required as it reports other presence changes.
5. A model that declares the field `Optional` keeps validating, and its IR bytes do not change.
6. Every new test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A view whose own filter makes a read value present should say so in the field's type, so a consumer of the view (a command, a step, a generated client) is not made to handle an absence the view cannot produce. Neutral shape above. The requester's proposed change, the field typed required, is theirs and is one of the options below.
2. **Class.** Gap, with a stated cost today: a documented rule ("a required field: `type_mismatch`", `website/docs/guides/specify/views.md`) is enforced as written, so this is not a defect; the fact "the filter proves presence" cannot be stated.
3. **Already expressible?** Only by the idiom the reporter uses: the field `Optional`, the consumer taking `Optional` and refusing the missing value in its own branch. That branch is unreachable through the view, so the suite cannot witness it, and the refusal the author writes is a figure no check reads (`docs/design/generic-language-features.md` § Policy, policy 1).
4. **Fit.** Grid R, what can be read where (`docs/design/language-grids.md`): a view field is a read position, and its type today is the source's type with `Optional` forced where the read can be absent. The request asks the type to follow the filter, in both read kinds the view has (a stored `Optional<T>`, a field through a reference), not for the reference read alone: the stored-field case is refused with the same code and message shape (reproduced above), so a fix for the reference read alone would leave its sibling. Siblings: an aggregate view reads through a reference only in the story `story:an-aggregate-view-reads-through-a-reference`, which keeps its own refusal; a view `order_by:` key and `paging:` stay as they are. Targets: validation, resolved IR, interpreter, synthesis, Rust, Go, TypeScript, OpenAPI, the UI generators, `ess verify diff`, docs.
5. **Second adopter.** A queue whose `Pending` view lists jobs whose `owner` is set (`Optional<OwnerId>` stored), and a worker command that takes the owner as required; a catalogue view of products whose category (read through a reference) has a name, feeding a command that takes the name.
6. **Cost.** A: one more rule in view-field typing, no key, no keyword; a format step by policy 2 only because documents the rule newly accepts must be refused below it; a case in each target's field nullability. B: a key on the field. C: nothing.
7. **Considered.** (a) A: the filter narrows, decided by `validate` from the conjuncts of a top-level `all:`; (b) a declared key on the view field (`presence: required` or `required: true`) that validate checks against the filter, which costs a second place that names the fact and a check that the declaration and the filter agree, and the field spelling `presence:` already means null-or-omitted on stored fields (`story:a-view-field-carries-its-source-presence`); (c) change nothing and document the idiom, which fails closed and leaves the consumer's unreachable refusal.

## Decisions

- **VN-D1, how a field learns it is present.**
  - A (recommended): the filter narrows. A field over an `Optional` read may be declared required where a top-level conjunct of the view's filter is `defined(x)` or a comparison of `x` that is false when `x` is absent; `validate` refuses it otherwise, naming the missing conjunct. One rule for the stored read and the reference read.
  - B: a declared key on the field, checked against the filter. A second place for one fact.
  - C: change nothing; the idiom stays. Costs the unreachable refusal.
- **VN-D2, the format.** A (recommended): the newest open format when this lands (`ess/38` is open), policy 2. B: no format: a document using it reads as refused below the release that added it, with no format to say why.
- **VN-D3, what else narrows.** A (recommended): the view's own filter only. B: also the source entity's invariants (an invariant that requires the field `defined` in a state the filter selects), which costs a prover over invariants and lifecycles; kept for a later story if a second adopter needs it.
- Recommended: A, A, A. Not architecture; taken on default if unanswered.

## Scope

- inferred: `crates/specify/ess-domain/src/view.rs` (view-field typing and `ESS-VIEW-002`)
- inferred: `crates/specify/ess-domain/src/predicate/` (the conjunct test)
- inferred: `crates/specify/ess-compiler/src/ir.rs`
- inferred: `crates/verify/ess-conformance/src/interpret/`, `crates/verify/ess-conformance/src/synthesize/`
- inferred: `crates/generate/ess-synth/src/` (Rust, Go and TypeScript field presence), `crates/generate/ess-openapi/src/`
- inferred: `crates/verify/ess-diff/src/delta.rs`
- cited: `website/docs/guides/specify/views.md`, `docs/design/language-grids.md`

## Source

A downstream, public, specification-block report of 2026-11-29 on ess 0.99.18 (`ess/38`): a view over a field of a referenced row, filtered on that field being set, whose field must be `Optional`, with a step command that takes the input as `Optional` and refuses a missing value itself.
