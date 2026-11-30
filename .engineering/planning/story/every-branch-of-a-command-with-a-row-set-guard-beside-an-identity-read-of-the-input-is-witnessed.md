---
format: aep.planning-md/3
id: story:every-branch-of-a-command-with-a-row-set-guard-beside-an-identity-read-of-the-input-is-witnessed
kind: story
status: active
title: Every branch of a command with a row-set guard beside a related row read by identity whose predicate reads the input is witnessed
summary: Such a command gets no scenario for any branch (ESS-SYNTH-003, the strict beside-row search), and a row-set selector reading an Optional subject field adds ESS-SYNTH-001 (0.99.22 and the 0.99.25 build; downstream report 2026-11-30)
tags:
- external-request
- from-adopter-report
relations:
- decomposes: epic:adopter-gaps-synthesis
- serves: vision:O2
- informed_by: story:a-creator-reading-several-related-rows-arranges-its-row-for-other-scenarios
revision: 4
transitions:
- {from: "draft", to: "proposed", at: "2026-11-30T13:31:41Z", actor: "human:timo", revision: 3, correlation: "operator-order-2026-11-30-d1-a-accept-row-set-guard-story"}
- {from: "proposed", to: "active", at: "2026-11-30T13:31:41Z", actor: "human:timo", revision: 4, correlation: "operator-order-2026-11-30-d1-a-accept-row-set-guard-story"}
---
## Need

A downstream report (2026-11-30, ess 0.99.22, worked around with authored `covers:` scenarios):
synthesis writes no scenario for any outcome of a command that holds a row-set `when_related`
guard beside an identity-addressed `when_related: {via: input.<field>, predicate: …}` whose
predicate reads the input. Every branch, the accepting one included, is refused `ESS-SYNTH-003`
with "no candidate of the 1 tried satisfies `a row of <E> for input.<field> … on which no branch
answering before <outcome> is selected, beside the row the scenario is arranged around`". The
same report adds a second shape of one cause: a row-set refusal whose selector reads an `Optional`
stored field of the addressed subject (`defined(subject.f)` and a comparison with `subject.f`)
leaves the 8 outcomes of the two commands that carry it without a scenario.

Reproduced on neutral models, ess 0.99.22 and a release build of the 0.99.25 integration
(`76975dfdaf4`), with the same output on both:

**Shape 1** (`grade`, `ess/38`). `Guild {guild_id, kinds: List<Kind {name, levels: List<String>}>}`,
`Member {member_id, label}`, `Grade {grade_id, member_id, name, level}`; one-state lifecycles; a
view per entity. `GradeMember(grade_id, guild_id, member_id, name, level)`:

```yaml
outcomes:
  - {name: taken, existing_instance: true, error: repro.grade.GradeTaken}
  - {name: no-guild, when_related: {via: input.guild_id, exists: false}, error: repro.grade.NoGuild}
  - {name: no-member, when_related: {via: input.member_id, exists: false}, error: repro.grade.NoMember}
  - name: undeclared-kind
    when_related:
      via: input.guild_id
      predicate: {not: {exists: {in: kinds, as: k, that: k.name == input.name}}}
    error: repro.grade.UndeclaredKind
  - name: undeclared-level      # the kind is declared, the level is not
    when_related: {via: input.guild_id, predicate: {all: [<kind declared>, <level not declared>]}}
    error: repro.grade.UndeclaredLevel
  - name: kind-taken
    when_related:
      entity: repro.grade.Grade
      where: {all: [member_id == input.member_id, name == input.name]}
      exists: true
    error: repro.grade.KindTaken
  - {name: graded, creates: repro.grade.Grade, instance: grade_id, sets: {…}}
```

| variant | scenarios | refusals |
|---|---|---|
| as above | 7 | `ESS-SYNTH-003` for `graded`, `kind-taken`, `undeclared-kind`, `undeclared-level` |
| without `no-member` (one row read by identity) | 6 | the same four |
| without `kind-taken` | 10 | none |
| without the two predicates that read the input | 8 | `kind-taken` `ESS-SYNTH-001` only (the creator shape of `story:a-row-set-refusal-is-witnessed-on-rows-whose-creator-needs-a-related-row-the-send-names`) |
| the two predicates compare with literals, not the input | 10 | `kind-taken` `ESS-SYNTH-001`, `undeclared-level` `ESS-SYNTH-003` |

**Shape 2** (`stage`, `ess/38`). `Plan {plan_id, steps: List<Step {name, terminal: Boolean}>}`,
`Unit {unit_id, label, step: Optional<String>}`. `EnterStep(plan_id, unit_id, step)` refuses
`no-plan` (`via: input.plan_id, exists: false`), `undeclared-step` (`via: input.plan_id`, no step of
the name), then:

```yaml
  - name: in-terminal-step
    when_related:
      entity: repro.stage.Plan
      where:
        all:
          - plan_id == input.plan_id
          - defined(subject.step)
          - exists: {in: steps, as: s, that: {all: [s.name == subject.step, s.terminal == true]}}
      exists: true
    error: repro.stage.InTerminalStep
  - {name: entered, updates: repro.stage.Unit, instance: unit_id, sets: {step: input.step}}
```

| variant | scenarios | refusals |
|---|---|---|
| as above | 4 | `no-plan` `ESS-SYNTH-001` ("reads a subject field the steps leave undetermined"); `undeclared-step`, `in-terminal-step`, `entered` `ESS-SYNTH-003` (as shape 1) |
| the row set without `subject.step` | 5 | `undeclared-step`, `in-terminal-step`, `entered` `ESS-SYNTH-003` |
| without `in-terminal-step` | 7 | none |

The requester's own model gives the same counts on both builds: 4 outcomes of one command refused
(shape 1), and with the shape-2 refusal added to two commands 8 more.

## Why, from the code

At `76975dfdaf4`, `crates/verify/ess-conformance/src/synthesize/related_guard.rs`: the scenario of
a branch arranged around a row set takes every row the input names from `named_rows` (from line
1816, `ess/32`). For a row read by identity whose guards are not the branch's own it asks
`beside_row(.., (at, true))` (lines 1896-1909), the strict search, which settles the row before any
input is chosen. A predicate over that row that reads the input is then undecided on every row, so
no row is found and `beside_refused` (line 1761) answers with the constant `tried: 1`. The
accepting branch meets the same path, so the command has no scenario at all. The setup-run path
of `story:a-creator-reading-several-related-rows-arranges-its-row-for-other-scenarios` fixed the
same strictness for a creator reading several related rows (`arranged_beside`, `steered_beside`:
the rows and the input are chosen together); the row-set path was not part of it.

Shape 2's `no-plan` refusal is a second site: the selector reads `subject.step`, which only the
command itself writes, and with no plan row every selector of the row set selects nothing, so the
refusal decides on no rows whatever the subject holds; synthesis reads the subject field as
undetermined instead (`synthesize/row_set.rs`, the `subject` reading of the row-set walk; inferred,
not traced).

## Outcome

A command that holds a row-set guard beside a row read by identity whose predicate reads the input
gets a scenario for every branch a bounded arrangement reaches: the row read by identity and the
input sent beside it are chosen together, as for a creator reading several related rows. A row-set
selector that reads an `Optional` stored field of the subject, absent until the command writes it,
is decided on an arrangement that leaves the field absent (no row selected by `defined(…)`) and on
one where an earlier send of the command wrote it. Where no arrangement exists the refusal names the
predicate and the number of candidates tried, not a constant 1.

## Acceptance

1. Two neutral models committed under `.engineering/repro/<this story>/`, the two shapes of § Need:
   on the base, the refusals of the two tables' first rows.
2. Red first, in an existing `ess-conformance` test binary: on shape 1 synthesis writes
   `graded`, `kind-taken`, `undeclared-kind` and `undeclared-level`; `kind-taken` sends a second
   `GradeMember` with the member and name of an earlier grade; `ess verify conform run --target
   interpreted` passes every scenario.
3. Red first, in the same binary: on shape 2 synthesis writes `no-plan`, `undeclared-step`,
   `in-terminal-step` (a unit that entered a terminal step is sent again) and `entered`; the
   interpreted target passes every scenario.
4. A mutant interpreter that drops the row set's `subject.` read fails the `in-terminal-step`
   scenario; one that ignores `input.name` in the related predicate fails `undeclared-kind`.
5. A model without such a pair keeps its suite bytes; the byte-pin targets of `AGENTS.md` § Gate
   stay green or name this story beside a re-pin.
6. Every new test runs in 60 s or less; each model's synthesis time is reported before and after.

## Fit review

1. **Need.** A command that refuses a duplicate across rows (row set) and checks a related row
   against its input (identity read) must get scenarios for its branches; a row-set refusal over a
   subject field that only the command writes must be witnessed. The requester proposed nothing and
   covered the outcomes with authored scenarios (`covers:`).
2. **Class.** Defect. `website/docs/reference/predicates.md` § "A row set beside rows the input
   names" (`ess/32`, beyond10x/ess#554) admits the pair and puts no limit on what the named rows'
   predicates read; its example compares them with literals only (`direction != output`), which
   synthesis witnesses. The doc comment of `named_rows` promises the scenario of a branch arranged
   around a row set beside those rows; the strict search refuses every such scenario when a
   predicate over them reads the input.
3. **Already expressible?** The specification is; only its suite is missing. Authored scenarios
   cover the branches, but they are the author's, not what the specification obliges
   (`authored-scenarios-are-selected-by-scenarios-and-discharge-no-obligation`).
4. **Fit.** No construct, no vocabulary: synthesis meeting its own design. Grid R rows
   "`when_related:` predicate" (input column) and "row-set `where:`" (subject column) are `yes`
   already. Siblings: the setup-run fix for creators reading several related rows (above) and
   `story:a-caller-guard-over-a-stored-field-is-witnessed-where-the-creating-command-also-refuses-a-duplicate-across-rows`
   (a later command's `when_subject:` beside the creator's row set; a different site,
   `subject_fact.rs` and the row-set walk). Targets: synthesis only.
5. **Second adopter.** A booking command refuses a second booking of a room for a slot (row set),
   refuses a room whose stored list of bookable slot kinds lacks the input's kind (identity read
   with an input-reading predicate), and refuses a room that is in a closed state the room's
   building declares as data.
6. **Cost.** No source format, suite major or IR change; suites that refused gain scenarios.
7. **Considered.** (a) Change nothing, authored scenarios: the obliged suite stays empty for such
   commands. (b) Choose the row read by identity and the input together in `named_rows`, as the
   setup path does (chosen). (c) Refuse by name with the real predicate and count: honest, still
   no witness; kept as the fallback only.

## Decisions

Accept, redesigned: the requester asked for nothing specific; the need is the documented
row-set witness.

- **T61-D1** (one story or two). **A (default):** one story, both shapes, one fix site per shape.
  B: split shape 2 (the subject read in a selector) into its own story.
- **T61-D2** (cost). Measured on the requester's model: adding the shape-2 refusal to two commands
  raised one synthesis from 0.58-0.62 s to 0.90-1.03 s of CPU on 0.99.19, 0.99.21 and 0.99.22
  alike (three runs each), so no release made it slower; on the 0.99.25 build it is 0.62-0.65 s
  against 0.57-0.61 s. The mutation audit (`--target interpreted`, one run each, memory-capped):
  0.99.22 62.7 s wall (56.9 s CPU) without the refusal and 88.0 s (83.6 s) with it; the 0.99.25
  build 59.8 s (55.4 s) and 65.2 s (57.3 s). **A (default):** no defect story for the time; acceptance 6 reports it.
  B: a performance story with a benchmark input in `perf/benchmarks.yaml`.
