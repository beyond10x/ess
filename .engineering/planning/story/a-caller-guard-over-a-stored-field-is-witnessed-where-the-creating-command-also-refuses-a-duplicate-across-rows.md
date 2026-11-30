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
revision: 6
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


**The same shape with an input operand** (a second downstream report, 2026-11-30, ess 0.99.21). A
command that records the result for a row compares the row's stored owner with an input
(`when_subject: {predicate: node_id != input.node_id}`), and the row's creating command refuses a
duplicate across stored rows. Reproduced on a neutral model on ess 0.99.22 and on a build of the
0.99.25 integration (which carries 0.99.24): entity `Image {image_id, node_id: String, digest:
String}`, `Preparing → Present | Failed`.

```yaml
  - name: repro.images.Prepare
    input: [{name: node_id, type: String}, {name: digest, type: String}]
    outcomes:
      - name: already-present
        when_related:
          entity: repro.images.Image
          where: {all: [node_id == input.node_id, digest == input.digest, state == Present]}
          exists: true
        error: repro.images.AlreadyPresent
      - name: prepared
        creates: repro.images.Image
        instance: image_id
        sets: {node_id: input.node_id, digest: input.digest}
  - name: repro.images.RecordPresent
    input: [{name: image_id, type: repro.images.ImageId}, {name: node_id, type: String}]
    outcomes:
      - {name: no-such-image, unknown_instance: true, error: repro.images.NoSuchImage}
      - name: not-own-node
        when_subject: {predicate: node_id != input.node_id}
        error: repro.images.NotOwnNode
      - {name: present, moves: repro.images.Image.present, instance: image_id}
      - {name: not-preparing, wrong_state: true, error: repro.images.NotPreparing}
```

```text
refused: refusal[ESS-SYNTH-001]: outcome repro.images.RecordPresent/not-own-node has no scenario `repro.images.RecordPresent/outcome/not-own-node`
  no witness: ``repro.images.Prepare/prepared` a step of the scenario changes rows of the selector's entity in a way synthesis does not follow (a set effect, a binding or a direct setup)` is `row set`, which sends a row-set command whose required branch the rows the scenario arranges do not decide
  help: give the field a type that has a finite value, or drop it from the command's input
```

The same for a `RecordFailed` command with the same guard. Without the `already-present` branch,
and nothing else changed, both `not-own-node` scenarios are written (13 scenarios, no refusal);
without `state == Present`, or with the duplicate check reading `digest` alone, or with an
`external:` `before_row` refusal on the creator, the refusal is the same; without the
`unknown_instance:` branch it is the same. The `already-present` scenario itself is written. With
the guard reading the caller instead (`node_id` set from `{caller: node_id}`, the duplicate check
on `digest` alone) the same model is refused `ESS-SYNTH-003` as above, and written without the
`already-present` branch.

Why, from the code (integration/0.99.24 at `729f61dee17`): the witness of a refusal naming no
subject starts with the absent-subject send, the command sent once for an identity no row carries
with no outcome required, only no event (`synthesize/subject_fact.rs:8476` `absent`, spliced first
in `around_row`, `subject_fact.rs:8954-8960`). The row-set re-check of every scenario
(`synthesize/row_set.rs:5530` `contradictions`, walking the steps with `walk`,
`row_set.rs:1722`) reads a send whose answer the scenario does not require, of a command with an
accepting branch, as an unfollowed change of every entity's rows (`row_set.rs:1745-1752`,
`all_opaque`). The creating command's send after it then has an undecided row-set branch
(`row_set.rs:1050-1051`), and the scenario is taken out. The absent-subject send changes no row: every
accepting branch of that command addresses an existing row and the identity names none. The
two-caller witness of the caller operand starts with the same send (the 0.99.22 suite of the
caller model without the row-set branch shows it), so a fix of the crossed reading alone meets this
re-check next.

## Outcome

`docs/design/caller-values.md` § Synthesis says a refusal for a caller who is not the record's owner
is witnessed with two callers: `first` creates the row, `second` sends the command and is refused.
That holds also where the row's creating command carries a row-set refusal over its own entity (a
duplicate across stored rows), with or without a caller read in that refusal. Where no reading can
arrange the row under one caller and send the command as the other, the refusal names the row-set
branch that stands in the way, not "no candidate satisfies stored account_id".

The same holds where the guard compares the stored field with an input instead of the caller
(`when_subject: {predicate: node_id != input.node_id}`): the row is created with one value and the
command sent with another, as it is where the creator has no row-set refusal. The absent-subject
send at the head of such a witness, which changes no row, leaves the rows of later sends decided,
so the row-set re-check keeps the scenario. Where a row-set branch still stands in the way, the
refusal names it and its help does not say "give the field a type that has a finite value".

## Acceptance

1. Two neutral models committed under `.engineering/repro/<this story>/`, the caller model and the
   input model of § Need: on the base, `ess verify conform synthesize` refuses
   `CloseNote/outcome/not-yours` `ESS-SYNTH-003` and `RecordPresent/outcome/not-own-node` and
   `RecordFailed/outcome/not-own-node` `ESS-SYNTH-001`.
2. Red first, in an existing `ess-conformance` test binary: synthesis writes `not-yours` with `OpenNote`
   sent as the first caller and `CloseNote` as the second, expecting `NotYours`; `OpenNote/outcome/taken`
   keeps its scenario; `ess verify conform run --target interpreted` passes every scenario.
3. Red first, in the same binary: synthesis writes both `not-own-node` scenarios of the input model,
   `Prepare` sent with one `node_id` and the record command with another, expecting `NotOwnNode`;
   `Prepare/outcome/already-present` keeps its scenario; `ess verify conform run --target
   interpreted` passes every scenario.
4. A mutant interpreter that ignores the caller in `when_subject:` fails the `not-yours` scenario; one
   that ignores the input operand in `when_subject:` fails the `not-own-node` scenarios.
5. A model without a row-set refusal on the creator keeps its suite bytes; the byte-pin targets of
   `AGENTS.md` § Gate stay green or name this story beside a re-pin.
6. Every new test runs in 60 s or less; each model's synthesis time is reported before and after.

## Fit review

1. **Need.** A refusal over a stored owner field must be witnessed although the row's creator
   refuses duplicates across rows, whether the guard compares that field with a caller attribute or
   with an input. The requesters proposed nothing; one worked around with a seed, the other left the
   duplicate refusal out of the creator and wrote it down as open.
2. **Class.** Defect, one cause with two refusal sites: the creating command's cross-row duplicate
   refusal leaves no witness for a later guard over a stored field. Caller operand:
   `docs/design/caller-values.md` § Synthesis promises the two-caller witness; synthesis refuses it
   (`crates/verify/ess-conformance/src/synthesize/caller.rs`, `merge_cross`, the note text at
   `synthesize.rs:629`; the refusal reason at `synthesize/subject_fact.rs:9944`). Input operand:
   the witness is built and then taken out by the row-set re-check, which reads the absent-subject
   send at its head as an unfollowed change of every row (`synthesize/row_set.rs:1745-1752` in
   `walk`, `row_set.rs:5530` `contradictions`; the send from `subject_fact.rs:8476` `absent`), so
   `ESS-SYNTH-001` names the creator's `prepared` send. The caller witness starts with the same send,
   so the two sites are fixed together.
3. **Already expressible?** Only with a seed (`--synthesis-seed`), which serves the subject-row branch
   by design (`docs/design/synthesis-seeds.md` § "Arrangement and obligation") and moves the arranged
   row out of what the specification states. Not an answer under policy 1. Leaving the duplicate
   refusal out of the creator changes the specification to suit synthesis.
4. **Fit.** Grid R, caller column and input column, `when_subject:` row: already `yes`; this is
   synthesis meeting its own design. No vocabulary.
   `story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers` (0.99.25) does the same
   for `when_related:`, row sets and set effects and does not change this path (a build of that work
   refuses the caller model above the same way, and a build of the 0.99.25 integration refuses the
   input model as 0.99.22 does). Targets: synthesis only.
5. **Second adopter.** A ticketing model: `OpenTicket` refuses a second open ticket with one subject
   (row set, `exists: true`), the ticket records `{caller: team_id}`, and `Reassign` refuses a caller
   of another team (`when_subject: {predicate: team_id != caller.team_id}`). The input-operand report
   (2026-11-30, ess 0.99.21) is a second adopter of the same shape: an agent prepares an artefact
   once per host and digest and records the result only for its own host.
6. **Cost.** No format, suite major or IR change; a suite that refused gains scenarios.
7. **Considered.** (a) Change nothing, document the seed: the seed moves the checked figure out.
   (b) Let the crossed reading arrange the creator's row under the first caller beside the row-set
   search, and let the row-set walk follow an absent-subject send as changing no row where every
   accepting branch of its command addresses an existing row (chosen). (c) Refuse by name with a
   hint toward a seed: honest, still loses the witness. (d) Drop the absent-subject send from such
   witnesses: loses the check that a refusal reading a stored row publishes nothing for a missing
   one.

## Decisions

Accept, redesigned: the requester asked for nothing specific; the need is the documented two-caller
witness.

2026-11-30, the input-operand report: same cause, folded in here rather than filed as its own
story. Both refusals disappear when the creator's row-set refusal is removed and nothing else
changes, and the caller witness carries the same absent-subject send the input witness is refused
over. The title names the caller operand only; the body covers both.
