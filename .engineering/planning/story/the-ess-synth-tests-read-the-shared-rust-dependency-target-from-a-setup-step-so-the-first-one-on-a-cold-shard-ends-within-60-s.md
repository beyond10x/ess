---
format: aep.planning-md/3
id: story:the-ess-synth-tests-read-the-shared-rust-dependency-target-from-a-setup-step-so-the-first-one-on-a-cold-shard-ends-within-60-s
kind: story
status: draft
title: The ess-synth tests read the shared Rust dependency target from a setup step, so the first one on a cold shard ends within 60 s
summary: The first ess-synth test that builds the shared Rust dependency target pays up to 44.7 s on a cold CI shard (run 46309980721); a setup step like task explore-lanes builds it once
tags:
- conformance
- defect
- test-budget
- tooling
relations:
- serves: vision:O2
- informed_by: story:the-test-step-meets-the-test-budget
revision: 1
---
## Finding

A budget defect of `story:the-test-step-meets-the-test-budget`. On a cold CI shard, the first `ess-synth` test that builds the shared Rust dependency target pays for building it: up to 44.7 s in one test (`adversary_related_guard_behaviour_pass1`, its Rust case), and 40.1 s in `emit_swap_served`, on CI run 46309980721 (2026-11-29, 20 cold shards). Sixteen `ess-synth` test files share that target. Every later test on the shard finds it built. The test is under 60 s with about 25 % margin, so a slower runner or one more dependency puts it over the bound; and the cost belongs to whichever test runs first, which is the per-test cost shape the organization's rule "Tests stay fast" names (an expensive product made inside a test).

The same shape was fixed for the explorer tests on 2026-11-30: three of them on one shard built their Go and TypeScript packages cold, side by side (54.7 s, 56.6 s and a kill at 60 s); a setup task, `task explore-lanes`, now builds the 26 packages once per run, keyed by the emitted sources, and the tests read them (35.3 s to 22.1 s for the three side by side on the build node; branch `integration/test-budget-1129`, commit `786440c447`). The Go test binaries of `ess-conformance` (at most 36.6 s) and the TypeScript output (no lock, each test compiles its own) have the same first-test shape and stay under 40 s.

## Outcome

The shared Rust dependency target of the `ess-synth` tests is built by a setup step before the tests run, in `build-tests`, the feature-off build, the test shards and `test-packages`, keyed by the sources it is built from (the emitted dependency manifests and lock), as `task explore-lanes` is. The tests read it; a test that finds it missing fails naming the task. No `ess-synth` test pays for the shared target.

## Acceptance

1. A task builds the shared target from an empty directory; a second run builds nothing; a changed input rebuilds it. `ci_lanes.rs` fails when a job that runs `ess-synth` tests lacks the step.
2. On a cold CI shard, `adversary_related_guard_behaviour_pass1`'s Rust case and `emit_swap_served` each end under 30 s, measured in the run and recorded here with the run id.
3. Without the variable that names the target, a test fails with a message that names the task.
4. The byte pins (`feasibility`, `adversary_related_guard_behaviour_pass1`, `http_binding_rust`, `served_codec_names`, `go`) compare the same bytes.
5. Every changed test runs in 60 s or less, the step in 120 s or less.

## Scope

- inferred: `Taskfile.yml` (a task beside `explore-lanes`), `.github/workflows/ci.yml` (the jobs that build or run `ess-synth` tests), `crates/edge/ess-xtask/tests/ci_lanes.rs`
- inferred: the `ess-synth` test helpers that build the shared Rust target (16 test files)

## Source

CI run 46309980721 of 2026-11-29, read while the explorer tests were given their setup step (2026-11-30).
