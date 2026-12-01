# ESS tracks its own synthesis time and memory

Status: implemented (`cargo xtask perf`, `perf/`, `.github/workflows/perf.yml`).

## The gap

Synthesis slowdowns reached adopters before anyone here saw them. A specification of 925
scenarios took 24 s on 0.99.7 and did not finish within 900 s on every release from 0.99.8 to
0.99.22. Another went from 143 s to over 900 s at 12 GiB. A test went from 58 s to over 70 s on CI
after a fix. Each was found by an adopter or a timeout and bisected by hand. No step of the gate
measured synthesis, and no release recorded what it cost.

## What is measured

`cargo xtask perf synth --ess <binary>` runs `ess verify conform synthesize --compact --jobs 4`
over every input of `perf/benchmarks.yaml`, one at a time. Each synthesis runs under a child of
the command (`perf child`), so its peak memory is that child's `RUSAGE_CHILDREN`, the one process
it waited for. Per input the record holds:

- wall, user and system time;
- peak resident memory;
- the scenario count, read from the suite;
- the authored and refusal counts, read from `ess`'s summary line;
- milliseconds per scenario;
- the suite's SHA-256;
- the input's source: a digest of its files, or the pinned repository and commit;
- how the synthesis ended: `ok`, `failed`, `timeout` at the cap, or `memory` at the memory cap.

The record also holds the binary's version, commit and SHA-256, the host's CPU count and its load
before and after. A synthesis is killed at 900 s by default. `--cap-from <record>` caps each input
at three times that record's wall time, and at least 120 s.

## The inputs

Two sets, each with its own thresholds.

**`gate`: real specifications, the release gate.** Public specifications pinned by commit and
fetched at run time into `target/perf/sources/`; they are not copied into this repository.
`--source <name>=<directory>` reads an existing clean checkout at the pinned commit instead.

| input | why |
|---|---|
| `orgspec-blocks` | the model that went from 24 s (0.99.7) to not finishing (0.99.8 to 0.99.22) |
| `agenticspec-blocks` | a large model that adopters synthesize on every change |
| `agenticspec-system` | the same specification as a whole system, with its packs |

Each gate input names a floor, the oldest release it is held to: `0.99.2` for `orgspec-blocks`.
The `agenticspec` pin requires ess 0.99.19, which 0.99.2 refuses, so its floor is 0.99.19.

**`neutral`: committed models, the fast local check.** About 80 s in all on a release build. The
models under `perf/inputs/` are named `.yaml.in`: `ess` reads them, and the tests that synthesize
every `.yaml` model of the tree pass them by, so they cost the test step nothing.

| input | why |
|---|---|
| `example-billing`, `example-gatepass`, `example-oracle-fixture`, `example-revision-pair-after` | the documented examples: small, so only a blow-up or a changed suite shows |
| `row-set-promote` | `Promote` of `row_set_many_selectors_work`: twelve row-set selectors, 4^12 combinations per branch unpruned |
| `row-set-approvals-3`, `-4` | `approvals(k)` of the same test at the sizes it pins |
| `row-set-approvals-5`, `-6` | the same model at 5 and 6 selectors, 7 and 44 s: the prefix search under load |
| `input-refusals-units-on-pools` | the model of `input_refusals_decided_once_work`: a related-row search beside an input refusal, the shape that grew past 12 GiB |
| `chain-of-rows-on-units` | the chain of rows of `creations_kept_across_unrelated_open_searches`, the 0.99.21 shape |
| `caller-readings-board-48` | the card model of `cargo xtask synth-jobs` (48 flags, 24 reading the caller): 270 scenarios, 2.5 GiB, the memory signal |

## Where the numbers live

`perf/synthesis.jsonl` holds one record per line, one line per release; a reviewer diffs one added
line. The release preparation commit appends the release's line:

```console
cargo build --release --locked -p ess-cli --bin ess
cargo xtask perf synth --ess target/release/ess --record
```

`--record` appends to the history and writes the record to `target/perf/`. A line with a `label`
(`head`) is not a release's own. The history is measured on one maintainer host, so its lines
compare with each other; CI compares only records it measured itself.

```console
cargo xtask perf synth --compare perf/synthesis.jsonl@0.99.21 perf/synthesis.jsonl@0.99.22
```

`<file>@<version>` selects the last unlabelled line of that version, `<file>@<label>` the last line
with that label.

## The lane

`.github/workflows/perf.yml` runs nightly, on a dispatch, on a pull request labelled `perf`, on
every release candidate before it merges, and from `release.yml` on the tagged commit. A release
candidate is a pull request that moves the workspace version (the `version` line of
`[workspace.package]` in `Cargo.toml`), whatever its head is named: `ci.yml`'s `diff` job decides
it from the merge commit against its base, a decision it cannot read counts as moved, and its
`perf` job calls the lane on that merge commit with the inputs the release passes, so the
benchmarks and thresholds are the same. `Gate` carries that job: it passes it only on success, or
skipped on a pull request that keeps the version or on a run that is no pull request. Release run
46548927353 (0.99.26) is why: the lane ran only after the merge, and it failed there. The release
preparation waits for the lane too. It runs no test.

On one runner it builds the commit's `ess`, then names the releases with `cargo xtask perf
releases`. The last release is the newest version tag merged into `HEAD^1`, the first parent of
the commit under test: on a tag, the release before it; on a pull request's merge commit, the
newest release of the base, never a tag the head carries (a hotfix is tagged before its pull
request runs, and its release is not published yet), among the tags whose release is published: the lane
lists them with the API first (`--published`), because a release run that failed leaves its tag on `main` and no archive
(0.99.26). The floors are those of the gate inputs. It downloads each release's Linux archive, checks
it against `SHA256SUMS`, and measures:

1. each floor on its gate inputs;
2. the last release on every input, capped from the floors;
3. the commit on every input, capped from the floors;
4. `perf synth --compare baseline.json head.json --floor floor-*.json`.

The cap keeps a synthesis that does not finish from holding the runner: three times the floor's
time is past twice its time per scenario, so the cap is already a failure. The records are kept
as the run's artifact.

## What fails

`--compare <old> <new>` fails an input when any of these holds:

- it did not write a suite: failed, timed out or killed at the memory cap;
- its time per scenario grew by more than the set's `time_ratio` and its wall time by more than
  `noise_seconds`: 1.5 for `neutral` and 1.25 for `gate`, 2 s;
- its wall time grew by more than `time_slack_seconds`: 60 s for `neutral`;
- its peak memory grew by more than the set's `memory_ratio` and by more than `noise_mib`: 1.3 for
  `neutral` and 1.25 for `gate`, 64 MiB;
- a gate input's time per scenario is more than `floor_ratio` (2) times its floor's, with
  `--floor`;
- its suite's digest changed, with `--same-suites`: for a change that claims every suite keeps its
  bytes.

An input whose source changed between the records, or that the old record did not finish, is
reported and not held to it. An input may name `known_regression: <story id>`, an open story of
the planning store: its floor is reported and not held, it is still held to the last release, and
a synthesis that stops where the last release's stopped too is reported as equal, not as a pass;
`perf` refuses the exception once the story is missing, implemented, archived, rejected or
superseded, so it goes when the story ships. `orgspec-blocks` carries one. The thresholds are in `perf/benchmarks.yaml`; the comparison's unit
tests are in `crates/edge/ess-xtask/src/perf.rs`, and `ci_lanes.rs`
(`the_synthesis_performance_lane_holds_release_candidates_and_nightly_runs_to_the_last_release`)
holds when the lane runs and what it compares.

## Not covered

- Timing inside the test step: a measurement is its own lane.
- macOS: the lane runs on Linux, and `perf child` enforces the memory cap through `/proc` only.
- A per-commit bisection: the lane names the regression and its numbers; `git bisect` with
  `perf synth --only <input>` as the test finds the commit.
