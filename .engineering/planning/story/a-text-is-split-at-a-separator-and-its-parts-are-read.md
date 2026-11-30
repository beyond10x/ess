---
format: aep.planning-md/3
id: story:a-text-is-split-at-a-separator-and-its-parts-are-read
kind: story
status: active
title: A text may be split at a separator, one part read, and a predicate asked of each part
summary: split(label, ".")[0] and any_of over a split parameter are ESS-SPEC-012 on 0.93.0 (adopter report)
tags:
- backlog
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-domain-language
- depends_on: story:text-functions-compute-values
revision: 5
transitions:
- {from: "draft", to: "proposed", at: "2026-11-12T21:27:51Z", actor: "human:timo", revision: 3, executor: "agent:b10x", correlation: "operator-2026-11-12-accept-16"}
- {from: "proposed", to: "active", at: "2026-11-12T21:27:52Z", actor: "human:timo", revision: 4, executor: "agent:b10x", correlation: "operator-2026-11-12-accept-16"}
---
## Need

A downstream adopter's service splits a text at a separator and reads one part (the first label of
a dotted name), and tokenises a search string so that a row matches when its field contains any
token. `story:text-functions-compute-values` adds `len`, `prefix`, `suffix`, `repeat`, `lower`,
`upper` and `trim`; it has no split, no index and no predicate over the parts. The adopter counts
20 open notes on it.

Refusals on 0.93.0 (`format: ess/37`, view `demo.t.Items` over `demo.t.Item` with a String field
`label` and an optional String parameter `q`):

```yaml
fields:
  - {name: head, type: String, expr: "split(label, \".\")[0]"}
```

```
error[ESS-SPEC-012]: `split(label, ".")[0]`: `[` is no part of an expression; it is written with paths, literals, `+ - * /`, parentheses and function calls
```

```yaml
filter:
  any:
    - "not defined(param.q)"
    - label: {any_of: {split: {param: q, by: " "}}}
```

```
error[ESS-SPEC-012]: predicate value list: expected a scalar, found a mapping
```

## Acceptance

- At a new source format an expression may split a text at a literal separator and read one part
  by position (the first, the last, the n-th); the spelling, the value when the position is past
  the parts, and the rule for an empty separator and for adjacent separators are stated in
  `generic-language-features.md`.
- A predicate may ask a text operator of each part of a split parameter or input ("the field
  contains any token of `q`", "every token"), in the positions `contains` validates in.
- The shared evaluator computes both; synthesis witnesses a text with two parts, a text without
  the separator, and for the predicate a row matching one token and a row matching none.
  `ess verify conform run --target interpreted` passes; a target that reads the whole text fails.
- JSON Schema and OpenAPI keep the field's declared type; generated Go and TypeScript targets
  compute the same parts as the interpreter.
- Below the new format both spellings keep today's refusals.

## Evidence

Both refusals were rerun for this story on `ess 0.93.0` and are quoted verbatim. The count of
notes is the adopter's.

## Decisions

**Accepted by the operator (2026-11-12),** with fifteen other drafts from one list of 25 that
he was shown with a recommendation and an outside review per draft. He accepted the drafts both
recommended. The two transitions carry the correlation `operator-2026-11-12-accept-16` and the executor
`agent:b10x`.

The fit review of `.agents/skills/assessing-external-requests/SKILL.md` is not written yet. It
is owed before this story is dispatched and says which form of acceptance applies (as proposed
or redesigned).

## Second report: the scope of an identity in a command guard

A second downstream report (2026-11-30, ess 0.99.22) needs the same split, in a command guard. An
identity is written `<scope>:<name>`, and the scope is the identity of another entity's row and no
stored field of its own. A command that pairs such a record with a related row read by identity
must refuse a related row of another scope: "the part of `input.unit_id` before the first `:` is
not the related row's identity". No predicate reads that part.

Reproduced on a neutral model (`ess/38`: `Plan {plan_id}`, `Unit {unit_id}`, both identities String
newtypes; `EnterStep(plan_id, unit_id, step)` reads the plan by `via: input.plan_id`), on ess
0.99.22 and a release build of the 0.99.25 integration (`76975dfdaf4`), the same on both:

| guard tried | result |
|---|---|
| `when_related: {via: input.plan_id, predicate: qualifier(input.unit_id) != plan_id}` | `ESS-COMMAND-002` (`type_mismatch`): "the left side of a comparison is a fact path or a function of exactly one fact" |
| `… predicate: {not: {input.unit_id: {starts_with: {fact: plan_id}}}}` | `ESS-SPEC-012`: an operand is a scalar, `{param: …}` or `{input: …}` |
| `when: {not: {unit_id: {starts_with: {concat: [{input: plan_id}, ":"]}}}}` | `ESS-SPEC-012`, the same |
| `when: {not: {unit_id: {starts_with: {input: plan_id}}}}` | valid, and wrong: a plan `ab` is a prefix of the unit `abc:x`, since the operand cannot carry the separator |

So the requester's case is this story's first acceptance bullet read in a command guard: the part
of a text before a separator, on the left of `==` or `!=`, beside a fact on the right
(`split(input.unit_id, ":")[0] != {fact: plan_id}`). Two things this story's acceptance does not
yet say, owed to its fit review: (1) the split part is admitted where a function of one fact is
admitted today (`website/docs/reference/predicates.md`, the function table: a command guard's
left side), so it is decided in `when:`, `when_subject:` and a `when_related:` predicate, and a
newtype of String compares with the String part; (2) synthesis witnesses an identity whose scope
names the related row, one whose scope names another row, and one without the separator.

Considered and not taken for this report: a qualified-identity type kind that declares its parts
(a new type kind for one reading of a text; the split covers it with no new kind), and a composed
operand for the text operators (`{concat: …}`; a second spelling of what the split part and `==`
say). The requester's proposed wording ("a predicate that reads the qualifier of an ID or compares
a field as a prefix of another") is theirs.
