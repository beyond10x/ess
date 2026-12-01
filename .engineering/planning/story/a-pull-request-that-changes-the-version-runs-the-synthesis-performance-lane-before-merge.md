---
format: aep.planning-md/3
id: story:a-pull-request-that-changes-the-version-runs-the-synthesis-performance-lane-before-merge
kind: story
status: active
title: A pull request that changes the workspace version runs the synthesis performance lane before it merges
summary: A release run failed the synthesis performance lane after a green merge; a version-changing pull request now runs it with the release's inputs and thresholds, and Gate requires it
tags:
- tooling
relations:
- serves: vision:O2
scope:
- confidence: cited
  path: .github/workflows/ci.yml
- confidence: cited
  path: .github/workflows/perf.yml
- confidence: cited
  path: AGENTS.md
- confidence: cited
  path: crates/edge/ess-xtask/tests/ci_lanes.rs
- confidence: cited
  path: docs/design/performance-tracking.md
revision: 9
transitions:
- {from: "draft", to: "proposed", at: "2026-12-01T02:37:00Z", actor: "human:timo", revision: 8, correlation: "operator-order-2026-12-01-0330-cet-file-a-story-and-do-it-with-0.99.27"}
- {from: "proposed", to: "active", at: "2026-12-01T02:37:00Z", actor: "human:timo", revision: 9, correlation: "operator-order-2026-12-01-0330-cet-file-a-story-and-do-it-with-0.99.27"}
---
## Problem

Release run 46548927353 for tag 0.99.26 failed its job `perf / Synthesis performance` after pull
request 868 had merged green. Two inputs regressed against the last release: `agenticspec-blocks`
took 3.44 times the time per scenario of 0.99.25 and `agenticspec-system` 3.21 times. The
synthesis performance lane (`.github/workflows/perf.yml`) ran only in the release run, so the
regression was found after the merge, with the version already chosen, and the release stopped.

## Outcome

- A pull request whose head changes the workspace version runs `perf.yml` with the inputs and the
  thresholds the release run uses (`perf/benchmarks.yaml`, `cargo xtask perf synth --compare`
  against the last release and the floors).
- `Gate` requires that run: a version-changing pull request cannot merge while the lane is red or
  did not run.
- Every other pull request skips the lane and logs why (the version is unchanged), so the
  ruleset's required check still reports.
- The decision "this head changes the workspace version" is written once, in the workflow.

## Acceptance

Cases in `crates/edge/ess-xtask/tests/ci_lanes.rs`, run against canned inputs for the decision and
against the workflow text for the wiring:

- a head that changes `[workspace.package] version` in `Cargo.toml` starts the lane with the
  release's inputs and thresholds;
- a head that leaves the version unchanged skips it and the log names the reason;
- `Gate` fails when the lane failed on a version-changing pull request and passes when it was
  skipped for an unchanged version;
- an error in reading the version decides "changed", never "unchanged";
- the existing case `the_synthesis_performance_lane_holds_release_candidates_and_nightly_runs_to_the_last_release`
  still holds for the other triggers.

## Scope

- `.github/workflows/ci.yml` (the decision step and `Gate`)
- `.github/workflows/perf.yml` (the trigger and its `if:`)
- `crates/edge/ess-xtask/tests/ci_lanes.rs`
- `docs/design/performance-tracking.md` (the lane's section)
- `AGENTS.md`, section Gate (one paragraph naming the new requirement)

Branch: `ci/perf-lane-on-version-bump-pull-requests`.

## Out of Scope

- The cause of the two regressions. It is a separate defect with its own story.
- Changing a threshold in `perf/benchmarks.yaml`.
- The ruleset: which checks are required is the owner's.
