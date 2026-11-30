---
format: aep.planning-md/3
id: story:a-caller-guard-over-a-stored-field-is-witnessed-where-the-creating-command-also-refuses-a-duplicate-across-rows
kind: story
status: draft
title: A caller guard over a stored field is witnessed by two callers where the row's creating command also refuses a duplicate across stored rows
summary: A when_subject caller guard is refused ESS-SYNTH-003 when the creator of its row carries a row-set duplicate check (0.99.14 to 0.99.22; downstream report 2026-11-30)
tags:
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-synthesis
- informed_by: story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers
revision: 1
---
## Need

A downstream report (2026-11-30, ess 0.99.14, worked around): commands guarded on a caller attribute
against a stored row are refused `ESS-SYNTH-003`, and a creating command that refuses a duplicate across
stored rows no longer gets its scenarios; synthesis seeds clear only the subject-guard refusals.

Reproduced on a neutral model on ess 0.99.14, 0.99.22 and a build of the 0.99.25 caller-row work
(`ess/37`): entity `Note {note_id, account_id: String, title: String, rank: Integer}`, `Open → Closed`
by `close`; actor `Member` with `attributes: [{name: account_id, type: String}]`, granted every command.

```yaml
  - name: repro.notes.OpenNote
    input: [{name: title, type: String}, {name: rank, type: Integer}]
    outcomes:
      - name: taken
        when_related: {entity: repro.notes.Note, where: title == input.title, exists: true}
        error: repro.notes.TitleTaken
      - name: opened
        creates: repro.notes.Note
        instance: note_id
        sets: {account_id: {caller: account_id}, title: input.title, rank: input.rank}
  - name: repro.notes.CloseNote
    input: [{name: note_id, type: repro.notes.NoteId}]
    outcomes:
      - name: not-yours
        when_subject: {predicate: account_id != caller.account_id}
        error: repro.notes.NotYours
      - name: closed
        moves: repro.notes.Note.close
        instance: note_id
```

```text
refused: refusal[ESS-SYNTH-003]: outcome repro.notes.CloseNote/not-yours has no scenario `repro.notes.CloseNote/outcome/not-yours`
  no candidate of the 2 tried satisfies ``repro.notes.Note` stored account_id selecting this branch, over the rows 2 bounded arrangements left`
note: `repro.notes.CloseNote/outcome/closed` retains its ordinary witness without a mixed-caller same-row witness: the mixed invocation planner retained the ordinary outcome: …
```

The same for an `updates:` command with the same guard. With the `taken` branch removed, and nothing
else changed, both `not-yours` scenarios are written (0.99.22: 7 scenarios, no ESS-SYNTH-003). With
the duplicate check scoped by an input (`where: {all: [account_id == input.account_id, title ==
input.title]}` beside `when: account_id != caller.account_id`) the refusal is the same. The `taken`
scenario itself is written on every version tried. So the cross-row duplicate check on the creating
command is what stops the documented two-caller witness of a caller guard over the rows it creates.

## Outcome

`docs/design/caller-values.md` § Synthesis says a refusal for a caller who is not the record's owner
is witnessed with two callers: `first` creates the row, `second` sends the command and is refused.
That holds also where the row's creating command carries a row-set refusal over its own entity (a
duplicate across stored rows), with or without a caller read in that refusal. Where no reading can
arrange the row under one caller and send the command as the other, the refusal names the row-set
branch that stands in the way, not "no candidate satisfies stored account_id".

## Acceptance

1. A neutral model committed under `.engineering/repro/<this story>/` (the model above): on the base,
   `ess verify conform synthesize` refuses `CloseNote/outcome/not-yours` `ESS-SYNTH-003`.
2. Red first, in an existing `ess-conformance` test binary: synthesis writes `not-yours` with `OpenNote`
   sent as the first caller and `CloseNote` as the second, expecting `NotYours`; `OpenNote/outcome/taken`
   keeps its scenario; `ess verify conform run --target interpreted` passes every scenario.
3. A mutant interpreter that ignores the caller in `when_subject:` fails the `not-yours` scenario.
4. A model without a row-set refusal on the creator keeps its suite bytes; the byte-pin targets of
   `AGENTS.md` § Gate stay green or name this story beside a re-pin.
5. Every new test runs in 60 s or less; the model's synthesis time is reported before and after.

## Fit review

1. **Need.** A caller-ownership refusal over a stored row must be witnessed although the row's
   creator refuses duplicates across rows. The requester proposed nothing; their workaround is a seed.
2. **Class.** Defect: `docs/design/caller-values.md` § Synthesis promises the two-caller witness;
   synthesis refuses it (`crates/verify/ess-conformance/src/synthesize/caller.rs`, `merge_cross`,
   the note text at `synthesize.rs:629`; the refusal reason at `synthesize/subject_fact.rs:9944`).
3. **Already expressible?** Only with a seed (`--synthesis-seed`), which serves the subject-row branch
   by design (`docs/design/synthesis-seeds.md` § "Arrangement and obligation") and moves the arranged
   row out of what the specification states. Not an answer under policy 1.
4. **Fit.** Grid R, caller column, `when_subject:` row: already `yes`; this is synthesis meeting its
   own design. No vocabulary. `story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers`
   (0.99.25) does the same for `when_related:`, row sets and set effects and does not change this
   path (a build of that work refuses the model above the same way). Targets: synthesis only.
5. **Second adopter.** A ticketing model: `OpenTicket` refuses a second open ticket with one subject
   (row set, `exists: true`), the ticket records `{caller: team_id}`, and `Reassign` refuses a caller
   of another team (`when_subject: {predicate: team_id != caller.team_id}`).
6. **Cost.** No format, suite major or IR change; a suite that refused gains scenarios.
7. **Considered.** (a) Change nothing, document the seed: the seed moves the checked figure out.
   (b) Let the crossed reading arrange the creator's row under the first caller beside the row-set
   search (chosen). (c) Refuse by name with a hint toward a seed: honest, still loses the witness.

## Decisions

Accept, redesigned: the requester asked for nothing specific; the need is the documented two-caller
witness.
