---
format: aep.planning-md/3
id: story:an-entity-may-be-a-stored-record-without-a-lifecycle
kind: story
status: active
title: An entity may be a stored record without a lifecycle
summary: 'An entity that omits lifecycle: is refused (missing field, 0.93.0 and 0.99.22); accepted: lifecycle: becomes optional and an entity without one is stateless, with no state member, no hidden state, and every state read refused by name (adopter reports 2026-10-19, 0.93.0, 2026-11-30)'
tags:
- backlog
- external-request
- from-adopter-report
- issues-2026-11-30
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-domain-language
revision: 12
transitions:
- {from: "draft", to: "proposed", at: "2026-11-30T03:54:33Z", actor: "human:timo", revision: 10}
- {from: "proposed", to: "active", at: "2026-11-30T03:54:36Z", actor: "human:timo", revision: 11}
---
## Need

A downstream adopter retrofits a service whose stored records mostly have no states of their own:
a row exists or it does not. Every entity must declare `lifecycle:` today, so each such record
carries a one-state lifecycle that states nothing (`{initial: Open, states: [Open], terminal:
[Open], transitions: []}`), and the adopter counts about 60 open notes on it.

Reproduced on 0.93.0 (`ess/37`; `crates/verify/ess-conformance/tests/fixtures/view-paging.yaml`
with the entity's `lifecycle:` line removed):

```text
$ ess specify validate --path system.yaml
system.yaml was refused:
  - system.yaml: missing field `lifecycle`
```

`provided: true` on the entity does not lift it (adopter's observation, not rerun here).

A second request, 2026-11-30: a downstream specification of a deployment topology carries 9
single-state placeholder lifecycles on plain value-like or reference entities, and asks either that
an entity may declare no lifecycle, or that ESS say why every entity needs one and what the honest
form is.

Reproduced on ess 0.99.22 (2026-11-30) with a neutral model: one entity `shop.catalog.Region`
(identity `region_id`, field `label`, no `lifecycle:`), one command creating it and one view over it:

```console
$ ess specify validate --path spec
spec was refused:
  - domains/catalog.yaml: missing field `lifecycle`
```

The refusal is serde's, with no validation code and no hint. It comes from `RawEntitySpec`, whose
`#[serde(rename = "lifecycle")] pub states: RawStateMachine` has no default
(`crates/specify/ess-domain/src/entity.rs:2177-2202`, `main` at `b2953be3f4`).

The same model with the placeholder `{initial: Listed, states: [Listed], terminal: [Listed]}`
validates, and every projection then publishes a state the domain does not have: the entity's JSON
Schema lists `state` under `required` with the enum `shop.catalog.Region.State` = `["Listed"]`, and
the generated documentation draws a state diagram and says the row "starts in `Listed`" (`ess
generate --kind schema` and `--kind docs`, 0.99.22).

## Acceptance

Each statement is held by a test on a neutral model: a reference entity with no `lifecycle:`,
created by one command, listed by one view, and read by a `when_related:` existence guard of a
second entity's command.

- At the new source format such a model validates, compiles and synthesizes. Its IR has no
  `lifecycle` and no `state_type` for the stateless entity and no `<Entity>.State` type.
- Its JSON Schema, OpenAPI, the generated Rust, Go and TypeScript types and the
  generated documentation carry no `state` member, no state enum and no state diagram for it.
- A view field or `filter:` reading `state`, an invariant, `when_subject:` or `when_related:`
  predicate reading its `state`, a `sets:` or `payload:` value reading a related row's `state`,
  `when_state:`, `moves:`, `into:`, `wrong_state:`, `when_subject_state:`, an aggregate grouped by
  `state` and a unique tuple held in listed states are each refused as `undeclared_reference`,
  naming the entity and saying it declares no lifecycle.
- `creates:`, `updates:`, `deletes:`, `affects:` and `when_related:` existence on it synthesize; the
  suite's scenarios for it carry no state step; a `provided: true` stateless entity's fixture has no
  `state`. The interpreter and the generated Rust, Go and TypeScript runtimes pass that suite.
- The entity runtime refuses the stateless entity with a lowering code of its own, naming it; it
  never lowers it to an invented state.
- `ess verify diff` reports a lifecycle added to or removed from an entity by name, as breaking.
- Below the new format the omission is refused as `unsupported_format_version` naming it, not as
  `missing field`. A model in which every entity declares `lifecycle:` keeps its IR bytes and its
  suite bytes (the repository-wide byte pins stay green unchanged).
- The entity reference and `website/docs/reference/spec-versions.md` state the stateless entity,
  what it refuses, and that a one-state lifecycle means a state the row never leaves.

## Fit review

Assessed 2026-11-30 against `main` at `b2953be3f4` and ess 0.99.22, covering both requests in
`## Need` and finding 15 of a downstream report of 2026-10-19
(`specification:a-stateless-record-declares-a-one-state-lifecycle`).

1. **Need.** A stored record with identity whose rows have no states: a row exists or it does not.
   ESS cannot say so; it refuses the entity (`## Need`). The requester's proposal (theirs): an
   entity may declare no lifecycle, or ESS states why every entity needs one and what the honest
   form is.
2. **Class.** Gap. The only form that validates, a one-state lifecycle, makes every projection
   publish a state the domain does not have: a required `state` member of an invented enum in the
   entity's JSON Schema, a state diagram and "starts in `Listed`" in the documentation (`## Need`).
   "This record has no state" cannot be written.
3. **Already expressible?** No, for a row with identity.
   - A value with no identity is a `struct` type on the field that holds it
     (`examples/billing/domains/invoice.yaml:25`, `Money`); that stays the honest form for a value
     object, but a struct has no identity, no rows, and cannot be created, referenced, guarded with
     `when_related:` or listed by a view.
   - `provided: true` (`ess/33`) says who holds the rows, not that they have no state; it is
     refused the same way without `lifecycle:`.
   - The one-state idiom adds a checked figure the reader sees and the domain lacks, so it is no
     answer (`docs/design/generic-language-features.md` § Policy, policy 1).
   - The one reason written for the requirement is against a default, not against absence: "a
     default would invent a state name the author never wrote, and every generated enum, diagram
     and stored value would then carry a word from this file rather than from the specification"
     (`crates/specify/ess-domain/src/entity.rs:2172-2175`). The placeholder makes the author invent
     that word by hand, at the same cost. No design page under `docs/design/` and no guide under
     `website/docs/guides/specify/` states why every entity needs a lifecycle.
4. **Fit.** Grid R's column "subject field / state" (`docs/design/language-grids.md:21-35`): the
   decision refuses the whole `state` half of that column for an entity with no lifecycle, in every
   position at once (`when_subject:`, `when_related:`, invariants, view `filter:`, `sets:`, event
   `payload:`), by one rule, never one cell. No new key: `lifecycle:` becomes optional. The IR
   follows the absence pattern of `relations` and `provided`, left out when absent
   (`crates/specify/ess-compiler/src/ir.rs:460`, `:470`), so a model whose entities all declare a
   lifecycle keeps its bytes. Composes with `creates:`, `updates:`, `deletes:`, `affects:`,
   `instance:` with `unknown_instance:` and `existing_instance:`, `when_related:` existence,
   relations of either kind, `provided: true` and views; every state construct (`moves:`, `into:`,
   `wrong_state:`, `when_subject_state:`, `when_state:`, a group by state, a unique tuple held in
   listed states) is refused by name on it. The mutation runner already names the case: "a row
   without a lifecycle is `(no state)`" (`docs/design/mutation-audit-and-model-runner.md:659`).
   Targets: Rust, Go, TypeScript and web types and runtimes carry no state; the interpreter keeps
   rows without one; `ess verify diff` names a lifecycle added or removed; generated
   documentation draws no diagram; the entity runtime refuses it by name, because entity-core
   lowers every entity to states with an initial one
   (`crates/generate/ess-entity-runtime/src/lib.rs:1079-1125`); synthesis writes no state step.
5. **Second adopter.** Three requests so far: finding 15 of 2026-10-19, the 0.93.0 report with
   about 60 notes, and the 9 placeholders of 2026-11-30. A further example: a currency table, each
   row a code and a label, created by an import command and referenced by the orders that name a
   currency. ESS's own normative example carries the shape: `billing.invoice.Account` declares
   `{initial: Active, states: [Active], terminal: [Active]}`
   (`examples/billing/domains/invoice.yaml:69-95`).
6. **Cost.** One source format (the one open when this story is implemented), no new keyword, no
   new validation code (`undeclared_reference` and `unsupported_format_version`), one new
   entity-runtime lowering code. No migration: a one-state lifecycle keeps validating, and keeps
   meaning "has a state it never leaves". The work is in the readers: `git grep -c
   '\.lifecycle\b'` on `main` counts 169 reads outside tests, in 50 files of the compiler,
   synthesis, conformance, diff, documentation, entity runtime and UI crates, each of which must
   answer the absent case or refuse it by name.
7. **Alternatives.**
   - (C) Change nothing and give the parse refusal a hint naming the one-state form: the
     2026-10-19 decline. Every such record keeps a required invented member in its published
     contract (point 2).
   - (H) The omission lowers to one hidden state: the word the code comment refuses to invent, now
     one the author never wrote, and `state` stays readable on a record that has none.
   - (S) A separate construct for reference records beside `entities:`: a second spelling for a
     thing with identity, fields, relations, commands and views, which is what an entity is.
   - (A, chosen) `lifecycle:` becomes optional; without it the entity has no state, nothing reads
     one and nothing projects one. The requester's first option is taken as proposed, with (H)
     refused.

## Decisions

Decision (2026-11-30): **accept as proposed**, answer (a). An entity may omit `lifecycle:` and is
then stateless. Reason: a lifecycle is required today only so that no default invents a state word
(`crates/specify/ess-domain/src/entity.rs:2172-2175`); the placeholder makes every adopter invent
that word by hand, and every contract publishes it as a required member. Absence states the domain
fact and invents nothing.

- **SL-D1, the IR.** A stateless entity has no `lifecycle` and no `state_type` in the IR, both left
  out when absent; no hidden state, no `<Entity>.State` enum. This closes the open question the
  earlier acceptance left to the scoper ("a distinct entity kind in the IR or one hidden state").
- **SL-D2, reads and effects.** Every construct that reads or moves the state of such an entity is
  refused as `undeclared_reference`, naming the entity and saying it declares no lifecycle; the
  rule covers the whole `state` half of grid R's column, in every position.
- **SL-D3, the other forms stay.** A value with no identity stays a `struct` type. A one-state
  lifecycle stays valid and means "has a state it never leaves". `provided: true` combines with no
  lifecycle; its fixture then carries no `state`.
- **SL-D4, the format.** The omission is admitted at the source format open when this story is
  implemented. Below it the omission is refused as `unsupported_format_version` naming that format,
  in place of serde's bare `missing field` message.
- **SL-D5, targets.** The entity runtime refuses a stateless entity by name with a lowering code of
  its own; every other target serves it (Acceptance).
- **SL-D6, the earlier decline.** `specification:a-stateless-record-declares-a-one-state-lifecycle`
  is reversed by this decision; it carries a section saying so.
- The normative example's `billing.invoice.Account` is not changed by this story.

- **LC-D1 = A**, the owner 2026-11-30 04:40 CET ("A", relayed by the operator session): `lifecycle:` becomes
  optional at a new source format; an entity without one is stateless (no `state` member, every
  state read refused by name). Supersedes the decline recorded in
  `specification:a-stateless-record-declares-a-one-state-lifecycle` (2026-10-19).

## Schedule

After 0.99.25 (operator, 2026-11-30). A source-format change, so it does not take the
documentation-only path to the next release.

## Owed lines

2026-11-30: the id is owed to the requester (an entity with no lifecycle). Not sent from the store.
