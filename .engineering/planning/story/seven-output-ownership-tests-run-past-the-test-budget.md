---
format: aep.planning-md/3
id: story:seven-output-ownership-tests-run-past-the-test-budget
kind: story
status: draft
title: The seven output-ownership tests of ess-cli each run under 60 s
summary: Seven ess-cli output_ownership tests take 151-382 s each alone on the development host and are killed at the 60 s per-test bound; CI runs them only where no 60 s bound exists
tags:
- tooling
relations:
- serves: vision:O2
scope:
- confidence: cited
  path: crates/edge/ess-cli/tests/output_ownership.rs
- confidence: cited
  path: crates/edge/ess-cli/tests/output_ownership_adversary.rs
- confidence: cited
  path: crates/edge/ess-cli/tests/output_ownership_correction.rs
revision: 5
---
## Problem

Seven `ess-cli` tests of the `output_ownership` test files take 151 to 382 s each when run alone
on the development host (measured 2026-11-30). The organization budget is 60 s per test. Locally
the runner kills each at 60 s and they fail, so every `ess-cli` gate run on the host fails on them.
CI runs them only in the macOS `Output ownership` witness jobs (`ci.yml`), which carry no 60 s
bound, so the overrun is invisible there.

## Outcome

Each of the seven tests ends in under 60 s on the development host, or the expensive step they
repeat is made once and shared (the organization rule "An expensive product is made once, never per
test": a committed generated file with a digest of its sources, or one shared fixture built once
per run). The macOS witness jobs keep running them and gain the same 60 s bound.

## Decisions

None yet.

## Scope

- `crates/edge/ess-cli/tests/output_ownership.rs`
- `crates/edge/ess-cli/tests/output_ownership_adversary.rs`
- `crates/edge/ess-cli/tests/output_ownership_correction.rs`
- `.config/nextest.toml` and `.github/workflows/ci.yml` (the witness jobs' bound), if the fix needs them

## Out of Scope

- Raising a timeout or removing a test: the rule says neither is a fix.
- The other `ess-cli` slow tests; `story:the-test-step-meets-the-test-budget` holds them.
