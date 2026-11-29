---
format: aep.planning-md/3
id: story:a-refusal-scenario-of-a-command-writing-one-row-per-list-element-reads-the-rows-absent-after-a-run-that-accepted-them
kind: story
status: draft
title: A refusal scenario of a command writing one row per list element reads the rows absent after a run that accepted them
summary: 'The synthesized duplicated-identity refusal of an each: command fails on the interpreter: it expects the list''s rows absent after an accepting step wrote them (ess 0.99.22 and 0.99.9)'
tags:
- defect
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:feature-request-459
revision: 1
---
## Need

On ess 0.99.22 and 0.99.9 the synthesized suite of a command that writes one row per list element with `affects:` and `each:`, and that refuses a list naming one identity twice with a `distinct:` guard, fails on the built-in interpreter: its refusal scenario reads the rows of the list absent after a run that accepted them. The suite is the one `ess verify conform synthesize` writes and `ess verify conform run --target interpreted --report-format 2` runs, with no authored scenario.

Neutral model (`format: ess/38`; the same at `ess/37` on 0.99.9). An `Item` entity (identity `item_id`, a `label`), a `Batch` entity (identity `batch_id`, a `note`), an actor of two commands, newtypes `ItemId` and `BatchId` over `Uuid`, events `BatchOpened` and `ItemsImported`, errors `DuplicateItem` and `NoSuchBatch`, a view `AllItems` over `Item` publishing both fields, a struct `Line` of `item_id` and `label`, and:

```yaml
commands:
  - name: demo.import.OpenBatch
    input: [{name: note, type: String}]
    outcomes:
      - name: opened
        creates: demo.import.Batch
        instance: batch_id
        sets: {note: input.note}
        emits: [demo.import.BatchOpened]
        payload: {demo.import.BatchOpened: {batch_id: {generated: true}}}
  - name: demo.import.ImportItems
    input:
      - {name: batch_id, type: demo.import.BatchId}
      - {name: note, type: String}
      - {name: lines, type: List<demo.import.Line>}
    outcomes:
      - name: duplicated
        when: {not: {distinct: {in: lines, as: l, by: l.item_id}}}
        error: demo.import.DuplicateItem
      - name: imported
        updates: demo.import.Batch
        instance: batch_id
        sets: {note: input.note}
        emits: [demo.import.ItemsImported]
        payload: {demo.import.ItemsImported: {}}
        affects:
          - entity: demo.import.Item
            each: {in: input.lines, as: line}
            instance: line.item_id
            sets: {label: line.label}
      - {name: no-such-batch, unknown_instance: true, error: demo.import.NoSuchBatch}
```

Observed: `ess specify validate` valid; `ess verify conform synthesize` 4 scenarios, 0 refusals; the run: `failed demo.import.ImportItems/outcome/duplicated`, the other scenarios passed. The failing checks are two `ESS-CF-VIEW` diagnostics, one per list identity: "no row of `demo.import.AllItems` carries the subject(item_id = ...), which the command removed", observed "1 row(s) still carry it". The scenario's steps: open a batch and send the list with a repeated identity (refused, no event), open a second batch and send the same list (refused), then send the list without the repeat to that second batch (`imported`, accepted, which writes the two rows), then `query_view` and `expect_subject_absent` for each of the list's identities. The absence is read after the accepting run wrote them (read from the written suite), so it cannot hold; the check is meant to prove that a refused run wrote none of its rows.

Removing the `duplicated` branch and declaring `repeated: last_wins` on the entry (`ess/35`) leaves 3 of 3 scenarios passing, so the defect is in the refusal scenario and not in the entry's accepting scenario. The documented rule it checks: "A refused run writes none of the records" (`website/docs/guides/specify/selection-effects.md`, "Write one record per element of an input list"). The interpreter's own unit test of that rule (`crates/verify/ess-conformance/tests/interpreted_set_effects.rs`, `each_entry_refused_run_writes_none`) asserts it on the interpreter alone, with no accepting run beside the refusal.

## Outcome

The synthesized refusal scenario of such a command reads the list's rows absent where no accepting run of the same scenario wrote them: the absence check comes before the accepting step, or the accepting step uses identities the check does not name, or the check is withdrawn where it cannot hold. The model above passes `ess verify conform run --target interpreted`.

## Acceptance

1. Red first, in `ess-conformance`: the model above (a fixture) synthesizes and `ess verify conform run --target interpreted --report-format 2` passes every scenario; today `.../outcome/duplicated` fails with `ESS-CF-VIEW`.
2. A target that writes the rows of a refused run fails the refusal scenario: a mutant of the interpreter that applies the `each:` entry before the `distinct:` refusal.
3. Every other suite is byte for byte unchanged, or the fixtures whose bytes move are named with the cause beside their pin.
4. The test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`. Found while assessing the bulk create request (`story:a-command-with-no-subject-of-its-own-writes-one-row-per-element-of-an-input-list`), not requested.

1. **Need.** A synthesized suite the reference interpreter fails is a defect in synthesis (the suite should pass on the interpreter of the model it was made from). Reproduction above.
2. **Class: defect.** ESS contradicts its own documented semantics: the refusal scenario's expectation contradicts its own steps, and `docs/design/set-effects-over-filtered-instances.md` § "Atomicity" says a refused run changes nothing.
3. **Already expressible?** Not applicable; no authored surface is asked for. A model that avoids the refusal with `repeated: last_wins` passes.
4. **Fit.** No new surface: synthesis only.
5. **Second adopter.** Every command that writes rows per element and refuses a repeated identity with `distinct:` beside a creating command for the parent row.
6. **Cost.** A change to the refusal scenario of an `each:` entry; suites of models with such a refusal and a view of the written entity change their bytes.
7. **What else was considered.** Change nothing (leaves a red reference run on the documented form); withdraw the check (loses the refusal's no-write guarantee, the point of the scenario).

## Decisions

accept: a defect of synthesis, its repair is the Outcome above. Nothing is built from this story before an operator wave takes it.

## Source

Found 2026-11-29 on ess 0.99.22 (and 0.99.9) while assessing a downstream request for bulk create.