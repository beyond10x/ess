---
format: aep.planning-md/3
id: story:primitive-canonical-serialization
kind: story
status: active
title: 'Canonical number serialization: the second stage of F08'
summary: Carry exact integers and decimals on the wire behind a format version, coordinated with the relying readers; stage one kept the bytes.
tags:
- P1
- review-2026-09-05
relations:
- decomposes: epic:review-boundary-remediation
- serves: vision:O2
- depends_on: story:review-primitive-semantics
scope:
- confidence: cited
  path: crates/generate/ess-gen/src/types.rs
- confidence: cited
  path: crates/generate/ess-synth/src/go/http.rs
- confidence: cited
  path: crates/generate/ess-synth/src/rust/wire.rs
- confidence: cited
  path: crates/specify/ess-primitives/src/facts.rs
- confidence: cited
  path: crates/specify/ess-primitives/src/node.rs
- confidence: cited
  path: crates/verify/ess-conformance/assets/coverage-admission.js
- confidence: cited
  path: crates/verify/ess-conformance/src/go/runtime.go
- confidence: cited
  path: crates/verify/ess-conformance/src/input.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/report.rs
- confidence: cited
  path: crates/verify/ess-conformance/src/witness.rs
revision: 17
transitions:
- {from: "draft", to: "proposed", at: "2026-09-12T01:29:11Z", actor: "human:timo", revision: 12, imported: true}
- {from: "proposed", to: "active", at: "2026-09-12T01:29:14Z", actor: "human:timo", revision: 13, imported: true}
---
# Canonical number serialization: the second stage of F08

## Finding and source

F08 (P1) from `docs/reviews/2026-09-05-architecture-review.md:326`. Stage one, story:review-primitive-semantics (wave 21), made fact numbers exact in-process and kept every persisted spelling, under the round-trip law its design page states (`docs/design/review-primitive-semantics.md`, "The round-trip law"): a `Number` is a fixed point of write∘read, so exactness beyond binary64 ends at the first write. review-result:primitive-semantics-adversary-wave21-pass2 F4 (pre-existing, `crates/specify/ess-primitives/src/node.rs:52`) measured the consequence: `9223372036854775296` and `9223372036854775807` are both declared-admissible `Integer`s and become one `Node::Number` on the read door, so an `expect_event` asserting one is satisfied by an implementation publishing the other. The acceptance statement's "without losing promised integer precision" does not hold for the `Integer` row until the wire carries the exact value.

## Acceptance

Two distinct declared `Integer`s (and two distinct `Decimal`s) never compare equal after a write and a read through any persisted ESS format, and every reader of those formats — the conformance runner, the Go runtime, the browser adapter, generated Rust and Go codecs, AEP's `aep-ess-evidence::adapt_json` — accepts the new spelling before any writer emits it by default.

## Implementation boundary

Reader and writer move together behind one format version (design page, "What stage two changes"): integers spelled as JSON integers, decimals as exact decimal strings where the schema already says so, binary64 unchanged. This is the migration obligation:review-contract-rollout-coordination names for F08: inventory the relying readers, the Atlas ADR, old/new compatibility with actual adapters, then the default writer in the approved order. Not a wave-21 unit.

## Scope

- `crates/specify/ess-primitives/src/facts.rs` (`Serialize for Number`), `node.rs` — cited.
- `crates/verify/ess-conformance/src/{input.rs,witness.rs,report.rs,go/runtime.go}`, `assets/coverage-admission.js` — cited by stage one.
- `crates/generate/ess-gen/src/types.rs`, `crates/generate/ess-synth/src/{rust/wire.rs,go/http.rs}` — cited by stage one.
- A format version for `ess-conformance-report/1`, suites and witnesses — inferred.
- Would collide with: any unit touching those files or the report/suite/witness formats — cited.

## State

2026-11-02 (store hygiene H0 of wave W1, reconcile roadmap section 2d; decision D9 option A, kept active with a dated note): Integer half done (`crates/specify/ess-primitives/tests/canonical_number_serialization.rs`); Decimal half lands with `story:a-rust-runner-compares-a-decimal-by-exact-value` in W5.

## A runtime refused the string a Decimal is written as (2026-11-29): a finding, no ESS change

Reported by a runtime that reads ESS-written documents: it refused a `Decimal` that arrived as a string, and is changing on its own side to accept it. This section records the finding against the story that owns the wire spelling of a number. It asks ESS for nothing and opens no story of its own.

What ESS writes, checked on the 0.99.22 release binary (no build) with the repository's `examples/billing` (`billing.invoice.Money.amount` is a `Decimal`): `ess generate types --path examples/billing --root billing.invoice.Money --target typescript` writes `"amount": string;` in `types.ts`. The guide states the rule: the model path "reuses ESS's existing JSON wire mapping: decimal strings, wire field names, optional object properties ..." (`website/docs/guides/generate-artifacts.md:451`). The design page's table gives the schema spelling `{"type":"string","format":"decimal","pattern":DECIMAL_PATTERN}` and the generated codecs `Decimal(string)` and `Decimal(String)` (`docs/design/review-primitive-semantics.md:35`).

Where the spellings differ: a conformance candidate carries a `Decimal` as a JSON number (`docs/design/review-primitive-semantics.md:42-45` and `:266-269`; read from the page, not re-run on 0.99.22). The page lists that disagreement as to be resolved in one direction by stage two (`:321`), which is the Decimal half of this story's acceptance: "decimals as exact decimal strings where the schema already says so". Until that half is done, a reader of ESS documents meets the string in every schema and generated type and the number in a conformance candidate, and accepts both.

Owner of the mapping: this story and the design page above. `decision-blocker:decimal-canonical-serialization-crosses-repositories` (cleared) records that a change of the spelling crosses repositories: every relying reader moves before any writer changes.

2026-11-29 (21:01 CET): the requesting runtime fixed it on its own side. It now accepts a `Decimal` as a string and as a number, and writes a string. No ESS change, as above.

## Owed lines

The id of this story and of its section of 2026-11-29 (a Decimal on the wire) is owed to the requesting runtime, with the finding that ESS writes a Decimal as a decimal string in schemas and generated types and as a number in a conformance candidate. Not sent from the store.
