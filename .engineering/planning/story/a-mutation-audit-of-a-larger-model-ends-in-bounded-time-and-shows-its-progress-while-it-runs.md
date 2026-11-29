---
format: aep.planning-md/3
id: story:a-mutation-audit-of-a-larger-model-ends-in-bounded-time-and-shows-its-progress-while-it-runs
kind: story
status: active
title: A mutation audit of a larger model ends in bounded time and shows its progress while it runs
relations:
- serves: vision:O2
scope:
- confidence: inferred
  path: CHANGELOG.md
- confidence: cited
  path: crates/edge/ess-cli/src/main.rs
- confidence: inferred
  path: crates/edge/ess-cli/tests/mutate_cli.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/mutate.rs
- confidence: inferred
  path: crates/verify/ess-conformance/src/synthesize.rs
- confidence: inferred
  path: crates/verify/ess-conformance/tests/once_per_model_work.rs
- confidence: inferred
  path: docs/design/
- confidence: inferred
  path: website/docs/
- confidence: inferred
  path: website/docs/guides/verify/mutation-audit.md
- confidence: inferred
  path: website/docs/reference/cli.md
- confidence: inferred
  path: website/docs/reference/formats.md
revision: 21
transitions:
- {from: "draft", to: "proposed", at: "2026-11-22T22:32:35Z", actor: "human:timo", revision: 14}
- {from: "proposed", to: "active", at: "2026-11-22T22:32:37Z", actor: "human:timo", revision: 15}
---
## Outcome

`ess verify conform mutate` on a model with many mutation sites ends within a stated bound of
work, or says at its start how much work it has before it, and reports each mutant as it is
decided. A run cut off by a caller's time limit leaves the mutants it decided on standard error,
not nothing. The verdicts, the report and the manifest of every mutant the audit runs stay
byte-identical to 0.97.3.

## Need

A downstream specification reported that `--class error-swap` on `--target interpreted` ended at
a 600 s limit with no output, after 405 s of user CPU; its other classes finish. Reproduced on the
released 0.97.3 binary:

- One synthesis of that specification is 78e9 instructions, 20 s of user CPU. A hand-made
  error-swap mutant of it synthesizes in the same 78e9: no mutant is slower than the model.
- `emit-swap`: 10 mutants, 868e9 instructions, 228 s. `guard-negate`: 27 mutants, 2,141e9,
  559 s. That is 79e9 per mutant: one full synthesis of the mutated model plus about 1 %.
- `error-swap` has one site per refusal (`error:` outcome) of every command: 44 on that
  specification: 44 mutants, all killed, 45 syntheses, 3,546e9 instructions, 934 s of CPU (exit
  0 when nothing bounds it). Nothing is printed until the last mutant is decided; a run cut at
  900 s wall printed nothing after 645 s of CPU. A frame-pointer profile puts 99 % of the run in
  the syntheses (`mutate::synthesized`) and about 1 % in the rest of the driver.
- A generic model of K commands with N input-guarded refusals each (released binary, error-swap):
  mutants = K x N; the audit costs (K x N + 1) syntheses. K=2: N=4 0.56e9, N=8 2.9e9, N=16 27.7e9
  instructions; N=4: K=4 2.0e9, K=8 7.7e9. One synthesis grows with the model too, so the audit
  grows as refusals times synthesis: quadratic in commands, faster in refusals per command.

Cause, at tag 0.97.3: `outcome_sites` (`crates/verify/ess-conformance/src/mutate.rs:2462`) and
`error_payload_sites` (`mutate.rs:2149`) make one mutant per refusal; `audit_with_authored`
(`mutate.rs:5910`) measures each with `measure` (`mutate.rs:5773`), which synthesizes the whole
mutated model afresh (`run_checked`, `mutate.rs:5643`). Every memo of a synthesis is scoped to one
synthesis, so nothing of the baseline's work is kept for a mutant, and the CLI renders the report
only after the last mutant (`crates/edge/ess-cli/src/main.rs:4792`). The 0.97.2 synthesis fixes
apply to each mutant's synthesis and do not change the count.

## Design

Three parts, each its own decision below; none changes a verdict.

1. Progress. Before the first mutant, one line on standard error: the selected classes, the
   number of mutants and the sites listed as unmutated or unavailable. After each mutant, one
   line: its index, id and verdict. Standard output, the report and the manifest are unchanged.
2. Reuse across mutants. A mutant whose edit leaves a command's synthesis inputs unchanged takes
   that command's scenarios from the baseline's synthesis instead of synthesizing them again. The
   unit and its key must be shown sound before it is built: the suite is today a function of the
   whole model (precedence checks, grants, views, withdrawals after generation), so the key is the
   part of the compiled model a command's scenarios read, and a test compares the reused suite
   with a fresh synthesis byte for byte on every mutant of `examples/billing` and the generic
   models. An error-swap edit changes one outcome's error; the expected answers that name it move,
   the arrangements do not.
3. A bound. `--max-mutants <n>` (or a work bound) stops after `n` mutants, lists every mutant not
   run as unmutated with a named reason, and exits 3 as an unavailable site does. Without the flag
   nothing changes.

## Acceptance

- On the generic model of 2 commands with 16 refusals each, `mutate --class error-swap --target
  interpreted` prints the mutant count before the first synthesis and one line per mutant on
  standard error; standard output and `--report-out` are byte-identical to 0.97.3.
- With part 2, the same run starts at most 1 + (number of commands a mutant changes) whole or
  partial syntheses per mutant, counted by `syntheses_started` or a counter of command syntheses,
  and its report and an `--emit` manifest and suites are byte-identical to 0.97.3 on
  `examples/billing`, the generic models and every class of the downstream specification that
  finishes.
- With part 3, `--max-mutants 5` on that model runs 5 mutants, lists 27 as unmutated with the
  reason, and exits 3.
- A work-bound test in an existing `*_work.rs` target of `ess-conformance` holds the count of
  part 2; no test over 60 s.

## Decisions

- D1 (default A): progress lines. A: on standard error in every format. B: only with `--format
  text`. C: none.
- D2 (default A): reuse across mutants. A: design it as a design page first, then build it with
  the byte-identity test. B: skip it and rely on parts 1 and 3. C: run mutants on several threads
  instead (same CPU, less wall time; no reuse).
- D3 (default B): a bound. A: `--max-mutants <n>`. B: no bound; parts 1 and 2 are enough, and a
  caller who wants fewer mutants selects classes. C: a sampled class (every k-th site), listed as
  unmutated with a reason.

## Scope

Derived 2026-11-22 by `story-scoper`. Every line is **cited** (read from the story or the tree) or **inferred** (a reading that could be wrong).

- **Primary surface:** `crates/verify/ess-conformance/src/mutate.rs` (7747 lines) and the `Mutate` verb of `crates/edge/ess-cli/src/main.rs` — cited
- **Files:** `mutate.rs`: `audit_with_authored` (5861), `measure` (5773), `run_checked` (5637, one `synthesized(ir)` per mutant), `selection` (1792), `UnmutatedReason` (1628, `class()` at 1666), `UnmutatedSite::check` (1722), `report_format` (/8), `unaudited_sites` (4476), `sites_without_a_live_mutant` (4486), `coverage` (4493). The line numbers differ from the story's, which are at 0.97.3. — cited
- **Files:** `main.rs`: `Mutate` args and help (~1000-1060), `conform_mutate` (4713), `finish_mutation_audit` (4974, the exit table), `write_emission` (4852) — cited
- **Tests to write or extend:** `crates/edge/ess-cli/tests/mutate_cli.rs` (stderr, exit 3, byte identity); `crates/verify/ess-conformance/tests/mutation_audit.rs` and `mutation_site_coverage.rs` (the report format and unmutated sites); the work bound goes in `once_per_model_work.rs` (inferred; the story says "an existing `*_work.rs`"); `crates/edge/ess-xtask/tests/` pins for the reference pages — inferred
- **Symbols:** `crate::synthesize::syntheses_started` (`synthesize.rs:3505`, counted at 3599 in `synthesize_in`, whole syntheses only), `UnmutatedReason`, `MutationOut`, `KeepingGrants` — cited
- **Also likely:** `crates/verify/ess-conformance/src/synthesize.rs`, only for part 2 (a per-command synthesis and a counter of command syntheses) — inferred
- **Documents:** `website/docs/reference/cli.md` (generated by `crates/edge/ess-xtask/src/cli_reference.rs` from the clap doc comments; regenerate it, do not hand-edit), `website/docs/reference/formats.md` (rows for /8 at line 430), `website/docs/guides/verify/mutation-audit.md`, `docs/design/mutation-audit-and-model-runner.md` and a new design page for part 2 (D2 A), `CHANGELOG.md` — inferred
- **Generated schema:** none found. `schemas/` holds no mutation-report schema, and `RawSpecFile` is not touched, so `cargo xtask schema` is not needed — cited, from `git grep`
- **Confidence:** high for parts 1 and 3 (the source site is named and read); medium for part 2 (the soundness key is unwritten)
- **Would collide with:** any unit in `mutate.rs`, the `Mutate` verb in `ess-cli/src/main.rs`, or `synthesize.rs` (`synthesize_in` and its memos) — part 2 only
- **Safety fact:** parts 1 and 3 change no verdict because `measure` is untouched and the printing sits beside the loop at `mutate.rs:~5905`; stderr is checked only by `mutate_sets_entries.rs:117` through a `note:` filter, so progress lines must not start with `note:` — step 2, unproven

## Decisions taken

Taken for this wave on 2026-11-22, 22:47 CET, as part of decision D24 (option A): the story's own
defaults stand.

- D1 A: progress lines go to standard error in every format.
- D2 A: a design page for reuse across mutants comes first.
- D3 B: no bound on the number of mutants.

This wave builds the progress unit and the design page. The reuse itself follows the page.

Its units are scheduled for the wave after the wave of 2026-11-23 (decision D33).

## Cost of a mutant, 2026-11-27

Cost of a mutant, reported 2026-11-27 on a downstream model: about 20 s per mutant, so the whole class set of that model exceeds a pool job's 30-minute limit (the most a job may name, `slot --timeout 30m`). It agrees with the measure under Need (one full synthesis of the mutated model per mutant, about 79e9 instructions on that report's model) and means a caller must split the audit by class or by site to stay inside one job. The progress lines of D1 A show how far a cut run got; the reuse across mutants (D2 A, the design page) is what lowers the per-mutant cost, and nothing here lowers it yet. Acceptance to add: a run over the model of this report ends within a stated bound of work, or names at its start how many mutants it will decide and the cost of one, so a caller can split it before a job limit cuts it.

## A second report: no class of one adopter's specification fits a 30-minute run, 2026-11-27

A second downstream report on the cost of the audit. `ess verify conform
mutate` rebuilds the whole suite for every mutant and cannot select sites, so the only cut a caller has is the class.
On this specification no class fits one pool job of 30 minutes, the most a job may name (`slot --timeout 30m`). Sites
per class:

| class | sites |
|---|---|
| `sets-drop` | 11 |
| `guard-boundary` | 23 |
| `emit-swap` | 54 |
| `from-drop` | 29 |

Two reports now say the same thing: the cost of a mutant is one full synthesis of the
mutated model, and the unit a caller can ask for is a class, which is too large.

This reopens decision D3 above. Its default B (no bound; "a caller who wants fewer mutants selects classes") was taken
for a wave on 2026-11-22; its premise, that a class is a small enough cut, does not hold for this specification. D2 A
(reuse across mutants) lowers the cost of every mutant but is not built, and nothing about it makes a cut possible.

### Decisions

- **D4 (open). How does a caller cut one audit into runs that each fit a job?** (A) A deterministic slice of the site
  list: `--sites <k>/<n>` runs the k-th of n slices of the sites in the order the report lists them. A slice that
  selects no site is a refusal, not an empty pass, so a mistyped `n` fails closed. The slices of one class together are
  exactly its sites, and the caller merges the reports. (B) Select by identifier: `--site <id>` repeated, with the
  identifier each line of the report already carries; the caller lists the sites first and chooses the cut. (C) Nothing
  new: only D2 A, so the cost per mutant falls and the class stays the cut. **Recommended: (A).** It needs no listing
  step, each job is independent, and its union is checkable; (B) costs the caller one extra run to list the sites and
  gives no guarantee that the cuts together cover the class; (C) cannot be measured to fit before it is built.

### Acceptance

- `mutate --class <class> --sites <k>/<n>` on a generic model with invented names runs exactly the mutants of the k-th
  slice, and the verdicts of the n slices of a class, put together, equal the verdicts of the whole class run; a test in
  `ess-conformance` holds it on a model small enough to synthesize once per run, under 60 s.
- A report names how many mutants the run decides and, before the first synthesis, the cost of one mutant (its
  synthesis count), so a caller can split the audit before a job limit cuts it. This is the line the section above
  already asks for, now with the cut it enables.
- The report of a sliced run says which slice it is, and `--emit` and `--report-out` of the whole class stay
  byte-identical to the unsliced run.

## A third report: the smallest class does not finish on 0.99.9, 2026-11-27

A third downstream report, on release 0.99.9 (which carries the synthesis speed-up of the story on synthesis time).
The `sets-drop` class of the same specification, 11 mutants and the smallest class in the table above, did not finish
in a 30-minute job. One synthesis of that specification took about 223 s on 0.99.9, so 11 mutants need about 2,450 s
against the 1,800 s a job may name. `mutate` has no per-site selection and no sharding of a class, so the caller had
no smaller cut than the class.

This confirms the premise of decision D4 and its recommended option A: the cut a caller needs is below a class, and the
faster synthesis of 0.99.9 did not bring any class of this specification under the job limit. Nothing else changes in
this story.

## A fourth report: a scope of one domain or component, 2026-11-29

A fourth downstream report, public (a library of specification blocks, a hardening pass of 2026-11-29 on ess 0.99.17 and `main` at `71903756b0`): the audit of a model of several domains cannot be limited to one domain or one component. Reproduced by the reporter on both:

- `ess verify conform mutate` has no `--domain`;
- `--component` is accepted only with `--emit` or `--collect`;
- `--target` takes no `--component`: the run that scores a suite against a target audits the whole model.

So a caller who wants the audit of one domain's suite against a target runs the mutants of every domain, each mutant still costing one full synthesis of the whole model. The cuts the story holds so far (the class under D3, the slice of sites under D4) shorten the list of mutants; none shortens what one mutant costs or limits the model to the part a suite covers.

Fit, per `.agents/skills/assessing-external-requests/SKILL.md`. The need is a cut by structure: the part of a model a team owns, which is also the part its suite covers. It is a second axis beside D4's, and the two compose (a scope, then a class, then a slice). `ess verify conform run --component` already scopes a run to one component (`story:a-run-with-component-says-what-it-covers-in-text-and-in-json`); this extends the same selector to the audit, and to `--target`. Second adopter: any specification of several domains held by several teams.

### Decisions

- **D5 (open). Which scope does a mutation audit take, and what does it do to the cost of a mutant?** (A) `--domain <name>` (repeatable) and `--component <name>` on `mutate`, with and without `--target`: only the mutation sites of the named domain's declarations or the named component's operations are mutated, and the report lists the sites and the suite scenarios outside the scope as not audited, never as survivors. The synthesis of each mutant stays the whole model's. (B) As A, and each mutant's synthesis is scoped to the same part of the model, so its cost falls with the scope; costs a statement of what a scoped synthesis may leave out and a test that its scenarios equal the whole model's for the part (byte-identity). (C) Nothing new: select by class and slice only. **Recommended: (A) first, then (B) as its own step**, because A is checkable by a single test and fails closed (an unknown name is a refusal, an empty scope is a refusal, not an empty pass), and B changes what synthesis does and needs the byte-identity proof the D2 design page already requires.

### Acceptance

- `mutate --domain <name>` and `mutate --component <name>`, each with `--target`, on a generic model of two domains with invented names, mutate only the named part's sites; the verdicts of the two scopes of a two-domain model, put together, equal the verdicts of the unscoped run for the same classes; a test in `ess-conformance` holds it on a model small enough to synthesize once per mutant, under 60 s.
- A name no declaration carries, and a scope that selects no site, are refused naming the name or the empty scope, with exit status 2; neither is an empty pass.
- The report names the scope and counts the sites outside it as not audited; `--emit` and `--report-out` of the unscoped run stay byte-identical.
- `--component` beside `--target` stops being refused where it is accepted for `--emit`, and the help states the scope rule in one place (`story:a-run-with-component-says-what-it-covers-in-text-and-in-json`).
