---
format: aep.planning-md/3
id: story:synthesis-time-does-not-grow-with-each-row-set-refusal-whose-filter-tests-that-a-related-row-does-not-exist
kind: story
status: draft
title: Synthesis time does not grow with each row-set refusal whose filter tests that a related row does not exist
summary: Synthesis of a command with several row-set refusals took twice as long per refusal since 0.99.8 (925 scenarios in 24 s on 0.99.7, no finish at 900 s on 0.99.21); fixed on fix/row-set-count-search, shipping as 0.99.23
tags:
- conformance
- defect
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:synthesis-time-on-large-specifications-after-0-97-3
- informed_by: story:a-row-set-branch-s-search-arranges-the-rows-of-a-selector-once-per-distinct-prefix-of-counts-not-once-per
- informed_by: story:a-row-set-branch-s-search-does-not-arrange-a-combination-of-counts-that-provably-cannot-take-the-branch-and
revision: 1
---
## Finding

A downstream, public (a specification of reusable blocks, reported 2026-11-29 on 0.99.19), synthesizes 925 to 931 scenarios in 24 to 27 s on 0.99.2 to 0.99.7 and does not finish on any release from 0.99.8: the run was killed at the pool's 10-minute limit on 0.99.19 (1,039 s when measured without the limit), ran out of a 12 GiB memory cap on 0.99.8, and had not finished at 900 s on 0.99.21 (3.2 GiB held). The release that did it is 0.99.8, whose first slow commit is `10c8356d23` (pull request 835), the commit named in `story:synthesis-time-on-large-specifications-after-0-97-3` (section "A slowdown from 0.99.8 on an adopter's specification"). It is a defect of the released tool: the extra scenarios that commit makes reachable are wanted, the time each costs is not. Accepted for fix on the host operator's order of 2026-11-29; a reproduced adopter defect is pending work (AGENTS.md § Hotfix).

## Evidence

Measured one synthesis at a time on one host, memory-capped at 12 GiB, `--jobs 4`, the same input throughout:

| release or commit | wall time | scenarios | peak memory |
|---|---|---|---|
| 0.99.7 and `77f1f6f9ba`, the parent of the first slow commit | 24 s | 925 | 5.0 GiB |
| `10c8356d23` (pull request 835) | out of memory at 76 s | none | 12 GiB cap |
| 0.99.19 | 1,039 s, measured without the pool limit | 972 | not recorded |
| 0.99.21 | not finished at 900 s | none | 3.2 GiB |
| the fix (`d282f52d8d`) | 47 s | 972 | 4.2 GiB |

A sweep of a part of the same specification by the number `k` of row-set selectors of one command that carry a not-exists related-row test, on 0.99.21 and on the fix:

| k | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| 0.99.21 | 30 s | 29 s | 32 s | 42 s | 115 s | 253 s | over 300 s |
| the fix | 24 s | 23 s | 23 s | 25 s | 28 s | 31 s | 36 s |

Time doubles and more with each such selector from the fourth on 0.99.21 and is nearly flat on the fix. A profile of 0.99.21 after about 30 s puts 67 to 88 % of the samples inside `row_set::prepare_with`, through `arrange_rows`, `Plan::arrange` and `row_set::arrange_row` into `arrange_toward_with`, the search for the creator of each arranged row or decoy.

## Cause

Before `10c8356d23`, every branch of the command behind its row-set refusals was refused early: the rows it needs were reached by no input. The commit makes them reachable, so each row-set selector of the command enters `row_set::prepare_with`, which tries a vector of counts per selector (`[1, 2, 0, 3]`, once per `forall` variant, at most 4,096 arrangements per branch) and, for each attempt, arranges its rows by a creator search. Two things repeat there:

- the creator search of one row is asked again, with the same arguments, in every attempt and under every count vector;
- once an attempt that gives rows to a selector another refusal of the branch needs empty has failed, every other attempt giving rows to that selector fails the same way, and each is still tried.

A neutral model reproduces it: a board of cards and of pins between them, one command refused by a rule per card kind (`Close` refused while a card of kind `K<n>` has no pin labelled `L<n>` to it), the filter of each rule carrying a not-exists related-row test, and one refusal needing the board empty. On that model two more rules triple the rows searched.

## Outcome

Synthesis of a command with several row-set refusals whose filters test that a related row does not exist takes time that grows with the number of distinct questions it asks, not with the number of refusals: a creator search asked under the same arguments is answered from memory, and count vectors that give rows to a selector another refusal needs empty are not tried again after one has failed. Every suite keeps its bytes.

## Acceptance

Each test runs in 60 s or less.

1. Red first, `crates/verify/ess-conformance/tests/row_set_many_selectors_work.rs`, test `rules_beside_a_refusal_needing_no_rows_add_searches_linearly`: with the memo and the pruning off, the rows searched are 18,914 at two rules and 59,354 at four, 246 s for both in a debug build, and the test is red; on the fix they are 221 and 377, about 4 s, and the test is green.
2. The suite written for the reported specification by the fix equals the one 0.99.21 writes where both finish (the sweep points `k` from 0 to 5, one more part of the specification, a second specification and a third compared byte for byte); where 0.99.21 does not finish (`k` of 6 and the whole specification) it equals the suite of an earlier build of the fix. Against 0.99.7 the suites differ only by the scenarios `10c8356d23` made reachable (925 and 972 scenarios on the whole specification, 850 and 882 on the part of the sweep).
3. The reported specification synthesizes in under 60 s at `--jobs 4` on the measuring host (47 s) and holds under 5 GiB (4.2 GiB); the reporter's own run on the release that carries the fix is the check, and a time above 60 s there reopens this story with the measurement.
4. The byte pins of AGENTS.md and the slow lane pass with no table moved.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A command with several refusals over rows, each carrying a "no related row" test, must synthesize in time that does not grow with each further refusal. The reporter's figures (25 s on 0.99.7, no finish on 0.99.21) are evidence of the need; the specification is private.
2. **Class.** Defect of the released tool, with a bisected first slow commit: a regression in cost, not a missing construct.
3. **Already expressible?** Not applicable: no change of the specification is asked, and removing the guards removes the scenarios that are wanted.
4. **Fit.** The two repeats are in one module, the row-set strategy; the earlier fixes of this family (`story:a-row-set-branch-s-search-arranges-the-rows-of-a-selector-once-per-distinct-prefix-of-counts-not-once-per` and `story:a-row-set-branch-s-search-does-not-arrange-a-combination-of-counts-that-provably-cannot-take-the-branch-and`) share one arrangement per distinct prefix and drop impossible combinations; this one answers the creator search from memory and drops the combinations that failed behind a refusal that needs a selector empty.
5. **Second adopter.** Any specification with a command refused by several rules over rows of one related entity.
6. **Cost.** No format, no new key, no diagnostic. A memo in the synthesis (`prepare_memo.rs`), a pruning in the count search, a counter for the test.
7. **Considered.** Raise the 4,096 arrangement cap (hides the repeat and loses scenarios); change the order of the selectors (does not remove the repeat); a coarser memo key (risks a wrong answer: the key keeps everything the search reads).

## Decisions

None open. Accepted for fix by the host operator's order; the two changes of the Outcome are the fix.

## Delivery

The fix is committed and pushed (2026-11-29): branch `fix/row-set-count-search`, commit `d282f52d8d`; gate 14 of 14 steps (formatting, strict Clippy, the stamp, four byte-pin steps, the row-set tests, the work tests, `test-xtask`, the slow lane in 234 s, `release-check`). It ships as 0.99.23, prepared on `hotfix/0.99.23` (release commit `1c4233d914`, a merge of the 0.99.22 head into the fix; gate 17 of 17), with pull request 863 for it; not tagged when this was written. Not "released" until the release is public with its four archives and `SHA256SUMS`.

The slow lane of the fix took 234 s, over the 120 s step budget: that is `story:the-test-step-meets-the-test-budget`, which names it.

## Owed lines

Owed to the reporting downstream and to the host operator: this story's id and the release that brings the specification under 60 s (0.99.23 once it is published); not sent (the store step messages no session). The id is also owed to the reporter of the three subsets on 0.99.21 under `story:synthesis-time-on-large-specifications-after-0-97-3`, who is measured again on the same release.

## Scope

- cited: `crates/verify/ess-conformance/src/synthesize/row_set.rs` (`prepare_with`, `arrange_rows`, `arrange_toward_with`), `crates/verify/ess-conformance/src/synthesize/row_set/related_rows.rs`
- inferred: `crates/verify/ess-conformance/src/synthesize/prepare_memo.rs` (the memo), `crates/verify/ess-conformance/src/synthesize.rs`, `crates/verify/ess-conformance/src/synthesize/threads.rs`
- tests: `crates/verify/ess-conformance/tests/row_set_many_selectors_work.rs`; `crates/verify/ess-conformance/tests/fixtures/synthesis-sources.digest` (the stamp, rewritten by its test's write mode)
- `CHANGELOG.md`

## Source

A downstream, public, report of 2026-11-29: synthesis of its library of specification blocks from 0.99.8 on. Diagnosis (bisect, profile, sweep over the selectors) and fix are this repository's; the neutral model above was written for this story.
