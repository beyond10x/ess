---
format: aep.planning-md/3
id: story:a-unique-tuple-may-hold-only-while-a-row-is-in-listed-states
kind: story
status: draft
title: A unique tuple may hold only while a row is in listed states
summary: 'No two rows of an entity in a state share a natural key beside the identity, free once a row leaves the state: an entity invariant has no form for it (ESS-ENTITY-009) and only a command guard holds it today (downstream report, 2026-11-29)'
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- depends_on: story:an-identity-may-be-a-composite-of-fields
- informed_by: architecture-decision-record:a-compound-key-is-a-uniqueness-constraint-first
- informed_by: story:synthesis-witnesses-a-unique-tuple-collision
- informed_by: story:generated-targets-enforce-a-unique-tuple
revision: 1
---
## Need

A downstream (a library of specification blocks, 2026-11-29, ess 0.99.14, format `ess/37`) has an entity whose rows are unique on a natural key that is not the identity, and the key is held only while a row is in some states: no two rows of entity E in state S share field f within the same value of field g. A name is held while a row is Live and free once it is Gone.

Today the creating command refuses a duplicate with a row-set guard (`when_related: {entity: E, where: {all: [g == input.g, f == input.f, state == S]}, exists: true}`), and that validates and runs. The rule itself, as something checked after every outcome, has no form:

- an entity invariant reads its own row only, and one that quantifies over the other rows of the entity (`not: {exists: {in: {entity: E}, as: other, that: {all: [state == S, other.state == S, other.<identity> != <identity>, other.g == g, other.f == f]}}}}`) is refused with `unsupported_construct` and `ESS-ENTITY-009`: a quantifier over `{entity: E}` is allowed only in the `where:` of a `{related: ...}` read and of a row-set `when_related:`;
- with the invariant removed the same two files validate, so this is the only refusal;
- the guard holds today only because the creating command is the only creator, the key fields are never written again and the releasing state is terminal; a second creator, a command that writes a key field, or a move back into S would break the rule and nothing would say so.

Two spellings were proposed by the reporter, and the reporter's spellings are input, not the design: (1) a quantifier over other rows in an entity invariant; (2) `unique: [{fields: [g, f], while: {state: S}}]`, checked after every outcome and compiled into the guard obligation of every branch that creates a row, writes one of the fields or moves a row into a listed state.

## Outcome

Open under UW-D1. From the format named under UW-D2, an entity may declare that a unique tuple holds only while a row is in listed states. The refusal on a create, on a write of a tuple member and on a move into a listed state is answered the way the parent story answers a plain tuple, and a branch that can break the constraint and carries no answer is refused by name.

## Acceptance

Provisional until UW-D1; for A (the declared scope):

1. Red first, `crates/specify/ess-domain/tests/unique_tuple.rs`: at the new format an entity may declare `unique: [{fields: [g, f], while: {state: Live}}]`, and `ess specify validate` exits 0. Each of these is refused by name: a state that is no state of the entity's lifecycle, an entity with no lifecycle, an empty `while:`, a field that is no stored field, the identity listed, and a field of a type without equality. Below the new format the key is refused as `unsupported_format_version` naming it.
2. A creating command whose new row starts in a listed state needs the answer for the tuple (`existing_instance: true` with an error, UW-D3) or is refused as `non_exhaustive_branches` naming the tuple; a creating command whose new row starts in a state outside the scope needs none.
3. An `updates:` branch that writes a member of the tuple on a row in a listed state, and a `moves:` branch that moves a row into a listed state from a state outside the scope, need the same answer or are refused as `non_exhaustive_branches`. A move from a listed state to one outside the scope, and a move between listed states, need none.
4. Synthesis writes the three sides on the minimal model of the parent story with a scope: a second create of a held tuple is refused with no event and the first row unchanged; the same tuple is created again after the first row moved out of the scope; two creates that differ in one member are both accepted. The interpreted run passes them, an interpreter that ignores `while:` fails the second, and one that checks the tuple in every state fails it too.
5. Generated Rust and Go servers pass the same scenarios; `ess generate openapi` answers the refusal with `409`; Entity Runtime lowering refuses the entity under the parent's lowering code, naming the `unique:` path.
6. `ess verify diff` reports a change of the scope (`while:` added, removed or widened) with a compatibility class, and the parent's `unique-added` and `unique-removed` keep theirs.
7. The IR carries the scope on the tuple. An entity without `while:` keeps its IR bytes at every format, and a plain tuple answers as the parent story says.
8. Every new test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A natural key held only in some states, checked after every outcome rather than trusted to every writing branch. The reporter's example, its refusal and the two proposed spellings are above. The reporter's own model holds the rule by a command guard whose conditions (one creator, key fields never rewritten, a terminal releasing state) are facts about the whole specification that no check reads.
2. **Class.** Gap by design, an extension of `story:an-identity-may-be-a-composite-of-fields` (active, not built): that story declares a unique tuple over all states of the row, answered on a create and on a write of a member by `existing_instance:`. A state scope is the one thing it cannot say.
3. **Already expressible?** Partly, and only as a command guard: a row-set `when_related:` with `state == S` in its `where:` validates and runs. It is per command, so another writer, a write of a member or a move into S breaks the rule unseen, and synthesis cannot arrange the state through it for a later command (the reason `story:an-identity-may-be-a-composite-of-fields` exists). As an entity invariant, no (`ESS-ENTITY-009`).
4. **Fit.** The accepted record (`architecture-decision-record:a-compound-key-is-a-uniqueness-constraint-first`, option C) chooses a declared uniqueness constraint beside a one-field identity, with synthesis witnessing a refused duplicate and an accepted differing tuple, servers and the interpreter checking the tuple on a create and on any update that writes a member, and the storage port gaining no method. This request keeps that shape and adds a condition on the row's state; the lookup a scoped check needs is the lookup `existing_instance:` already uses with `state` in the selection. Targets: validation, resolved IR, interpreter, synthesis, Rust and Go behaviour, OpenAPI, Entity Runtime lowering, diff, docs. Its stories are `story:synthesis-witnesses-a-unique-tuple-collision` (the witnesses) and `story:generated-targets-enforce-a-unique-tuple` (the targets), both active and not built.
5. **Second adopter.** A name held while a record is active and free once archived; one open request per (parent, kind) while a ticket is open and free once it is closed. Both are unique tuples released by a lifecycle state, and both are a command guard today.
6. **Cost.** A: one key under `unique:` (`while:`), one source format by policy 2, one more case in the parent's refusals (a move into a listed state is a third kind of branch to answer, after a create and a write), the scoped witness pair in synthesis, one diff kind. No new code beyond the parent's if the answer is reused (UW-D3 A). B: the quantifier, below.
7. **Option (1), a quantifier over other rows in an entity invariant: not taken as the answer to this need, and why.**
   - An entity invariant is checked after every outcome on the rows the outcome touched, in the interpreter, in generated servers and in Entity Runtime. A quantifier over `{entity: E}` makes every such check a scan of the whole entity unless a target recognises the uniqueness shape inside an arbitrary predicate; recognising it is the declared constraint with a worse spelling.
   - What synthesis, the diff and the targets need is the set of branches that can break the rule and the lookup that answers it. A declared tuple names both. An arbitrary predicate over other rows names neither, so every branch would carry an obligation that nothing could discharge or witness.
   - `docs/design/cross-record-and-stored-field-guards.md` states the limit on purpose: a quantifier over other rows lives in the `where:` of a read and of a guard, which select rows for one command, and an invariant is a fact about a row. Lifting it is a feature of its own (cross-row invariants: at most N rows, range overlap, an aggregate), with a cost every target pays.
   - What would change this: a second adopter whose rule over rows is not a uniqueness (a count bound, an overlap). That is a separate generic story, not this one, and a declared `unique:` stays the smaller answer for the uniqueness cases whichever way it goes.
8. **Why a new story and not a section on the parent.** The parent's acceptance is one cut (a plain tuple, a create and a write, `existing_instance:`). A state scope adds a key, a lifecycle check, a third branch kind (a move into a listed state), a scoped witness (the tuple reused after release) and a diff kind in every one of the parent's three stories, which would more than double the acceptance of an active story. It depends on the parent and follows it.

## Decisions

- **UW-D1, where the rule lives.**
  - A (recommended): one declared constraint, `unique:` with a state scope, beside the parent's plain tuple. Costs one key and the cases above; gives synthesis, the targets and the diff a named set of branches and one lookup.
  - B: a quantifier over other rows in an entity invariant (`ESS-ENTITY-009` lifted for this shape). Costs a scan or a shape recogniser in every target, an obligation nothing can discharge, and a design page's limit, for uniqueness only; see 7.
  - C: change nothing; the command guard stays, with the three conditions it needs written down in the reference. Fails closed; costs the check after every outcome.
- **UW-D2, the format.** A (recommended): the newest open format when this lands (`ess/38` is open, story:the-specification-format-ess-38-is-open-as-the-newest-reads-and-compiles-every-specification-exactly-as-ess), policy 2. B: no format, which leaves a document using it reading as refused below the release that added it with no format to say so.
- **UW-D3, the answer on a branch that can break the rule.** A (recommended): the parent's `existing_instance: true` with an error, also on an `updates:` or `moves:` branch that the rule covers (the parent already requires it for an update that writes a member). B: a second marker for a move or a write, which costs a second spelling for one refusal.
- **UW-D4, the spelling of the scope.** A (recommended): an entry of `unique:` may be a mapping `{fields: [...], while: {state: S}}`, with `state:` taking one state or a list of states, beside the parent's plain list of names. B: a separate key (`unique_while:`), which costs two keys that must agree.
- Recommended: A, A, A, A. Nothing is built before the parent story's cut for a plain tuple is chosen to land first; the scope builds on it.

## Scope

- inferred: `crates/specify/ess-domain/src/entity.rs` (the key and its refusals)
- inferred: `crates/specify/ess-domain/src/command.rs` (the answer on a create, a write and a move)
- inferred: `crates/specify/ess-compiler/src/ir.rs`
- inferred: `crates/verify/ess-conformance/src/synthesize/existence.rs`, `crates/verify/ess-conformance/src/interpret/execute/existence.rs`
- inferred: `crates/generate/ess-synth/src/rust/behaviour.rs`, `crates/generate/ess-synth/src/go/behaviour.rs`
- inferred: `crates/generate/ess-entity-runtime/src/subset.rs`
- inferred: `crates/verify/ess-diff/src/delta.rs`
- cited: `docs/design/cross-record-and-stored-field-guards.md`
- tests: `crates/specify/ess-domain/tests/unique_tuple.rs`

## Source

A downstream, public, specification-block report of 2026-11-29 on ess 0.99.14 (`ess/37`): the entity invariant refused with `ESS-ENTITY-009`, the command guard that validates and runs, and the two proposed spellings.
