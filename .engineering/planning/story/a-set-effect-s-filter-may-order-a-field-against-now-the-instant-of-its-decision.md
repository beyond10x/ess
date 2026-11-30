---
format: aep.planning-md/3
id: story:a-set-effect-s-filter-may-order-a-field-against-now-the-instant-of-its-decision
kind: story
status: draft
title: A set effect's filter may order a field against now, the instant of its decision
summary: 'A command that runs every period with no input and no subject cannot select the rows that are due: now is refused in an instances or affects filter (ESS-COMMAND-002), and the stamp-and-level-step idiom does not run on the interpreter (downstream report, 2026-11-29)'
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:a-command-value-may-read-the-clock-and-a-generated-view-query-reads-the-instant-of-its-read
- informed_by: story:a-component-declares-level-and-time-steps-that-validate-checks-and-the-interpreter-runs
- informed_by: story:a-suite-fixes-the-targets-clock
- informed_by: story:related-record-effects
revision: 1
---
## Need

A downstream (2026-11-29, ess 0.99.18, rechecked on 0.99.19) has a sweep: a command that runs every period and changes the rows whose due instant has passed. The component runs it as a time step (`form: time`), and a time step passes its command no input and no subject (`docs/design/component-steps.md`). With no input to carry an instant and no subject to guard, the only place left to say "the rows that are due" is the selection of the set effect, and that filter cannot read `now`.

Reproduced on 0.99.19 with a model written for this story: an entity `Job` with `due_at: Timestamp` and states `Waiting`, `Expired`; a command `Sweep` with no input whose one outcome is `moves: Job.expire` with `instances: {where: due_at <= now}`; a component with `{form: time, command: Sweep, actor, every: PT60S}`. `validate` refuses it:

```text
ESS-COMMAND-002 type_mismatch: `due_at <= now` compares the Timestamp `due_at` with the current time, `now`, which is admitted only in a command outcome's `when:` over its input and, from ess/22, in its `when_subject:` and `when_related:` predicates ... an invariant, a view filter, a selection or a set-effect filter is not
```

The same filter in an `affects:` entry's `where:` is refused alike. The reference says so (`website/docs/reference/predicates.md`, "Where a predicate is accepted", row "a set effect's `instances: {where}` or `affects:` entry `where`": "no `now`, window, `trimmed` or function"), and Grid R of `docs/design/language-grids.md` has the cell `instances:` / `affects:` `where:` by `now` at "no", while its Target for the `now` column is "every command position, every view position (a request clock), not invariants".

The requester's workaround: a command stamps every row with a deadline, and a level step decides by the clock. Its second half does not run on the interpreted target today: a level step reads its view with no clock, so a view filter ordering a field against `now` ends the run as unsupported (reproduced; recorded in the section "Reported: the clock of a step, 2026-11-29" of `story:a-component-declares-level-and-time-steps-that-validate-checks-and-the-interpreter-runs`). The stamp also needs a deadline computed from the clock, which is `story:a-command-value-may-read-the-clock-and-a-generated-view-query-reads-the-instant-of-its-read` (TC-D1).

## Outcome

From the format named under Decisions, `instances: {where}` and an `affects:` entry's `where:` may order a `Timestamp` field against `now`, with the offsets a `when_subject:` predicate already takes. Every row of the selection is decided at the one instant the decision reads, the instant every other `now` of that decision reads (`predicates.md`, "A `Timestamp` against the current time": one command decision reads one instant). A command with no input and no subject can therefore select the rows that are due.

## Acceptance

Each test runs in 60 s or less.

1. Red first, `crates/specify/ess-domain/tests/set_effects.rs`: the model above validates at the new format and is refused below it naming the format; today it is `ESS-COMMAND-002` with the text quoted under Need.
2. The interpreter selects exactly the rows whose field orders against the decision's instant as the filter says, a row at the boundary included or excluded as the operator says, and an empty selection is an accepted answer with a count of 0.
3. Synthesis arranges rows on both sides of the boundary, one second either side, as it does for `when_subject:` over `now`, and the suite reads them back at the instant it holds for the step (`story:a-suite-fixes-the-targets-clock`).
4. `ess verify diff` reports a changed filter as it does today. The generated Rust, Go, Web and Clap targets and Entity Runtime lowering refuse the set effect by name as they do (`SetEffectUnsupported`), and the story states that the new operand is refused the same way and never read as another value.
5. `now` stays refused in an invariant and in the other places the grid refuses it, by name.
6. `website/docs/reference/predicates.md`, `website/docs/guides/specify/selection-effects.md` and `docs/design/language-grids.md` (Grid R, `now` column) say it.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A command that runs on a period, with no caller to send an instant and no subject, changes the rows that are due. The requester proposed no syntax.
2. **Class.** Gap: the rule "the rows past their due instant" is a domain fact that cannot be stated in the selection of a set effect, and the grid's own Target says the column is meant to open.
3. **Already expressible?** Partly, and not checked: a stamp on every row and a level step over a view that orders the stamp against `now`. The stamp needs the clock as a value (TC-D1, draft), and on the interpreted target the level step's view read has no clock today. A `when_related: {entity, where, …}` row-set guard reads `now`, but it guards the outcome; it does not select the rows the effect writes.
4. **Fit.** Cell: Grid R, row `instances:` / `affects:` `where:`, column `now`. The siblings in that row of the grid already read it: `when_subject:` and the row-set `where:` read `now` from `ess/22`, a view `filter:` from `ess/30`. The vocabulary and the offsets are theirs; the instant is the decision's one instant, so a guard and a selection of one outcome agree. Targets: validation, resolved IR, interpreter, synthesis, diff, docs, and the code targets by name.
5. **Second adopter.** A session service expires the sessions past their `expires_at`; a library returns the loans past their due date to the shelf; a queue releases the leases whose deadline passed.
6. **Cost.** One operand admitted in two positions, one source format by policy 2 (SN-D2), the interpreter's selection reads the decision's instant, a synthesis arrangement already written for the guards, docs. No new key.
7. **Considered.** (a) Change nothing: the stamp and level step idiom, which is unchecked on the interpreted target and needs TC-D1. (b) `now` in the filter: chosen. (c) A time step may fill a `Timestamp` input with its instant: a different construct, an input source for steps, waiting for a second requester (`story:a-command-value-may-read-the-clock-and-a-generated-view-query-reads-the-instant-of-its-read`, "Not decided here"); it would not serve a command that is not a step.

## Decisions

Accept as a generic feature: one cell of the `now` column. The downstream's model is not copied here.

- **SN-D1, the position.**
  - A (recommended): `now` in `instances: {where}` and in an `affects:` entry's `where:`, with the offsets of `when_subject:`. Costs the witness of a filter over rows at the boundary.
  - B: `instances:` only. Costs the same question again for `affects:`, one row of the grid.
  - C: change nothing. Fails closed; the sweep stays unchecked.
- **SN-D2, the format.**
  - A (recommended): the next source format opens with it (policy 2), or the newest open format if it is unreleased when this lands.
  - B: no format. Costs a document reading as refused with no format to say so.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/expression.rs` (the refusal quoted under Need, near line 2778) and `crates/specify/ess-domain/src/command/set_effects.rs` (the filter, which `docs/design/language-grids.md` cites at `set_effects.rs:1738-1757, 1766-1800`)
- inferred: `crates/verify/ess-conformance/src/interpret/execute/` (the selection), `crates/verify/ess-conformance/src/synthesize/` (the arrangement at the boundary)
- cited: `website/docs/reference/predicates.md`, `website/docs/guides/specify/selection-effects.md`, `docs/design/language-grids.md`
- tests: `crates/specify/ess-domain/tests/set_effects.rs`, `crates/verify/ess-conformance/tests/` (existing binaries)

## Source

A downstream, public, report of 2026-11-29 on ess 0.99.18, rechecked on 0.99.19. The probe above was written for this story.
