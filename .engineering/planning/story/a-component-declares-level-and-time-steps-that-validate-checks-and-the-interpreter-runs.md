---
format: aep.planning-md/3
id: story:a-component-declares-level-and-time-steps-that-validate-checks-and-the-interpreter-runs
kind: story
status: draft
title: A component declares level and time steps that validate checks and the interpreter runs
summary: A component that acts on its own (a command run per row a view answers, a command run every period) has no declaration; the time form is partly a periodic binding, the level form has none
tags:
- downstream-report
- gap
- issues-2026-11-26
relations:
- serves: vision:O2
- informed_by: story:periodic-binding-trigger-contract
- informed_by: story:system-issued-command-is-awaited-not-driven
revision: 13
---
## Need

A downstream product has components that act on their own, in two forms, and the specification cannot say so. A level step: while a view answers rows, an actor runs a command (for each answered row). A time step: an actor runs a command every period. Wanted by the reporter, declared on the component:

```yaml
steps:
  - {form: level, view: <view>, command: <command>, actor: <actor>, every: <period>}
  - {form: time, command: <command>, actor: <actor>, every: <period>}
```

`validate` checks that the view and the command exist and that the actor may run the command and read the view, and the interpreter runs the steps. Today the product keeps the steps in a comment table and runs hand-written controllers in its simulator, so nothing checks the table against the model and the suite never exercises the loop.

The reporter's spelling above is theirs, one option below, not the outcome.

## What main does today (origin/main 14248d409e)

- A component declares what it owns, accepts and publishes, who reaches it, its command-line surface, naming, summary, settings and refs, and refuses any other key: `crates/specify/ess-domain/src/component.rs:119-165` (`RawComponentSpec`, `deny_unknown_fields`). It has no key for work it starts itself.
- A time step has a part of its meaning today as a periodic binding cause: `when: {periodic: {every: PT2S, anchor, first, cadence, overlap, missed, lifetime, cancellation, host: {owner, authority, eligibility, context_fields, read_fields}}}` with `invoke: {command}` (`docs/design/periodic-binding-triggers.md`, `website/docs/guides/specify/binding-context.md:50-85`, `crates/specify/ess-domain/src/binding.rs:166-243`). It names a component as `host.owner` and a command, takes the whole-second `Period` (`PT<seconds>S`), and is validated against the declared command and component. It names no actor; the interpreter does not run it: a periodic host's inputs "have not been supplied" and the answer is `unsupported` (`crates/verify/ess-conformance/src/interpret/bindings.rs:399`, `await_outcome.rs:213-217`).
- A command only the system issues is declared by grants: an actor with `system: true` and a command granted to no other actor (`docs/design/system-issued-commands.md`, ess/27, implemented). The design refuses a second key that names who issues a command: "grants stay the one place that says who issues a command, and no second key can disagree with them". A binding whose `invoke:` names such a command is refused as `conflicting_declaration`. The runtime awaits the system-issued command's outcome on an instance within `await_within:`; it does not run it.
- An actor reads a view where its `may:` names the view (`crates/specify/ess-domain/src/actor.rs:175-180`, `may_read`, from ess/22), so "the actor may read the view" is a check main already answers.
- No level form exists: nothing in `docs/design/` or the format starts a command from the rows a view answers. A search of the design pages and the store for `controller`, `reconcile`, `level`, `trigger`, `schedule`, `every`, `step` finds, for the time form, `story:a-binding-may-be-triggered-by-a-period` (archived, delivered as the periodic cause), `story:periodic-binding-trigger-contract` (implemented) and `story:a-periodic-binding-may-run-on-a-wall-clock-schedule` (draft, a different need: a wall-clock schedule); for the level form, nothing. The `controller` hits of the store are other things (`story:a-view-answers-a-request-not-only-a-model`, `story:review-execution-recovery-design`).

## Decisions

Open, lettered. The form is open. Recommended: C.

- D1, the declaration.
  - A: the reporter's form: a component key `steps:` naming view, command, actor and `every`. Cost: a second place that names who runs a command, beside grants (the rule above), checked for consistency; a second spelling of a period cause beside the periodic binding; a format step.
  - B: no key on the component. The time step is the periodic binding that exists; add one new binding cause, a level cause naming a view, so that a binding says what starts a command (an event, a period or a view's rows); the actor is the system actor the command is granted to. Cost: the periodic binding stays a binding with its host contract, which is heavier than the reporter's line; no component-level listing.
  - C: the component lists its steps in the reporter's spelling (`form`, `view`, `command`, `every`), and the actor is the one actor the command is granted to as a system actor, not named a second time; the compiler lowers a time step to the existing periodic cause (reusing `Period` and its validation) and a level step to a new level cause, so there is one meaning and one projection set; a command granted to several actors needs the actor named, and then validate checks it is among the grants. Cost: a format step and the lowering; the checks the reporter asked for hold (view and command exist, the actor may run the command and read the view).
- D2, what a level step passes to its command. A: one run per answered row, each command input filled from the row's field of the same name and type, with the identity input the row's identity; refused at validate where an input has no such field. B: one run per evaluation, no inputs from the row, every input of the command supplied or `Optional`. Recommended: A.
- D3, how the interpreter runs steps. Steps run after each command of a scenario, in the declaration order, until no level step's view answers rows, or until a bound named in the format is reached, which is a named refusal and never a silent stop; a time step runs once per elapsed period of the scenario's clock (`story:elapsed-time-claims`), not on wall time. Recommended as written.

- D161 = C/yes/yes (the operator session, 2026-11-26): D1 = C, the component lists its steps in the reporter's spelling and the actor is the one actor the command is granted to as a system actor; the two further answers are "yes", read as D2 = A and D3 as written, the recommended options. Built on pull request 842 (open).
- D162 = A (the owner, 2026-11-26 15:5x, relayed by the operator session): the steps unit, its dependents and batch 10's units are delivered as one pull request from `weft/steps-2026-11-26`, which is pull request 842; open, not released.

## Acceptance

- At the new source format `ess specify validate` exits 0 on a component with one level step and one time step, and refuses: a view or a command that does not exist (`undeclared_reference`, the declared names in the hint); an actor that may not run the command, or may not read the view (`conflicting_declaration`, naming the grant that is missing); a period that is not a valid `Period` (the `Period` parse refusal, unchanged); a level step over a command with an input no row field fills (`type_mismatch` or `missing_declaration`, naming the input).
- Below the new format each key is refused as `unsupported_format_version` naming it; the compiled IR of a model with no step keeps its bytes.
- The interpreter, on a generated model, runs a level step until its view answers no rows and the model's views and rows after it are those the declared steps give; a time step runs once per period of the scenario's clock; a level step that never empties its view ends in the named refusal of D3, under the 60 s bound of one test.
- Synthesis writes a scenario for each step or names a refusal for it; generated Rust and Go either run the step or refuse it by name; `ess verify diff` reports an added, removed or changed step.
- `docs/design/` has a page for the construct, and `website/docs/reference` lists the keys.

## Fit review

1. Need, apart from the syntax: a system that acts on its own (a loop that works the rows a view shows, a sweep that runs every period) is a domain fact the component cannot state, so the suite never exercises it and a hand-kept table drifts from the model. Reporter's proposal: `steps:` on a component, as above.
2. Class: gap. The time form is partly expressible (periodic binding); the level form is not.
3. Already expressible: only the time form, as a periodic binding with a host contract and a system actor; that leaves the actor unnamed in the binding, the interpreter unable to run it, and no level form. An idiom that moves the loop into a hand-written controller moves a checked figure out of the specification, so it is no answer (policy 1, `docs/design/generic-language-features.md`).
4. Fit: grid R (what can be read where) admits a view's rows as a source in a command's position only as input; a level step opens a new row, "a view's rows start a command", and the siblings (bindings, events) must say the same or refuse by name. It reuses `every` and `Period`, the `system: true` actor and the grants as the one place that says who issues a command. Every target handles it or refuses it by name: Rust, Go, TypeScript, the interpreter, `ess verify diff`, the entity runtime, generated docs, synthesis.
5. A second adopter, brand-free: a job queue whose worker runs a `Lease` command for each row of a `pending` view; a cache whose sweeper runs `Expire` every minute.
6. Cost: a source format (the next open one), a new binding cause or component key, new checks on existing codes, an IR carrying a step, a diff classification, and for the interpreter a loop with a bound.
7. Considered: change nothing (rejected: the table stays a comment); A, B, C above, and for the time form only, the periodic binding as it is.

## Scope

- `crates/specify/ess-domain/src/component.rs`, `binding.rs` and `binding/periodic.rs`, `actor.rs`.
- `crates/specify/ess-compiler/src/ir.rs`, `resolve.rs`.
- `crates/verify/ess-conformance/src/interpret/`, `synthesize/`.
- `docs/design/` (new page), `website/docs/reference/`.

## Status

Pull request 842 (https://github.com/beyond10x/ess/pull/842, "feat: component steps, and batch 10's units") is open and not delivered (2026-11-27): red test `e7df708f0e` and fix `b6991cb9de` for component steps; the pull request also carries the open-format batch of `ess/38` and the story of the comparison over an absent Optional field. Delivery form D162 A. Not in any release.

## Authored scenarios and system-issued commands, 2026-11-28

A downstream consumer asks (2026-11-28, ess 0.99.14) for authored scenarios that exercise commands the system issues itself, and reads the authoring refusals `ESS-AUTHOR-044`, `ESS-AUTHOR-045` and `ESS-AUTHOR-046` as the obstacle. Assessed with `.agents/skills/assessing-external-requests/SKILL.md`; decision: decline the driven form with the released idiom, and take the step-effect part into this story.

- **Released today: the awaited form.** An authored act that names a system-issued command and no actor is read as the system's own step. It compiles to `await_outcome` for an accepting or external outcome and to `expect_not_issued` for a refusal outcome, its `input:` is the stated, partial input, and the identity input is required (`docs/design/system-issued-commands.md`, "Every lane", row "authored"). The three codes refuse the forms that cannot be that: `ESS-AUTHOR-044` an act that sends such a command as a system actor, `ESS-AUTHOR-045` an awaited act that names no record, `ESS-AUTHOR-046` a refusal act that claims what only an issued command answers (`website/docs/reference/diagnostics.md`).
- **Refused by design: driving a system-issued command with inputs the author chooses.** The design page decides "Every input of a system-issued command is decided by the system" (`docs/design/system-issued-commands.md`, "Inputs: decided and minted"), and names the alternative it rejected, "authored scenarios only (an author marks steps as awaited)", as insufficient for synthesis, not as a form to add for authors. A caller cannot be the system, so a driven act names a non-system actor and is checked as a grant refusal.
- **What this story takes.** The `steps:` of `ess/38` (on `main`, unreleased) run after each command a scenario sends, on the interpreted target, with the inputs read from a view row or none (`docs/design/component-steps.md`); they run steps, not chosen inputs. An authored scenario that sends a command and then reads a view therefore already sees the steps' effect on the interpreted target. What is missing, and is acceptance of this story: a documented authored form that states the step's effect (`await_outcome` on the step's command, reached through a step rather than only through a command the scenario sent), and an authored scenario of a time step that states the period it advances.
- Decision recorded for the requester: the driven form is declined with the awaited idiom; the step form joins D3 of this story. No new story: the findings are covered by this feature.

## Delivery

0.99.18 is in release (2026-11-29): prepared as pull request 857 (`release/0.99.18`, preparation commit `660e0a0661`, gate 6/6 on 2026-11-29 04:26 CET); the tag does not exist yet and the release is not published when this was written (2026-11-29 06:30 CET). Format `ess/38` carries `components[].steps:` (`{form: level, view, command, actor, every}` and `{form: time, command, actor, every}`), the interpreted target runs them after each command (level steps in rounds until no view answers a row, ended at `STEP_ROUNDS` 64 as an unsupported answer naming the bound and the views), `ess verify diff` reports `component/<name>/step-added`, `step-removed` and `step-changed` from `ess-diff/24`, and synthesis and every generator target refuse a step by name (`step_loop_deferred`). Pull request 842 of the Status above was closed, folded into pull request 850.

0.99.18 is released (2026-11-29 08:23 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.18 with four archives and `SHA256SUMS`, authored by the organization bot. Pull request 857 was merged as `ed2a5f51c4` and the tag was pushed on that commit. The line above that says the release is in preparation states what was true before this one.

## Reported: a level step whose command refuses its row, 2026-11-29

A downstream (2026-11-29, a build of `main` with `ess/38`, a scale-refusal case) has a level step whose command refuses a row it was sent for: the row stays in the view, the step sends the command again each round, and the interpreter stops after 64 rounds (`STEP_ROUNDS`) with an unsupported answer naming the bound and the views. The behaviour is what the Delivery above states and D3 above chose ("until a bound named in the format is reached, which is a named refusal and never a silent stop"). What the report shows is the model's duty: the view a level step reads has to stop answering a row once the command has been sent for it, and nothing says so in the documentation.

Decisions, open, lettered:

- **ST-D1, a row the command refuses.**
  - A (recommended): documented, no behaviour change: `docs/design/component-steps.md` and the reference say that a level step's view must drop the rows its command refuses, or the run ends at the bound as an unsupported answer; the answer names the view and the command. Costs a page and a test that holds the sentence; fails closed.
  - B: a defect of the interpreter: a level step sends its command at most once per row per scenario step, and a refused row is not retried within that step. Costs the retry a model may mean (a row refused now and accepted after another row changed); `ess/38` is not published yet, so no pinned consumer reads the key.
  - C: `validate` refuses a level step whose view cannot be shown to drop the row the command acts on. Costs a prover for views, and refuses models the interpreter would run.
- Recommended: A. Not architecture; taken on default if unanswered.

Acceptance for A: the reference page names the rule in one sentence; a test in `crates/verify/ess-conformance/tests/` runs a level step whose command refuses its row and holds the answer (the bound, the view, the command), under 60 s.

## Reported: generated code runs no step, 2026-11-29

The same downstream, reading 0.99.17 and `main`: only the interpreter runs steps; synthesis writes no scenario for a step and every generator target refuses it as `step_loop_deferred`, so a model whose components act on their own can be checked in the interpreter and cannot be generated. The Delivery above states that refusal; no story exists for a generated target running a level or a time step (a search of the store on 2026-11-29 found none). The report is the first for it. It is recorded here, the story that owns the steps and their refusal by every target, until a story for generated steps is filed from a downstream that adopts them in a generated target.

## Owed lines

Owed to a requesting downstream (G3 of its report of 2026-11-28, the steps part of authored scenarios for system-issued commands): the release line when `ess/38` steps are published. Not sent: that session was stopped on 2026-11-28 22:21 CET and a message restarts a stopped session. 0.99.18, which carries the steps, is in release and not published when this was written (2026-11-29 06:30 CET).

## Requester input on ST-D1: a second report, 2026-11-29

A second downstream report of the same stop (2026-11-29, ess 0.99.18), reproduced on the released binary on a neutral model: a job entity with a `size`, a level step over a view of the jobs that wait, and a step command whose branch `when_subject: {predicate: size > 5}` refuses the row and leaves it waiting. One authored scenario sends a job of size 10. The run answers `unsupported` with "cannot expose running the level steps: the level steps ran 64 rounds (STEP_ROUNDS) and <view> still answer rows", and `ess verify conform run` exits 1.

What the report adds to ST-D1:

- The consequence it names is a model restriction: a step command cannot have a refusal branch for a row that stays in the view, so a row that is not ready yet (a stored condition not met, a related row not there) cannot be told apart from a row the step can never serve. The model either drops the branch, which moves the check out of the command, or runs into the bound.
- The ask is one of two: a refused row drops out of the round (ST-D1 B), or the documentation says the stop is intended (ST-D1 A). It does not ask for C.
- The report also shows that `unsupported` counts against the run: a scenario that ends at the bound makes `conform run` exit 1, so A is not a silent documentation point for an adopter whose suite gates on the exit status; the page's sentence has to say that the run fails, not only that the answer is `unsupported`.

The recommendation stays A on default until the question is answered; the choice between A and B now has two requesters' evidence. Acceptance of A gains: the sentence names the exit status of `conform run`.

## Reported: a step's emitted events are not counted on the scenario step that triggered the round, 2026-11-29

A downstream (2026-11-29, ess 0.99.18) states that the events a step's command emits do not count toward the scenario step that triggered the round, so `events:` of that step cannot see them. Reproduced on the released binary on a neutral model (a job submitted by one command; a level step that leases it with a second command that emits `Leased`): the scenario step that sends the submit and claims `events: [Submitted, Leased]` fails with `event queue.job.Leased published` expected and only `queue.job.Submitted` observed, although the step ran (a view of leased jobs, asserted after the same scenario step with `contains:`, holds the row and passes). Nothing in `docs/design/component-steps.md` says whether a step's events belong to the triggering step, so this is a gap in the documented meaning, not a contradiction of it.

Where it comes from (origin/main `ed2a5f51c4`): `run_step` in `crates/verify/ess-conformance/src/interpret/steps.rs` ends in `self.decide(&request, &mut instant).map(drop)`, so the outcome and the events of a step's decision are discarded.

The need, apart from the spelling: what a system does by itself after a command is part of that command's consequences, and a scenario that cannot claim it cannot check the loop it was written to exercise. It is the second half of the authored need the "Authored scenarios and system-issued commands" section took into this story (the step's effect stated in an authored scenario); that section asks for an `await_outcome` form, this report asks for the claim to be available on the step that caused it.

Decisions, open, lettered:

- **ST-D2, whose events a step's command emits are.**
  - A (recommended): they belong to the scenario step that triggered the round, after that step's own events and in emission order, for `events:`, `no_events:` and the captured identities; a time step's events belong to the scenario step whose clock advance ran it. One meaning for every claim of the step; no new key. Costs a change of what existing claims see (a `no_events:` of a step with a level step can now fail), which touches only models that declare steps, and `ess/38` is published in 0.99.18 only. How the events of a binding a step's event triggers count is not known to this section; the red test reads it and the answer is written into the page.
  - B: a separate authored form names the step's events (the `await_outcome` form of the section above) and the triggering step's events stay its own. Costs a second spelling and a scenario that has to name the step it expects.
  - C: change nothing; document that a step's events are not observable by `events:` and that the view is the way to see the effect. Fails closed; leaves the loop's events unchecked.
- Recommended: A. Not architecture; taken on default if unanswered. The synthesis and generator halves stay with the story (`step_loop_deferred`); this decision binds the interpreter and the authored claim only.

Acceptance for A: a test in `crates/verify/ess-conformance/tests/` runs the model above, claims `events: [Submitted, Leased]` on the submitting step and passes, and fails when the claim names an event the step's command does not emit; a `no_events: [Leased]` on the same step fails; both under 60 s. `docs/design/component-steps.md` states whose events a step's command emits are.

## Reported: the round-limit message names every level view, 2026-11-29

A downstream (2026-11-29, ess 0.99.18) states that the stop at `STEP_ROUNDS` lists every level view, not only those still answering rows. Reproduced on the released binary on a neutral model with two level steps, `PendingJobs` over jobs that wait and `LeasedJobs` over jobs that were leased, and one scenario that sends a job whose step command is refused: only `PendingJobs` answers rows (no job is leased), and the answer is "cannot expose running the level steps: the level steps ran 64 rounds (STEP_ROUNDS) and `queue.job.PendingJobs`, `queue.job.LeasedJobs` still answer rows".

That contradicts the page this story owns: `docs/design/component-steps.md`, "The interpreter", item 3, says the answer names "the bound and the views that still answer rows". It is a defect of the message, not a design question: no decision is needed, and the fix is in the interpreter's step loop (`crates/verify/ess-conformance/src/interpret/`), where `run_level_steps` builds the list from every level step's view (`names`, after the loop) and keeps no record of which views answered a row in the last round.

Acceptance: a test in `crates/verify/ess-conformance/tests/` runs the model above and holds the message: it names `PendingJobs` and not `LeasedJobs`; a second case where both views answer rows names both; both under 60 s. It shares the model with the test of ST-D1 A and ST-D2 A and builds on the same file.

## Reported: the clock of a step, 2026-11-29

A downstream (2026-11-29, ess 0.99.18, rechecked on 0.99.19) reports that a time step never fires inside a scenario. Reproduced on 0.99.19 on a neutral model, and a second finding beside it.

**The time step reads the runner's clock, not the scenario's `at:`.** The model: a job entity with a `size`, a command `Submit`, a command `Sweep` with no input that moves every waiting job (`instances: {where: size >= 0}`), a view of the expired jobs, and a component with `{form: time, command: Sweep, actor, every: PT60S}`. One authored scenario sends `Submit` at `at: 2026-01-05T09:00:00Z`, sends `Submit` again at `at: 2026-01-05T09:05:00Z`, and asserts that the view of expired jobs holds the first job. `ess verify conform run --target interpreted` passes both acts and fails the view: "the view holds no rows". Five minutes of `at:` passed and no period of the step ran.

Where it comes from (origin/main `606d0f6a06`): `run_time_steps` in `crates/verify/ess-conformance/src/interpret/steps.rs` counts whole periods between the instant of the scenario's first command decision (`step_origin`) and the instant of the current one, both read from the target's command clock. `ess verify conform run --target interpreted` hands the target the runner's command clock, the one wall reading the runner takes for each step (`crates/verify/ess-conformance/src/runner/step_instant.rs`, `interpret.rs` "Where the current time comes from"), and the acts' `at:` values are not what it reads. Between two acts the elapsed time is the runner's own, never a period. The decision D3 above says a time step runs "once per elapsed period of the scenario's clock (`story:elapsed-time-claims`), not on wall time", and `docs/design/component-steps.md` says "the scenario's clock" without saying what the scenario's clock is: an authored scenario has no other clock than its `at:` values, so in an authored scenario the interpreter runs no time step at all. The suite's own tests of a time step hand the target a clock they advance, so the step is tested and the path a scenario takes is not.

This is the question the story `story:an-authored-scenario-and-the-interpreted-run-read-one-now-and-the-documentation-names-it` decides in its DC-D1 (what `now` is in an authored scenario): its recommended A, one fixed instant for every check and run, leaves every act on one instant, so elapsed time is zero for a time step by construction; B, `now` is the act's `at:` and advances with the scenario, is the reading a time step needs.

Decisions, open, lettered:

- **ST-D3, the clock a time step counts.**
  - A (recommended): the act's `at:` is the scenario's instant, for a `now` guard and for the time step's period count alike (DC-D1 B of the story above); a time step runs once for each whole period between the first act and an act, and the page says so. Costs a changed verdict for an authored scenario that relied on the fixed instant (DC-D1's own cost), and decides DC-D1 with this one.
  - B: keep DC-D1 A's fixed `now` and count a second measure for time steps, the difference of the acts' `at:`. Costs two readings of time in one scenario.
  - C: document that a time step does not run in an authored scenario, and that the generated suites hold it with a clock the suite advances. Fails closed; leaves the time step unchecked where an author writes a scenario.
- Recommended: A, decided with DC-D1. Not architecture; taken on default if unanswered.

Acceptance for A: a test in `crates/verify/ess-conformance/tests/` runs the model above and passes the view claim, with a second case whose acts are less than a period apart and asserts the sweep did not run; both under 60 s. `docs/design/component-steps.md` names the clock.

**A level step reads its view with no clock.** The same model with a level step over a view whose `filter:` orders a field against `now` (`due_at <= now`, admitted from `ess/30`) and a command that moves the row it is given: the first `Submit` of an authored scenario ends as unsupported, "cannot expose interpreted view: the model does not determine a complete typed view observation". The same model without the `now` conjunct passes. `run_level_steps` in the same file reads each level view through `views::query(…, None)`, and `views.rs` reads a filter over `now` as Unknown, so unsupported, "without one" (its own comment). The page says a step's command reads the clock once (`component-steps.md`, "A step's command is a decision like any other"); the view read that selects its rows does not read one. It is a defect of the interpreter, not a design question: the read takes the instant of the command decision that started the round, the one instant that decision read.

Acceptance: a test in `crates/verify/ess-conformance/tests/` runs a level step over a view filtered `due_at <= now`, with one row on each side of the instant and holds that only the due row is sent to the command; under 60 s. It matters beyond this page: it is the second half of the idiom (a stamp, a view ordered against `now`, a level step) that `story:a-command-value-may-read-the-clock-and-a-generated-view-query-reads-the-instant-of-its-read` and `story:a-set-effect-s-filter-may-order-a-field-against-now-the-instant-of-its-decision` name as the way to a sweep today.
