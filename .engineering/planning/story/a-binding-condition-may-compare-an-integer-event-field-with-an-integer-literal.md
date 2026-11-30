---
format: aep.planning-md/3
id: story:a-binding-condition-may-compare-an-integer-event-field-with-an-integer-literal
kind: story
status: draft
title: A binding condition may compare an Integer event field with an integer literal
summary: 'A binding where: compares only String, enum and Boolean leaves, so a binding that fires for one value of an Integer the event carries cannot be declared (downstream report 2026-11-28)'
tags:
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:binding-conditions-compare-boolean-event-fields
- informed_by: story:a-command-line-binding-declares-the-exit-status-of-each-outcome-of-the-command-it-forwards-and-a-suite-reads
revision: 1
---
## Need

A downstream building a chain of event bindings (2026-11-28, ess 0.99.2) invokes a command only for an event whose Integer field has one value: an event carries `exit_code: Integer`, and the binding fires for `exit_code == 0`. A binding condition (`where:`) compares only a String or enum leaf with a text literal, and a Boolean leaf with `true` or `false` (`ess/27`). For an Integer leaf only `defined(...)` and `missing(...)` work.

Reproduced on 0.99.9 (2026-11-28) with a neutral model: an event `JobEnded {job_id, exit_code: Integer}` and a binding `where: [event.exit_code == 0]`, `ess specify validate`:

```text
error[ESS-BINDING-002]: `event.exit_code` is compared with `0`, which is not text; a binding condition compares a String or enum leaf with a text literal
`ess-domain` refuses this as `type_mismatch`
```

The sibling positions compare an Integer already: a command guard, a view filter and an invariant. The Boolean comparison was added for the same reason by `story:binding-conditions-compare-boolean-event-fields`; the Integer leaf is the next one the design page's rule ("comparisons end at String or enum leaves", `docs/design/conditional-binding-failure-policies.md`) leaves out.

## Outcome

From the format named under Decisions, a binding condition and a selection `where` may compare an Integer leaf (or a newtype of one) of the event with an integer literal, `event.exit_code == 0` and `event.exit_code != 0`. The comparison proves presence as any definite comparison does, composes under `all`, `any` and `not`, and is evaluated by every target that evaluates a condition. Below that format it is refused naming the format.

## Acceptance

1. Red first, `crates/specify/ess-domain/tests/`: the model above validates at the new format and no longer gets ESS-BINDING-002; below the format the same text is refused naming the format; a literal that is no integer (`event.exit_code == "0"`, `== 1.5`) over an Integer leaf is a `type_mismatch` naming the expected form.
2. Synthesis writes the `condition-false` scenario by changing the compared Integer to another value and requires zero invocations, and the `condition-absent` scenario where the leaf is Optional; the flow, mapping and delivery scenarios publish a payload the condition holds for (`exit_code` 0).
3. The generated Rust and Go dispatch evaluate the comparison before the transformation and the invocation, or keep the binding's condition an obligation that names it; no target reads it as true.
4. `ess verify diff` reports an added, changed or removed Integer comparison as `predicate-changed`, as it does for the existing leaves.
5. A selection's `where:` over an Integer item leaf accepts the same comparison, or the story names why it stays refused (the Boolean story's sibling rule).
6. Every new test runs in 60 s or less.

## Fit review

1. **Need.** A binding fires only for one value of an Integer the event carries. Reproduction above. The downstream proposed nothing; its spelling is the guard grammar's.
2. **Class.** *Gap*, not a defect: the design limits binding comparisons to text leaves on purpose, and the Boolean story widened it once. The refusal is accurate and names the rule.
3. **Already expressible?** Not without changing the claim. `defined(event.exit_code)` tests presence, not the value. Moving the test into the invoked command (a branch that accepts nothing when `exit_code != 0`) validates, but synthesis loses the binding's flow and delivery scenarios, as the Boolean story measured (ESS-SYNTH-010), and the binding then states that every event invokes the command. Re-declaring the field as an enum changes the event's wire type.
4. **Fit.** `==` and `!=` against an integer literal is how guards, filters and invariants spell it (`website/docs/reference/predicates.md`); no new key. Siblings: the selection `where` (same bounded fragment), the delivery-context fields (never proved present), the CLI binding's exit status (`story:a-command-line-binding-declares-the-exit-status-of-each-outcome-of-the-command-it-forwards-and-a-suite-reads`, where an event carrying an exit code is the natural trigger of a follow-up). Targets: the interpreter's condition evaluator, synthesis `condition-false`, generated Rust and Go dispatch, docs, graph and AsyncAPI rendering, `ess verify diff`.
5. **Second adopter.** A status code on an event (`status == 200`) selecting the binding that handles success; an attempt counter (`attempt == 0`) selecting a first-delivery binding.
6. **Cost.** A new leaf kind in the condition grammar, its literal check, `condition-false` over integers (a value other than the compared one that the field's type admits), and the target and diff cases. A source format by policy 2, per IC-D1.
7. **Considered.** (a) Change nothing: the test lives in the invoked command and the binding's scenarios are refused. (b) `==` and `!=` of an Integer leaf (recommended). (c) Also `<`, `<=`, `>`, `>=` of an Integer leaf. Cost: a range needs a witness on each side of its bound, and an Optional leaf's Unknown reading has to be stated per operator.

## Decisions

Accept, as a generic feature of the binding condition grammar.

- **IC-D1, the format.** A: the next source format opens with it (policy 2; the newest open format if it is still unreleased when this lands) (recommended). B: no format, on the ground that a refusal becomes an admission. Cost: B breaks policy 2, a document using it would read as refused below the release that added it, with no format to say so.
- **IC-D2, the operators.** A: `==` and `!=` only, as the Boolean story did (recommended: the reported need). B: also the four orderings. Cost: a witness on each side of the bound and a per-operator Unknown rule, with no adopter evidence for it.
- **IC-D3, the leaf types.** A: Integer and a newtype of one (recommended). B: also Decimal. Cost: exact decimal equality over a wire number, which the inexact-decimal story refuses elsewhere.
- Recommended: A, A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/binding/condition.rs` (the leaf resolution and the literal check; the refusal text `a binding condition compares a String or enum leaf with a text literal`)
- cited: `crates/specify/ess-domain/src/selection.rs` (the selection `where` fragment)
- cited: `crates/verify/ess-conformance/src/synthesize/binding_condition.rs` (`condition-false` varies enum variants today)
- cited: `crates/generate/ess-synth/src/condition.rs` (the dispatch condition's leaf kinds)
- inferred: `crates/specify/ess-domain/src/system.rs` (format history row)
- cited: `website/docs/guides/specify/binding-conditions.md`, `website/docs/reference/formats.md`, `docs/design/conditional-binding-failure-policies.md`, `CHANGELOG.md`
- tests: `crates/specify/ess-domain/tests/`, `crates/verify/ess-conformance/tests/` (existing binaries)

## Source

A downstream, report of 2026-11-28 on ess 0.99.2, item 3 of a list of five binding gaps.
