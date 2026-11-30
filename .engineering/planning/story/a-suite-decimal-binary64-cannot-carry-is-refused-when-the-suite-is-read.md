---
format: aep.planning-md/3
id: story:a-suite-decimal-binary64-cannot-carry-is-refused-when-the-suite-is-read
kind: story
status: draft
title: A suite Decimal that binary64 cannot carry is refused when the suite is read, not rounded
summary: The suite reader takes a Decimal literal through binary64, so a suite sending 0.1000000000000000000001 and expecting 0.1 passes (0.99.22); refuse it as an authored literal is refused
tags:
- backlog
- defect
relations:
- serves: vision:O2
- informed_by: story:an-inexact-authored-decimal-is-refused
- informed_by: story:an-inexact-decimal-in-an-expression-or-binding-mapping-is-refused
- informed_by: decision-blocker:decimal-canonical-serialization-crosses-repositories
- informed_by: story:a-decimal-has-one-wire-form-for-projections-and-runtimes
- informed_by: story:primitive-canonical-serialization
- decomposes: epic:zero-open-issues-2026-11
revision: 1
---
## Need

A `Decimal` in a conformance suite that binary64 cannot carry exactly is read as its binary64
neighbour, without a diagnostic. A suite that sends `0.1000000000000000000001` and expects `0.1`
passes, so the runner holds a `Decimal` to binary64's places where the published contract
(`type: string`, `format: decimal`, pattern `^-?(0|[1-9][0-9]*)(\.[0-9]+)?$`) admits any number of
places. The authored model already refuses such a literal (`inexact_decimal_literal`,
`story:an-inexact-authored-decimal-is-refused`); the suite is a door that rounds instead.

Reproduction on the 0.99.22 release binary, with a minimal model written for this story: one entity
`Account` with `balance: Decimal`, a command `Deposit {account_id, amount: Decimal}` that sets
`balance` from `amount` and emits `Deposited {account_id, amount}`, and a view `AccountById`
publishing `balance`.

1. `ess verify conform synthesize` writes the `Deposit` input as `{"kind": "literal", "value": 2.0}`
   and the expected payload and view field as the same `2.0`.
2. Variant a: the input, the expected payload and the expected view field each changed to
   `0.1000000000000000000001`. `ess verify conform run --target interpreted`: 7 passed.
3. Variant b: the input `0.1000000000000000000001`, the expected payload and view field `0.1`.
   The same run: 7 passed.

Variant b passing means the input and the expectation were the same value to the runner. The
suite's reader takes a non-integral token through binary64:
`crates/specify/ess-primitives/src/facts.rs:367-375` (`spelled`: `Number::new(number.as_f64())`),
reached from `visit_map` at `:349-363` under `arbitrary_precision`. A token a target process
reports is held exactly (`Repr::Observed`, `facts.rs:67-80`, read by `Number::from_json_token`); the
suite's literal is not. Whether the interpreted target rounds as well was not separated from the
suite's reading by this run. `facts.rs` is unchanged on `integration/0.99.25`.

## Acceptance

- A suite whose `Decimal` literal (an input, an expected payload, response or view field, a setup
  value) binary64 cannot carry exactly is refused when it is read, naming the scenario, the step
  and the field, by `ess verify conform run`, `report`, `mutate` and `select`; variants a and b
  above are both refused.
- A suite with `0.5`, `2.0` or `12.25` there reads and runs as before, and every committed suite
  keeps its bytes.
- The same rule in the Go and TypeScript runners, or each refuses such a suite by name.
- The reference page that says what a `Decimal` is states the bound: a `Decimal` ESS checks is a
  value binary64 carries exactly, and the canonical text the runner compares and writes.

## Fit review

1. Need, apart from syntax: a runner that rounds a value it was given can pass a target that drops
   digits. No new syntax; reproduction above.
2. Class: defect. The 2026-10-07 decision on
   `decision-blocker:decimal-canonical-serialization-crosses-repositories` chose "refuse at
   validation an authored `Decimal` that binary64 cannot hold exactly", never a rounded value; the
   suite door still rounds.
3. Expressible today: no; nothing an author writes changes how the suite is read.
4. Fit: the same refusal, one more door; the sibling doors are an authored literal (implemented)
   and a literal in `{expr: …}` or a binding `mapping:` constant
   (`story:an-inexact-decimal-in-an-expression-or-binding-mapping-is-refused`, draft). Grid O,
   column Decimal: the column's carrier is unchanged.
5. Second adopter: any money or measurement model whose suite is edited or written by hand with a
   fraction of more than 15 significant digits.
6. Cost: a refusal, no format version, no byte moves. The run-time writer half stays parked under
   the 2026-10-23 answer on that blocker.
7. Considered: change nothing (a green run that checked fewer places than the contract states);
   carry the suite value exactly (moves the comparison but not the writer, and reopens the parked
   decision); refuse (chosen).

Found while checking an adopter's request that a `Decimal` have one wire form; the requester closed
that request (its runtime reads the string form). This story is ESS's own half.

## Decisions

- D1. What the suite reader does with a `Decimal` binary64 cannot carry exactly. A: refuse it by
  name, as an authored literal is (recommended, the default). B: hold it exactly and compare
  exactly, writing binary64 as today (reopens the 2026-10-23 answer: a new decision-blocker with
  `Decider: operator`). C: change nothing and document binary64's places.
- D2. The canonical text a runner compares and writes for a `Decimal`. A: no exponent, no `+`, no
  leading zero, trailing fractional zeros dropped and at least one fractional digit kept (`12.5`,
  `10.0`, `0.0`, `-0.25`); with D1 A this is binary64's shortest round-trip text, so no byte moves,
  and a sent `12.50` comes back `12.5` (recommended, the default). B: keep the sent scale (`12.50`
  stays `12.50`), which needs an exact carrier and moves bytes (same reopening as D1 B).
- D3. Where the rule lives. A: in this story, beside its two sibling doors (recommended, the
  default). B: folded into `story:an-inexact-decimal-in-an-expression-or-binding-mapping-is-refused`
  as a third door.
