---
format: aep.planning-md/3
id: story:a-duration-is-ordered-by-its-elapsed-seconds-wherever-another-type-is-ordered
kind: story
status: draft
title: A Duration is ordered by its elapsed seconds wherever another type is ordered
summary: 'A guard such as limit <= 0s is refused (ESS-COMMAND-002) on 0.99.19: the reference and the checker say Duration has no ordering, the design page lists it as target and no story owns it (downstream report, 2026-11-29)'
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:expression-arithmetic-and-time
- informed_by: story:aggregate-measures-over-expressions
revision: 1
---
## Need

A downstream (2026-11-29, ess 0.99.18, rechecked on 0.99.19) takes a `Duration` as a command's input and refuses a non-positive one: `limit <= 0s`. The checker refuses the guard. The downstream points at the design page that lists Duration ordering; which of the two is wrong, the page or the checker, is the first question of this story.

Reproduced on 0.99.19 with a model written for this story: a command `Submit` with `limit: Duration` whose first outcome is `when: limit <= 0s` answering an error, and a command `Finish` whose outcome is `when_subject: {predicate: spent > limit}` over two stored `Duration` fields. Both are refused:

```text
ESS-COMMAND-002 type_mismatch: `limit <= 0s`: a Duration has no ordering, because its ISO 8601 text would put `PT10M` below `PT5M`; compare it with `==` or `!=`, or declare the length as a number, such as whole seconds in an Integer, to order it
```

Which is wrong, from the text of each source:

- The checker and the released reference agree: `website/docs/reference/predicates.md` ("`Duration` has no ordering.") and `website/docs/guides/specify/fields-and-invariants.md` ("`Duration` has no ordering yet."). Grid O of `docs/design/language-grids.md` records the row `<` `<=` `>` `>=` for Duration as "no", and the refusal is `crates/specify/ess-domain/src/expression.rs` (cited there as `dom/expression.rs:2322-2337`).
- The design page `docs/design/generic-language-features.md` lists it in its G1 operations table ("`<` `<=` `>` `>=` on every ordered type: ... Duration (by elapsed seconds) ...") and in its witness table ("Duration compared by elapsed seconds instead of the refusal"), and plans it as item 2 of its Wave 3 ("Duration ordering and time arithmetic in every position"). That page states the decided target in the present tense; Grid O's Target says the same ("Duration and an enum with a declared order join; https://github.com/beyond10x/ess/issues/566"). No story in the store carries the wave item, so the target has no owner.

So the checker is right to the shipped contract and the design page is the wrong reader's text: two defects of different kinds, one of documentation (a target written as a fact), one of coverage (a decided capability with no story). Neighbours that already order a Duration: measure `min` and `max` over a Duration field (`ess/36`) and `min(a, b)`, `max(a, b)` and `abs(x)` over Durations in a value expression (`website/docs/guides/specify/values-and-views.md`), so the language compares two Durations in a value and refuses to in a guard.

## Outcome

From the format named under Decisions, `<`, `<=`, `>` and `>=` compare two `Duration` operands, or a `Duration` and a literal (`0s`, `5m`, `1h`, `PT5M`), by elapsed seconds, in every position that orders another type: `when:`, `when_subject:`, `when_related:`, a row-set `where:`, a set effect's filter, an invariant and a view `filter:`. `PT10M` orders above `PT5M`. The design page says in its operations table which rows are target and which are shipped.

## Acceptance

Each test runs in 60 s or less.

1. Red first, `crates/specify/ess-domain/tests/` (`expression.rs`, the existing binary): `limit <= 0s` and `spent > limit` validate at the new format and are refused below it naming the format; today both are `ESS-COMMAND-002` with the text quoted under Need.
2. The interpreter decides a Duration comparison by elapsed seconds: `PT10M > PT5M` holds, where the text order says it does not, and a literal `0s` orders against an input.
3. Synthesis witnesses a Duration guard on its boundary, one second either side, as it does for a `Timestamp` (`docs/design/generic-language-features.md`, witness table), and the mutation audit swaps the strictness of a Duration comparison as it does for numbers.
4. The generated Rust, Go and TypeScript decoders and runners order a Duration as the interpreter does or refuse it by name; Entity Runtime lowering does the same.
5. `website/docs/reference/predicates.md`, `website/docs/guides/specify/fields-and-invariants.md`, `website/docs/reference/spec-versions.md`, `docs/design/language-grids.md` (Grid O) and `docs/design/generic-language-features.md` say it, and the last page marks each table row it states as target until this lands.

The documentation sentence of row 5 (the design page marking its target rows) is a defect fix that needs no format and does not wait for the rest.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** Bound a `Duration` input or compare two stored Durations in a guard: a non-positive limit refused, a time spent over its allowance refused. The requester proposed no syntax.
2. **Class.** Gap: a decided capability (Grid O Target, `docs/design/generic-language-features.md` Wave 3 item 2) with no story and no format. Plus a documentation defect: the design page's operations table reads as shipped.
3. **Already expressible?** Partly. `==` and `!=` over a Duration hold today; ordering needs a number, as the refusal says ("declare the length as a number, such as whole seconds in an Integer"). An `Integer` of seconds orders, but it cannot take `Timestamp + limit` or `Timestamp - Timestamp` arithmetic, so a model that adds the limit to an instant has to hold a `Duration` and gives up the bound, or holds both spellings and states their agreement nowhere the suite checks. The idiom moves the checked figure out of the guard (policy 1).
4. **Fit.** Cell: Grid O, row `<` `<=` `>` `>=`, column Duration: "no", with Target "closed whole" for the column ("Duration gains everything an ordered numeric type has except `*` between two Durations"). The sibling cells already ordered: measure `min`/`max` and `min()`/`max()` in values. One rule for every position that orders a number. Targets: validation, resolved IR, interpreter, synthesis (the one-second ladder), mutation, diff, docs, the code targets and Entity Runtime.
5. **Second adopter.** A ticket queue refuses a response time over its allowance; a lease service refuses a lease shorter than a minimum; a job runner refuses a timeout of zero.
6. **Cost.** A source format by policy 2 (DU-D2): below it the comparison stays refused naming the format. No new key.
7. **Considered.** (a) Change nothing: whole seconds in an `Integer`, which loses the Duration arithmetic. (b) Ordering in guards and invariants only, values keep `min` and `max`: the same question again for views and set effects. (c) Every position, as above: chosen.

## Decisions

Accept as a generic feature: one column of Grid O. The downstream's model is not copied here.

- **DU-D1, the reach.**
  - A (recommended): every position that orders another type, as in Outcome.
  - B: command guards and invariants first, views and set effects at the next format. Costs a second story for one column.
  - C: change nothing; refuse by name and keep the page honest. Fails closed.
- **DU-D2, the format.**
  - A (recommended): the next source format opens with it (policy 2), or the newest open format if it is unreleased when this lands.
  - B: no format. Costs a document reading as refused with no format to say so.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/expression.rs` (the Duration refusal, `docs/design/language-grids.md` cites `dom/expression.rs:2322-2337`)
- cited: `crates/specify/ess-primitives/src/predicate.rs` (evaluation, cited as `prim/predicate.rs:1809-1928`)
- inferred: `crates/verify/ess-conformance/src/synthesize/` (the witness ladder), `crates/verify/ess-conformance/src/mutate.rs` (strictness swap), the generated runners
- cited: `docs/design/generic-language-features.md`, `docs/design/language-grids.md`, `website/docs/reference/predicates.md`, `website/docs/guides/specify/fields-and-invariants.md`
- tests: `crates/specify/ess-domain/tests/expression.rs`, `crates/verify/ess-conformance/tests/` (existing binaries)

## Source

A downstream, public, report of 2026-11-29 on ess 0.99.18, rechecked on 0.99.19. The probe above was written for this story.
