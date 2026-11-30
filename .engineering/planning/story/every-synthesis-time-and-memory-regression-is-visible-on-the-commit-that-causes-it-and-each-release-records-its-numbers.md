---
format: aep.planning-md/3
id: story:every-synthesis-time-and-memory-regression-is-visible-on-the-commit-that-causes-it-and-each-release-records-its-numbers
kind: story
status: active
title: Every synthesis-time and memory regression is visible on the commit that causes it, with numbers, and each release records its numbers
summary: 'The owner''s order 2026-11-29: ess tracks its own performance, synthesis first; a benchmark set, cargo xtask perf synth, a committed history, a nightly lane, and a release gate on pinned public specifications that fails at 25 % over the last release or 2 times 0.99.2''s cost per scenario'
tags:
- external-request
- issues-2026-11-29
- test-budget
- tooling
relations:
- serves: vision:O2
- informed_by: story:synthesis-time-on-large-specifications-after-0-97-3
- informed_by: story:synthesis-time-does-not-grow-with-each-row-set-refusal-whose-filter-tests-that-a-related-row-does-not-exist
- informed_by: story:the-test-step-meets-the-test-budget
revision: 7
transitions:
- {from: "draft", to: "proposed", at: "2026-11-29T21:40:01Z", actor: "human:operator", revision: 2}
- {from: "proposed", to: "active", at: "2026-11-29T21:40:05Z", actor: "human:operator", revision: 3}
---
## Need

The owner, 2026-11-29 22:35 CET, typed in this repository's orchestrator session: "ess must start tracking its own performance, especiallyd the synthesiszing bits ...".

Synthesis time and memory regress, and the regression reaches an adopter before anyone here sees it. Today's evidence, all on public releases:

- A downstream specification went from 24 s on 0.99.7 to not finishing in 900 s on 0.99.8 through 0.99.21, from the commit that made a creator reachable beside a row-set refusal (`10c8356d23`, pull request 835). It was found by the adopter, then bisected by hand. The defect story is `story:synthesis-time-does-not-grow-with-each-row-set-refusal-whose-filter-tests-that-a-related-row-does-not-exist` (fix in 0.99.23, pull request 863).
- Another downstream went from 143 s and 202 s (0.99.13 era) to 711 s and over 900 s at 12 GiB on 0.99.21.
- 0.99.8 took a specification from 18-27 s to 158-245 s and 17.2 GB; 0.99.2 to 0.99.9 took another from 70 s to 319 s and 9.4 GB (`story:synthesis-time-on-large-specifications-after-0-97-3`, its sections of 2026-11-27 and 2026-11-28).
- A test went from 58 s to over 70 s on CI after a fix (`story:the-test-step-meets-the-test-budget`).

No workflow of this repository runs `ess verify conform synthesize` on a large specification (`git grep synthesize origin/main -- .github/workflows` finds nothing). The tests that guard each fix are work-bound tests on generic models written after the report; they hold the fixed path, and the next widening goes around them. The gate's test step must stay free of timing (`~/beyond10x/AGENTS.md`, "Tests stay fast"), so a measurement is its own lane.

Requester input, relayed by the operator session on 2026-11-29 and carried here as the requester's: the cost keeps coming back for three structural reasons: (1) no gate on synthesis cost for a large specification; (2) every release discards every adopter's synthesized cache, because the cache key holds the ESS version (see `story:ess-verify-conform-synthesize-keeps-a-cache-keyed-by-the-digest-of-its-own-inputs`); (3) every adopter builds its own cache one suite at a time and misses a case.

## Outcome

Every synthesis-time or memory regression of ESS is visible on the commit that causes it, with numbers, before a release; and each release records its numbers, so any two releases compare.

## Decisions

- Operator decision of 2026-11-29 (the operator session, on the owner's order, answering the requester's proposals): take A and C now, before further features. A is this story's release gate; C is the acceptance of `story:synthesis-time-on-large-specifications-after-0-97-3`; B (an ESS-owned cache) is filed separately and scheduled after A and C.
- The benchmark of the release gate is public specifications, pinned by commit: the public agent-specification repository of the organization (its `blocks/` directories and its whole system: a core and four packs), and the public organization-specification repository's `blocks/`. The repositories and their commits are named in the benchmark's manifest at implementation; this text describes them and does not copy them (a neutral model of the same shape stands in the per-commit set).
- Two lanes, two thresholds. The per-commit lane (nightly) compares `main` with the last release record on the neutral set at the thresholds of `cargo xtask perf synth --compare`. The release gate compares a release candidate with the last release on the pinned public specifications at the thresholds below.

## Acceptance

Implementation started on `feat/performance-tracking` on the owner's word (2026-11-29 22:35 CET); the items are what that branch is held to.

1. **Design page.** `docs/design/performance-tracking.md` states what is measured, on which inputs, where the numbers live, which lane runs it and what fails.
2. **A benchmark set of neutral inputs, committed.** The repository's examples that synthesize; neutral models of the shapes that regressed (the row-set model of `row_set_many_selectors_work` at its sizes; the input-refusals and linked-leaf models of `input_refusals_decided_once_work`); a few larger synthetic models each sized to run 10 to 60 s on a release build. The page says why each input is there.
3. **`cargo xtask perf synth` (Rust, in `ess-xtask`).** Runs a release `ess` over the set, one input at a time, and records per input: wall time, peak resident memory from the child's rusage, scenario and refusal counts and the suite digest; plus the ESS version, the commit, the host CPU count and its load. One JSON record per run. `--compare <old> <new>` prints per input the ratio and exits non-zero when time grows over ×1.5 and 60 s, or memory over ×1.3, or the suite digest changes where it must not.
4. **A committed history** (`perf/synthesis.jsonl`, one line per release, appended by `cargo xtask perf synth --record` in the release preparation); the page says how a release prepares it. Seeded with 0.99.7, 0.99.21, 0.99.22 and the head of `main` when it was written, from released archives checked against `SHA256SUMS`.
5. **The nightly lane.** The `schedule` run and `workflow_dispatch` measure `main` against the last release record and fail on a regression; a pull request may opt in by label. Not part of `Gate`, not in the test step, held in `ci_lanes.rs` like the other lanes.
6. **The release gate, a slow lane** (operator decision above). It synthesizes the pinned public specifications (the agent specification's `blocks/` directories and whole system, the organization specification's `blocks/`) with `--jobs 4`, and fails when:
   - time per scenario or peak memory rises more than 25 % over the last release's record, or
   - cost per scenario exceeds 2 times the cost per scenario of 0.99.2 on the same specification.
   Each release records the numbers of this run in the history. Cost per scenario is wall time over scenarios synthesized; a run of the gate names its host and load.
7. **A fast test (under 10 s) in the default lane** for the compare logic on canned records: both sides of each threshold, a suite digest change, a missing input; and the `ci_lanes.rs` case for both lanes.
8. Gate: `task fmt-check`, Clippy `-D warnings` on `ess-xtask`, `task ci-lint`, `task test-xtask`, the new tests. No synthesis runs in the test step.

Which release carries the gate: none yet. The pull request that merges the branch decides; the gate is part of the first release after it.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`. Not a language construct, so questions 4 and 5 do not apply.

1. **Need.** Cost regressions of the product are found by adopters. Evidence above.
2. **Class.** Gap in the repository's own gate: it checks bytes and work counts, never time or memory on a large input.
3. **Already expressible.** `story:the-test-step-meets-the-test-budget` bounds a test, not a product run; `story:synthesis-time-on-large-specifications-after-0-97-3` fixes the causes one at a time and holds them with work-bound tests. Neither measures a release against the last.
6. **Cost.** A slow lane and a nightly job on the runners; one committed file per release; no format change; no new authored surface.
7. **Considered.** Change nothing: the regression keeps arriving through adopters. Work-bound tests only: they guard the fixed path. Timing inside the test step: refused by the rule. Chosen: a measurement lane with a committed history.

## Related

- `story:synthesis-time-on-large-specifications-after-0-97-3` (accepted with a cost ceiling on the benchmark here; the pinned benchmark is its measurement).
- `story:synthesis-time-does-not-grow-with-each-row-set-refusal-whose-filter-tests-that-a-related-row-does-not-exist` (the regression this story's lane would have shown on `10c8356d23`).
- `story:the-test-step-meets-the-test-budget` (the rule that keeps timing out of the test step).
- `story:ess-verify-conform-synthesize-keeps-a-cache-keyed-by-the-digest-of-its-own-inputs` (B, after this story and its neighbour).

## Owed lines

Owed to the requester (the adopter whose request of 2026-11-29 asked for the gate): the id of this story and the release that carries the gate when it exists. Not sent from the store.

## Status

Moved draft, proposed, active on 2026-11-29 22:40 CET by the operator, as the acceptance of the owner's order of 2026-11-29 22:35 CET. Not delivered: the branch `feat/performance-tracking` holds the implementation in progress; no pull request, no release.
