---
format: aep.planning-md/3
id: story:conform-author-and-run-say-what-they-need-before-reading-nothing
kind: story
status: draft
title: conform author reads the manifest's scenarios or says it read none, and conform run's help names the report format current suites need
summary: Without --scenarios, conform author, synthesize, run and mutate leave the manifest's scenarios out silently; they name them, and --scenarios <manifest dir> runs the list (adopter reports 2026-10-22 and 2026-11-30); run's help names the report format
tags:
- adopter-report
- defect
- ess-0.70.0
- feature-request
- issues-2026-11-30
- severity-medium
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-generated-code
scope:
- confidence: cited
  path: crates/edge/ess-cli/src/input_discovery.rs
- confidence: cited
  path: crates/edge/ess-cli/src/main.rs
- confidence: cited
  path: crates/edge/ess-cli/tests/authored_scenarios.rs
- confidence: cited
  path: crates/edge/ess-cli/tests/conform_report.rs
- confidence: cited
  path: website/docs/reference/cli.md
revision: 13
---
## Need

Reported by an adopter session (item 6 of 9, 2026-10-22). Two of the conformance verbs have
requirements they never state:

(a) `ess verify conform author --path DIR` without `--scenarios` reads nothing and succeeds, although
the manifest in `DIR` lists scenario files. `synthesize` behaves the same.

(b) `ess verify conform run` on a current suite without `--report-format 2` refuses, and `--help`
does not say so up front.

Reproduction on 0.92.0: a model directory whose `ess-inputs.yaml` lists five specification files
and two scenario files under `scenarios:`.

```text
$ ess specify validate --path model
billing v3 — 5 file(s), 2 scenario(s), valid
$ ess verify conform author --path model                       # stderr empty, exit 0
0 authored scenario(s) from 0 file(s), 0 refusal(s), suite ess-conformance/34, nothing written
$ ess verify conform author --path model --scenarios model/scenarios
2 authored scenario(s) from 2 file(s), 0 refusal(s), suite ess-conformance/34, nothing written
$ ess verify conform synthesize --path model --out suite.json  # no word about the listed scenarios
32 scenario(s) (0 authored), 0 refusal(s), written to suite.json
$ ess verify conform run --suite suite.json --path model --target interpreted
error: suite/8 through /63 require explicit --report-format 2 before execution
$ ess verify conform run --help        # the --report-format entry:
      --report-format <REPORT_FORMAT>
          Report contract version; JSON/YAML detailed v2 is ess-conformance-run/2
```

So `validate` reads the manifest's scenarios, while `author` and `synthesize` silently do not.

## Where it lives

- (a) `crates/edge/ess-cli/src/main.rs:694` (`author --scenarios`, no default; dispatched at
  `:3763`); `crates/edge/ess-cli/src/input_discovery.rs:80` (`authored`: absent means empty) and
  `:96-101` ("a model argument never implies scenarios"; `listed_scenarios`, which `validate` uses).
- (b) `crates/edge/ess-cli/src/main.rs:795-797` (default `--report-format 1`, help text "Report
  contract version"); refusal at `crates/edge/ess-cli/src/coverage.rs:202`.

## Cause

(a) is by design (`input_discovery.rs:98-99`), but silent. (b): the default stays 1 because AEP
readers accept only report/1 (`docs/design/review-conformance-coverage.md:253`). Changing the
default is a contract change.

## Fit review

1. **Need.** An author who runs the documented verbs must not get an empty success or a requirement
   nobody announced. The requester's words: "conform author --path . reads 0 files silently
   without --scenarios; conform run needs --report-format 2 unannounced".
2. **Class: gap (UX).** Neither behaviour contradicts a documented rule. Both leave the author
   without what they need to know to go on.
3. **Already expressible?** Yes: pass `--scenarios` and `--report-format 2`. The gap is that
   nothing says so.
4. **Fit.** No authored surface. (a) When `--scenarios` is absent and the manifest names scenario
   files, warn naming the manifest entries and the flag. The same rule holds for `synthesize`
   (sibling rule). (b) Keep the default (AEP readers), and name the requirement in `--help` for
   `--report-format`.
5. **Second adopter.** Any first-time adopter who follows the tutorial with a manifest.
6. **Cost.** No format version. A warning changes no existing invocation's output on stdout or its
   exit status. The report default is not changed.
7. **Alternatives.** (a) Change nothing. (b) Default report format 2: breaks AEP readers. (c) Read
   manifest scenarios by default: reverses `input_discovery.rs:98-99` for existing invocations.
   (d) Chosen: warn in (a), and document in (b).

## Decisions

**accept, redesigned.** No default changes. `author` and `synthesize` say they read no scenarios
and name the manifest entries they ignored. `run --help` names the report format that suite/8 and
later require. The help text is pinned in the generated `website/docs/reference/cli.md`
(`crates/edge/ess-xtask/src/cli_reference.rs`), which is regenerated in the same change.

2026-11-09: the earlier revision recorded this as released in 0.70.0. It was not. 0.92.0 still
behaves as reproduced above, the named test cases do not exist, and `CHANGELOG.md` has no entry for it.

## Acceptance

Fixture: a model directory whose manifest lists two scenario files, written by the test.

- **`author` names what it ignored.** Transition: `ess verify conform author --path DIR` without
  `--scenarios`. Before: stdout `0 authored scenario(s) from 0 file(s), ...`, nothing on stderr,
  exit 0. After: stderr names both manifest entries and `--scenarios`, and the exit status and stdout
  stay the same. Test: `crates/edge/ess-cli/tests/authored_scenarios.rs`, case
  `author_without_scenarios_names_the_manifest_entries_it_ignored`.
- **`synthesize` names what it ignored.** Transition: `ess verify conform synthesize --path DIR
  --out FILE` without `--scenarios`. After: the same warning on stderr, and the suite written is
  byte-identical to the current tree's. Same file, case
  `synthesize_without_scenarios_names_the_manifest_entries_it_ignored`.
- **Silent where nothing was ignored.** Transition: both verbs on a manifest with no scenario
  entries, and both with `--scenarios` given. After: stderr empty, output byte-identical. Same
  file, case `no_warning_when_no_manifest_scenario_was_ignored`. Mutation check: emitting the
  warning unconditionally fails this case.
- **`run --help` names the requirement.** Transition: `ess verify conform run --help`. Before: the
  `--report-format` entry reads "Report contract version; JSON/YAML detailed v2 is
  ess-conformance-run/2". After: it says suite/8 and later need `2`, and the default is still 1. Test:
  `crates/edge/ess-cli/tests/conform_report.rs`, case
  `run_help_names_the_report_format_current_suites_require`. `website/docs/reference/cli.md` is
  regenerated (`cargo xtask cli-reference`), and `cargo xtask cli-reference --check` passes.

## Scope

- cited: `crates/edge/ess-cli/src/main.rs`
- cited: `crates/edge/ess-cli/src/input_discovery.rs`
- cited: `crates/edge/ess-cli/tests/authored_scenarios.rs`
- cited: `crates/edge/ess-cli/tests/conform_report.rs`
- cited: `website/docs/reference/cli.md` (generated)

confidence: high

## Request of 2026-11-30

A downstream specification (2026-11-30) asks that `ess verify conform run` run the `scenarios:`
list of its `ess-inputs.yaml`, reading that `run` takes one `--scenarios` directory per run.

What `ess-inputs.yaml` declares (`format: ess-inputs/1` or `/2`): `specification:` and
`scenarios:`, each a list of exact relative paths, nested at any depth and of any extension; no
directory entry, glob or include (`docs/design/review-authored-discovery.md`, "Manifest shape").
A model argument never selects the scenarios list (rule 1 there); `validate` compiles a nonempty
list.

Reproduced on ess 0.99.22 (2026-11-30): a neutral directory whose manifest lists one model file
and two scenario files in two subdirectories (`authored/a/one.yaml`, `authored/b/two.yaml`):

```console
$ ess specify validate --path .
cascade v1 — 1 file(s), 2 scenario(s), valid
$ ess verify conform run --target interpreted --path . --report-format 2 --report-out r0.json
  7 scenarios: 7 passed, 0 failed, 0 error, 0 unsupported
$ ess verify conform run --target interpreted --path . --scenarios . --report-format 2 --report-out r1.json
  passed cascade.feed/authored/cancel-discards-pending
  passed cascade.feed/authored/cancel-discards-pending-again
  9 scenarios: 9 passed, 0 failed, 0 error, 0 unsupported
$ ess verify conform run --target interpreted --path . --scenarios authored --report-format 2 --report-out r2.json
error: refused --scenarios authored: no .yaml or .yml scenario files found directly in this directory; subdirectories are present but are not searched; pass the intended child directory or scenario file with --scenarios
```

So the list runs today with one flag value, the manifest's own directory, whatever directories its
entries lie in. The gap is the first run: two listed scenarios are left out and nothing says so,
the same silence `## Need` records for `author` and `synthesize`.

**The CLI rule when both are given**, stated by this story for every verb that reads authored
scenarios (`author`, `synthesize`, `run` where it synthesizes, `mutate`):

- `--scenarios` given selects alone: a file is that file; a directory with an `ess-inputs.yaml` is
  exactly its `scenarios:` list; a directory without one is its immediate `.yaml`/`.yml` files. It
  is never merged with the list of the manifest `--path` reads. Naming the manifest's directory
  for both flags is how the list is run.
- `--scenarios` omitted selects none. Where the manifest `--path` reads lists scenarios, stderr
  names each listed entry and `--scenarios <that directory>`; stdout, the exit status, the report
  and the suite bytes stay as they are.
- `run --suite` reads no manifest and warns of nothing: a committed suite holds what was compiled
  into it.

**IL-D1, the default.** That the list be read without the flag was asked before and declined with
this idiom (beyond10x/ess#735 in `story:an-authored-scenario-retires-the-refusal-it-covers`, and
`specification:authored-scenarios-are-selected-by-scenarios-and-discharge-no-obligation`). This
request brings no case the flag does not serve, so the decline stands. Considered: (B) from a new
manifest format the list becomes the default and `--scenarios` replaces it. Costs a manifest format
whose only change is what one flag value already says, and two meanings of an omitted flag by
manifest version. Reopened by: an owner's change of rule 1 of the discovery design.

Acceptance, added:

- `run_without_scenarios_names_the_manifest_entries_it_ignored`
  (`crates/edge/ess-cli/tests/authored_scenarios.rs`): the reproduction's first run prints both
  entries and `--scenarios` on stderr; its stdout, exit status and report are byte-identical to
  today's. The same case for `mutate --target interpreted`.
- `run_with_the_manifest_directory_runs_every_listed_scenario`: the second run passes both
  authored scenarios from their two subdirectories.
- `no_warning_when_no_manifest_scenario_was_ignored` also covers `run` and `mutate`, and a run
  with `--suite`.
- `website/docs/guides/verify/author-scenarios.md` states the rule above with the reproduction's
  layout, and `website/docs/reference/cli.md` is regenerated.

## Schedule

After 0.99.25 (operator, 2026-11-30). Builds on its earlier decision (no default changes); no format, no owner pick. Among the
requests of the downstream specification of 2026-11-30, ranked: 1–3 its three earlier drafts
(`story:a-bearer-or-api-key-scheme-may-bind-its-credential-by-reference-to-one-actor-and-the-generated-server-authenticates-with-it`,
`story:a-stale-specification-pin-of-a-binding-is-refused-with-the-digest-to-restate-and-says-whether-the-binding-is-otherwise-valid`,
`story:a-generated-server-with-unmet-obligations-names-the-routes-that-would-serve-and-may-start-answering-each-unmet-route-unfinished`);
4 `story:a-refusal-for-a-missing-related-row-may-answer-before-the-held-state-branches-of-its-command`; 5 `story:a-command-guard-compares-a-value-with-the-digest-of-several-named-inputs-hex-sha256-tuple-and-the-interpreted`;
6 this story. Rank 4 and 5 move a
check the suite cannot see today into it; rank 6's need is met today by one flag value.

## Owed lines

2026-11-30: the id is owed to the requester. Not sent from the store.
