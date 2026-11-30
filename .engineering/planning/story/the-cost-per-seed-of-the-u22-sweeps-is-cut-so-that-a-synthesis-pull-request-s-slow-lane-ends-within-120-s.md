---
format: aep.planning-md/3
id: story:the-cost-per-seed-of-the-u22-sweeps-is-cut-so-that-a-synthesis-pull-request-s-slow-lane-ends-within-120-s
kind: story
status: draft
title: The cost per seed of the u22 sweeps is cut so that a synthesis pull request's slow lane ends within 120 s
summary: The seeded u22 sweeps are 63 % of the ess-conformance slow lane (573-822 s summed, 2.1-8.3 s of synthesis per seed); a seed draws different guards, so the premise that seeds only reorder one model is checked first
tags:
- conformance
- test-budget
- tooling
relations:
- serves: vision:O2
- informed_by: story:the-test-step-meets-the-test-budget
revision: 1
---
## Need

The seeded sweeps of `crates/verify/ess-conformance/tests/adversary_u22_pass1.rs`, `adversary_u22_pass2.rs` and `adversary_u22_pass3.rs` run in the slow lane and are most of its time. Measured on the build node on 2026-11-29 at 6 test threads (the width of a hosted runner is smaller): the three files add up to 573 to 822 s of the summed test time of the `ess-conformance` slow lane, 63 % of it (`pass1` 295 to 515 s, `pass3` 207 to 216 s, `pass2` 71 to 91 s), and the lane's step took 211 to 223 s against the 120 s budget of `story:the-test-step-meets-the-test-budget`. The cost is the product's synthesis of each seed's model: per seed the model is built in 0.04 to 0.4 s, synthesized in 2.1 to 8.3 s (27,000 to 66,000 guard-directed steps) and its reachability tabulated in 0.08 to 0.28 s. Decision D1 of that story (taken 2026-11-29) runs the sweeps only when the synthesis stamp differs from the base's, so a pull request that does not touch synthesis skips them; a pull request that does touch synthesis still runs them, at the cost above, and the sweeps are the reason its slow lane is over the budget.

## Premise to check first

The request is to share one synthesis across the seeds where the seed only changes the order of the model. In the three files read for this story a seed draws the guards themselves (`seeded_chain`, `mixed_chain`, `wide_chain`: the literals, the use of `not:` and the nested `any:` come from the seed's draw), so two seeds are two different models, not one model in two orders; one synthesis does not serve both. The first step is to find out which seeds, if any, are the same model up to an order of refusals (a canonical form of the model text decides), and how often the ranges the tests sweep overlap: the full range test of `pass1` (24 seeds) and its slice tests (1 to 5) and the short twin sweep seeds the others sweep as well, if the slow lane runs both.

## Outcome

The u22 sweeps synthesize each distinct model once per test run, and the cost of a model's synthesis in a sweep is cut where the product allows it, so that the `ess-conformance` slow lane of a pull request that changes synthesis, with the sweeps running, ends within 120 s at 6 test threads. No assertion is weakened: every reachable branch of every seeded chain still has its scenario, and each guard of the sweeps is still held by a mutation.

## Acceptance

Each test runs in 60 s or less.

1. The distinct-model count of each sweep is recorded here (the canonical form, the number of seeds, the number of models, the overlap between the full range, the slices and the short twin), and a test pins that two seeds of one model are synthesized once.
2. The slow-lane step of `ess-conformance` on a branch that changes a synthesis source, with the sweeps running, ends within 120 s at 6 test threads on the build node; the measured step and its ten slowest tests are recorded here.
3. The sweeps assert what they assert today: a mutant that drops a branch's scenario, one that reorders the refusals of a chain and one that changes a literal of a seed's guard each turn the sweep red.
4. Where the product's own cost per model is cut (the 27,000 to 66,000 steps per seed), the suites keep their bytes: the byte pins of `AGENTS.md` pass and no table moves.

## Fit review

1. **Need.** A pull request that changes synthesis must pass a slow lane within the budget; the sweeps are the largest share of that lane.
2. **Class.** Defect of the test budget (`story:the-test-step-meets-the-test-budget`), with a product cost under it: the sweeps are slow because the synthesis they call is, which `story:synthesis-time-on-large-specifications-after-0-97-3` covers for specifications.
3. **Fit.** Three ways, in the order of what they change: (a) synthesize each distinct model once (a memo on the canonical model text, in the test); (b) share work across the models of one sweep (the models draw from one input shape, so the arrangement of the inputs is the same and is computed once per sweep); (c) lower the per-model cost in the product. (a) changes no product code and is claimed by the premise above only where models repeat; (b) and (c) are product work with the byte pins as their check.
4. **Considered.** Halving the seeds (decision D1 C of the budget story: less coverage for the same code); moving the sweeps to a release-only lane (D1 B: a regression is found after the merge).

## Decisions

Draft, not architecture. Recommended: (a) first, measured; (b) and (c) only if (a) leaves the step over 120 s; taken on default if unanswered.

## Scope

- cited: `crates/verify/ess-conformance/tests/adversary_u22_pass1.rs`, `adversary_u22_pass2.rs`, `adversary_u22_pass3.rs`
- inferred: `crates/verify/ess-conformance/src/synthesize/` (if (b) or (c)), `crates/verify/ess-conformance/tests/fixtures/synthesis-sources.digest`
- tests: the slow lane, `task test-slow PACKAGES=ess-conformance`

## Source

The round 2 report of the test-budget defects, 2026-11-29: the slow-lane step of `ess-conformance` over 120 s at 6 test threads, and the decision D1 taken with it.
