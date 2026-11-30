---
format: aep.planning-md/3
id: story:a-command-input-may-be-declared-write-only-and-the-runtime-hands-its-value-to-a-named-custody-capability
kind: story
status: draft
title: A command input may be declared write-only, and the runtime hands its value to a named custody capability
summary: A secret a command takes may be set on no field, carried in no event payload, returned and logged nowhere; validation refuses every reading, the plan carries the hand-off as an obligation (downstream report, 2026-11-29); security-marked, no default
tags:
- external-request
- issues-2026-11-29
- security
relations:
- serves: vision:O2
- informed_by: story:field-sensitivity-class
- informed_by: story:a-secret-value-appears-in-no-output-of-the-process
revision: 1
---
## Need

A downstream, public (a product specification profile, 2026-11-29, a third gap of a set of three; a second adopter asked for the same), has a command whose input is a secret value that a store of secrets is to keep: a password, a token or a key. The specification must say that the value:

- may never be set on a field of an entity;
- may never be carried in an event payload;
- is never returned by the command, and never written to a log or an error;
- is handed by the runtime to a custody capability (the store of secrets), and every other part of the system refers to it by a name, never by the value.

Probed on 0.99.14 (the release installed where this was written; not run on a newer one), on a copy of the public `gatepass` example with a `String` input `pass_code` added to its register command, set on a new stored field and written into the registered event's payload:

```text
$ ess specify validate           # the plain input, read by sets: and by the payload
gatepass v1 — 3 file(s), valid
$ ess specify validate           # the same input with write_only: true
  - domains/visit.yaml: unknown field `write_only`
$ ess specify validate           # the same input with sensitivity: credential
  - domains/visit.yaml: unknown field `sensitivity`
```

So the value that must never be stored or published validates where it is stored and published, and neither spelling of the wish exists. Today the only protection is the discipline of whoever writes the specification and the code, which no check holds (policy 1 of `docs/design/generic-language-features.md` fails: the figure the reader asks about is outside the specification).

## Outcome

A command input may be declared write-only. From the format named under Decisions:

- validation refuses every reading of a write-only input other than its hand-off: as a source of a `sets:` entry, in an event payload, in a command response or an error field, and in a view (the exact list is WO-D2), each with a diagnostic naming the input, the position and the repair;
- the declaration names the custody capability the value is handed to, and the plan carries one obligation for it on each outcome that takes the input: the implementation hands the value to that capability and keeps no copy outside it (as `one_time_response` states the duty of atomic durable consumption and fresh issuance and leaves it to the implementation);
- what the rest of the system holds is a reference to the custody entry, an ordinary typed value a field or an event carries, so that other parts of the system refer to the secret by that name;
- a synthesized suite sends a marker as the input's value and fails a target that writes it into any scanned channel, by the check of `story:a-secret-value-appears-in-no-output-of-the-process` (the dynamic half).

ESS applies no custody itself: the capability is the implementation's, and the specification says which input it takes and that nothing else may read it.

## Acceptance

Each line holds under the owner's answers (every decision below is security-marked); the spelling of the declaration is this story's design once WO-D1 is answered. Each test runs in 60 s or less.

- A generic model with an invented command taking a write-only input validates at the new format, and below it is refused naming the format; a model without the key keeps its compiled bytes.
- For each position of WO-D2, a model that reads the input there is refused with a diagnostic naming the input and the position, and the same model without the read validates; each refusal is held by a mutation (the check removed, the test red).
- The capability a declaration names must be declared in the system; an undeclared name is refused as `undeclared_reference` with the declared names.
- The plan lists the hand-off as an obligation on each outcome that takes the input, with the contract clause naming the input and the capability and never a value; every generator target emits it as an obligation, not as behaviour.
- A synthesized suite carries a marker for the input and a scan of every channel the run observes; a target that echoes the marker in an event field, an answer or an error fails by name and the one that does not passes. The diagnostic never quotes the value or a fragment of it (the rule of `story:a-secret-value-appears-in-no-output-of-the-process`).
- `ess verify diff` reports a write-only input added, removed or changed as breaking, as it does a changed input (`ess-diff`); the compiled IR and `--kind docs-ir` carry the declaration.
- `website/docs/guides/specify/` names the declaration, the positions it refuses and the obligation, and `docs/design/` holds one page for it.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A command takes a value that must reach a store of secrets and nowhere else, and the specification must be able to say so and have it checked. The requester's proposed key names and the case (a command that stores one secret) are evidence of the need, not the design.
2. **Class.** Gap, with two neighbours that each cover a part and join nothing. `story:field-sensitivity-class` (draft) declares a class on a field, and on a command input since its fit review of 2026-11-25, and checks nothing. `story:a-secret-value-appears-in-no-output-of-the-process` (draft, `decision-blocker:secret-values-and-their-output-lines`, SV-D1 to SV-D6, no default) scans the channels of a run for a declared value, and SV-D5 option A refuses a secret-class field in an event, view, answer or error statically. Neither refuses the input's use as a `sets:` source or in a payload (SV-D5 is about fields in output positions), and neither names where the value goes.
3. **Already expressible?** No (the probe above). Close precedents: `one_time_response` marks a response field whose plaintext may appear in no other position and states the implementation's duty as an obligation (`docs/design/one-time-response-values.md`); the runtime document names a secret slot by identity (`crates/generate/ess-deployment/src/runtime.rs`), which is a value the deployment provides, not one a command receives.
4. **Fit.** The refusal half is the static rule of SV-D5, widened from fields in output positions to an input in every reading; it is the cheapest and fails closed. The hand-off half fits the shape `one_time_response` set: the specification states the duty and the plan carries it, the implementation owns it; ESS builds no custody. The dynamic half is the marker scan that story already designs, and this story adds the input as one more place a marker enters.
5. **Second adopter.** A command registering an API credential for a service; a command rotating a signing key; a command taking a client secret for an integration. The same refusals and the same hand-off.
6. **Cost.** One key on an input (or a class, WO-D1) and a format step, shared with `story:field-sensitivity-class` if both land together; a capability declaration (WO-D3); one to three diagnostic codes; an obligation kind in the plan; a diff rule; an interpreter and synthesis rule for the marker. No generated runtime behaviour.
7. **Considered.** (a) Change nothing: the discipline stays outside the specification. (b) The class of `story:field-sensitivity-class` and SV-D5 A alone: refuses a secret in an output position, leaves `sets:` and the payload of an input unmentioned, names no capability. (c) A per-field `secret: true` on entities: protects the value at rest and leaves it open in flight, as that story's own review says. (d) The declaration in the runtime document only (WO-D3 B): the model alone cannot be checked.

## Decisions

Draft. Security-marked: every choice below changes what a specification may reveal, so none is taken on default; each names the fail-closed option and a recommendation.

- **WO-D1, where the declaration lives.**
  - A (recommended): the class of `story:field-sensitivity-class` on the input (`sensitivity: <class>`), with the class vocabulary declaring whether a class is write-only (SV-D6 A's `output: forbidden`, extended to the reading positions). One declaration for fields and inputs, one format step. Costs the dependency on that draft.
  - B: a key of its own on the input (`write_only: true`, naming the capability). Independent of the class story; a second spelling of a fact the class carries.
  - Fail-closed: A or B alike; no default.
- **WO-D2, which readings are refused.**
  - A (recommended, fail-closed): every reading: a `sets:` or `affects:` source, an event payload, a response or error field, a view column, and a guard or a `when:` expression. The only legal use is the hand-off.
  - B: A, except a guard that tests presence only (`defined(input.x)`). Costs a position through which a length or an equality could leak later.
  - C: only `sets:`, payload and response. Costs a guard that compares the secret and leaks it by its refusal.
- **WO-D3, the capability and the reference.**
  - A (recommended): a custody capability declared in the model (a named port the implementation owns), named by the input's declaration; what the rest of the system holds is a typed reference the outcome mints, as `{generated: true}` does. Costs a new declaration and the join with `ess-runtime`'s secret slot being open.
  - B: the capability is a secret slot of the runtime document, as SV-D3 A. Costs the model not checking alone.
  - C: no capability declared; only the refusals. Half the ask; fails closed.
- **WO-D4, the format.**
  - A (recommended): the same step as the key of `story:field-sensitivity-class`.
  - B: the next open format on its own.
- Not decided here: the spelling of any key, the diagnostic codes and the format number; which targets can observe which channel (SV-D2).

## Scope

- inferred: `crates/specify/ess-domain` (the declaration, the refusals), `crates/verify/ess-conformance` (the marker and the scan, with `story:a-secret-value-appears-in-no-output-of-the-process`), `crates/generate/` (the obligation in the plan, as `one_time_response`'s), `crates/edge/ess-xtask/` (the diff rule)
- cited: `docs/design/one-time-response-values.md`, `docs/design/generic-language-features.md`, the Kubernetes credential edge of `AGENTS.md` (its redaction tests and mutation guard are the model for the guard tests here)
- `website/docs/guides/specify/`, `CHANGELOG.md`, a new `docs/design/` page

## Source

A downstream, public, report of 2026-11-29, the third gap of a profile of a product specification: a write-only command input held in custody. The probe above was written for this story.

## Owed lines

The id is owed to the requester; not sent (session not messaged).
