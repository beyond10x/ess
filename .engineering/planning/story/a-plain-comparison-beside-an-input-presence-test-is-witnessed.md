---
format: aep.planning-md/3
id: story:a-plain-comparison-beside-an-input-presence-test-is-witnessed
kind: story
status: draft
title: A plain comparison beside an input presence test is witnessed
summary: 'Follow-up of story:a-parent-tenant-guard-holds-across-every-related-row-and-absent-field: a related-row guard any(not defined(input.tenant), tenant != input.tenant) leaves CreateChild/created refused (ESS-SYNTH-003); pre-existing adversary finding, backlog'
tags:
- backlog
- defect
- from-finding
- review-finding
- severity-medium
- zero-open-issues
relations:
- decomposes: epic:zero-open-issues-2026-11
- serves: vision:O2
revision: 2
---
## Need

A natural tenant guard refuses when no tenant is sent or a different one is:
`{any: ['not defined(input.tenant)', tenant != input.tenant]}` on a related row (a folder) reached
through `when_related via: input.folder_id`. Synthesis refuses `CreateChild/created` as
ESS-SYNTH-003 ("no candidate of the 1 tried satisfies a row of demo.d.Folder … on which no branch
answering before created is selected"), though a folder created under the tenant sent, with that
tenant sent, witnesses it.

Found by the second adversary pass over
`story:a-parent-tenant-guard-holds-across-every-related-row-and-absent-field`; pre-existing (base
`ccefa367b7` refuses the same). The cause is not verified: likely `leaves_to` decides
`not defined(input.tenant)` with no input before the plain comparison is steered.

## Acceptance

1. `adversary2_a_plain_comparison_beside_an_input_presence_test_is_a_plain_comparison` in
   `crates/verify/ess-conformance/tests/parent_row_guard.rs` loses its
   `#[ignore = "backlog: presence-tested-plain-guard ..."]` and passes with its assertions
   unchanged.
2. No suite-bytes row moves except for a model guarding a related row on an input presence test
   beside a plain comparison.

## A row-set selector with an input presence test (2026-11-29)

The same class in a row-set selector, found on the 0.99.22 release binary while checking a uniqueness guard over an omitted `Optional` input (`story:a-comparison-over-an-optional-field-a-row-holds-absent-is-decided-or-named-by-validate-and-not-left-unknown-for-the-interpreter-to-refuse`, section of 2026-11-29). Neutral model: an entity with `handle: Optional<String>`, a creating command with `handle: Optional<String>` copied into the row, and a refusal `taken` before the creating branch `opened`.

- `taken: {when_related: {entity: E, where: {all: [defined(handle), defined(input.handle), handle == input.handle]}, exists: true}}`: `validate` exits 0; `ess verify conform synthesize` writes 1 scenario and refuses `opened`: `refusal[ESS-SYNTH-001]: outcome <Command>/opened has no scenario …/outcome/opened`, "no witness: `<Command>/opened: `taken` is not decidedly passed over: its row set is True` is `row set`, which has no arrangement of rows the declared commands produce on which the rows its selector selects take this branch". An empty store, or the input left out, passes `taken` over.
- The same test written as the branch's own `when: defined(input.handle)` beside `where: {all: [defined(handle), handle == input.handle]}` synthesizes 2 scenarios with no refusal, and the interpreter decides the authored run with the input left out.

The acceptance of this story gains the case: the in-selector form synthesizes `opened`, as the `when:` form does.
