---
format: aep.planning-md/3
id: story:an-outcome-may-move-the-rows-of-one-entity-by-more-than-one-transition-when-no-row-can-take-two
kind: story
status: draft
title: An outcome may move the rows of one entity by more than one transition when no row can take two
summary: Two affects entries with moves over one entity are refused (ESS-COMMAND-004), so a command that admits or ends one row cannot also return other rows of the entity in the same outcome (downstream report, 2026-11-29)
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:related-record-effects
- informed_by: story:each-entry-moves-the-rows-its-elements-name
- informed_by: story:feature-request-452
revision: 1
---
## Need

A downstream (2026-11-29, ess 0.99.18) has a command that admits one row, releases one, or ends one, and in the same outcome must return other rows of the same entity to an earlier state, for example the other running rows of the one slot the admitted row takes. It cannot say both in one outcome. Its workaround is a flag on those rows and a second level step that moves the flagged rows, so the return is not one outcome and no scenario claims the two moves together.

Reproduced on 0.99.19 with a model written for this story: an entity `Job` with a `slot` and states `Waiting`, `Running`, `Held`, and transitions `start` (`Waiting` to `Running`), `pause` (`Running` to `Waiting`), `hold` (`Waiting` to `Held`). A command `Start` whose outcome is `moves: Job.start` with `instance: job_id` and two `affects:` entries over `Job`, one `moves: Job.pause` where `slot == subject.slot` and one `moves: Job.hold` where `slot != subject.slot`:

```text
ESS-COMMAND-004 conflicting_declaration: outcome `started` of `queue.job.Start` moves rows of `queue.job.Job` in `affects[0]` and again in `affects[1]`; an outcome takes one transition per entity, since one row both entries select would have to take two
```

What is allowed today, on the same model: the subject's own `moves:` with one `affects:` entry that moves the entity's other rows validates (the subject is never among the rows its own entity's entries select). So the limit is a second moving entry over one entity, in one outcome. The documentation states it: "One outcome moves the records of one entity at most once: a second entry with `moves:` over the same entity is refused" (`website/docs/guides/specify/selection-effects.md`), and the code comment gives the reason: "a row both select would have to take two, and no order between their moves is defined" (`one_move_per_entity` in `crates/specify/ess-domain/src/command/set_effects.rs`). Two `each:` entries are the exception, because they apply in the order written (`story:each-entry-moves-the-rows-its-elements-name`).

## Outcome

From the format named under Decisions, one outcome may carry several `affects:` entries with `moves:` over one entity when no row can take two of the moves: the transitions' `from` states are pairwise disjoint, so a row resting in one transition's `from` state is outside every other's. Every entry's filter reads the store as it was before the outcome (the snapshot a filter reads today), so the entries are order-free. A pair whose `from` states share a state stays refused, and the refusal names the shared state.

## Acceptance

Each test runs in 60 s or less.

1. Red first, `crates/specify/ess-domain/tests/set_effects.rs`: the model above, with two moving entries whose `from` states are `Running` and `Waiting`, validates at the new format and is refused below it naming the format; today it is `ESS-COMMAND-004` with the text quoted under Need.
2. Two entries whose transitions share a `from` state stay refused at the second entry, naming the shared state and both entries.
3. The interpreter applies both: rows the first filter selects that rest in its `from` state take its transition, rows the second selects that rest in its own `from` state take that, a row resting elsewhere is left, and the result does not depend on the order the entries are written in.
4. Synthesis arranges, for each entry, rows it selects resting in its `from` state and rows it selects resting outside it, and reads every row back from the unfiltered view the single-entry form already requires; the suite fails a target that applies the second entry to a row the first moved.
5. `ess verify diff` reports an added or removed moving entry as it does today. The generated Rust, Go, Web and Clap targets and Entity Runtime lowering refuse a set effect by name as they do (`SetEffectUnsupported`).
6. `website/docs/guides/specify/selection-effects.md` and `docs/design/set-effects-over-filtered-instances.md` state the new rule and the sentence "at most once" is replaced by it.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** One outcome returns or releases some rows of an entity while it admits or ends another, with more than one transition over that entity. The requester proposed no syntax.
2. **Class.** Gap, refused by name with a reason that does not hold where the `from` states are disjoint.
3. **Already expressible?** Partly: one moving entry beside the subject's own move validates. For more than one, a flag on the rows and a second level step, or a binding on the emitted event running a command that moves them. Both put the second move outside the outcome, so one scenario step cannot claim the pair and the interleaving is a runtime race. That is the idiom of the requester; it moves a checked figure (which rows come back) out of one outcome.
4. **Fit.** Cell: the effect grid of G2 (`docs/design/generic-language-features.md`), row `affects:` with `moves:`. The reuse is the existing rule "a record resting outside the transition's `from` states is left as it is" (`selection-effects.md`), which makes disjoint `from` sets order-free with no new semantics; the `each:` pair already shows a written order is not the only form. No new key. Targets: validation, resolved IR, interpreter, synthesis, diff, docs, and the code targets by name.
5. **Second adopter.** Granting a seat to one booking returns the other held bookings of the same seat to waiting and cancels the expired ones; promoting one task to in progress pauses the other in-progress tasks of the same owner and parks the blocked ones.
6. **Cost.** A validation rule replaced (disjointness of `from` sets instead of a count); one source format by policy 2 (MV-D2), since a document that validates now would read as refused below; a synthesis arrangement per entry. No new key.
7. **Considered.** (a) Change nothing: the flag and second step. (b) Written order for every pair, as `each:` entries: a row may take two moves, which the rule's reason names as undefined for selections that overlap. (c) Disjoint `from` states: chosen; it defines nothing new.

## Decisions

Accept as a generic feature of set effects. The downstream's model is not copied here.

- **MV-D1, the rule.**
  - A (recommended): several moving entries over one entity when their `from` states are pairwise disjoint; filters read the store before the outcome; a shared `from` state is refused naming it.
  - B: written order for every pair, each entry reading the rows the earlier ones left. Costs a row taking two moves, and an order a reader must know.
  - C: change nothing; the refusal stays and the idiom is a second command. Fails closed.
- **MV-D2, the format.**
  - A (recommended): the next source format opens with it (policy 2), or the newest open format if it is unreleased when this lands.
  - B: no format. Costs a document reading as refused with no format to say so.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/command/set_effects.rs` (`one_move_per_entity`)
- inferred: `crates/verify/ess-conformance/src/interpret/execute/` (the application of the entries), `crates/verify/ess-conformance/src/synthesize/` (the arrangement per entry)
- cited: `website/docs/guides/specify/selection-effects.md`, `docs/design/set-effects-over-filtered-instances.md`
- tests: `crates/specify/ess-domain/tests/set_effects.rs`, `crates/verify/ess-conformance/tests/` (existing binaries)

## Source

A downstream, public, report of 2026-11-29 on ess 0.99.18. The probe above was written for this story and run on 0.99.19.
