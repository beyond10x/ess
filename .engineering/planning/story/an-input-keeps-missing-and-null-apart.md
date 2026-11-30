---
format: aep.planning-md/3
id: story:an-input-keeps-missing-and-null-apart
kind: story
status: active
title: A command input keeps a missing member and an explicit null apart
summary: 'Three-state input: missing, null and a value, readable by guards and sets:'
tags:
- zero-open-issues
refs:
- provider: github
  reference: beyond10x/ess#678
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-domain-language
- decomposes: epic:zero-open-issues-2026-11
- depends_on: story:ess-37-and-conformance-64-65-are-open-for-the-epics-constructs
- depends_on: story:the-specification-format-ess-38-is-open-as-the-newest-reads-and-compiles-every-specification-exactly-as-ess
scope:
- confidence: inferred
  path: crates/generate/ess-entity-runtime/src/lib.rs
- confidence: cited
  path: crates/generate/ess-entity-runtime/src/subset.rs
- confidence: inferred
  path: crates/generate/ess-entity-runtime/tests/lowerable_subset.rs
- confidence: cited
  path: crates/generate/ess-synth/src/failure.rs
- confidence: inferred
  path: crates/specify/ess-compiler/src/ir.rs
- confidence: cited
  path: crates/specify/ess-domain/src/command.rs
- confidence: cited
  path: crates/specify/ess-domain/src/command/value_expression.rs
- confidence: cited
  path: crates/specify/ess-domain/src/expression.rs
- confidence: cited
  path: crates/specify/ess-domain/src/primitive_admission.rs
- confidence: inferred
  path: crates/specify/ess-domain/tests/keep_on_missing.rs
- confidence: cited
  path: crates/specify/ess-primitives/src/predicate.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/admission.rs
- confidence: cited
  path: docs/design/language-grids.md
- confidence: cited
  path: docs/design/omitted-or-null-presence.md
- confidence: inferred
  path: website/docs/reference/entity-runtime-lowering.md
revision: 25
transitions:
- {from: "draft", to: "proposed", at: "2026-11-10T00:39:53Z", actor: "human:timo", revision: 14, decided_on: {"recorded":{"review_outcome":2,"verification":1}}}
- {from: "proposed", to: "active", at: "2026-11-10T00:39:54Z", actor: "human:timo", revision: 15, decided_on: {"recorded":{"review_outcome":2,"verification":1}}}
---
## Need

A PATCH-style write body has a member that is not required and may be `null`, and the three
spellings mean three things against a stored row whose `summary` is "old": `{}` keeps "old",
`{"summary": null}` clears it, `{"summary": "new"}` sets it. The wire half shipped in `ess/31`
(0.69.0): `presence: omitted_or_null` admits both a missing member and `null`, projected not
required and `anyOf [T, null]`. The model still reads both as one absent value, so no `sets:` and no
guard can tell them apart. The accepted ADR `a-missing-input-keeps-and-null-clears` (option A)
decides the rest: `sets: {summary: {input: summary, missing: unchanged}}` and a guard function
`sent(input.x)`.

Minimal reproduction on 0.92.0 (`triage/678/repro/run.txt`; a `Note` with
`summary: Optional<String>`, `EditNote` with `summary: Optional<String>, presence: omitted_or_null`):

```text
$ ess specify validate --path plain-copy            # sets: {summary: input.summary}
example v1 — 1 file(s), valid                       # projected anyOf [string, null], not required
$ ess specify validate --path missing-unchanged     # sets: {summary: {input: summary, missing: unchanged}}
  - error[ESS-COMMAND-002]: `summary` is `Optional<String>`, and a nested mapping fills a struct's fields
exit 1
$ ess specify validate --path sent-guard            # when: "sent(summary)"
  - error[ESS-SPEC-012]: cannot parse predicate "sent(summary)": ...
exit 1
$ ess specify validate --path coalesce-idiom        # {expr: "coalesce(input.summary, subject.summary)"}
example v1 — 1 file(s), valid                       # keeps on missing, but also keeps on null
```

## Acceptance

Format (D77, 2026-11-24): this story's construct lands in `ess/38`, opened by story:the-specification-format-ess-38-is-open-as-the-newest-reads-and-compiles-every-specification-exactly-as-ess; where this text names `ess/37`, `ess/39`, "the new format", "the next source format" or a format still to be decided as the format of this construct, read `ess/38`, and where it names `ess/36` as the format below it, read `ess/37` (`ess/37` shipped empty in 0.93.0); a reproduction model keeps the format it declares.

- `docs/design/omitted-or-null-presence.md` gains § "Keep on missing, clear on null", status
  accepted, stating the three-valued input, both constructs, their positions on the grids, every
  refusal, the format `ess/37`, and for each target the story that builds it and the interim
  refusal below.
- At `format: ess/37`, the reproduction with
  `sets: {summary: {input: summary, missing: unchanged}}` validates and compiles, the IR carrying
  the new source variant; `when: "sent(summary)"` beside `defined(summary)` validates on an input
  declaring `omitted_or_null`, at every input-reading predicate position where `defined()` over
  that input is admitted (`cargo test -p ess-domain --locked --test keep_on_missing`, new).
- Refused by name, each with its code and path: `missing: unchanged` on an input without
  `omitted_or_null`; on a creating branch (no stored value to keep); in an event's or an error's
  `payload:`; beside `else:`. `sent(…)` over anything but an input path whose presence is
  `omitted_or_null` (a stored field or a view field has one absent spelling, so the function would
  be constant), with a hint naming `defined(…)`.
- At `format: ess/36` both are refused as `unsupported_format_version` naming `ess/37`; a plain
  `input.summary` copy keeps its meaning (missing and `null` both clear) at every format, and a
  model without either keeps its IR bytes.
- Interim refusal, synthesis and the interpreter: on the `missing-unchanged` and `sent-guard`
  reproductions at `ess/37`, `ess verify conform synthesize --path <dir> --out suite.json` and
  `ess verify conform run --target interpreted --path <dir>` each exit 1, write no suite, and print
  one `ess_conformance::admission::model` issue at the construct's path (ending `.sets.summary`
  for `missing: unchanged`, at the branch's `when` for `sent(summary)`) naming the construct.
- Interim refusal, generated Rust, Go and web: on the same two reproductions,
  `ess generate synthesize --target <rust|go|web> --path <dir> --out out` exits 1, writes no
  workspace, and prints `<target> target cannot emit this workspace` followed by a
  `MissingRepresentation` line at the same path naming the construct.
- Interim refusal, Entity Runtime: `cargo test -p ess-entity-runtime --locked --test lowerable_subset`
  passes a case in which lowering each reproduction returns one `LoweringDiagnostic` at the
  construct's path, with a new `LoweringCode` that `subset::CONSTRUCTS` lists as
  `Lowering::Refused`, and the generated `website/docs/reference/entity-runtime-lowering.md`
  matches the catalogue.
- After `cargo xtask schema`, `schemas/generated/ess.schema.json` admits `missing: unchanged` in
  the `{input: …}` source of `sets:`, and `task projection-check` passes.

## Scope

- cited: docs/design/omitted-or-null-presence.md
- cited: docs/design/language-grids.md (grid O, `defined()` row)
- cited: crates/specify/ess-domain/src/command.rs (`PayloadSource::InputOrGenerated`, 1276-1288; input source parsing near 1708 and 2061-2215)
- cited: crates/specify/ess-domain/src/command/value_expression.rs
- cited: crates/specify/ess-domain/src/expression.rs (`defined()` handling, 3431, 3821)
- cited: crates/specify/ess-primitives/src/predicate.rs (`Predicate::Defined`, 1498)
- cited: crates/specify/ess-domain/src/primitive_admission.rs (`Presence`)
- inferred: crates/specify/ess-compiler/src/ir.rs
- inferred: crates/specify/ess-domain/tests/keep_on_missing.rs (new)
- cited: crates/verify/ess-conformance/src/admission.rs (`model`, the interim refusal both `conform synthesize` and `conform run` call)
- cited: crates/generate/ess-synth/src/failure.rs (an interim gate beside `input_absent`)
- inferred: crates/generate/ess-entity-runtime/src/lib.rs (`LoweringCode`, the lowering refusal)
- cited: crates/generate/ess-entity-runtime/src/subset.rs (`CONSTRUCTS`)
- inferred: crates/generate/ess-entity-runtime/tests/lowerable_subset.rs
- inferred: website/docs/reference/entity-runtime-lowering.md (generated from `CONSTRUCTS`)

confidence: medium

Shared surfaces moved: proposes the `ess/37` `FORMAT_HISTORY` sentence and its `CHANGELOG.md`
sentence, and regenerates `schemas/generated/ess.schema.json` and
`website/docs/reference/spec-versions.md`; no byte-pin row moves.

## Fit review

1. **Need.** An input member keeps three states (missing, `null`, a value) that a stored effect and
   a guard can each tell apart. Reproduction above. Requester's proposal (issue comment): a
   nullable presence (shipped as `omitted_or_null`) and either a plain `sets:` meaning
   missing-keeps under that presence or an explicit `unless_missing:`.
2. **Class: gap.** The model holds one absent value for both spellings (`ess specify formats`,
   `ess/31` entry: "both read as one absent value"; `crates/verify/ess-conformance/src/input.rs:1789`,
   "`null` is absent").
3. **Already expressible?** No. `coalesce(input.summary, subject.summary)` validates (run 4) and
   gets row 1, but `null` is also absent, so row 2 keeps instead of clearing; two commands or a
   `clear_summary: Boolean` input no longer describe the served body, so the suite cannot hold the
   PATCH meaning (ADR option C; policy 1, `docs/design/generic-language-features.md:588-594`).
4. **Fit.** Grid O: `sent()` is a sibling row of `defined()` (`docs/design/language-grids.md`,
   `defined()` row), opened over the whole input column of grid R for predicates, and refused for
   every other root with the reason (no other root has two absent spellings). `missing: unchanged`
   extends the existing `{input: …}` source beside `else:` (`command.rs:1276-1288`) in every
   `sets:` that writes an existing row, refused on creation and in payloads with the reason. It
   reuses `omitted_or_null` rather than adding a presence. Targets: split into
   `story:conformance-holds-missing-keeps-and-null-clears`,
   `story:generated-code-decodes-a-missing-member-apart-from-null` and
   `story:ess-verify-diff-classifies-keep-on-missing`.
5. **Second adopter.** A user-profile API where `PATCH {"nickname": null}` removes the nickname and
   omitting it leaves it; a JSON Merge Patch (RFC 7396) endpoint has exactly these semantics.
6. **Cost.** One source format, one source variant, one predicate function, about six refusals, a
   diff classification, a schema regeneration; the suite format moves only if a step cannot carry a
   missing member apart from `null` (decided on the design page). No migration: a plain copy keeps
   its meaning.
7. **Alternatives** (ADR options): A, explicit `missing: unchanged` and `sent()` (chosen); B,
   implicit under the presence, the requester's first form: one spelling would mean two things
   depending on a declaration elsewhere; C, keep it out: the body is no longer described. The
   requester's `unless_missing:` is the same idea as A under the name the ADR fixed.

## Decisions

**accept, redesigned.** Option A of the accepted ADR `a-missing-input-keeps-and-null-clears`
(operator, 2026-10-23). The wire half the earlier body covered shipped in `ess/31` (0.69.0, part of
beyond10x/ess#678), so this story now holds the keep-versus-clear half only. Refined here: `sent()` is
opened over the whole input column and refused elsewhere by reason, and `missing: unchanged` over
every `sets:` writing an existing row. The work is split by target.

- Format: `ess/37`, the epic's one source format (epic § Shared surfaces); the ADR's 0.70.0 target
  is past.
- The interim refusals sit at each target's existing front gate (`admission::model`,
  `ess-synth`'s `failure.rs`, Entity Runtime's `CONSTRUCTS`), so a target never reads either
  construct as a plain copy; `story:conformance-holds-missing-keeps-and-null-clears` and
  `story:generated-code-decodes-a-missing-member-apart-from-null`, which depend on this story, lift
  the conformance and Rust/Go refusals, and the Entity Runtime refusal stays.
- `ess generate types --target typescript` writes structural declarations, not behaviour, and
  already spells a not-required nullable member apart from a missing one, so it reads neither
  construct and has no interim refusal.

**PK-D1: how a keep-on-missing copy is held and taught, from the second request (2026-11-29).**

- A (recommended): this story's acceptance gains two rows. Synthesis sends, for each keep-on-missing copy (`missing: unchanged` once built, and today's `{expr: "coalesce(input.<f>, subject.<f>)"}` over an input read nowhere else), one run with the input left out against a stored row holding a value, and requires the stored value unchanged afterwards, so a target that clears on missing fails. The guide `website/docs/guides/specify/values-and-views.md` gains a short section "Keep a stored value when an input is left out" with the `coalesce` form, what it does with `null`, and the pointer to `missing: unchanged` once it ships. Costs one more synthesized scenario per such copy, written with the interpreter's and the runners' existing steps (no suite format moves), and a page section.
- B: the guide section only; the suite keeps not holding the keep until `missing: unchanged` ships. Costs nothing now and leaves a target that clears on missing green.
- C: change nothing; the requester keeps an authored scenario. Costs every adopter the same discovery.

Recommended A. The idiom is the answer for keep-on-missing today (item 2 above), and an answer the suite cannot hold is the figure moving out of the specification that question 3 of the skill warns about.

**PK-D1 decided: A, 2026-11-29, taken on the default under the operator's word of 2026-11-29.** The decision stays inside ESS's design (a synthesized scenario written with the existing steps, and a guide section; no construct and no suite format moves). Option text: A (recommended): this story's acceptance gains two rows. Synthesis sends, for each keep-on-missing copy (`missing: unchanged` once built, and today's `{expr: "coalesce(input.<f>, subject.<f>)"}` over an input read nowhere else), one run with the input left out against a stored row holding a value, and requires the stored value unchanged afterwards, so a target that clears on missing fails. The guide `website/docs/guides/specify/values-and-views.md` gains a short section "Keep a stored value when an input is left out" with the `coalesce` form, what it does with `null`, and the pointer to `missing: unchanged` once it ships. Costs one more synthesized scenario per such copy and a page section. Consequence: the two acceptance rows are built with this story in its scheduled release (see `## Schedule`).

## Source

github:beyond10x/ess#678

## Second request, 2026-11-29

A second requester (a component written against 0.99.9, 2026-11-29) asks that an update command can "keep the stored value for an omitted input field", because its existing API keeps omitted fields and an update command here must replace every field. Assessed with `.agents/skills/assessing-external-requests/SKILL.md`. Every output below is ess 0.99.22 and 0.99.9 on a neutral model: an entity `Note` with three fields (`title`, `summary`, `color`), an `OpenNote` creator and an `EditNote` command with `updates:`, one input per field.

1. **Did the ADR ship?** No. `architecture-decision-record:a-missing-input-keeps-and-null-clears` (accepted 2026-10-23, target 0.70.0) did not land in 0.70.0; only its wire half did (`presence: omitted_or_null`, `ess/31`, 0.69.0). On 0.99.22 `sets: {summary: {input: summary, missing: unchanged}}` is refused `ESS-COMMAND-002` (`type_mismatch`): "`summary` is `Optional<String>`, and a nested mapping fills a struct's fields". `when: "sent(summary)"` is refused `ESS-SPEC-012`: "cannot parse predicate "sent(summary)": ... contains disallowed character '('". Both are the same on 0.99.9 (at `ess/37`). Neither word appears in `website/docs/` or `docs/design/` except as the future construct of this story (`docs/design/omitted-or-null-presence.md`). `ess specify formats` on 0.99.22 lists no format that adds either; `ess/38` (0.99.18) is the newest.
2. **Keep on missing is expressible today, and the suite runs it.** Form: `sets: {summary: {expr: "coalesce(input.summary, subject.summary)"}}` on an `updates:` outcome, the input `Optional<String>`, the stored field `String` or `Optional<String>`. First format `ess/27` (0.63.0: below it, refused `unsupported_format_version` naming `ess/27`, checked on 0.99.22 with `format: ess/26`; at `ess/27` valid). Checked on a model with required stored fields and optional inputs:
   - `ess specify validate`: valid, on 0.99.22 and on 0.99.9 (`ess/37`).
   - `ess verify conform synthesize`: 3 scenarios, 0 refusals, on both.
   - `ess verify conform run --target interpreted --report-format 2` with one authored scenario (open a note with all three fields, edit sending only `title`, edit sending only `color`, then the view row holds the new `title`, the old `summary` and the new `color`): 4 of 4 passed on both. The same authored scenario on the plain copy `summary: input.summary` fails: the view row carries `summary = null`, `color = null`.
3. **What the idiom does not do.** `null` and a missing member are one absent value for `coalesce`, so `{"summary": null}` keeps the stored value too; no spelling clears a field on `null` and keeps it on missing (the ADR's three-valued input, this story). An authored scenario sending `summary: null` expects the clear and fails on the idiom, and on the plain copy it fails on the other field (the plain copy clears the field it leaves out). Generated code keeps the command an obligation named by the expression, written by hand: measured for Rust (`ess generate synthesize --target rust` on the model: 11 generated, 1 obligation), stated for Go and Entity Runtime lowering by the guide (`website/docs/guides/specify/values-and-views.md`, "From ess/27: a computed value").
4. **No synthesized witness of the keep.** The synthesized suite of the model is the same 3 scenarios with the idiom as with the plain copy, and both pass: the branch under test sends every copied optional present (`docs/design/unread-optional-inputs.md`), so no scenario sends an update with an input left out. A target that clears on missing passes the suite; only an authored scenario holds the keep. This is the one new gap the second request shows, and it is the same gap this story closes for `missing: unchanged`: a keep-on-missing copy of either spelling needs a run with the input left out and the stored value read back.
5. **The guide names no idiom.** `website/docs/guides/specify/values-and-views.md` documents `coalesce(a, b)` over a command's own values and says nothing of keeping a stored value; a requester has to find `subject.<field>` inside `{expr:}` by trying. Item 3 of the first fit review above recorded the idiom as "gets row 1" only; for a requester that needs rows 1 and 3 (keep on missing, set on a value) it is the answer.
6. **Class and decision.** The keep half: convenience, answered with the idiom (question 3 of the skill: the idiom keeps the checked figure inside the specification, since the stored field and the view read are in the model; it lacks a synthesized witness, item 4). The clear half: the gap this story already holds, unchanged by the request. Decision: no change to the story's design (accept, redesigned, stands). The request adds PK-D1.

## Owed lines

Owed to the requester of partial update (2026-11-29, a component written against 0.99.9): the id is owed to the requester, `story:an-input-keeps-missing-and-null-apart` (active; `missing: unchanged` and `sent()` not built, target `ess/38`), with the answer: keeping a stored value for an omitted input is possible today as `sets: {<field>: {expr: "coalesce(input.<field>, subject.<field>)"}}` on an `updates:` outcome, from `ess/27` (0.63.0), valid, synthesized and run by the interpreter on 0.99.9 and 0.99.22; it keeps on `null` as well, and the synthesized suite does not hold the keep (an authored scenario does). Not sent from the store.

Owed to the requester of `coalesce` over a list (2026-11-29, a component written against 0.99.9): the id is owed to the requester, this story (active, scheduled 0.99.25) for `missing: unchanged` over a list input (section "List inputs and the other declared types (2026-11-29)"), and `story:coalesce-picks-between-two-values-of-any-one-declared-type-so-a-stored-list-map-struct-enum-or-identity-is-kept` (draft, not scheduled) for `coalesce` over a list; the form today is two outcome branches, one `when: defined(input.<f>)` copying `input.<f>`, one leaving `<f>` out. Not sent from the store.

## Schedule

**Moved to release 0.99.26** (2026-11-30). Reason: the operator, on the owner's word relayed by the operator session (2026-11-30 00:18 CET), put an adopter's work first: 0.99.24 carries the fix for a generated server that refuses to start on a `{generated: true}` field synthesis does not count, and 0.99.25 carries the caller-attribute stories (`story:caller-attributes-are-readable-in-a-when-related-predicate`, `story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers`, `story:generated-targets-answer-a-caller-read-in-a-row-reading-guard`). The scope below is unchanged and moves with it; where it says 0.99.25, read 0.99.26.

Earlier schedule (2026-11-29): scheduled for release **0.99.25**, taken on the default under the operator's word of 2026-11-29: the first feature release after 0.99.23 (synthesis fixes) and 0.99.24 (test budget and the synthesis performance gate).

Why: the accepted ADR `architecture-decision-record:a-missing-input-keeps-and-null-clears` (accepted 2026-10-23) targeted 0.70.0 for this half. It did not ship; only the wire half did, in 0.69.0 (`presence: omitted_or_null`, `ess/31`). The target is therefore past by many releases, and this story is the one that carries the keep-versus-clear half. The release number replaces the ADR's 0.70.0.

Scope of 0.99.25: `missing: unchanged` and `sent()` at the newest open format (`ess/38` when this lands, policy 2), the three-valued input in the interpreter, synthesis and the diff, and the two acceptance rows of PK-D1 A (a synthesized keep-on-missing witness and the guide section). Generated Rust and Go decoding and the conformance lift stay with their own stories that depend on this one. A release number is a target, not a promise: if 0.99.25 ships without it, this section is changed with the reason.

## List inputs and the other declared types (2026-11-29)

A requester (a component written against 0.99.9, 2026-11-29) writes `sets: {tags: {expr: "coalesce(input.tags, subject.tags)"}}` on a `List` field, is refused, and asks whether this story covers a list input (`missing: unchanged` on a list). Assessed with `.agents/skills/assessing-external-requests/SKILL.md`. Run on the 0.99.22 release binary and read on `main` at `7d3c8e4f28`, on a neutral model: an entity with `title: String`, `tags: List<String>`, `labels: Map<String, String>`, an `Optional` struct field and an enum field, and an `updates:` command with one `Optional` input per field.

1. **Does this story cover a list input?** By its design yes, by its acceptance no. `missing: unchanged` is a source on `{input: …}`, and a source copies a value of any declared type: `tags: {subject: tags}` validates on 0.99.22, and `presence: omitted_or_null` on an `Optional<List<String>>` input validates on 0.99.22. But the reproduction and every acceptance row above are on `Optional<String>`, so a build that handled scalars only would pass all of them. On 0.99.22 `tags: {input: tags, missing: unchanged}` is refused as it is for a String (not built): `ESS-COMMAND-002` (`type_mismatch`), "`tags` is `List<String>`, and a nested mapping fills a struct's fields".
2. **A case the refusals above do not name.** Under `omitted_or_null` a `null` clears the field. Into a stored field that is not `Optional` (here `tags: List<String>`) the `null` spelling has nothing to write. Today the plain copy into such a field is refused, `ESS-COMMAND-002`: "`<Command>.tags` has type `Optional<List<String>>`, and `<Entity>.tags` holds `List<String>`; no conversion is declared". `missing: unchanged` needs the same refusal, by name, or it would admit a `null` that clears a required field.
3. **`coalesce` over a list is not this story's construct.** It is the typing of the expression language (grid O, the `coalesce(x, d)` row of `docs/design/language-grids.md`), and it keeps on `null` as well, which is a different answer from `missing: unchanged`. It is held by `story:coalesce-picks-between-two-values-of-any-one-declared-type-so-a-stored-list-map-struct-enum-or-identity-is-kept`, drafted the same day with its own fit review. The PK-D1 witness of this story reads "a keep-on-missing copy" of any declared type, so it covers a `coalesce` keep of a list once that story opens one.

Acceptance rows added (read with `## Acceptance`; same release, 0.99.25):

- `cargo test -p ess-domain --locked --test keep_on_missing` holds `missing: unchanged` over an `Optional<List<T>>`, an `Optional<Map<K, V>>`, an `Optional` struct, an `Optional` enum and an `Optional` identity input, each validating and compiling as `Optional<String>` does; the interpreter and the PK-D1 witness give each the same three answers (missing keeps, `null` clears, a value sets).
- `missing: unchanged` into a stored field that is not `Optional` is refused by name (`type_mismatch`, at the entry), the message saying that `null` would clear a field that cannot be absent and the hint naming an `Optional` stored field.

Decision: no change to the design (accept, redesigned, stands). The fit review's item 4, "`missing: unchanged` over every `sets:` writing an existing row", reads "of every declared type"; the two rows above hold it. The schedule (0.99.25) is unchanged.
