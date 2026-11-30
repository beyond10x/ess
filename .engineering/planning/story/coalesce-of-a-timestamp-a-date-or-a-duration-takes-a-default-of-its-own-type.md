---
format: aep.planning-md/3
id: story:coalesce-of-a-timestamp-a-date-or-a-duration-takes-a-default-of-its-own-type
kind: story
status: draft
title: coalesce of a Timestamp, a Date or a Duration takes a default of its own type
summary: coalesce over an Optional Timestamp refuses every default, so defined() is the only absence form for an instant (downstream report 2026-11-28, F3)
tags:
- defect
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:a-comparison-over-an-optional-field-a-row-holds-absent-is-decided-or-named-by-validate-and-not-left-unknown-for-the-interpreter-to-refuse
revision: 1
---
## Need

A downstream (2026-11-28, on 0.99.2, finding F3) guards a request by a grant's expiry, an `Optional<Timestamp>` a grant may hold absent: `when_related: {via: input.grant_id, predicate: expires_at <= input.at}`. Over a grant without an expiry the comparison is Unknown, and the interpreter answers the scenario unsupported. That half is documented (an absent `Optional` compares as Unknown; `story:a-comparison-over-an-optional-field-a-row-holds-absent-is-decided-or-named-by-validate-and-not-left-unknown-for-the-interpreter-to-refuse`). The way the design names for saying what absence means is `coalesce(x, default)` (`docs/design/generic-language-features.md`, presence row: "`coalesce(x, y)` … the inner type"; and "the specification says so with `coalesce(x, default)` as the comparison's operand, never by reading `Unknown` as false"). For a `Timestamp` no default can be written.

Reproduced on 0.99.9 (2026-11-28) with a neutral model (`format: ess/37`; a `Grant` with `expires_at: Optional<Timestamp>`, a `Decide` command with `at: Timestamp`), `ess specify validate`:

```text
predicate: 'coalesce(expires_at, "9999-12-31T00:00:00Z") <= input.at'
  [type_mismatch] … `coalesce(expires_at, "9999-12-31T00:00:00Z")` calls `coalesce` with a Timestamp and a String; `coalesce` takes two values of one type, or an Integer and a Decimal; `expires_at` is `Optional<Timestamp>`

predicate: 'coalesce(expires_at, input.at) < input.at'
  [type_mismatch] … the left side of a comparison is a fact path or a function of exactly one fact, such as `coalesce(retries, 0)`; `coalesce(expires_at, input.at)` is neither

predicate: expires_at <= input.at
  repro v1 — 2 file(s), valid
```

So `defined(expires_at)` is the only absence form for a `Timestamp`. A comparison of a `Timestamp` with an RFC 3339 text is admitted (`docs/design/cross-record-and-stored-field-guards.md:220` refuses only "a non-RFC 3339 text for a `Timestamp`"), so the literal exists for a comparison and not for `coalesce`. The same holds, by the message's rule, for `Date` and `Duration`.

## Outcome

`coalesce(<fact>, <default>)` over a `Timestamp`, a `Date` or a `Duration` fact takes a default of that type: an RFC 3339 text for a `Timestamp`, as a comparison takes one, a date text for a `Date`, and a duration literal (`60s`, `5m`, `1h`) for a `Duration`. It is admitted at every site a `coalesce` of a number or a text is admitted, and every target that evaluates `coalesce` evaluates it.

## Acceptance

1. Red first, `crates/specify/ess-domain/tests/`: the first predicate above validates; a default that is no valid instant (`"tomorrow"`) is refused as `type_mismatch` naming the expected form.
2. The interpreter decides `Decide` over a grant without an expiry as the default says (the request is not expired), and synthesis witnesses both arms (the fact absent and present), as `docs/design/generic-language-features.md` asks of `coalesce`.
3. The generated Rust and Go behaviour evaluate it, or keep the behaviour an obligation that names the construct; no target reads it silently as false.
4. `Date` and `Duration` defaults: one case each.
5. Every new test runs in 60 s or less.

## Fit review

1. **Need.** A guard says what an absent instant means (no expiry is "never expires") in the guard itself. Reproduction above. The reporter proposed nothing; `coalesce` is the design's own answer.
2. **Class.** *Defect*: the design names `coalesce(x, y)` with the inner type as its type, and a comparison already admits the RFC 3339 literal of a `Timestamp`; `coalesce` refuses it.
3. **Already expressible?** In part: `{all: [defined(expires_at), expires_at <= input.at]}` decides the guard. It is an idiom for "absent means not expired" only, and it is longer; `coalesce` is the form the design names, and for a default that is not a bound (an absent start read as a fixed instant) the `defined` form needs a second branch.
4. **Fit.** No new key: the literal forms are the ones comparisons (`Timestamp`) and the time row of the design (`60s`, `5m`, `1h`) already admit. Sibling sites: every site of `coalesce` in `docs/design/language-grids.md` (row `coalesce(x, d)`). A second fact as the default (`coalesce(expires_at, input.at)`) is a different cell (a function of two facts) and stays out; CO-D2 says so.
5. **Second adopter.** A booking whose `checked_out_at` is absent while the guest stays, read as the end of the booking period in a guard.
6. **Cost.** A wider type rule for `coalesce`'s second argument; no format version where `coalesce` is already admitted (`ess/27`), unless CO-D1 decides one. Synthesis and targets: the arms already exist for numbers and texts.
7. **Considered.** (a) Change nothing: `defined` only. (b) Typed literals as defaults (recommended). (c) A fact as the default as well. Cost: a function of two facts, a new grid cell.

## Decisions

Accept, as a defect fix.

- **CO-D1, format.** A: no format version: the rule widens where `coalesce` is already admitted, and a specification that used it before is unchanged (recommended). B: a format version for the wider rule. Cost: a bump for a refusal that contradicts the design.
- **CO-D2, a fact as the default.** A: out of this story; a function of two facts is its own grid decision (recommended). B: in this story. Cost: a new grid cell decided in a defect fix.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/expression.rs` (`left_text` 3245-3290; the `coalesce` argument type rule)
- cited: `docs/design/generic-language-features.md` (presence row), `docs/design/language-grids.md` (row `coalesce(x, d)`)
- inferred: `crates/verify/ess-conformance/src/` (interpreter and synthesis of `coalesce`), `crates/generate/ess-synth/src/` (Rust and Go guards)
- tests: `crates/specify/ess-domain/tests/`, `crates/verify/ess-conformance/tests/`

## Source

A downstream, report of 2026-11-28 on 0.99.2, finding F3.
