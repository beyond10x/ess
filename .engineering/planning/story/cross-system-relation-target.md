---
format: aep.planning-md/3
id: story:cross-system-relation-target
kind: story
status: draft
title: A relation may target an entity another system declares
relations:
- serves: vision:O2
revision: 4
---
## Outcome

An entity in one system can declare a relation whose target entity another system declares, so
type packs authored as separate ESS systems (for example engineering and org) can relate their
entities (a merge request's author is a person).

## Acceptance

- The relation's target is written as a reference through an `ess-composition` import (the existing
  cross-system mechanism: service imports and semantic references), not by copying the other
  system's entity.
- Validation refuses a target the imported system does not declare, and a linking field whose type
  differs from the target's identity type, with the existing composition diagnostics or new codes.
- The compiled IR records the target's system and entity, so a downstream generator can emit the
  edge between the two packs.

## Status

Design to settle before implementation: whether the relation lives in the importing system's
entity (with a composition reference) or in a composition document that joins the two systems.

Related request, 2026-11-27: `story:a-binding-maps-an-event-of-one-system-to-a-command-of-another-system-in-one-run`
asks for a binding across two systems. Its decision CS-D1 (an included system, or a composition
document above both) is the same open question as the one above: the two stories take one answer.

## A third consumer, 2026-11-29: a system names the declarations of another system, read-only

A third report, public (a library of reusable specification blocks; probes on 0.99.2 and 0.99.14, confirmed again on the released 0.99.19 on 2026-11-29): one system cannot name the types and entities of domains that another system declares, read-only, pinned by a reference. The two earlier consumers of this area asked for a relation target (this story) and for a binding (`story:a-binding-maps-an-event-of-one-system-to-a-command-of-another-system-in-one-run`); this one needs every name, not one construct. It is the case this story's Outcome names, type packs authored as separate systems whose entities relate, here with a shared-identifiers domain and a second domain that relates to it.

### What is refused, on 0.99.19

- A `system.yaml` that lists domains outside its own prefix is refused once per declaration of them (124 on the reporter's pair), the model `system: alpha`, `domains: [beta.shared, beta.party]`:

```text
. was refused:
  - [conflicting_declaration] system.types: `beta.shared.ItemId` is not inside the system `alpha`, so this specification cannot declare it
```

- `ess specify vendor` writes a consumer's copy of one owner's type, and of the named types it reaches, under the consumer's own prefix, proved by a conformance. It copies types: an entity and a `references` relation to it have no copy, and the copy is owned by the consumer.
- `ess specify compose` pins each side by a `services:` entry that carries a `component`, and a type is nameable only from a domain the selected component owns (`docs/design/composition-type-conformance.md`). A block set with no component on both sides has nothing to pin.

### Asked (the requester's proposal, theirs, not a design)

A read-only import of another system's domains, pinned by a reference (system, version, digest), so that a system's types, relations and guards name them without a copy.

### Assessment

Per `.agents/skills/assessing-external-requests/SKILL.md`.

- Class: gap, the same row as this story and as the binding story: the grid cell "a declaration names a declaration of another system". No idiom: the vendored copy covers types only and the composition path needs components on both sides.
- It is the option this repository set aside twice: A of D132 (`approval-record:d132-types-across-specifications-by-vendor`, "a source `imports:` key ... stays possible later") and option A of CS-D1 in the binding story (a source key that includes a second system's domains), where the owner took a composition document above both systems. The answer for names has to be the one for bindings: this story's Status says the two take one answer.
- Second adopter: any product built from separately specified packs (identity, billing, files) where one pack types a field by another pack's identifier.

### Decision

CT-D1 (ARCHITECTURE, open, default A). How a system's source names a declaration of another system, read-only, under CS-D1 (a composition document above both):

- A (recommended): the composition document carries the pin (system, version, digest) and a list of the declarations a consumer may name; the consumer's source names them as its own declared names; the compiler resolves them from the pinned IR into the merged IR once, under their own prefix; the consumer never owns, writes or generates them (the ownership rule is unchanged); a pin whose digest has drifted is refused by name; no component is needed for a read-only pin of identifiers and entities. Costs: a composition format version; the consumer's source alone cannot name them, so its validation runs through the composition.
- B: extend `ess specify vendor` from types to entities and their relations, with a conformance each. Costs: the copies stay owned by the consumer and generate their artifacts; no pin is read-only.
- C: a source key of `system.yaml` that pins the other system (the option the owner did not take for bindings). Costs: a source format version and a pin in the source format.

### Acceptance added

- `a_system_names_a_type_and_an_entity_of_a_pinned_system_without_a_conflicting_declaration`: a model of two systems with two prefixes (system `alpha` with a field typed by `beta.shared.ItemId` and a `references` relation to `beta.party.Item`) validates and compiles with the pin, and the `conflicting_declaration` above is not raised; each system alone keeps its bytes.
- `an_imported_declaration_is_never_owned_written_or_generated_by_the_importer`: an `updates:` or `creates:` of an imported entity, and an artifact for it in the importer's output, are refused or absent by name.
- `a_pin_whose_digest_drifted_is_refused_naming_the_pin`.

## Owed lines

Owed to the requesting downstream (report of 2026-11-29): the id of this story is owed to the requester; not sent (session not messaged). The release line follows when the story ships; no release carries it.
