---
format: aep.planning-md/3
id: story:an-optional-read-under-a-presence-guard-and-a-declared-conversion-into-an-optional-string-are-generated-and-not-counted-as-synthesis-obligations
kind: story
status: draft
title: An Optional read under a presence guard and a declared conversion into an Optional<String> are generated and not counted as synthesis obligations
summary: A read of an Optional<T> in a branch whose guard proved it present, and a declared newtype-of-String to Optional<String> conversion, are counted as obligations and keep the generated server from starting (adopter report, 0.99.12 and 0.99.14); fix on fix/synthesis-obligations-narrowing for 0.99.24
tags:
- conformance
- defect
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
- informed_by: story:a-not-defined-branch-narrows-an-optional-in-later-branches
revision: 2
---
## Finding

On an adopter's specification (generated Rust server, seen on 0.99.12 and 0.99.14; synthesis obligations fell from 41 to 10 between them) two forms that the language and the interpreter answer are counted as synthesis obligations, so the generated server names them as unmet at start instead of answering them:

1. **An `Optional<T>` read under a presence guard.** A branch is taken only when an optional input is present, and its outcome sets a required `T` field from that input. The read is counted as an obligation (6 commands of the adopter's model); inside the branch the input is a `T`, which is how validation and the interpreter read it (`story:a-not-defined-branch-narrows-an-optional-in-later-branches`, active, is the neighbouring narrowing rule for an absent-optional refusal).
2. **A declared conversion into an `Optional<String>`.** A newtype of `String` is converted to `Optional<String>` by a declared conversion that an outcome uses. It is counted as an obligation; a conversion whose body is expressible is generated.

## Neutral reproduction

1. An entity `Note` with a required `code: String`; a command `Retitle` with an optional input `code: Optional<String>`; a branch whose `when:` says `input.code` is present and whose outcome sets `code: {input: code}`. `ess generate synthesize --target rust` is reported to count an obligation for the read, and `PLAN.md` to list it; the reproduction on `main` is in progress.
2. An id-like newtype `Label` of `String`, an entity field `label: Optional<String>`, a declared conversion `Label` to `Optional<String>` and an outcome that sets the field through it: an obligation is reported to be counted for the conversion.

## Outcome

A read inside a branch whose guard proved the optional present is read as `T` by synthesis, by the rule validation and the interpreter use, and a declared conversion from a newtype of `String` to `Optional<String>` is generated. A read the guard does not prove present stays an obligation, named with its place. A minimal specification with each form synthesizes with 0 obligations and the generated server starts.

## Acceptance

1. Red first, in `ess-synth`: on each neutral model above the plan counts no obligation.
2. The two models synthesize with `0 obligation(s)` and the generated Rust server starts; the adopter's `Optional<T>` forms of the same shape, without a presence guard, stay obligations.
3. Every generated tree that moves is regenerated and its byte pin re-pinned with this cause beside it. Every new test runs in 60 s or less.

## Delivery

Being reproduced on branch `fix/synthesis-obligations-narrowing` (2026-11-30); release **0.99.24** for both forms. Not released until 0.99.24 is public with its four archives and `SHA256SUMS`.

## Owed lines

The id and the release are owed to the adopter (through the operator session). Not sent from the store.

## Source

An adopter's report on 0.99.12 and 0.99.14, relayed by the operator session, 2026-11-30.
