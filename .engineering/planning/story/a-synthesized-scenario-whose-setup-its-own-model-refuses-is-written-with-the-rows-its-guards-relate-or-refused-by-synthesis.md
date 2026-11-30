---
format: aep.planning-md/3
id: story:a-synthesized-scenario-whose-setup-its-own-model-refuses-is-written-with-the-rows-its-guards-relate-or-refused-by-synthesis
kind: story
status: draft
title: A synthesized scenario whose setup its own model refuses is written with the rows its guards relate, or refused by synthesis
summary: '25 of 201 scenarios of a downstream model fail interpreted on 0.99.0 to 0.99.2: a link compared with an input (older than 0.97.4) and a re-pointed creation (regression fd8a86bcf3, 0.98.0); two red tests, fixes planned'
tags:
- conformance
- defect
- external-request
- gap-reports-2026-11-24
relations:
- serves: vision:O2
- informed_by: story:a-guard-compares-a-link-field-with-an-input
- informed_by: story:a-setup-runs-refusal-names-the-real-cause-where-its-branch-has-a-scenario-of-its-own
revision: 18
---
## Summary

A synthesized conformance suite of a downstream application's model fails 25 of its 201 scenarios
when it runs against the declared interpreter of that same model (`ess verify conform run --target
interpreted`); the identical numbers hold on 0.99.0, 0.99.1 and 0.99.2. The suite of 0.97.4 had 124
scenarios and all passed. All 25 failing scenarios are among the 77 that 0.97.4 did not write: 17
were first written, and failing, by 0.98.0, the other 8 by 0.99.0. A scenario the interpreter of
its own model refuses is a synthesis defect: the setup step sends an input the model's own guards
refuse, or sends rows apart from the link the subject holds, so the model answers a refusal that
the scenario did not expect.

## Evidence

Three groups, by the reporter's counts and by the diagnosis (each verdict is by reading and by the
red test named; reductions are generic models, committed as tests):

1. **A link compared with an input, beside refusals that read the row the input names.** 13
   scenarios of two reply commands, answered with a "not a reply of that kind" refusal. A command
   has a `when_subject` guard that compares the subject's stored link with an input
   (`stored ref != input ref`) beside `when_related` refusals that read the row that input names.
   The later branches are sent a related row arranged apart from the subject's link, and a setup
   that ignores the held-state guards, so the model answers the held-state refusal where the
   scenario expects a later outcome; the interpreter follows the declared precedence. Older than
   0.97.4: the reduction fails on every release from 0.97.4 to 0.99.2, and the larger coverage of
   0.98.0 and 0.99.0 exposes it. No regression commit.
   Red test `a_link_guard_beside_a_missing_row_refusal_on_the_same_input_passes_its_own_model` in
   `crates/verify/ess-conformance/tests/link_field_guard.rs`, commit `32f75b7249` (0.07 s for the
   binary): the interpreter refuses two scenarios of the reduction with an "other-account" refusal.
2. **An "elsewhere" refusal.** 8 scenarios of three commands. Two causes under one refusal name:
   6 scenarios of one command are group 1's defect (a stored environment compared with an input
   beside related refusals on that input); the 2 others fail in a setup grant whose component lives
   in another environment than the one sent, the symptom of group 3 (the mechanism is inferred by
   pattern, not traced).
3. **A setup creation refused by the guards of its own creating act.** 4 scenarios of a revoke
   command have the grant command of their setup step answered with a "namespace not allowed"
   refusal. The revoke's scenarios point the created row's stored link at an arranged row by
   rewriting the creating act's input (`relink`, the `Link::Row` arm of
   `crates/verify/ess-conformance/src/synthesize/related_guard/stored.rs`), and that act was
   arranged as its own scenario (`as_own_scenario`) with rows its guards relate to the old link, so
   the rewritten send is refused. A regression of `fd8a86bcf3` (released in 0.98.0): at its parent
   `df7eb37a65` the revoke outcome is refused by synthesis and 13 scenarios pass; at `fd8a86bcf3`
   it is written, 17 scenarios, 4 fail.
   Red test `a_setup_run_arranged_as_its_own_scenario_keeps_the_rows_its_guards_relate` in
   `crates/verify/ess-conformance/tests/related_guard_multiple_vias.rs`, commit `a8d35b75de` (binary
   3.33 s, 19 tests): the interpreter refuses four scenarios of the reduction.

Both red tests are on the branch `fix/n88-n89-2026-11-25` (pushed at `a8d35b75de`), without a fix.

## Fix plan (by group, not built)

- Group 1, `related_guard.rs` (`drive` and `drive_several_strict` for a command with a subject):
  where a `when_subject` guard answered before the branch compares a stored link of the subject
  with the input that a `when_related` read uses as its via, bind that via to the row the subject's
  link names (the pins and bound values) instead of arranging a row beside it; where the branch
  needs another row there, refuse the branch with a note (as the "no account" outcome below an
  "other account" row needs).
- Group 3, `related_guard/stored.rs` (`relink`, the `Link::Row` arm): refuse the scenario as
  unpointed where a `when_related` guard that the creating act answers before its writer relates
  the row the rewritten input names to another input (a predicate over another row reading that
  input, or over that row reading another input), so the scenario is refused as on 0.97.4 instead
  of sent a creation its own guards refuse. Later: re-arrange the creator with the link bound.
- Group 2 follows from the two above; its two scenarios of the group 3 symptom are checked after
  group 3, since their mechanism was not traced.

## Acceptance

- The two red tests are green with the fixes, and the interpreted run of the reporter's model class
  passes every scenario that is written: a scenario the interpreter of its model refuses is
  refused by synthesis with a note instead.
- Suites move. A fix that refuses a branch or binds a different row changes the written suites;
  every moved committed suite and byte pin is re-pinned in the change with its cause beside it, and
  the release's `CHANGELOG.md` names the moved suites.
- The fix leaves group 3's 0.97.4 behaviour (the revoke outcome refused by synthesis) where the
  creating act's guards refuse the rewritten send, and writes the scenario again where the creator
  is re-arranged with the link bound.

## Fit review

1. **Class.** A defect of synthesis (a suite that fails against its own model). Group 3 is a
   regression of `fd8a86bcf3`; group 1 is older than 0.97.4.
2. **Release.** A fix moves suites, so it is a release of its own after 0.99.3 (the patch release
   of `story:a-setup-run-that-falls-back-to-its-creating-commands-own-scenario-builds-that-scenario-once-per-distinct-arrangement-not-once-per-candidate-row`),
   not part of it. The changelog names the moved suites.
3. **Borders.** `story:a-guard-compares-a-link-field-with-an-input` (a link compared with an input
   is refused, ESS-SYNTH-003; implemented) and
   `story:a-setup-runs-refusal-names-the-real-cause-where-its-branch-has-a-scenario-of-its-own`
   (a draft about the refusal text).
4. **Safety net.** A check after synthesis that runs each written scenario against the model is a
   story of its own:
   `story:a-synthesis-runs-each-written-scenario-against-the-declared-interpreter-of-its-model-and-turns-a-failing-one-into-a-refusal-with-a-note`.

## Decisions

- None open. The release route of the fixes (after 0.99.3, a release of its own) follows from the
  moved suites.

- D153 (the coordinator, 2026-11-26): N90B and N95 ship in 0.99.6, N93 in 0.99.7, each a patch release from the previous tag.

## Delivery

Branch `fix/n88-a-synthesized-setup-is-accepted-by-its-own-model`, head
`090b691e2dc686620b0940243b297885a6d3c67b`, pushed: the group 3 fix `39f1b33bc3`, a third red test
`4eb8a5a6a3` (`a_link_guard_on_the_input_naming_a_row_beside_passes_its_own_model`), and the group
1 fix `090b691e2d`. On the reported model 0 of 178 scenarios fail (25 of 201 on 0.99.2). 23
scenarios are no longer written; each of them failed before, and none that passed was lost. No
committed byte table moved. The gate ran every step with exit 0.

Tagged 0.99.4 on `daae8ebd1d` (branch `hotfix/0.99.4`, release commit `78c4ba842c`); the tag's
release run 45621137834 takes the full gate and was in progress when this was written.

0.99.4 is released (2026-11-25): the tag's release run 45621137834 took the full gate and ended in
success; the release is public at https://github.com/beyond10x/ess/releases/tag/0.99.4 with four
archives and `SHA256SUMS`, authored by the organization bot. Pull request 832 brings
`hotfix/0.99.4` to `main` with `main` merged in (head `c788b3bb79`); it was open when this was
written.

0.99.3 and 0.99.4 are on `main` since 2026-11-25 20:02 CET (pull request 832, merge commit `760b555161`).

N93: in 0.99.7, prepared on branch `hotfix/0.99.7` at `e4232da4eb`; not tagged when written.

0.99.7 is released (2026-11-26 13:17 CET) with the N93 fix, a branch reading the row the subject links is sent that row: https://github.com/beyond10x/ess/releases/tag/0.99.7. It is on `main` through pull request 839 (https://github.com/beyond10x/ess/pull/839, merge commit `a861afd90e`, merged 2026-11-26 18:33 CET).

0.99.15 is approved and not yet tagged (2026-11-28 16:41 CET): branch `hotfix/0.99.15`, head `4ae5283079`, pull request 855 open; the operator session decided at 16:12 CET to tag that commit after 0.99.14 is published. One of its fixes belongs here: the scenarios lost since 0.99.4. The group 3 fix `39f1b33bc3` made `relink()` in `crates/verify/ess-conformance/src/synthesize/related_guard/stored.rs` refuse every rewrite of a creating act whose guards relate the row its input names to another input, also where a party guard over a row the caller opened (`party_a: {caller: party}`) is decided not to hold for a send from that party. `still_taken()` now evaluates each such branch over what the arranged row holds and the literals the act is sent, and the refusal stays wherever one holds or is undecided. Test `party_guards_of_a_relinked_row`, red on 0.99.14 (1 of 2), green; its shelf pair, which failed on 0.99.2, stays refused. On a public block library 1074 scenarios become 1081: the 7 lost at 0.99.4 are written again, every other scenario is byte-identical, and the library's root suite passes 1136 of 1136 against the interpreter. Not released when this was written.

0.99.15 is tagged and was never published (2026-11-28): tag 0.99.15 on `4ae5283079`, pull request 855; its release gate failed, and 0.99.16 changes the refusal code it reused. 0.99.16 is tagged (2026-11-28 20:17 CET) on `d67f06f31a` and was never published: its release gate (run 46180319574) failed on two tests that pin the synthesis refusal catalogue. 0.99.17 is released (2026-11-29 02:21 CET), https://github.com/beyond10x/ess/releases/tag/0.99.17, five assets, authored by the organization bot, release run 46203395498; it carries every change of 0.99.15 and 0.99.16, the rewrite through a stored reference among them, and the two pins.

0.99.21 is released (2026-11-29 16:36 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.21 with four archives and `SHA256SUMS`, authored by the organization bot (pull request 860; the publish succeeded on its second attempt). It carries the two fixes of "Reported again on 0.99.18 and 0.99.19" (the copied field under a related-row guard, and a related row's field compared with an input) that 0.99.20 shipped and never published: tag 0.99.20 is on `19dc74ffc2` (pull request 859), its release run was cancelled when a test of its own found a model of its own red (see `story:a-text-operator-reads-a-binder-or-a-field-as-its-operand`), and its pull request was closed in favour of 0.99.21.

0.99.22 is released (2026-11-29 19:45 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.22 with four archives and `SHA256SUMS`, authored by the organization bot (publish run 46296278454); tag 0.99.22 is on `b3f9730520` (pull request 861, merged into `main` as `7d3c8e4f28`). Two fixes of this story's family:

- a refusal that holds when a stored field of a row is defined and differs from an input, on a row whose creating command reads a related row and compares it with two or more of its input fields, is arranged and its scenario written (it was refused `ESS-SYNTH-003`, "no candidate of the 3 tried satisfies `<Entity>` stored ..., over the rows 3 bounded arrangements left", on 0.99.19 and on 0.99.21); the creation falls back to the guard-directed drive the related-row guard uses, as the existence branches do;
- the further row an accepting branch is witnessed on is sent with an Optional input's reference left out where a command also reads a related row through that input (it was sent naming a row no step created, and a target answered the `exists: false` branch); where the reference is required, no further row is sent.

The red test is a neutral model in `ess-conformance` (a subject row created with a stored field from its input, a second command that refuses first when the field is defined and differs from the input), extended with an Optional reference; both were red before. One downstream model went from 1,075 scenarios with 498 refusals to 1,076 with 497, every scenario passing the interpreted target. The first push of the tag's branch moved two committed suites through a refactor of the fix and the slow lane went red on the pull request; it was a regression of the refactor, fixed in code, and no table was re-pinned.

A release of the tags 0.99.15, 0.99.16 and 0.99.20, which have none, is owed: backfill runs of `release.yml` one at a time after 0.99.23 is published, each release then carrying a note that it is superseded (0.99.20 by 0.99.21; 0.99.15 and 0.99.16 by 0.99.17, the next published). The check "every version tag has a release" is red on the tag runs of 0.99.18 and 0.99.21 until they exist. Not done when this was written.

## Left open

The 23 scenarios are refused by synthesis and not arranged; arranging them is not built.

## Reported after 0.99.4

Reported 2026-11-25 on 0.99.4 by a downstream application: several scenarios of a command whose branches read the row the subject links are refused with "no candidate of the 0 tried satisfies" a branch that "refuses first". This is the first half of group 1 of the Fix plan and of "Left open".

Verdict: a defect, an arrangement that is not built, in `arranged_at` of `crates/verify/ess-conformance/src/synthesize/related_guard.rs` (the early `GuardUnsatisfiable` with `tried: 0`, commit `090b691e2d`, 0.99.4); the shape is wrong since before 0.97.4. The refusal is right for what synthesis builds: it arranges the row the input names apart from the subject, so an earlier branch with the guard `<link> != input.<field>` answers first (0.99.1 wrote those scenarios and they failed). The arrangement a hand-written scenario uses, where the input names the row the subject links, is not built.

Cause. "0 tried" is literal: no filter empties a list. `arranged_at` returns before any candidate when `subject_link_refuses` finds that guard answered first and the field names the focus row or a row beside it. Three of the refused branches belong to `story:a-link-copied-from-a-related-row-s-proved-reference-is-itself-proved-so-a-command-reading-it-needs-no-dead-exists-false-branch` (a dead branch: no arrangement exists at all). Reading through the stored link instead (`stored::arranged_at`) does not help the reported shape: a link copied from another row's field is refused ("does not write it from its input unchanged"), and where the creator writes the link from its input the scenarios are written but send the compared input as a placeholder, so the earlier branch answers on the interpreted target (a further defect of the same class, `related_guard/stored.rs`). The refusal of a revoke on a revoked row is group 3 of this story (0.97.4 behaviour restored, by design).

Reduction: a generic model with an order, a store, and a command that ships an order from a store, reproduces the refusals on the 0.99.5 binary; a hand arrangement exists (open the store, place the order at it, freeze it, ship naming it).

Fix plan, in order: (1) `arranged_at`, where `subject_link_refuses` fires for the read field, arranges through `stored::arranged_at` with the subject's link as the read row and binds `input.<field>` to that row instead of refusing; (2) `stored::arranged_at`, non-absent arm, binds every `input.<field>` that a step-3 guard `<link> != input.<field>` compares to the linked row's instance, which fixes the placeholder send; (3) a relink through a link a creator copies from another row's field, arranging that row's link first (the reported shape needs it; no strategy has it).

Built (2026-11-26): branch `fix/n93-a-branch-reading-the-row-the-subject-links-is-sent-that-row`, head `b0054486c1`, pushed. Red tests, each in `link_field_guard.rs`: A `a_branch_reading_the_row_the_input_names_beside_a_link_refusal_is_sent_the_subjects_own_row` (`746bf7b55b`), B `a_branch_reading_the_subjects_stored_link_beside_a_link_refusal_is_sent_that_row` (`298cd5d7e1`), C `a_branch_beside_a_link_refusal_is_sent_the_subjects_own_row_where_the_link_is_copied_from_another_row` (`f32b46797b`), D `a_branch_reading_two_rows_beside_a_link_refusal_is_sent_the_subjects_own_row` (`be63bb054e`, the reported shape with a second row beside). Fixes: part 2 (`7f63a3f059`), part 1 (`61f63169e8`), part 3 (`b7e0c1e132`), part 4 (`ad3c57b4e6`, several rows). `link_field_guard` 13 of 13; the gate ran every step with exit 0 on the third run and no committed byte row moved; the longest test was 48.5 s. Planned for 0.99.6 or 0.99.7.

## Reported again on 0.99.9: a child under the same parent

Reported 2026-11-28 by a second downstream application, on 0.99.2 and checked on 0.99.9: 5 scenarios
of one specification are refused `ESS-SYNTH-003` since 0.99.4 (the refusal of `39f1b33bc3`, the
group 3 fix above) where 0.99.2 wrote them and they failed on the interpreter. The refusal is
right; the downstream asks for the scenarios.

Shape, generic. A parent entity stores a list of names (slots of a shelf). A creating command
places a child under a parent and checks, through `when_related: {via: input.parent_id, predicate:
not exists …}`, that the named slot is one of the parent's own. An updating command moves a child
to another slot and checks the slot against the parent its stored link names (`when_related: {via:
parent_id, …}`). Synthesis arranges the guard of the updating command on one parent and creates the
child through the creating command, which relates the parent its input names to another of its
inputs (the slot) before storing it; the arrangement then creates the child under the other
parent, with a slot that is not one of the first parent's, so the setup's own creating command
answers "unknown slot". Since 0.99.4 synthesis refuses these scenarios instead:

```text
refused: refusal[ESS-SYNTH-003]: outcome shelves.rack.MoveTag/moved has no scenario `shelves.rack.MoveTag/outcome/moved`
  no candidate of the 0 tried satisfies `the stored `shelf_id` of the addressed subject: `shelves.rack.PlaceTag` relates the row `input.shelf_id` names to another of its inputs before storing it, and the arrangement created the subject naming another row`
```

Neutral reproduction on 0.99.9:
`.engineering/repro/a-synthesized-scenario-whose-setup-its-own-model-refuses-is-written-with-the-rows-its-guards-relate-or-refused-by-synthesis/system.yaml`.
`ess verify conform synthesize` writes 6 scenarios and refuses 4: `MoveTag/outcome/moved`,
`MoveTag/outcome/unknown-slot` and the invariant scenario after `MoveTag/moved` as `ESS-SYNTH-003`,
and `MoveTag/outcome/no-tag` as `ESS-SYNTH-008`. The downstream's 5 scenarios are the same family
(three branches of the moving command and two invariant scenarios built on them).

Wanted, as a witness: where the creating command checks a value of its input against the row it
relates (a slot of that parent), the arrangement picks the child's value from the same parent the
guard was arranged on (the parent's own list), and sends the creating command the parent and a
value of that parent together. This is the "arranging it is not built" of Left open for the case
where the creating command's own guard decides whether the value is one of the related row's. No
format key; a suite of a model that has the shape gains scenarios and keeps the bytes of every
other scenario.

Acceptance, added: on the reproduction above, the three `ESS-SYNTH-003` refusals become scenarios
that pass `ess verify conform run --target interpreted`; a model whose creating command's check
cannot hold for any value of the parent keeps the refusal and names the check.

## Reported again on 0.99.2: four groups of ESS-SYNTH-003 beside a command's other refusals (2026-11-28)

Reported 2026-11-28 by a downstream control-plane specification, on 0.99.2: one command P, addressing a request R and a cluster C by two inputs, has 10 outcomes refused `ESS-SYNTH-003`, "no candidate of the N tried satisfies ...", in four groups by refusal text. Another 26 outcomes of the same command are refused `ESS-SYNTH-001` for a different cause, on `story:a-selector-rows-test-over-a-related-entity-whose-tie-key-is-a-minted-identity-is-arranged-by-the-identity-its-creator-answers`. The four groups, with the number the refusal gives:

1. 1 outcome: "no candidate of the 3 tried satisfies `<R>` stored related row selecting this branch, over the rows 3 bounded arrangements left".
2. 3 outcomes: "no candidate of the 1 tried satisfies a row of `<C>` for `input.c_id` of `<P>` on which no branch answering before `<outcome>` is selected, beside the row the scenario is arranged around". Each of the three branches tests a pair of fields of the row `input.c_id` names.
3. 3 outcomes: "no candidate of the 16 tried satisfies `<C>` stored related row selecting this branch, over the rows 16 bounded arrangements left; a move toward it reads a related row of `<C>` itself, which is arranged one level deep and only where its lifecycle starts".
4. 3 outcomes, each an `external:` refusal: "no candidate of the 1 tried satisfies `<outcome>` forced beside a present related row on which no `when_related` branch claims the input: none of" the command's earlier `when_related` branches, each listed with its guard.

Each group names a bound of the arrangement search: the candidates tried (1, 3 or 16), the bounded arrangements left, or the arrangement depth (one level). They fall under this story's "arranging it is not built", and a fix would raise those bounds or choose the candidates by the guards that answer first. The downstream asks for the scenarios, not for a change of its model. No group is reproduced here with a neutral model; the log of the run holds the four texts. A neutral reproduction of each group is owed before a fix is planned.

## Owed lines

Not sent (2026-11-29 02:22 CET), to a downstream session that was stopped: "0.99.17 released: 7 scenarios of one command, lost since 0.99.4, are synthesized again; a step whose guard compares a minted identity with a literal of the suite is refused as ESS-SYNTH-026; a synthesis speed-up (one measured model from 87-91 s to 61-62 s) follows in 0.99.18". The release lines for 0.99.16 and 0.99.17 were owed to the same session from 2026-11-28 22:21 CET. On 2026-11-29 06:14 CET it was allowed to run again and the 0.99.17 line was delivered.

## Reported again on 0.99.18 and 0.99.19: items 2 and 4 of a downstream's sweep (2026-11-29)

Two further groups of synthesis refusals, reproduced on neutral models on both releases, each refusal named and none dropped silently.

- A guard over a field a creator copies from a related row (`{related: {via, field}}`), where the creator itself sits under a related-row guard: 9 scenarios, 7 refusals (`ESS-SYNTH-003` for the branches that need the copy, `ESS-SYNTH-004` for the transition scenarios of the entity they create). Cause: `make_creations` in `crates/verify/ess-conformance/src/synthesize/subject_fact.rs` called `copied_creations` only for a creator that is not routed through a related-row guard, so the share was never determined. Removing the creator's own related guard from the model gave all 13 scenarios.
- A related row's field compared with an input (`<row field> != input.<id>`): 6 scenarios, 5 refusals (`ESS-SYNTH-003`, `ESS-SYNTH-004`). Cause: `with_row_where` in `related_guard.rs` compared the row's captured instance with the sent literal, which is undecided, and the arrangement let the row beside replace the input at the send.

Delivered on branch `fix/unmapped-sweep`, commit `36775bfe59`. The first group drives the copying creator through `related_guard::drive` with the copied row held; test `crates/verify/ess-conformance/tests/copied_field_guard_on_a_related_row.rs` (7 refusals before, 14 scenarios after, every one passing the interpreted target). The second reads a row's captured instances as the literal identity they were created under (`literal_instances`), fixes the identity of the row beside as the input (`beside_compared`), and sends the held row an input names (`subject_fact::held_identified`); test `related_field_equals_an_input.rs` (red before, 10 scenarios after, every one passing). Two committed suites moved, both refusal scenarios now arranged on the identity the send carries, and each fixture's own interpreter test passes; the change names them beside their pins.

Release: shipped in 0.99.20 (tagged on `19dc74ffc2`, never published) and carried by 0.99.21, pull request 860, in preparation and not tagged when this was written (2026-11-29 12:48 CET). Not in this change: the nested row test over minted rows, the draft story `a-selector-rows-test-over-a-related-entity-whose-tie-key-is-a-minted-identity-is-arranged-by-the-identity-its-creator-answers`.

## Two regressions of 36775bfe59, fixed for 0.99.23 (2026-11-29)

A downstream's reproductions on 0.99.22 (2026-11-29) found two wrong scenarios, both brought in by this story's delivery `36775bfe59` (the 0.99.20 hotfix, whose parent is the 0.99.19 tag; 0.99.20 was never published, so both are in 0.99.21 and 0.99.22). 0.99.19 refused both outcomes, and its suites passed.

- **C, a refusal over a related row compared with the subject's input.** A command whose refusal compares a field of a related row with an identity the send carries got a scenario that expected that refusal and observed a neighbouring one (9 scenarios, 8 passing). Cause: `literal_instances` in `related_guard.rs` made the related row's field decidable against the input identity, but the send replaces that identity with the subject's. Fix: `subject_compared` decides it on the subject sent and on the identities the setup bound. The outcome is refused ESS-SYNTH-003 again, as on 0.99.19 (8 scenarios, 8 passing). Test `related_guard_reads_the_subject_input`, `a_related_row_compared_with_the_subjects_input_is_decided_on_the_subject_sent`.
- **B, a guard on a copied field beside a grant with two branches.** The arranged row carried the copied field's value of the other branch, and the outcome observed was the accepting one (12 scenarios, 11 passing). Cause: the relink in `stored.rs` rewired the creating step's input but kept the field already copied through it. Fix: the field is copied again after the relink (12 of 12 passing). Test `copied_field_guard_beside_two_moves`, `a_copied_field_guard_is_arranged_through_the_move_its_row_selects`.

Both fixes are commit `bd61e62258` on branch `fix/agentic-b15`, from `hotfix/0.99.23`. On the downstream's whole specification: 1116 scenarios, 1116 passing, synthesis 110 s against 154 s on 0.99.22, the suite byte for byte as 0.99.22's. Two other specifications are unchanged. Decision D2 (2026-11-29, operator): both fixes are folded into 0.99.23, which was not yet tagged, instead of a 0.99.24 of their own. The fold is ready at `b7e31c27f9` (2026-11-30), with CI of pull request 863 running. Not released until 0.99.23 is public with its four archives and `SHA256SUMS`.

The ids are owed to the downstream with 0.99.23. Not sent from the store.
