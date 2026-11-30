---
format: aep.planning-md/3
id: story:synthesis-time-on-large-specifications-after-0-97-3
kind: story
status: active
title: 'Synthesis time on large specifications: 0.97.3 took the largest known one from 2,159 s to 719 s, the way to 300 s is open'
relations:
- serves: vision:O2
scope:
- confidence: cited
  path: crates/generate/ess-gen/src/provenance.rs
- confidence: cited
  path: crates/specify/ess-domain/src/spec.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/aggregate/contrast.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/caller.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/created_memo.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/disclosure.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/first_kept.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/made.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/model_memo.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/ordered_head.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/related_guard.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/row_set.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/run_memo.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/seeds.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/shorthand.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/synthesize/subject_fact.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/witness_memo.rs
- confidence: inferred
  path: crates/verify/ess-conformance/tests/fixtures/stored-rows-decided-once.yaml
- confidence: inferred
  path: crates/verify/ess-conformance/tests/fixtures/synthesis-suite-bytes-table.tsv
- confidence: inferred
  path: crates/verify/ess-conformance/tests/stored_rows_decided_once_work.rs
revision: 43
transitions:
- {from: "draft", to: "proposed", at: "2026-11-29T21:40:06Z", actor: "human:operator", revision: 38}
- {from: "proposed", to: "active", at: "2026-11-29T21:40:08Z", actor: "human:operator", revision: 39}
---
## Outcome

`ess verify conform synthesize` on a large specification (tens of domains, about a hundred
commands, stored-field guards, actors with attributes) finishes in minutes on one machine. Its
cost grows with the distinct rows and inputs it has to decide, not with how often the same ones
are asked again. The suites it writes are byte for byte the suites written before. The largest
specification reported so far (797 scenarios) synthesizes in at most 300 s of user CPU; release
0.97.3 brought it to 719 s, and the rest is this story's remainder.

## Need

An adopter reported a downstream specification on 0.97.1: 20 domains, 29 entities, 110 commands,
41 views and 175 authored scenarios. Synthesis took 1,993 s in CI and 2,249 s locally (2,159
CPU-seconds, peak RSS 796 MB, one busy thread) for 797 test cases that then run in about 2 s.
A second reporter measured 744 s on 0.96.0 for a second downstream specification.

Reproduced on this host (instructions:u, user CPU; measured in the working session of the fix,
counters and profiles not kept in the repository):

- First specification. 0.97.1 runs over 300 s with all authored scenarios, with one, and with
  none. It is over 300 s with the earlier synthesis fix too, and without the served components.
  Authored scenarios do not drive the time.
- Second specification. 0.97.1 runs over 300 s (over 796e9 instructions). The earlier fix ends at
  667e9 (about 155 s CPU).
- Generic model: one entity whose N fields are each set by one of N commands, and each command
  refuses a row whose own field is set. Instructions: N=8 0.19e9, 16 0.83e9, 32 7.4e9, 48 33.6e9,
  so growth is about N^3.2 to N^3.7.

## Causes (measured)

Each cause carries what 0.97.3 did about it (details under "Delivered in 0.97.3").

1. **The same branch decision is made again for each search that advances a row.** The
   stored-row search (`search_rows`) advances every row by every move. For a command that reads
   stored fields, it decides for each input which branch the command selects on that row. Every
   moving branch and every goal asks this again. In the first caller reading of the first
   specification, 519,552 decisions were made for 54,991 distinct questions, and 32,673 profiles
   were computed for 4,998 distinct ones. Fixed by commit `fa431ec2a9`: second specification
   667e9 -> 469e9, same suite. Delivered.
2. **The whole stored row is bound again for each predicate evaluated.** `evaluate_row` clones
   the field list, rebuilds the values and binds every settled field of a row of up to 39 fields
   for every guard, leaf and hint. That is about 100-140 us per call, and the allocator takes
   37-44 % of cycles. On the generic model after cause 1, `profile` and `evaluate_row` are
   69-75 %. On the second specification `meet` -> `profile` is 47 %. Delivered: a row is bound
   once for all predicates decided over it.
3. **Caller readings synthesize the model again from nothing.** With actor attributes,
   synthesis reads the model as all-first and all-second, plus 2 focused runs for each command
   whose callers differ, plus 2 more per such command. Each reading rewrites the model at a new
   address, and the memories are keyed by address, so each reading repeats the searches of the
   ones before. On a generic model this costs 9x-17x. On the first specification the same
   external-witness searches (same keys, same 2,101 advance pairs) ran in both whole readings and
   in both focused runs of the command concerned. Partly delivered: the two whole readings are
   made once and keep what their searches found; the second caller reading still does not share
   the work of the first (see Remaining).
4. **The chain search costs about 28 ms per successor row.** In the first specification, a
   narrowed external branch (ess/29) with `later` searches a chain of rows. Each depth makes 24
   successor rows from 2 fresh ones, and only 2 of them are new. The search walks 18 depths to 38
   rows and ends without a witness, after 4-14 s of CPU per search. The cost of each successor is
   choosing its inputs and deciding the branch for each one: picked/selects 44 %, hinted 15 %,
   inputs_for 12 %, meet/profile 13 %. Reduced by the fixes of causes 1 and 2 and by the inputs
   toward a goal being made once; skipping already-seen successors was tried and dropped as
   inexact, so the search itself is unchanged.
5. **The external-witness search itself has no repeat.** Within one reading, 25 calls (7 with
   `later`) had 25 distinct keys. The plain search after a `later` search reads the same depths
   from memory (0.03-0.2 s). The searches end before the 64-row budget, so stopping at the budget
   saves nothing. inputs_for's witness questions are already memoised by their exact guards, and
   they miss because each row carries new values. A cache in that search changes nothing. Still
   true on 0.97.3.

## Delivered in 0.97.3

Tag `0.97.3`, commit `cd9698fd65`. It carries the content of 0.97.2, which was tagged and never
released (its gate failed, see `story:a-release-preparation-runs-every-table-that-pins-the-trees-models`).
The `0.97.2` section of `CHANGELOG.md` at that tag lists about 40 fixes from 17 parallel tracks
plus 6 costs found by profile, one line each; they cover the stored-row search, the binding of a
row to facts, the caller readings, creating-branch rows and value-invariant runs, related-row
arrangement, per-model analyses kept once, `ess specify validate` and the loaders, and the
commands around synthesis (reading and serializing each document once).

Measured, user CPU and instructions:u:

| specification | 0.97.1 | first fix | 0.97.3 |
|---|---|---|---|
| largest reported (797 scenarios) | 2,159 s (adopter's figure) | 1,134.4 s | 719.2 s, 1,780.8e9 |
| second downstream specification | 470.7 s, 1,822.9e9 | | 24.6 s, 102.0e9 |
| third downstream specification | not finished within 1,800 s | | 23.7 s, 101.5e9 (released binary) |

The changelog gives 24.1 s for the third, from an earlier build; the figure above is the released
binary's. Suite bytes of the second are unchanged. Of the largest, 8 scenarios (read-grant
scenarios) lose 24 copied `query_view` and `expect_view` steps; the other 789 keep their bytes.

Two breaking output changes shipped with the release:

- `ess verify conform synthesize --component`, `ess specify validate --component` and
  `ess verify conform mutate --emit --component` synthesize and report only the operations that
  component realises (see `story:a-run-with-component-says-what-it-covers-in-text-and-in-json`).
- A read-grant scenario no longer copies the reads of other views from the scenario it borrows its
  arrangement from.

Each fix has a work-bound test in `ess-conformance` (13 `*_work.rs` targets at the tag; their
placement is `story:work-bound-tests-live-in-one-binary-and-behind-one-counter-module`).

## Remaining

- The largest reported specification takes 719 s against the 300 s wanted. A profile of the
  release code on it is being made; the next story is cut from that profile, not from this list.
- The second caller reading does not share the work of the first.
- Skipping already-seen successors in the chain search was dropped as inexact.
- Contract hashing still copies a JSON map (`construct` bodies in `crates/generate/ess-gen/src/provenance.rs`).
- `row_projections` is still built per call at 5 sites of `synthesize.rs`.
- `Specification::validate_after` runs twice (`crates/specify/ess-domain/src/spec.rs`).

## Acceptance

- Each fix comes with a work-bound test in `ess-conformance` on a generic model with invented
  names. The test bounds a work count (not a clock) that the code before the fix exceeds, and it
  runs under 60 s. Met for every fix of 0.97.3; it holds for each fix still to come.
- Suites are byte-identical (`cmp`) before and after on `examples/billing` (formats 4 and 5), the
  earlier fix's reproductions, the second downstream specification, and generic models
  N=4..64. The byte pins `synthesis_suite_bytes_table`, `synthesis_suite_bytes_table_cli_read`,
  `adversary_related_values_all_bytes` and `external_beside_held_guard` pass. Met for 0.97.3
  apart from the read-grant change above.
- The first downstream specification synthesizes with the adopter's command and finishes. Met:
  719.2 s on 0.97.3, measured to the end. Open: at most 300 s, measured once to the end the same
  way (instructions:u, user CPU, suite hash), after the Remaining items chosen from its profile.

## Out of scope

- Threads in synthesis: reported, not built.
- Changing any synthesized byte, suite format or refusal beyond the two breaking changes of 0.97.3.
- A coarser key for any memory. A key must contain everything the computation reads.

## A slowdown from 0.99.8 on an adopter's specification, 2026-11-27

An adopter reported that `ess verify conform synthesize` on one specification became much slower with 0.99.8. It is a
defect of the released tool, not of the specification: the extra scenarios are wanted, the cost per scenario is not.
Measured by running the released binaries one after another on one copy of the specification (the same input, pinned
to the oldest release for the older binaries), and by building the commits between 0.99.7 and 0.99.8:

| release or commit | wall time | scenarios | steps | peak memory |
|---|---|---|---|---|
| 0.99.2 to 0.99.7 | 18 s to 27 s | 320 | 2,736 | 1.1 GB to 1.6 GB |
| 0.99.8 | 158 s to 245 s | 565 | 21,683 | 17.2 GB |
| `77f1f6f9ba`, parent of the first slow commit (load on the host 41) | 39.3 s | 320 | 2,736 | 1.09 GB |
| `10c8356d23`, the first slow commit (pull request 835) | 244.5 s | 559 | 21,683 | 17.2 GB |

The first slow commit is `10c8356d23`. The 262 scenarios it adds carry 17,629 steps (average 67, longest 281 steps; the
scenarios before it average 8.6), so the cost per scenario went from about 57 ms to about 377 ms and memory grew by
sixteen times. The new scenarios are wanted; the way they are decided is what costs.

A profile of that commit (sampled with last-branch records) shows where the time goes:

- About 21 % in `core::fmt::write`, building Debug-string memo keys (`subject_fact::reached_key`, the keys of
  `created_memo`, `held_key`: actor maps, arrangements and step vectors are printed to make a key).
- 11.7 % inclusive (6.2 % self) in `EssIr::drivers`, which rebuilds the map from entity to its driving commands on
  every call.
- About 9 % in clones of step lists and arrangements.
- 49 % of the samples are in the C library (`memcpy`, `malloc`, `free`).

Reading, inferred from the profile and not yet tried: a key built by printing a long step list costs time and memory in
proportion to the length of the list, so a scenario of 281 steps asks it often; the map of drivers is a function of the
model alone and wants building once; a step list wants sharing, not cloning, where a search extends it.

### Acceptance

- On a generic model with invented names whose scenarios carry long step lists, a work-bound test in an existing
  `*_work.rs` target of `ess-conformance` counts key bytes printed, builds of the driver map and step-list clones, and
  the counts exceed the bound on 0.99.8 and meet it on the fix. No test runs over 60 s. A key still holds everything the
  computation reads (the rule under Out of scope).
- The suite written for the reported specification by the fix is byte-identical to the one 0.99.8 writes (565
  scenarios), compared with `cmp`; the byte pins of `AGENTS.md` pass.
- Synthesis of the reported specification, measured to the end the same way (user CPU, peak memory, suite hash), costs
  at most twice 0.99.7's cost per scenario (57 ms, so 565 scenarios in about 65 s) and stays under 4 GB. The figures
  are proposed; the fix's own measurement may move them with its reason.
- The same measurement is run before and after on `examples/billing` and on the largest reported specification of the
  story above; no figure rises.

## Status

The hotfix is delivered as a tag, not yet as a release. 0.99.9 tagged 2026-11-27 18:00 CET on `88d3d695df` (`hotfix/0.99.9`); release run [46038774492](https://github.com/beyond10x/ess/actions/runs/46038774492) ("Release preparation") queued, and release 0.99.9 not found, at 18:10 CET. "Shared source gates" on the tag passed (run [46038774677](https://github.com/beyond10x/ess/actions/runs/46038774677)). A release that carries the fix names this story in its pull-request line. Not "published" until the release exists with its four archives and `SHA256SUMS`.

[0.99.9](https://github.com/beyond10x/ess/releases/tag/0.99.9) published 2026-11-27 21:28 CET (bot; four archives and `SHA256SUMS`). An adopter measured 223 s on a host at load 20-22 against 343 s on 0.99.8, same suite bytes.

Moved draft, proposed, active on 2026-11-29 22:40 CET by the operator on the decision quoted in the section "A cost ceiling per scenario on a pinned benchmark: accepted, 2026-11-29". Not delivered.

## A second adopter after 0.99.9, 2026-11-28

A second adopter measured a slowdown from 0.99.2 to 0.99.9 on 2026-11-28, on a specification of
reusable building blocks (32 files: a core and four packs), with
`ess verify conform synthesize --compact --strict-requires --jobs 4`, one run each on a shared
host under load, no other change between the runs:

| release | wall time | peak resident memory | scenarios | refusals |
|---|---|---|---|---|
| 0.99.2 | 70 s | not measured | 913 | 293 |
| 0.99.9 | 319 s | 9.4 GB | 920 | 287 |

That is 77 ms per scenario on 0.99.2 and 347 ms on 0.99.9 (4.5 times), for 7 more scenarios. A
repeat on 0.99.9 on a copy of the specification with one invariant added took 337 s. The figures
are one sample each on a loaded host, as the earlier ones of this story, and the suite bytes of the
two releases were not compared.

They are over the bounds of the 0.99.8 section's acceptance above: at most twice 0.99.7's 57 ms per
scenario, and under 4 GB. 0.99.9 carries the fix for that section, so on this specification the
slowdown the fix targeted is still there after it. The first adopter's own run on 0.99.9 (223 s
against 343 s on 0.99.8, same suite bytes) also stays over the 300 s wanted.

No neutral reproduction yet: the specification is private. The acceptance of the 0.99.8 section (a
work-bound test on a generic model with long step lists, and a before and after on
`examples/billing`) applies to this adopter too, and the adopter's own run is the check that the
figure comes down. A bisect between 0.99.2 and 0.99.9 with the timing as the test is the first
step, as `AGENTS.md` asks of a step that got slower.

## Delivery

0.99.13 removes the cost that commit `10c8356d23` (pull request 835, shipped in 0.99.8; the first slow commit of the table above) put on a creator beside a row-set refusal. Two changes, tag 0.99.13 on `a3a78c82fd` (branch `hotfix/0.99.13`, commits `29b3cf817e` and `da3d470e5e`):

- the memo key of an arranged creation leaves out the fields the creating command copies into its row and reads nowhere (unread chosen fields), and the identities of the rows it reads that it names itself (via-field identities), so such inputs are arranged once: a reduced model took 585 s (beyond 600 s on 0.99.11) and takes 378 s, same suite;
- whether a row arranged beside a creator leaves the branch under test to answer an input (`Around::admits`) is decided once per model and synthesis: a model set of 1,074 scenarios took 263 s (47 s on 0.99.7) and takes 93 s, same suite.

[0.99.13](https://github.com/beyond10x/ess/releases/tag/0.99.13) is released, published 2026-11-28 14:02 CET by the organization bot with four archives and `SHA256SUMS`. Pull request 853 brings `hotfix/0.99.13` to `main`; it was open when this was written. The figures above are the CHANGELOG's; this story's acceptance (at most twice 0.99.7's 57 ms per scenario, under 4 GB) waits for the adopters' runs on 0.99.13.

0.99.18 is in release (2026-11-29): prepared as pull request 857 (`release/0.99.18`, preparation commit `660e0a0661`, gate 6/6 on 2026-11-29 04:26 CET); the tag does not exist yet and the release is not published when this was written (2026-11-29 06:30 CET). It carries two rounds of synthesis speed-ups, and its CHANGELOG states that they keep every suite byte for byte; one measured downstream model went from 87-91 s to 61-62 s. Round 2 is pull request 856.

0.99.18 is released (2026-11-29 08:23 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.18 with four archives and `SHA256SUMS`, authored by the organization bot. Pull request 857 was merged as `ed2a5f51c4` and the tag was pushed on that commit. The line above that says the release is in preparation states what was true before this one.

0.99.21 is released (2026-11-29 16:36 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.21 with four archives and `SHA256SUMS`, authored by the organization bot (pull request 860; the publish run succeeded on its second attempt). It carries the two fixes of "Round 2 of the memory and time fixes": a created row is kept inside a related-row search for every search open around it that the creation cannot meet, and each combination of the guard-directed witness search is decided on the search's base input. Every suite keeps its bytes. The story's acceptance is not met by it: see "A downstream's three subsets on 0.99.21".

## Reports of 2026-11-28 on 0.99.2

Four downstream reports of 2026-11-28, all on 0.99.2, each asked for a run on 0.99.13. Shapes named generically; the specifications are private.

1. A governance specification: 386 s against 78 s for the same repository without its governance packs (three runs at once, `--jobs 4`). Two guard shapes carry most of it, each found by removing it:
   - an `exists` over a list field of a related record inside a refusal guard, beside four equality disjuncts and an expiry test in one `any:` (`when_related: {via: input.<grant>, predicate: {any: [… , {exists: {in: <list field>, as: e, that: e == input.<case>}}]}}`): about 170 s of 386 s. Split into five related branches it cost more (325 s), not less;
   - a guard across a cross-domain relation (a proposal in one domain that references a decision in another): about 156 s.
   After both were reshaped the tree still took 211 s against 81 s, spread over the arrangement of the rows two domains share; no single removal saved more than about 20 s.
2. The same downstream's earlier report (finding F4): its synthesis went from 28 s to 215 s, and a reduced model with a related read of a list field of prohibited scopes beside coverage refusals took over 13 minutes against about 100 s without that read. Whether this is the shape 0.99.13 addresses (Delivery above) is open.
3. An infrastructure specification (finding C2): a command reading two related rows, 8.5 s for each read alone and 22.1 s for both. 0.99.13's first fix arranges a creation that reads two related rows once per input that differs only in fields it does not read. The reporter's profile named `witness::search_with`, `input::bind`, `EssIr::named_type` and `relations_carried_by`.
4. A control-plane specification (finding W2): 36 outcomes of one command refused by three row-set guards, which 0.99.8's `10c8356d23` (pull request 835) likely fixed, and 33 `ESS-SYNTH-003` refusals of one arrangement.

What each run on 0.99.13 must report: wall time, peak memory, scenario and refusal counts, and the suite hash against 0.99.2. A shape still over this story's acceptance after 0.99.13 gets a neutral reproduction under `.engineering/repro/` and a bisect, as `AGENTS.md` asks.

## Owed lines

Not sent: the release that carries the speed-ups of the two rounds (0.99.18, in release), owed to two downstream sessions that were stopped on 2026-11-28 22:21 CET; the 0.99.18 line owed from 2026-11-29 02:01 CET names level steps in `ess/38` for one downstream's scale-refusal case and the two rounds. Both sessions were allowed to run again on 2026-11-29 06:14 CET.

Owed to the reporting downstream of the three subsets (2026-11-29): the id of `story:synthesis-time-does-not-grow-with-each-row-set-refusal-whose-filter-tests-that-a-related-row-does-not-exist`, and the 0.99.23 release when it is published; not sent (session not messaged). The measurement of the three subsets on 0.99.23 is owed back from the downstream.

Owed to the requester of the cost ceiling (2026-11-29): the ids of the benchmark story (every-synthesis-time-and-memory-regression-is-visible-on-the-commit-that-causes-it-and-each-release-records-its-numbers) and of the cache story (ess-verify-conform-synthesize-keeps-a-cache-keyed-by-the-digest-of-its-own-inputs), and the release that carries the gate when it exists. Not sent from the store.

## Round 2 of the memory and time fixes, 2026-11-29

Round 2, 2026-11-29: the result, and the target is missed. A downstream's subset of its specification took 781 s and 7.4 GiB at `--jobs 4` after 0.99.19's related-row change, and did not finish within 900 s at `--jobs 2`. Two causes in the creation of a row a related-row guard needs were found and fixed on branch `fix/synthesis-blowup` (commit `98ed5f523b`): a created row was kept under a key that held every related-row search open on the thread, though the creation sends no command those searches are for, so each row of a chain created its unit again for every row above it (in a neutral chain of 60 rows the unit's related-row search ran 10,174 times for 95 distinct questions, 200 after); and the guard-directed witness search built the whole command input for each combination of a ladder group, where only the group's own atoms are read.

Measured, one synthesis at a time, memory-capped at 12 GiB, off the build pool:

- the downstream subset at `--jobs 2`: 686 s and 6.06 GiB at the first fix, 599 s and 6.08 GiB at the last commit (`bcfe37cb9d`), 573 scenarios, against the target of 200 s and 6 GiB in this story. Not met. At `--jobs 4` the merge without the fix took 760 s and 7.40 GiB. Suites equal those of the merge without the fix on that subset, four other specifications and the chains.
- a neutral chain of k rows (before, with the fix): k=12, 1.51 s and 0.36 GB, 1.10 s and 0.27 GB; k=30, 7.59 s and 2.17 GB, 3.71 s and 1.41 GB; k=60, 26.9 s and 9.91 GB, 13.5 s and 6.74 GB.
- the chain's own suite grows with the square of its rows: 7,317, 40,725 and 156,885 steps at 12, 30 and 60 rows, at 86 to 150 microseconds and 35 to 43 kB per step.

Why the rest is not shared: over 240 s of the downstream synthesis the creating command's most searched guard set was searched at 334 distinctions and gave 334 distinct answers, whose projections onto the paths the guards read are also 334 distinct, because every leaf a guard reads is built from the creation's distinction. A memo of an answer therefore shares no work between creations.

The same downstream's reruns on 0.99.19 did not finish: two of its three subsets ran 3,912 s at 8.9 GB and 3,481 s at 7.3 GB with no suite, the third was not run, and the three are rerun on 0.99.21 one at a time under a 12 GiB memory cap and a 900 s limit; the second and third have not been measured on 0.99.21 and that is the open risk. The fix is in 0.99.21 (pull request 860, in preparation, not tagged when this was written (2026-11-29 12:48 CET)); 0.99.20, which it carries, was tagged and never published.

## A downstream's three subsets on 0.99.21, 2026-11-29

The downstream of the round 2 section measured its three subsets on 0.99.21, one at a time, under a 12 GiB memory cap and a 900 s limit:

| subset | 0.99.13 | 0.99.21 | peak memory | scenarios |
|---|---|---|---|---|
| A | 143 s | 711 s | 7.2 GiB | 554 |
| B | not measured | 706 s | 7.5 GiB | 588 |
| C | 202 s | killed at 900 s, no suite | 12 GiB cap | none |

All three are over this story's acceptance (about 300 s, under 4 GiB). The 0.99.13 era times are the same subsets on that release; A took 5 times as long on 0.99.21 and C more than 4 times, so the slowdown from 0.99.13 to 0.99.21 is the finding: the round 2 fixes that 0.99.21 carries did not remove it.

Whether the row-set defect of that story is the cause here is not known. The next measurement is subset C on the release that carries its fix (0.99.23), then A and B. A subset still over its bound after that gets a neutral reproduction under `.engineering/repro/` and a bisect between 0.99.13 and 0.99.21 with the timing as the test, as `AGENTS.md` asks of a step that got slower.

The row-set slowdown of the section "A slowdown from 0.99.8 on an adopter's specification" has a cause this story's profile did not name, and its own story: `story:synthesis-time-does-not-grow-with-each-row-set-refusal-whose-filter-tests-that-a-related-row-does-not-exist` (the creator search of each arranged row asked again for every count vector; its fix is in 0.99.23).

## A cost ceiling per scenario on a pinned benchmark: accepted, 2026-11-29

Operator decision of 2026-11-29 (the operator session, on the owner's order, answering a requester's three proposals; the requester wrote that synthesis cost "keeps coming back" for want of a gate): "take A and C now, before further features". This story is accepted. The cost ceiling below is added to its acceptance, measured on the pinned benchmark of `story:every-synthesis-time-and-memory-regression-is-visible-on-the-commit-that-causes-it-and-each-release-records-its-numbers`, whose release gate (A) is the measurement.

Requester's evidence for the ceiling (adopters' runs on public specifications, 2026-11-29):

- the agent specification's whole system: 85 to 100 s for 909 scenarios on a 0.99.2-era run (about 0.1 s each); 249 s for 1,122 scenarios on a forge run of 0.99.22 at 4 threads (0.22 s each);
- the same specification's `blocks/` directories on one tree: 175 s on 0.99.19 and 199 s on 0.99.22 (one run each, one host);
- the organization specification's `blocks/`: 27 s on 0.99.2 and 1,039 s on 0.99.19.

The 0.99.9 section of this story says "No neutral reproduction yet: the specification is private"; the specifications above are public, so a pinned benchmark replaces the private one.

Acceptance added by this decision:

- The release gate of the benchmark story synthesizes the pinned public specifications with `--jobs 4` and records the cost per scenario of each (wall time over scenarios synthesized), host and load named.
- Ceiling: no pinned specification costs per scenario more than 2 times what 0.99.2 cost on it, and no release costs per scenario or peak memory more than 25 % above the previous release's record. A release over either ceiling does not pass the gate; the cause gets a section here or a defect story, as the row-set regression did.
- 0.99.2's cost per scenario on each pinned specification is measured once, from its release archive, and committed with the benchmark's record. Where the ceiling is exceeded when the gate first runs, the story's remaining causes (section "Remaining") are worked in the order of the profile until it holds; the earlier acceptance (at most 300 s on the first downstream specification, measured to the end) stays.

## The performance lane's known regression (2026-11-30)

Pull request 864 (the work of `story:every-synthesis-time-and-memory-regression-is-visible-on-the-commit-that-causes-it-and-each-release-records-its-numbers`, head `7a707fab67`, open when this was written) adds a performance lane that synthesizes pinned public specifications. One pinned large specification does not finish within the lane's bound on 0.99.22 or on the head (0.99.2 took 39.4 ms per scenario on it), so the lane's input for it carries `known_regression: story:synthesis-time-on-large-specifications-after-0-97-3`, this story's id: the lane reports the comparison with the cost floor for that input without failing while this story is open, and the comparison against the last release stays strict. The lane refuses the line once this story is implemented or closed, so the exception ends with the story. Decided by the operator on 2026-11-30 (00:26 CET): the pinned specifications keep their names (they are public), and only this one input takes the exception.
