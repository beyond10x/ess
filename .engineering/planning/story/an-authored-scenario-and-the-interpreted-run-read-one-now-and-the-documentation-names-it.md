---
format: aep.planning-md/3
id: story:an-authored-scenario-and-the-interpreted-run-read-one-now-and-the-documentation-names-it
kind: story
status: draft
title: An authored scenario and the interpreted run read one now, the documentation names it, and a literal on the other side is refused
summary: The interpreted target fixes now at 2026-09-27T00:00:00Z for authored scenarios while the authoring check accepts a later literal; the docs name no instant (two downstream reports)
tags:
- defect
- downstream-report
- issues-2026-11-28
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-verdicts
- informed_by: story:a-suite-fixes-the-targets-clock
revision: 4
---
## Outcome

One instant is `now` for an authored scenario, whether `ess verify conform author` (and `validate`, which runs the
same check on the listed scenarios) checks it or `ess verify conform run --target interpreted` runs it; the
documentation names that instant; and an authored act that sends a literal instant a `now` guard orders, from the
side of `now` the run will not be on, is refused when the scenario is authored, by name, instead of failing at
the run.

## Problem

A downstream scenario for a command guarded by `now` passes the authoring check and fails the run, or the other
way round, depending on the date written in the scenario. Two downstreams reported it, the second public, on
ess 0.99.2.

Reproduction (a minimal model, written for this story, run on `ess` 0.99.2 and 0.99.14 with the same result):
a `Pass` entity with a stored `expires_at: Timestamp`, a command `Redeem` whose first outcome is refused as
`Expired` when `when_subject: {predicate: expires_at <= now}`, and an authored scenario that issues a pass with
`expires_at: <X>`, redeems it as the next act, and expects `Expired`. The scenario's acts are dated
`2026-01-05T09:00:00Z` and `2026-01-05T09:00:01Z`. The run's verdict, by `<X>`:

| `<X>` | verdict on the interpreted target |
|---|---|
| `2026-01-15T08:00:00Z` | passed (refused as expired, although the act is dated 2026-01-05) |
| `2026-09-26T23:59:59Z` | passed |
| `2026-09-27T00:00:00Z` | passed |
| `2026-09-27T00:00:01Z` | failed |
| `2026-11-27T08:00:00Z` | failed |

So on the interpreted target `now` is `2026-09-27T00:00:00Z` for every authored scenario, whatever the acts'
`at:` say. The code: `now_offset.rs` `scenario_wall` returns `earliest_run()`, and `runner.rs`
`Runner::command_clock` reads that wall at each step. That instant is the one
`docs/design/current-time-guards.md` and `website/docs/reference/predicates.md` name for synthesis ("the day the
operand was implemented, and so no later than any run"), as the boundary beyond which a literal is on the other
side of `now` at every run.

Three places disagree:

- The authoring check `ESS-AUTHOR-041` (`authored.rs`, `at_every_run`) reads `now` from the same instant, so it
  refuses a scenario whose expected branch a past expiry contradicts. It accepts a literal instant after
  `2026-09-27T00:00:00Z` sent into a field a `now` guard orders, as undecided, because a guard over `now` is
  "decided only where it reads the same at every run" (`website/docs/guides/verify/author-scenarios.md`,
  "Expect the branch the input selects"). The run then decides it, at `2026-09-27T00:00:00Z`, the other way from
  the scenario's expectation, which is the failure above.
- The runner's `AdvancingClock` (`runner.rs`, `DEFAULT_START_MS`) starts at `2023-11-14T22:13:20Z` on another
  path of the same command, a third instant.
- `website/docs/reference/predicates.md` calls `now` "the moment the implementation handles the request" and
  `website/docs/guides/verify/mutation-audit.md` says a `now` guard "is decided at the instant of the step"; neither
  that page nor `website/docs/guides/verify/author-scenarios.md` names an instant for an authored scenario. A reader cannot know that `now` is a fixed
  date before every real run.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A scenario's author and the run must agree on what `now` is. Reproduction above. The reporters
   proposed no syntax.
2. **Class.** Defect: ESS contradicts its own documented semantics (the instant of the step) and its own authoring
   check (`ESS-AUTHOR-041` reads a different answer than the run gives).
3. **Already expressible?** An author can avoid a `now`-ordered literal by choosing a literal on the same side of `now` at every run (before the instant above). Whether an authored act can carry a `now_offset` the way a synthesized one does: I do not know. No idiom answers the documentation gap.
4. **Fit.** The clock of a suite step already exists as the target's capability beside `Clock`
   (`story:a-suite-fixes-the-targets-clock`, implemented); the fix names and aligns the instant, it adds no
   key. The Go, TypeScript and Rust runners read their own clock; the story states which instant each reads for
   an authored scenario.
5. **Second adopter.** Any authored scenario for a command with a `now` guard (an expiry, a notice period, a
   grace window); two downstreams have it.
6. **Cost.** A new `ESS-AUTHOR-*` refusal (or a widened `ESS-AUTHOR-041`), two documentation pages, tests. No
   format version if the authoring refusal applies to the scenario format as it stands; DC-D2 decides.
7. **Considered.** (a) Document the fixed instant only. (b) One clock for authoring and running, documented, with
   the authoring refusal (recommended). (c) The run takes `now` from the act's `at:`: it makes the authored
   instants the clock.

## Decisions

Accept as a defect fix; the choice of the clock is DC-D1.

- **DC-D1, the clock.**
  - A (recommended): `now` for an authored scenario is the one fixed instant `2026-09-27T00:00:00Z` at every
    check and every run, of the interpreted target; the documentation names it, and the story lists the instant each other runner reads. Costs nothing in behaviour, and an author
    must write instants relative to it.
  - B: `now` is the act's `at:`, advancing with the scenario. Costs a changed verdict for every authored scenario
    that relies on the fixed instant, and a format or suite version.
  - C: change nothing in behaviour; name the instant only. Fails closed on nothing: the contradiction stays.
- **DC-D2, the authoring refusal.**
  - A (recommended): a literal instant after the clock, sent into a field a `now` guard orders, is refused when
    the expected branch depends on which side of `now` it falls, naming the field, the instant and the clock.
    Costs a new refusal; a scenario that passes today with a literal that is on the expected side stays valid.
  - B: a warning only. Costs a contradiction that `validate` accepts and a run that fails.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Acceptance

Each case runs in 60 s or less.

1. Red first, a test over the model above in `crates/verify/ess-conformance/tests/`: the scenario with
   `expires_at: 2026-11-27T08:00:00Z` expecting `Expired` is refused when authored (today it validates and fails
   the run).
2. The scenario with `expires_at: 2026-01-15T08:00:00Z` stays valid and passes the run.
3. The authoring check and the interpreted run read one function for the instant (one definition in
   `now_offset.rs`), held by a test that fails when either reads another instant.
4. `website/docs/reference/predicates.md` and `website/docs/guides/verify/author-scenarios.md` name the
   instant and the rule; a docs check holds the instant written there equal to `earliest_run()`.
5. The runner's other default start (`DEFAULT_START_MS`) is named in the story's report as used or unused for an
   authored scenario; if it is used on a path that reaches an authored scenario, it is aligned.

## Scope

- cited: `crates/verify/ess-conformance/src/now_offset.rs` (`earliest_run`, `scenario_wall`)
- cited: `crates/verify/ess-conformance/src/runner.rs` (`Runner::command_clock`, `AdvancingClock`)
- cited: `crates/verify/ess-conformance/src/authored.rs` (`at_every_run`, `ESS-AUTHOR-041`)
- cited: `crates/edge/ess-cli/src/main.rs` (the interpreted target's clock)
- cited: `website/docs/reference/predicates.md`, `website/docs/guides/verify/author-scenarios.md`,
  `website/docs/reference/diagnostics.md`
- inferred: `docs/design/current-time-guards.md`, `CHANGELOG.md`

## Reports

- A downstream specification of a product, found while authoring scenarios for a command guarded by `now` (first report; its model is not copied here).
- A second, public downstream, a library of specification blocks, 2026-11-28, ess 0.99.2: the same contradiction between an authored scenario that validates and the interpreted run.

- The same public downstream, 2026-11-28, ess 0.99.14: the authoring check `ESS-AUTHOR-041` reads `now` from `2026-09-27T00:00:00Z`, and the interpreted runner starts its clock at `2023-11-14T22:13:20Z` (`runner.rs`, `DEFAULT_START_MS`), so no authored scenario for a command guarded by `now` passes both the check and the run. It is the third instant the Problem names, seen from a downstream's own model; acceptance row 5 holds it: the runner's other default start is aligned wherever it reaches an authored scenario.
- A downstream, 2026-11-29, ess 0.99.14 and 0.99.17: it observed the interpreter reading the real clock for a `now` guard, not the `at:` of the act. Not reproduced here, and the story's own reproduction shows another reading, the fixed instant `2026-09-27T00:00:00Z`, which is neither the real clock nor the act's `at:`. It is a further reading of the same contradiction: an author cannot know which instant `now` is.

## Owed lines

Owed to the downstream that reported the clock contradiction first: the version that carries the fix. Not sent: that session was stopped on 2026-11-28 22:21 CET and a message restarts a stopped session. The story is a draft and no release carries the fix, so there is no version to send; the state of the story went to the session on 2026-11-29 06:14 CET, when it was allowed to run again, with the 0.99.17 line.

## Requester input: a time step in an authored scenario, 2026-11-29

A downstream (2026-11-29, ess 0.99.18, rechecked on 0.99.19) adds evidence for DC-D1 from the other side: a component's time step never runs inside an authored scenario, because the interpreter counts its periods on the runner's clock and every act is decided on the clock of its step, not on the act's `at:`. Reproduced on a neutral model: two acts with `at:` values five minutes apart, a time step every 60 seconds, and the step's effect not there afterwards. The full report is the section "Reported: the clock of a step, 2026-11-29" of `story:a-component-declares-level-and-time-steps-that-validate-checks-and-the-interpreter-runs`, which carries the decision ST-D3.

What it changes here:

- DC-D1 A (one fixed instant at every check and run) leaves every act of a scenario on one instant, so a time step can never see a period pass in an authored scenario. DC-D1 B (`now` is the act's `at:` and advances) is the reading a time step needs. The choice is now between a fixed `now` and the need the steps story records, and ST-D3 A is decided with this one.
- The cost of B named above (a changed verdict for an authored scenario that relies on the fixed instant, and a suite version) stands. The report adds a cost of A: authored scenarios cannot exercise a model's time steps on the interpreted target.
- Acceptance row 5 (the runner's other default start, `AdvancingClock`'s 2023 instant) is the same split seen from the step: the time step reads the instant of the step's wall reading, whichever of the instants that is.
