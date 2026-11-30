---
format: aep.planning-md/3
id: story:an-affects-entry-s-sets-may-lower-or-raise-a-counter-of-each-row-it-selects-and-may-compute-a-value-from-that-row
kind: story
status: draft
title: An affects entry's sets may lower or raise a counter of each row it selects and may compute a value from that row
summary: 'A command that ends one row and must lower a counter on a related row cannot say it in one outcome: {increment} and {expr} in an affects or instances sets are refused ESS-COMMAND-009 (downstream report, 2026-11-29)'
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:related-record-effects
revision: 1
---
## Need

A downstream (a library of specification blocks, 2026-11-29, ess 0.99.14, a second report on ess 0.99.17) keeps a counter on one entity and the rows that count against it on another. One command ends a counted row and must lower the counter of the row it belonged to, in the same command and outcome: the counted entity's `moves:` outcome, with an `affects:` entry over the counter's entity whose `sets:` writes the counter one lower. Today the entry cannot say "one lower":

```text
ESS-COMMAND-009 unsupported_construct: `taken` is set from `{increment: …}` on a set effect; a source reading one row or the caller is not admitted over a set of rows in this cut
ESS-COMMAND-009 unsupported_construct: `{expr: …}` is a value of the outcome's own subject or payload; a set effect's `sets:` (`instances:`, `affects:`) does not take one yet
```

Reproduced on 0.99.17 with a model written for this story: entities `Slot` (`taken: Integer`) and `Booking` (`slot_id`, states `Held`, `Ended`), a command moving `Booking` to `Ended` with `affects: [{entity: Slot, where: slot_id == subject.slot_id, sets: {taken: {increment: -1}}}]`. `{increment: -1}`, `{expr: "taken - 1"}` and `{subject: taken}` in that `sets:` are each refused as above (the last with the same code and the words "a source reading one row or the caller"). A literal or `input.<field>` in that `sets:` is what the design page admits.

The refusal is the documented cut of an earlier story. `story:related-record-effects` (implemented) admitted `moves:` inside `affects:` and excluded "`{increment}` over a set (the sign-in counter)" as "a separate design question about per-row semantics"; `docs/design/set-effects-over-filtered-instances.md` ("`sets:` of either takes a literal, `input.<field>`, `{input: …, else: …}`, `{generated: true}` or `{cleared: true}`") lists `{subject: …}`, `{related: …}`, `{increment: …}` and `{caller: …}` as refused under a set effect. This story is that design question.

## Outcome

From the format named under Decisions, the `sets:` of an `affects:` entry, and of an `instances:` outcome, may name a value computed from the row each selection reaches: `{increment: <number>}`, read as the row's own value before the outcome plus the number (the meaning `{increment: …}` has on the outcome's own subject, `docs/design/value-expressions.md` § E3), and `{expr: "<expression>"}` over that row's fields and the command's input. A field the row holds absent, or an `Optional` target, is refused by name as it is for the subject's own `sets:`. Every selected row is written from its own value, so one outcome that selects several rows lowers each counter by the same number.

## Acceptance

Each test runs in 60 s or less.

1. Red first, `crates/specify/ess-domain/tests/set_effects.rs`: the model above validates at the new format with `{increment: -1}`, and below it is refused naming the format; today it is `ESS-COMMAND-009` with the text quoted under Need.
2. The same for `{expr: "taken - 1"}`: validates at the new format and is refused below it, naming the format.
3. The interpreter applies it: a scenario ends a booking and reads the slot back with its counter one lower, and with two slots selected by a filter, each one lower than it was.
4. Synthesis asserts `before - 1` where the arrangement determined `before`, as it does for the subject's own `{increment}`, and writes the arrangement of a row whose counter is read; a selected row whose counter the arrangement leaves open stops being a claim about that row, as for the subject.
5. `ess verify diff` reports the changed source of an entry as it reports a changed `sets:` source today; the generated Rust, Go, Web and Clap targets and Entity Runtime lowering refuse a set effect by name as they do (`SetEffectUnsupported`, `MissingRepresentation`), and the story names that the new sources are refused the same way and not read as another value.
6. `website/docs/guides/specify/selection-effects.md` and `docs/design/set-effects-over-filtered-instances.md` name the two sources and drop them from the refused list.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** One outcome changes its own subject and a counter of a related row, in one command. The reporter's words are about a counted row that ends and a counter that goes down; the shape is any denormalised count, remaining quantity or balance kept on a parent.
2. **Class.** Gap, designed and excluded by name: the earlier story's cut and the design page's refused list. A reproduction on a released binary, above.
3. **Already expressible?** Partly. A second command lowering the counter is a second call (a binding on the emitted event can run it, the stand-in the earlier story's fit review names), so the two writes are not one outcome and a scenario cannot claim them together. A `sets:` of the subject's own `{expr}` reads the subject's value only. A literal or `input.<field>` writes a value the caller computes, which the specification cannot check.
4. **Fit.** The sources exist and have a meaning on the subject (`{increment}` in E3 of `value-expressions.md`, `{expr}` from `ess/27`). The set effects refused them because one entry selects several rows and the source was defined over one. Over a row selected by a filter the reading is the same per row: each selected row's own value before the outcome, the snapshot the filter already reads. Where the entry is over the subject's own entity the subject is excepted, as under every entry. Targets: validation, resolved IR, interpreter, synthesis, diff, docs, the code targets by name.
5. **Second adopter.** Cancelling an order returns its quantity to stock; archiving a task lowers the open count of its project; closing a ticket lowers a queue's backlog.
6. **Cost.** Two sources admitted in `affects:` and `instances:`; a numeric-target check per selected row's entity; the interpreter applies the source per row; a synthesis assertion; one diff line; docs. A source format by policy 2, per DS-D2. No new key.
7. **Considered.** (a) Change nothing: a binding on the emitted event lowers the counter in a second command, unwitnessed as one outcome. (b) `{increment}` only (recommended first cut). (c) `{increment}` and `{expr}` together (recommended). (d) A new `adjusts:` verb: a second spelling of `sets:`, refused.

## Decisions

Accept as a generic feature of set effects; the downstream's models are not copied here.

- **DS-D1, the sources.**
  - A (recommended): `{increment}` and `{expr}` both, over the selected row's own fields and the input. Costs the expression grammar inside a set effect, checked against the entry's entity.
  - B: `{increment}` only, the reported need. Costs a second story the first time a counter is written from another field of the row.
  - C: change nothing. Fails closed: the construct stays refused by name.
- **DS-D2, the format.**
  - A (recommended): the next source format opens with it (policy 2), or the newest open format if it is still unreleased when this lands.
  - B: no format. Costs a document using it reading as refused below the release that added it, with no format to say so.
- **DS-D3, the empty selection and the absent value.**
  - A (recommended): no selected row writes nothing and answers as accepted, as `instances:` does; a selected row that holds the target absent is refused by name when the outcome runs, never skipped silently.
  - B: skip a row holding the target absent. Costs a counter that silently stops counting.
- Recommended: A, A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/command/set_effects.rs` (the refusals quoted under Need)
- inferred: `crates/specify/ess-domain/src/command/` (the source read for an entry), `crates/verify/ess-conformance/src/interpret/execute/` (the per-row write), `crates/verify/ess-conformance/src/synthesize/` (the assertion of `before - n`), `crates/edge/ess-xtask/` (the diff line)
- cited: `docs/design/set-effects-over-filtered-instances.md`, `docs/design/value-expressions.md` (§ E3), `website/docs/guides/specify/selection-effects.md`
- tests: `crates/specify/ess-domain/tests/set_effects.rs`, `crates/verify/ess-conformance/tests/` (existing binaries)

## Source

A downstream, public, report of 2026-11-29 on ess 0.99.14 and 0.99.17: a command that ends a row and lowers a counter of a related row. The probe above was written for this story and run on 0.99.17.
