---
format: aep.planning-md/3
id: story:coalesce-picks-between-two-values-of-any-one-declared-type-so-a-stored-list-map-struct-enum-or-identity-is-kept
kind: story
status: draft
title: coalesce picks between two values of any one declared type, so a stored list, map, struct, enum or identity is kept where an input is left out
summary: coalesce is typed over seven scalar kinds and refused (ESS-COMMAND-002) over an Optional list, map, struct, enum or identity, though it only selects; keeping such a field needs one outcome branch per combination of sent inputs (downstream request, 2026-11-29)
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:an-input-keeps-missing-and-null-apart
- informed_by: story:a-guard-says-what-an-absent-value-compares-as
revision: 3
---
## Need

A requester (a component written against 0.99.9, 2026-11-29) keeps a stored list when an update leaves its input out: `sets: {tags: {expr: "coalesce(input.tags, subject.tags)"}}` on a `List<String>` field. It is refused; `else:` cannot read the stored value; the requester wrote a second outcome branch instead. Their ask: `coalesce` over list fields as for scalars.

Reproduced on the 0.99.22 release binary, and read on `main` at `7d3c8e4f28`, on a neutral model: an entity with `title: String`, `tags: List<String>`, `labels: Map<String, String>`, `badge: Optional<Badge>` (a struct) and `color: Color` (an enum); an `updates:` command with one `Optional` input per field; one `sets:` entry per variant, at `ess/38`.

| `sets:` entry | 0.99.22 |
|---|---|
| `title: {expr: "coalesce(input.title, subject.title)"}` | valid |
| `tags: {expr: "coalesce(input.tags, subject.tags)"}` | `ESS-COMMAND-002` (`type_mismatch`) |
| `labels: {expr: "coalesce(input.labels, subject.labels)"}` | `ESS-COMMAND-002`, the same text |
| `badge: {expr: "coalesce(input.badge, subject.badge)"}` | `ESS-COMMAND-002`, the same text |
| `color: {expr: "coalesce(input.color, subject.color)"}` | `ESS-COMMAND-002`, the same text |
| `tags: {input: tags, else: subject.tags}` | `ESS-COMMAND-010` (`misspelled_reference`): "`subject.tags` reads as the literal text `subject.tags`" |
| `tags: {input: tags, else: {subject: tags}}` | refused: "`else:` admits `{generated: true}`, a literal (format ess/16) or `input.<path>` (format ess/22)" |
| `tags: {expr: "coalesce(input.tags, [])"}` | `ESS-SPEC-012`: "`[` is no part of an expression" |
| two branches: `when: defined(input.tags)` with `tags: input.tags`, and one without `tags` | valid; synthesized, 3 scenarios, 0 refusals |

The refusal, for the list: "`input.tags` is `Optional<List<String>>`, and an expression computes over Integer, Decimal, Timestamp, Duration, String, Bytes and Boolean values; a Binary64 takes part in comparisons only, and an enum, a Uuid, a struct or a collection in none", hint "copy the value with its own source instead, such as `input.tags` written without `{expr: …}`". It is written at `crates/specify/ess-domain/src/expression/value.rs:79-91` (`no_operand`, text at `:84`).

Why lists are excluded: the expression language computes over seven scalar kinds and nothing else. `kind_of` (`crates/specify/ess-domain/src/expression/value.rs:57-77`) answers `None` for every declared type that is not one of them through its newtypes: a `List`, a `Map`, a struct, an enum, a union, a `Uuid`, a `Binary64` and `Json`. `Kind` (`crates/specify/ess-primitives/src/expr.rs:51-71`) has the seven variants, and `coalesce` is typed over two `Kind`s (`expr.rs:1082-1094`: one kind, or an Integer and a Decimal). Its evaluation never reads its operand: the first present value, otherwise the second (`expr.rs:1187-1196`). So the refusal is the language's operand domain, not anything `coalesce` needs. Grid O records the row as `yes` for the seven and `no` for Binary64, enum, identity and List / Map, with no reason given for the `no` cells (`docs/design/language-grids.md:82`).

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** Keep a stored value of any declared type when an update leaves its input out, in one `sets:` entry, for a field whose type is a list, a map, a struct, an enum or an identity. The requester's proposal (theirs): `coalesce` over list fields as for scalars.
2. **Class: gap.** For one field the two-branch form above expresses it. For N such fields the keep needs one branch per combination of present inputs, 2^N branches, each witnessed apart; that is not expressible in practice. Grid O's `coalesce` row is decided cell by cell, and its `no` for enum and identity sits beside `==`'s `yes` for both (`docs/design/language-grids.md`, grid O), with no stated reason.
3. **Already expressible?** For scalars, yes: `coalesce(input.f, subject.f)` (`ess/27`), with no synthesized witness of the keep yet (`story:an-input-keeps-missing-and-null-apart`, PK-D1 A). For the other types: only the branch form. `missing: unchanged` (that story, 0.99.25) keeps on missing for every type, but only on an input declaring `presence: omitted_or_null`, clears on `null`, and has no value for `null` into a stored field that is not `Optional`; it does not keep on an absent value of a plain `Optional` input.
4. **Fit.** Grid O, row `coalesce(x, d)`: the decision opens or refuses the whole row. `coalesce` selects and never computes, so every column it lacks today can be opened with one rule: `x` is `Optional<T>`, `d` is `T` or `Optional<T>` of the same declared type, the result is `T` or `Optional<T>`. Every other function and operator keeps its row (they compute, so the scalar domain is theirs). Vocabulary: none new; the mapping form `{input: f, else: x}` already lowers to `coalesce(input.f, x)` (`docs/design/generic-language-features.md:153`), so the expression is the one meaning and `else:` keeps its sources. Positions: a value position (`sets:`, `payload:`, a view field) takes it for every type; a guard takes `coalesce(x, d)` as an operand only of an operator whose own row admits the type (`==` takes an enum and an identity, nothing takes a list). Targets: the interpreter and synthesis must carry a whole value through it; generated Rust and Go already make a `{expr: …}` entry an obligation (measured for Rust in the second request on `story:an-input-keeps-missing-and-null-apart`, item 3) and keep doing so by name, as the guide states for Go and Entity Runtime lowering (`website/docs/guides/specify/values-and-views.md`, "From ess/27: a computed value"); how `ess verify diff` classifies a changed `{expr:}` entry: I don't know, to be read before building.
5. **Second adopter.** A profile with `roles: List<Role>` and `preferences: Map<String, String>` whose PATCH-style update keeps what it is not sent; a ticket whose `priority` (an enum) and `assignee` (an identity) are kept unless sent.
6. **Cost.** No key, no function. The expression type gains a carried kind for a declared type the language does not compute over, which only a bare path and `coalesce` pass on, and every computing function refuses by its existing rule; `ess-domain`'s typing compares declared types for it. Evaluation gains a whole value beside the scalar `FactValue` (`crates/specify/ess-primitives/src/facts.rs:1060-1068` holds a boolean, a number or a text). Synthesis gains the PK-D1 witness for each new type (one run with the input left out against a stored row holding a value). One source format by policy 2: below it, the new cells are refused as `unsupported_format_version` naming it, and a model without them keeps its IR bytes.
7. **What else was considered.** See `## Decisions`. The requester's proposal is taken, widened from lists to the whole row.

## Decisions

- **CO-D1, how a stored value of any type is kept where an input is left out.**
  - A (recommended): open grid O's `coalesce` row whole: `coalesce(x, d)` over any one declared type, in value positions, and as a guard operand where the operator's own row admits the type. Costs a carried kind in the expression type and a whole value in evaluation, and the witness per type. Fails closed: a mismatched pair of types and a computing function over the new kinds stay refused by name.
  - B: `else:` admits `{subject: f}` (a source, so any type) and the `coalesce` row stays as it is. Costs a source form with no expression it lowers to, which breaks the lowering table of `docs/design/generic-language-features.md:153`, and leaves enum and identity out of `coalesce` beside `==`.
  - C: change nothing: the branch form, and `missing: unchanged` once it ships. Costs 2^N branches for N kept fields of these types, and no keep on `null`.
  - Recommended A: the cleaner change; one meaning, one row decided whole, no new spelling.
- **CO-D2, the format.** A (recommended): the newest open format when this lands, policy 2. B: no format, which leaves a document using it refused below the release that added it with no format to say so.

## Acceptance

Provisional until CO-D1 and CO-D2 are decided; for A and A:

1. Red first, `crates/specify/ess-domain/tests/` (a new `coalesce_any_type` binary module): at the CO-D2 format the neutral model above validates and compiles for `tags`, `labels`, `badge` and `color`, and for an identity field; `coalesce(input.tags, subject.labels)` is refused `type_mismatch` naming both declared types; `coalesce(input.tags, subject.tags) + 1`, `min(…)` and `abs(…)` over the new kinds keep the refusal at `crates/specify/ess-domain/src/expression/value.rs:84`.
2. Below that format each new cell is refused `unsupported_format_version` naming it, and a model without one keeps its IR bytes and digest.
3. In a guard, `coalesce(input.color, subject.color) == Red` validates where `==` admits the enum; `coalesce(input.tags, subject.tags) == …` keeps the refusal of `==` over a list.
4. The interpreter keeps the stored value where the input is left out and writes the sent value where it is present, for each type; synthesis writes the PK-D1 witness for each such entry (the input left out against a stored row holding a value, the stored value unchanged after), and a target that clears on missing fails it.
5. Generated Rust and Go keep the command an obligation named by the expression, and Entity Runtime lowering refuses it by name, as each does for a scalar `{expr:}` today; `ess verify diff` reports adding or changing such an entry under the classification it gives a scalar `{expr:}` entry.
6. `docs/design/language-grids.md` grid O row `coalesce(x, d)` reads `yes` across, with the format; `website/docs/guides/specify/values-and-views.md` gains the list example beside the scalar one.
7. Every new test runs in 60 s or less.

## Scope

- cited: `crates/specify/ess-primitives/src/expr.rs` (`Kind`, `ExprType`, `Function::Coalesce` typing and evaluation)
- cited: `crates/specify/ess-domain/src/expression/value.rs` (`kind_of`, `no_operand`, `check`)
- cited: `crates/specify/ess-primitives/src/facts.rs` (`FactValue`)
- inferred: `crates/verify/ess-conformance/src/interpret/` (evaluation of a `sets:` expression), `crates/verify/ess-conformance/src/synthesize.rs` (the PK-D1 witness)
- cited: `docs/design/language-grids.md`, `docs/design/generic-language-features.md`, `website/docs/guides/specify/values-and-views.md`

## Source

A downstream component's request of 2026-11-29 (written against 0.99.9): `coalesce` over a list field, refused. Refusals and valid forms observed on 0.99.22.

## Owed lines

Owed to the requester of `coalesce` over a list (2026-11-29, a component written against 0.99.9): the id is owed to the requester, `story:coalesce-picks-between-two-values-of-any-one-declared-type-so-a-stored-list-map-struct-enum-or-identity-is-kept` (draft, not scheduled, open under CO-D1), with the answer: today a stored list, map, struct, enum or identity is kept where its input is left out only by two outcome branches (`when: defined(input.<f>)` copying `input.<f>`, and one leaving `<f>` out); `coalesce` over such a field is refused `ESS-COMMAND-002` on 0.99.22, and `missing: unchanged` over a list is in scope of `story:an-input-keeps-missing-and-null-apart` (scheduled 0.99.25). Not sent from the store.

## Decisions taken (2026-11-29)

**CO-D1 = A** and **CO-D2 = A**, taken on 2026-11-29 (23:43 CET) under the operator's word, by the standard the owner set that day: "whats the cleaner change, not the faster one - i need clean stuff, and correct stuff". `coalesce(x, d)` is typed over any one declared type, as the `coalesce` row of grid O decided whole, at the newest open format when it lands (policy 2). The acceptance, written for A and A, is no longer provisional. No release is scheduled for it.
