---
format: aep.planning-md/3
id: specification:a-lifecycle-a-record-declares-as-data-is-checked-by-guards-over-its-declaration
kind: specification
status: draft
title: A lifecycle a record declares as data is checked by guards over its declaration's row
summary: 'Decline, with the idiom, of a downstream item (2026-11-30): a lifecycle each scope declares at run time is typed rows and guards, not an ESS lifecycle'
tags:
- adopter-report
- external-request
relations:
- informed_by: epic:adopter-gaps-domain-language
- serves: vision:O2
- informed_by: story:a-when-related-predicate-reads-the-addressed-row-as-subject-field-and-subject-state-so-one-branch-is-selected
- informed_by: story:every-branch-of-a-command-with-a-row-set-guard-beside-an-identity-read-of-the-input-is-witnessed
revision: 1
---
## Statement

An ESS lifecycle is part of the specification: its states and transitions are fixed when the
specification is written, and ESS's own checks (a transition's `from`, `wrong_state:`, terminal
states, dead ends) apply to those states only. A lifecycle that each record of the system declares
at run time (a scope declares its own states and transitions, and its members move between them) is
data: the declaration is a row with typed fields (a list of states, a list of transitions), the
member's position under it is a stored field, and every rule over it is a guard over the
declaration's row, written in the specification and checked by synthesis like any other:

- an undeclared state or transition: a `when_related: {via: input.<declaration>, predicate: …}`
  refusal with `exists` over the declaration's list compared with the input;
- no declaration: `when_related: {via: …, exists: false}`;
- one declaration per scope: a row-set refusal over the declaration's entity;
- a transition out of the member's current position, and no move out of a terminal position: a
  guard that reads the member's stored position beside the declaration. Today that is a row-set
  refusal over the declaration whose selector reads `subject.<position>` (`ess/22`); with
  `story:a-when-related-predicate-reads-the-addressed-row-as-subject-field-and-subject-state-so-one-branch-is-selected`
  it is the identity read's own predicate.

Answers item 4 of a downstream report (2026-11-30, ess 0.99.22): "an entity's lifecycle states
are fixed at authoring time; a lifecycle an instance declares is a text field, so ESS's transition
and wrong-state checks do not apply to it". Decision: **decline, with this idiom** (by design).
Design precedent: `docs/design/stored-rules-boundary.md` ("Rules held as data are the system's to
evaluate"): every ESS path is static and resolved when the specification is compiled; what the
specification states about rows held as data is typed rows and guards over them. A declared
lifecycle is the decidable case of that page: its rules are list membership and equality, which
guards already state, so nothing is left to an `external:` evaluator.

## Run

Neutral model `stage` (`ess/38`): `Plan {plan_id, steps: List<Step {name, terminal: Boolean}>}`,
`Unit {unit_id, label, step: Optional<String>}`, `EnterStep(plan_id, unit_id, step)` with `no-plan`
(`exists: false`), `undeclared-step` (`not exists s in steps: s.name == input.step`) and `entered`
(`sets: {step: input.step}`). Release build of the 0.99.25 integration (`76975dfdaf4`):

```console
$ ess specify validate --path model.yaml
repro v1 — 1 file(s), valid
$ ess verify conform synthesize --path model.yaml --out suite.json
7 scenario(s) (0 authored), 0 refusal(s)
$ ess verify conform run --path model.yaml --suite suite.json --target interpreted --report-format 2
  7 scenarios: 7 passed, 0 failed, 0 error, 0 unsupported
```

The terminal-position refusal (a row-set over `Plan` reading `defined(subject.step)` and
`s.name == subject.step`) validates on the same build; its suite is refused today with
`ESS-SYNTH-001`/`-003` for every branch of the command, the defect filed as
`story:every-branch-of-a-command-with-a-row-set-guard-beside-an-identity-read-of-the-input-is-witnessed`.

## Decisions

- **T61-D3** (a lifecycle declared as data). **A (default):** decline, with this idiom; the
  synthesis gap of the terminal check is the defect story above, and the from-state check reads
  `subject.` through the identity read's story above. B: a lifecycle whose states and transitions
  a related row's lists declare (`states_from:`), so `wrong_state:` and the transition checks apply
  to them; a new construct, a format, every target and the diff classes, for what guards already
  state; deferred until a second adopter needs the ESS checks themselves rather than the rules.
  C: change nothing and record nothing; the requester's report stays open.
