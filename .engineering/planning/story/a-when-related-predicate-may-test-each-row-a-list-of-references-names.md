---
format: aep.planning-md/3
id: story:a-when-related-predicate-may-test-each-row-a-list-of-references-names
kind: story
status: draft
title: A when_related predicate may test each row a list of references names
summary: A list of references is tested for a missing row only (ESS-COMMAND-009), so a command cannot refuse on a state of any listed row; the design reserves the next cut (downstream report 2026-11-28)
tags:
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:a-guard-over-the-rows-a-list-of-references-names-shares-a-command-with-other-related-guards-its-missing-row
- informed_by: story:row-queries-quantify-over-a-list-of-references
- informed_by: story:navigation-reaches-any-depth-in-guards
- informed_by: story:a-guard-compares-fields-of-two-named-rows
revision: 4
---
## Need

A downstream, public (2026-11-28, ess 0.99.2, a library of specification blocks), refuses a command when any row a list input names rests in one state: `when_related: {via: input.x_ids, predicate: state == Retired}`, where `x_ids` is a `List<XId>` and `Retired` a state of entity X. The check that a listed row exists is admitted (`ess/28`); a predicate over each listed row is not:

```text
ESS-COMMAND-009 unsupported_construct: a list of references is tested for a missing row only in this cut
```

The design reserves it. `docs/design/generic-language-features.md` (§ G2, "First cut, `ess/28`"): the list form is `not forall(id in input.<list>: exists(E[id]))`, "A predicate over each listed row waits for navigation in guard predicates and is refused by name." `story:a-guard-over-the-rows-a-list-of-references-names-shares-a-command-with-other-related-guards-its-missing-row` keeps it refused at every format ("Kept refused, unchanged at every format: ... a `predicate:` over the listed rows").

## Outcome

From the format named under Decisions, a `when_related:` guard whose `via:` names a list of references may carry a `predicate:` over the stored row of each listed element, read as a quantifier over the list: it holds when some listed row satisfies the predicate (the refusal's reading: any listed row is `Retired`) or when every listed row does, per LP-D1. The predicate is the stored-field grammar of `when_related: {via, predicate}`. A listed element naming no row is the existing missing-row guard's, answered before the predicate by the one precedence rule.

## Acceptance

1. Red first, `crates/specify/ess-domain/tests/related_list.rs`: the guard above validates at the new format; below it, it is refused naming the format, where today it is `unsupported_construct` with the text quoted under Need.
2. The interpreter answers it for a list of two rows (one `Retired`, one not) as LP-D1 decides, for an empty list (the reading LP-D1 gives) and for a list holding an element that names no row (the missing-row guard answers first).
3. Synthesis witnesses both sides of the guard: a list whose rows all fail the predicate, so the guard does not fire, and a list in which one row satisfies it (for `forall`, a list in which one row fails it), the rows arranged through the creating command of X.
4. The generated Rust and Go behaviour evaluate the quantifier, or keep the guard an obligation that names it; no target reads it as false.
5. The kept-refused cases in the neighbouring story stay: a list inside `all:` and a `predicate:` over rows through another path.
6. Every new test runs in 60 s or less.

## Fit review

1. **Need.** A command refuses on a property of any (or every) row a list of references names. Reproduction in words above; the downstream's refusal is the reserved cut.
2. **Class.** *Gap*, designed and reserved: the first cut tests existence only, and the design page names this as the next cut.
3. **Already expressible?** Partly. A row-set guard over the entity (`when_related: {entity: X, where: <state test and id in input.x_ids>, exists: true}`) states "some row of X, in the list, rests in `Retired`" when the list can be an operand of the selector's `where`; `story:a-row-set-selected-by-a-literal-identity-and-an-input-list-is-witnessed` covers the identity-and-list selection. That ties the guard to the whole row set of X, and a scenario has to arrange it as a row set; it does not read as a predicate over the listed rows. For one listed row a scalar `via` with `predicate:` does it, and a list of one input per row is not a list.
4. **Fit.** It composes with the quantifier the first cut already has (`not forall(id in input.<list>: exists(E[id]))`): `exists(id in input.<list>: pred(E[id]))` and `forall(id in input.<list>: pred(E[id]))`, the collection quantifiers of `docs/design/generic-language-features.md`. It waits, in the page's words, for navigation in guard predicates: `story:navigation-reaches-any-depth-in-guards` (active) and `story:a-guard-compares-fields-of-two-named-rows` (active) decide the row read; this story depends on them for how `E[id]` is read in a predicate. The neighbouring story's "kept refused" line for a predicate over the listed rows is the line this story lifts, and moves with it. Targets: validation, resolved IR, interpreter, synthesis, Rust and Go behaviour, docs, `ess verify diff`.
5. **Second adopter.** Archiving a set of documents is refused when any is locked; shipping several orders is refused when any is cancelled.
6. **Cost.** A quantifier case in the list guard, its precedence step (after the missing-row answer), arrangement of one failing row beside passing rows, the target cases. A source format by policy 2, per LP-D2.
7. **Considered.** (a) Change nothing: the downstream moves the check to the implementation (`external:`), unwitnessed. (b) The quantified predicate over the listed rows (recommended). (c) A row-set guard with the list as a selector operand only. Cost: the guard reads every row of X, not the listed rows, and the empty list and the missing element read differently from the list guard.

## Decisions

Accept, as the next cut of the list guard.

- **LP-D1, the reading.** A: `exists` and `forall` both, chosen by the keyword the author writes (`any:` or `all:` over the list's rows) (recommended). B: `exists` only, the reported need. Cost: B leaves "every listed row" to a second story; the empty list then reads false for `exists` and true for `forall`, and the story states both.
- **LP-D2, the format.** A: the next source format opens with it (policy 2; the newest open format if it is still unreleased when this lands) (recommended). B: no format. Cost: B breaks policy 2, a document using it reads as refused below the release that added it, with no format to say so.
- **LP-D3, the order.** A: it waits for the neighbouring list-beside-other-guards story and the navigation stories, as the design page says (recommended). B: it goes first, as its own refusal row. Cost: the precedence plan of the neighbouring story is built twice.
- Recommended: A, A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/command/related_list.rs` (the refusal "a list of references is tested for a missing row only in this cut")
- inferred: `crates/specify/ess-domain/src/command/precedence.rs`, `crates/specify/ess-domain/src/command/related_guard.rs` (the step of the predicate after the missing-row answer)
- inferred: `crates/verify/ess-conformance/src/interpret/execute/related.rs` (the read of each listed row), `crates/verify/ess-conformance/src/synthesize/` (the witness with one failing row)
- cited: `docs/design/generic-language-features.md` (§ G2), `website/docs/reference/predicates.md` ("The rows a list of references names"), `CHANGELOG.md`
- tests: `crates/specify/ess-domain/tests/related_list.rs`, `crates/verify/ess-conformance/tests/related_list.rs` (existing binaries)

## Source

A second downstream, public, report of 2026-11-28 on ess 0.99.2, the second of two list-of-references guard findings.

## Reported with it: a guard over the elements of a list and the rows of an entity, 2026-11-28, corrected 2026-11-29

The same downstream, on ess 0.99.2 and again on 0.99.14, a second refusal in the same area. This section replaces the one the story carried from 2026-11-28, which answered the report with a workaround that reads the wrong way.

### The need

A command refuses when, for some element of a stored list on a row the input names by identity, no row of a second entity has a field equal to a member of that element: "some listed element has no matching row". The same is wanted for each element of an input list. In the shape of a model: a row `H` holds `items: List<Item>`, each `Item` has a member `name`; the command takes `h_id`; it refuses when some element of `H[h_id].items` has no row of entity `E` whose `name` equals the element's `name` and whose state is not `Deleted`.

### What the earlier section got wrong

It said the guard is a row-set guard over `E` whose `where:` quantifies over the list, `{entity: E, where: {exists: {in: <list>, as: x, that: name == x.<member>}}, exists: false}`, read "no row matches any element". That is the other statement: `exists: false` over that row set holds when no row of `E` matches any element, not when some element matches no row (shown by the reporter on 0.99.14, probe `P6`, for the input-list case). A command refusing under it lets through a list where only one element has a row. The workaround is withdrawn, and so is the acceptance row the earlier section added for a hint of `ESS-COMMAND-005`: the refusal is right for its own shape, and no hint text stands in for the guard.

### What is refused today, on 0.99.14

- `P1`: `when_related: {via: input.h_id, predicate: exists: {in: items, as: x, that: {not: {exists: {in: {entity: E}, as: e, that: {all: [e.name == x.name, e.state != Deleted]}}}}}}`, the predicate walking the stored list of the related row and, inside it, the rows of `E`. Refused `ESS-COMMAND-009` (`unsupported_construct`): a nested walk in a related predicate.
- `P2` and `P3`: the row-set forms of the same test, one over `E` and one over `H` with `exists: true` and the nested `not: {exists: …}` over `E` inside the list's `exists`. Refused `ESS-COMMAND-005` (`missing_declaration`): the rows of `E` the test walks are not tied to the candidate, because the tie `e.name == x.name` is to the list element of an enclosing quantifier and not to the candidate row of the row set.

### Assessment

Per `.agents/skills/assessing-external-requests/SKILL.md`. It is not the case of this story's Outcome: that story tests the stored row of each identity a list names; this one compares the values in a list with a field of the rows of an entity, a join on a field that is not the entity's identity. It composes with the same quantifier machinery (`exists` over a list's elements, `exists` over an entity's rows) and needs the two nested, which neither refusal above admits. Second adopter: a request listing the names of things that must all exist (roles, tags, regions, features) before the command accepts; a document whose references are checked against a catalogue.

### Decisions

- **LM-D1 (open). Where does the nested test live?**
  - A: in this story: a `predicate:` of a `when_related:` guard may walk a stored list of the related row and, inside it, rows of an entity (the `P1` form), read as a quantifier pair. Costs the nested walk in the predicate grammar, its precedence step and synthesis of the missing element.
  - B (recommended): in the row-set guard: the no-tie check of `ESS-COMMAND-005` takes a tie to any enclosing quantifier's variable (a list element), not only to the candidate row, so `P3` validates. Costs one rule in validation, with the same witnesses; no new key, no new surface.
  - C: a new story for the list-element-against-rows guard alone, leaving this one the identity-named case. Costs a second story for a pair of forms with one design.
- Recommended: B. Not architecture; taken on default if unanswered.

### Acceptance (provisional until LM-D1)

For B, each test runs in 60 s or less:

1. Red first, `crates/specify/ess-domain/tests/related_rows_quantifier.rs`: the `P3` form over a stored list validates; today it is `ESS-COMMAND-005` quoted above. The `P6` form still reads "no row matches any element", held by a test beside it, so the two readings stay apart.
2. The interpreter refuses for a list where one element has no row and accepts a list where every element has one, including an empty list, per the quantifier's reading stated in the story.
3. Synthesis witnesses both sides: a list whose elements all have rows, and a list in which one element has none, the rows arranged through the creating command of `E`.
4. The same for an element of an input list, `input.<list>[*].<member>`.
5. The generated Rust and Go behaviour evaluate the guard or keep the command an obligation that names it; no target reads it as false.

The probes are the reporter's, on a downstream model that is not copied here.

## Owed lines

Owed to the reporting downstream (2026-11-28 22:21 CET): the id of this story and of its corrected section of 2026-11-29 (a guard over the elements of a list and the rows of an entity, decision LM-D1). Not sent when it was owed; the session was allowed to run again on 2026-11-29 06:14 CET and the line stays owed until it is sent.
