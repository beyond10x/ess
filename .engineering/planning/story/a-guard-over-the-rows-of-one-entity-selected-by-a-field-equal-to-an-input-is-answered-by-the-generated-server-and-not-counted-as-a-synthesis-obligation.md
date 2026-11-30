---
format: aep.planning-md/3
id: story:a-guard-over-the-rows-of-one-entity-selected-by-a-field-equal-to-an-input-is-answered-by-the-generated-server-and-not-counted-as-a-synthesis-obligation
kind: story
status: draft
title: A guard over the rows of one entity selected by a field equal to an input is answered by the generated server and not counted as a synthesis obligation
summary: A row-set guard whose rows are selected by a field equal to an input is counted as an obligation and keeps the generated server from starting (adopter report, 0.99.12 and 0.99.14); fix on fix/synthesis-obligations-narrowing, 0.99.24 or 0.99.25 by where the cause lies
tags:
- conformance
- defect
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
- informed_by: story:generated-behaviour-reads-several-related-rows
revision: 2
---
## Finding

On an adopter's specification (generated Rust server, 0.99.12 and 0.99.14) a guard over several rows of one entity, a row set selected by a field equal to an input, is counted as a synthesis obligation, so the generated server names it as unmet at start instead of answering it (1 command of the adopter's model, one of its 10 obligations on 0.99.14).

The shape is adjacent to `story:generated-behaviour-reads-several-related-rows` (active; a command that reads several related rows, each named by an input, answered in the interpreter's order) and is not the same: here the rows are a row set selected by a field, not the rows several `via` inputs name.

## Neutral reproduction

An entity `Task` with a field `owner: Identity` and a state; a command `Assign` with an input `owner` whose guard counts or tests the `Task` rows with `owner == input.owner` (a row-set refusal, such as a cap on that count). `ess generate synthesize --target rust` is reported to count an obligation for the guard and the server to name it at start; the reproduction on `main` is in progress.

## Outcome

The generated targets answer a row-set guard selected by a field equal to an input in the interpreter's order, or name the one part they cannot, with its place, so the server's obligation count says what is missing. A minimal specification with the shape synthesizes with 0 obligations and the generated Rust server starts.

## Acceptance

1. Red first, in `ess-synth`: on the neutral model the plan counts no obligation for the guard.
2. The model synthesizes with `0 obligation(s)`, the generated Rust server starts, and the row-set refusal answers as the interpreter answers it for a request below and at the cap.
3. Every generated tree that moves is regenerated and its byte pin re-pinned with this cause beside it. Every new test runs in 60 s or less.

## Delivery

Being reproduced on branch `fix/synthesis-obligations-narrowing` (2026-11-30). Release **0.99.24** or **0.99.25**, by where the cause lies: **0.99.25** when it lies in the row-set guard code that `feat/caller-row-guards` edits (`story:generated-targets-answer-a-caller-read-in-a-row-reading-guard`), **0.99.24** otherwise. Not released until that release is public with its four archives and `SHA256SUMS`.

## Owed lines

The id and the release are owed to the adopter (through the operator session). Not sent from the store.

## Source

An adopter's report on 0.99.12 and 0.99.14, relayed by the operator session, 2026-11-30.
