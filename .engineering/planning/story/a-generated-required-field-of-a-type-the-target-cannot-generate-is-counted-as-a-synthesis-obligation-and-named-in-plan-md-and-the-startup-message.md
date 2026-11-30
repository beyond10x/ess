---
format: aep.planning-md/3
id: story:a-generated-required-field-of-a-type-the-target-cannot-generate-is-counted-as-a-synthesis-obligation-and-named-in-plan-md-and-the-startup-message
kind: story
status: draft
title: 'A {generated: true} required field of a type the target cannot generate is counted as a synthesis obligation and named in PLAN.md and the server''s startup message'
summary: 'A required String, Decimal or enum field with {generated: true} makes the generated server refuse to start while synthesis counts 0 obligations and names no place (adopter report 2026-11-29, 0.99.12 and 0.99.22); fix on fix/generated-startup-obligation for 0.99.24'
tags:
- conformance
- defect
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
revision: 3
---
## Finding

A required field whose source is `{generated: true}` (in `sets:` or in an event's `payload:`), of a type the generated server's memory context cannot assign (a `String`, a `Decimal`, an enum; not a `Uuid` or a `Timestamp`, and not an `Optional`), makes the generated Rust server refuse to start, while synthesis counts no obligation for it:

- `ess generate synthesize` reports `9 generated, 0 obligation(s), 0 refused`, and `PLAN.md` lists nothing;
- the built server exits 1 at start with `unmet startup obligations:` and `assigned value: String`, naming no command, outcome or field.

Reported by an adopter on 0.99.12 and 0.99.22 (2026-11-29, relayed by the operator session); reproduced on `origin/main` at `7d3c8e4f28` (= 0.99.22).

## Neutral reproduction

One entity `Note` with a required field `code: String`, a creating command `AddNote` whose outcome `added` sets `code: {generated: true}`, a component that owns the domain, accepts the command and is `reached_by: network`. `ess generate synthesize --target rust`, then build and start the generated server: the summary and the startup line above.

## Cause

`SynthesisPlan::of` (`crates/generate/ess-synth/src/plan.rs`) never plans a value the generated server's memory context cannot assign. The Rust and Go entry points (`crates/generate/ess-synth/src/rust/entry.rs:68`, `crates/generate/ess-synth/src/go/entry.rs:137`) add them at start from the context's unmet set, keyed by type only, outside the plan, so the summary, `PLAN.md` and the server disagree, and the startup line cannot say where the value is owed.

## Outcome

Synthesis counts each such value as an obligation, one per place a served surface reaches (`<command>/<outcome>/sets.<field>`, `payload[<event>].<field>`, a nested member), with the reason naming the type; `PLAN.md` lists each, and the server's startup message names the same place. The target does not invent a `String`, a `Decimal` or an enum value: none can be derived without a rule (decided by the operator, 2026-11-29 23:56 CET: counted, named in `PLAN.md`, named in the startup message).

## Acceptance

1. Red first, `crates/generate/ess-synth/tests/served_entry.rs`: on the neutral model the plan's obligations are the places above (none on `main`).
2. On the neutral model the summary reads `1 obligation(s)`, `PLAN.md` has the row `assigned value | <command>/<outcome>/sets.<field>`, and the server's startup message names that place, in the Rust and Go targets.
3. A `Uuid` or `Timestamp` field with `{generated: true}`, and an `Optional` one, stay generated and counted as today.
4. Every generated tree that moves is regenerated and its byte pin re-pinned with this cause beside it. Every new test runs in 60 s or less.

## Delivery

Release **0.99.24** (operator, 2026-11-29 23:56 CET and 2026-11-30 00:18 CET). Implementation on branch `fix/generated-startup-obligation` from `main`, in progress when this was written: on the adopter's model the summary moves from `0 obligation(s)` to `1 obligation(s)` and the startup message names `<command>/<outcome>/sets.<field>`. Not released until 0.99.24 is public with its four archives and `SHA256SUMS`.

## Owed lines

The id is owed to the adopter (through the operator session) with the release that carries it. Not sent from the store.

## Source

An adopter's report, 2026-11-29 (on 0.99.12 and 0.99.22), relayed by the operator session.

## Caller attributes and external-branch answers needed at start (2026-11-30)

The base fix is built (2026-11-30, commit `e65a012026` on `fix/generated-startup-obligation`): `plan.rs` plans a new obligation kind, `assigned value`, named `<command>/<outcome>/sets.<field>`; on the neutral model the report moves from 0 to 1 obligation and the startup message names it. Gate 9 of 11 on the build node at that point (the two others needed harness environment the node did not carry).

Found the same day: the server needs more at start than a generated value, and the same counting must cover it. A caller attribute the server needs at start, and an answer an external branch needs at start, are unmet at start in the same way: the summary counts 0 obligations, `PLAN.md` names no place, and the startup line names no command. The work resumed on the same branch to extend the counting to both, so one rule holds: whatever the generated server cannot supply at start is an obligation of the plan, named with its place in `PLAN.md` and in the startup message, and the summary count equals the startup list.

Acceptance added: on a neutral model with a caller attribute read at start, and on one with an external-branch answer needed at start, the summary counts each, `PLAN.md` names the place, and the server's startup message names the same places; a model that supplies them starts with 0 obligations.
