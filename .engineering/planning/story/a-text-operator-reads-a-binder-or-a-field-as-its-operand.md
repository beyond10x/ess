---
format: aep.planning-md/3
id: story:a-text-operator-reads-a-binder-or-a-field-as-its-operand
kind: story
status: active
title: 'A text operator reads a binder or a field as its operand ({fact: t}), and a bare word spelling a binder is refused'
tags:
- zero-open-issues
refs:
- provider: github
  reference: beyond10x/ess#759
relations:
- decomposes: epic:zero-open-issues-2026-11
- depends_on: story:ess-37-and-conformance-64-65-are-open-for-the-epics-constructs
- depends_on: story:text-shape-operators-ignore-case
- serves: vision:O2
- depends_on: story:the-specification-format-ess-38-is-open-as-the-newest-reads-and-compiles-every-specification-exactly-as-ess
scope:
- confidence: inferred
  path: crates/specify/ess-domain/src/expression.rs
- confidence: inferred
  path: crates/specify/ess-domain/src/expression/lexical.rs
- confidence: cited
  path: crates/specify/ess-primitives/src/predicate.rs
- confidence: inferred
  path: crates/specify/ess-primitives/tests/text_operand_fact.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/go/predicate.go
- confidence: cited
  path: crates/verify/ess-conformance/src/ts/predicate.ts
- confidence: cited
  path: crates/verify/ess-conformance/src/witness.rs
- confidence: cited
  path: docs/design/language-grids.md
- confidence: cited
  path: website/docs/reference/predicates.md
revision: 11
transitions:
- {from: "draft", to: "proposed", at: "2026-11-10T00:42:07Z", actor: "human:timo", revision: 6, decided_on: {"recorded":{"review_outcome":3}}}
- {from: "proposed", to: "active", at: "2026-11-10T00:42:08Z", actor: "human:timo", revision: 7, decided_on: {"recorded":{"review_outcome":3}}}
---
## Need

A row matches when each token of a list parameter is a substring of one of its fields: a text
operator (`contains`, `starts_with`, `ends_with`, and the ignore-case operators) must test a field
against the element a quantifier binds. Its operand can only be a literal, `{param: <name>}` or
`{input: <name>}` (`crates/specify/ess-primitives/src/predicate.rs:3706-3735`, from `ess/22`). A bare
word is "the text it spells", never a path (`website/docs/reference/predicates.md`, after the
`starts_with` examples). A comparison's right side already reads a binder in scope and takes the
explicit operand `{fact: <name>}` (`predicates.md:262-282`).

The trap: the specification the requester believed expressible validates and means something else.
Minimal reproduction (0.92.0, `ess/36`): view `example.calls.CallSearch`, parameter
`q: List<String>`, filter `not: {exists: {in: param.q, as: t, that: {not: {any: [{from_number:
{contains: t}}, {to_number: {contains: t}}]}}}}` (`repro/run.txt`):

```text
$ ess specify validate --path contains
example v1 — 1 file(s), valid
$ ess verify conform synthesize --path contains --out contains-suite.json
  `example.calls.CallSearch` filters on `not (exists t in param.q: (not ((from_number contains "t" or to_number contains "t"))))`, ...
```

`t` is the one-letter text `"t"`. `{contains: {param: t}}` is `undeclared_reference` (no parameter
`t`). The compact `from_number contains t` does not parse.

## Acceptance

Format (D77, 2026-11-24): this story's construct lands in `ess/38`, opened by story:the-specification-format-ess-38-is-open-as-the-newest-reads-and-compiles-every-specification-exactly-as-ess; where this text names `ess/37`, `ess/39`, "the new format", "the next source format" or a format still to be decided as the format of this construct, read `ess/38`, and where it names `ess/36` as the format below it, read `ess/37` (`ess/37` shipped empty in 0.93.0); a reproduction model keeps the format it declares.

- At `ess/37`, `{contains: {fact: t}}`, `{starts_with: {fact: t}}`, `{ends_with: {fact: t}}`,
  `{equals_ignore_case: {fact: t}}` and the three operators of
  `story:text-shape-operators-ignore-case` (`contains_ignore_case`, `starts_with_ignore_case`,
  `ends_with_ignore_case`) take `{fact: <name>}` naming a binder in scope, a binder's member
  (`t.label`), or a field the place reads, typed String or a newtype of it; the reproduction with
  `{fact: t}` validates, and synthesis renders it `from_number contains t`.
- At `ess/37`, a bare operand of a text operator that spells a binder in scope is refused as
  `type_mismatch`, naming `{fact: t}` as the repair, as a dotted word naming a parameter in `in` is
  refused (`predicates.md:615-621`). Below `ess/37` such an operand keeps its meaning and
  `ess specify validate` prints a warning naming the repair (exit status unchanged).
- A `{fact: …}` operand that is not text is `type_mismatch`; below `ess/37` it is
  `unsupported_format_version` naming `ess/37`.
- Synthesis witnesses the reproduction view: a row whose `from_number` holds each token of `q`
  (selected), a row missing one token in both fields (not selected), and a decoy whose fields hold
  the letter `t` but not the tokens. `ess verify conform run --target interpreted` passes, and a
  target reading the operand as the literal fails.
- The interpreted target and the Go and TypeScript predicate runtimes evaluate the operand
  (`crates/verify/ess-conformance/src/go/predicate.go`, `crates/verify/ess-conformance/src/ts/predicate.ts`).
  Generated Rust and Go view queries keep such a view an obligation named by its filter, as for
  quantifiers today.

## Scope

- cited: crates/specify/ess-primitives/src/predicate.rs
- inferred: crates/specify/ess-domain/src/expression.rs
- inferred: crates/specify/ess-domain/src/expression/lexical.rs
- cited: crates/verify/ess-conformance/src/witness.rs
- cited: crates/verify/ess-conformance/src/go/predicate.go
- cited: crates/verify/ess-conformance/src/ts/predicate.ts
- inferred: crates/specify/ess-primitives/tests/text_operand_fact.rs
- cited: website/docs/reference/predicates.md
- cited: docs/design/language-grids.md
confidence: medium

Shared surfaces moved: proposes its sentences for the `ess/37` row of `FORMAT_HISTORY` and
`CHANGELOG.md`; the schema is regenerated; no suite-bytes row.

This story owns `{fact: …}` on the ignore-case operators: it depends on
`story:text-shape-operators-ignore-case`, which lands those operators first with the operands
they take today.

## Fit review

1. **Need.** A text test against a value bound by a quantifier over a list parameter. Requester's
   text (theirs): "Every token of a list is expressible too, with a `List<String>` parameter and a
   double negation; this validates". It validates and means the literal `"t"` (`run.txt`).
2. **Class.** Gap, with a trap. The operand form has no binder (`predicate.rs:3706-3735`). The
   silent reading follows the documented rule ("The operand is the text it spells"), so it is not a
   defect of the evaluator. It is a trap the comparison operators already close: a binder named like
   a field is refused there (`predicates.md:270-273`).
3. **Already expressible?** No. `{param: t}` names no parameter, and the compact form does not
   parse (`run.txt`, `mapping-bound`, `compact-bound`).
4. **Fit.** It reuses the comparison's explicit operand `{fact: …}` (`predicates.md:276-282`) for
   the text operators, so one operand spelling reads a fact in every operator. That opens the
   operand column of grid O's text rows (`docs/design/language-grids.md:73-74`, "param/input operand
   `ess/22`") for every fact the position reads, not for binders alone. It composes with
   quantifiers (`exists`, `forall`), `when_related:` predicates and row-set `where:` wherever those
   read binders.
5. **Second adopter.** A permission check `exists: {in: input.scopes, as: s, that: {granted_scopes_text:
   {contains: {fact: s}}}}`; a tag search `forall: {in: param.prefixes, as: p, that: {sku:
   {starts_with: {fact: p}}}}`.
6. **Cost.** Source format `ess/37`. One operand form on more operators, no new key. One new
   refusal at `ess/37`, which breaks documents that relied on the literal reading, so it is
   only a warning below the format. No suite format: filters are decided at synthesis.
7. **Alternatives.** (a) Change nothing: the trap stays. (b) Read a bare binder name as the binder:
   refused, it silently changes the meaning of documents that validate today. (c) `{fact: …}` plus
   a refusal of the ambiguous bare word: chosen.

## Decisions

accept, redesigned. Not in the request: the request assumed this worked. The finding is that it
does not, and the repair is the existing `{fact: …}` operand.

## Source

github:beyond10x/ess#759

## Delivery

Reported again on 0.99.18 and 0.99.19 (a downstream's sweep for constructs that validate and mean something else, 2026-11-29): `starts_with: p`, where `p` is the binder of an enclosing `exists` or `forall`, validates and is read as the one-letter text `p`; `ess specify inspect` shows `"starts_with": "p"`. This is the trap in this story's Need. Cause: `Checker::text_match` and `Checker::fold_match` in `crates/specify/ess-domain/src/expression.rs` took the operand as text without looking at the binders in scope.

Delivered, as the refusal only: a binder in scope as the operand of `starts_with`, `ends_with`, `contains`, `equals_ignore_case` or `in_ignore_case` is refused as `type_mismatch` (`ESS-COMMAND-002`) by `binder_literal`; test `a_binder_as_the_operand_of_a_text_operator_is_refused_not_read_as_its_name` in `crates/specify/ess-domain/tests/text_operand_misreads.rs`, red before. Branch `fix/unmapped-sweep`, commit `36775bfe59`. The commit does not say whether the refusal is held back below `ess/37`; this story's second acceptance bullet keeps the old meaning there with a warning, so the two are to be read against each other before the story is closed. The read itself, `{contains: {fact: t}}` and the other operators, is not built and stays this story's work.

Release: that commit ships as 0.99.20, tagged on `19dc74ffc2` (pull request 859) and never published: the test shards found `expression_distinct` red in a control model of that test, the release run was cancelled, and the tag stays with no release, as 0.99.15 and 0.99.16. The red test was the test's own model: it compared a Timestamp with the bare word `y`, which names no binder (the binder was `stamp`), so the refusal that 0.99.20 added was right and validation is unchanged. Release 0.99.21 carries the fix of this story together with 0.99.20's other fixes: pull request 860, branch `fix/synthesis-blowup` at `b700252505`, in preparation and not tagged when this was written (2026-11-29 12:48 CET); the tag is created only when that pull request's Gate is green.

0.99.21 is released (2026-11-29 16:36 CET) and carries this story's fix: https://github.com/beyond10x/ess/releases/tag/0.99.21, four archives and `SHA256SUMS`, authored by the organization bot (pull request 860). 0.99.20, which shipped it first, was tagged on `19dc74ffc2` and never published (its release run was cancelled on a red test whose own model was wrong, so the refusal was right and validation is unchanged); a release of that tag is owed, as a backfill run of `release.yml` after 0.99.23 is published, with a note that it is superseded by 0.99.21. Not done when this was written.

## Found again: a bare operand in a related predicate

Found again on 2026-11-30 while reproducing a downstream report (a guard that reads the scope of an
identity), on ess 0.99.22 and a release build of the 0.99.25 integration (`76975dfdaf4`), the same
on both. In a `when_related: {via: input.plan_id, predicate: …}` predicate whose left side is an
input, `{not: {input.unit_id: {starts_with: plan_id}}}` validates (`plan_id` is the related row's
identity and an input), and so does `{starts_with: step}` (`step` an input only). The same operand
naming a declared stored field of the related row, `{starts_with: steps}`, is refused
`ESS-COMMAND-002` ("reads `steps` as the text literal "steps", not the field `steps`: a string
operator compares with a literal only"), and in `when:` `{unit_id: {starts_with: plan_id}}` is
refused the same way. So inside a related predicate the refusal of a literal that names a field
reads the related row's stored fields only, not its identity and not the input. Both validating
forms mean the text they spell.

Owed with this story's refusal: inside a `when_related:` predicate, a bare text operand that spells
the related row's identity or an input field is refused as one spelling a stored field is.
