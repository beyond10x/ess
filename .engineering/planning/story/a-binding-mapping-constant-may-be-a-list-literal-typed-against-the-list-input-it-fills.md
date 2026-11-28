---
format: aep.planning-md/3
id: story:a-binding-mapping-constant-may-be-a-list-literal-typed-against-the-list-input-it-fills
kind: story
status: draft
title: A binding mapping constant may be a list literal, typed against the List input it fills
summary: 'A binding mapping constant is a scalar or text, so a binding that starts a command from an empty list cannot declare it; sets: has admitted [] since ess/31 (downstream report 2026-11-28)'
tags:
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:a-required-list-field-may-be-set-to-the-empty-list
- informed_by: story:feature-request-445
revision: 1
---
## Need

A downstream building a chain of event bindings (2026-11-28, ess 0.99.2) invokes a command whose input is a `List<String>` and has nothing to put in it: the event carries no list, and the command is invoked to start from an empty one. A binding `mapping:` value that is not an event path is a constant, and a constant is an unquoted Boolean, integer or decimal or text (`website/docs/guides/specify/bindings-and-components.md`, "Fill a command input with a constant"). A list is no constant. The downstream declared a conversion it did not mean to get an empty list.

Reproduced on 0.99.9 (2026-11-28) with a neutral model: a command `Finish(job_id, outputs: List<String>)` and a binding mapping `outputs: []`, `ess specify validate`:

```text
a.yaml was refused:
  - a.yaml: invalid type: sequence, expected an existing mapping string, a boolean, a number or closed {selection, path} object
```

A `sets:` entry stores `[]` in a required `List<...>` field from `ess/31` (`story:a-required-list-field-may-be-set-to-the-empty-list`), and a constant of a mapping is typed against its input "as `sets:` and `payload:` type a literal" (`story:feature-request-445`). The empty list is the literal `sets:` already admits and a mapping does not.

## Outcome

From the format named under Decisions, a binding `mapping:` value may be a list literal typed against the `List<...>` input it fills: the empty list `[]`, and, per LL-D1, a list of constants of the element type. The conformance suite expects that list in the invoked command's input, and the generated Rust and Go adapters pass it typed. Below that format it is refused naming the format.

## Acceptance

1. Red first, `crates/specify/ess-domain/tests/`: the model above validates at the new format; `[]` over a field that is no `List<...>` (a scalar, an `Optional<List<...>>`) is a `type_mismatch`, as in `sets:`; below the format it is refused naming the format, where today it is a parse message that names no repair.
2. Resolved IR carries the constant as a typed list value; two spellings of the same list compile to the same bytes.
3. Synthesis expects the invoked command's input to hold the list (`expect_invocation` input), and the interpreter and the generated Rust and Go adapters pass it.
4. A refused spelling is refused by name, with the same text a `sets:` entry gives for the same mistake.
5. Every new test runs in 60 s or less.

## Fit review

1. **Need.** A binding starts a command from an empty collection. Reproduction above. The downstream proposed nothing.
2. **Class.** *Gap*: the mapping constant grammar is the scalar subset of the `sets:` grammar, and `ess/31` widened `sets:` alone.
3. **Already expressible?** Only through a declared conversion from another type to `List<...>`, which states a fact about the model that is not true, so a reader and a diff see a conversion that does not exist. Or by dropping the input from the command and writing the empty list in its `sets:`, which changes the command's contract for every caller.
4. **Fit.** The literal is the one `ess/31` admits in `sets:`; a binding constant is typed against its input the same way. Sibling sites: an event `payload:` and a nested mapping refuse `[]` today (`ess/31` admits it as a `sets:` source only); a scenario's structured literals are `story:precondition-inputs-take-structured-literals`. A non-empty list needs the element type's literal grammar. Targets: validation, the compiler's resolved mapping (`MappingSource::Scalar` has no list case), the interpreter, synthesis, Rust and Go adapters, `ess verify diff`.
5. **Second adopter.** A binding that opens a collection of tags or members from an event that names only the owner; a reset binding that clears a list field through an updating command's input.
6. **Cost.** A list case beside the scalar constant in the mapping source and its IR value, the typed check, and the adapters. A source format by policy 2, per LL-D2.
7. **Considered.** (a) Change nothing: the fake conversion stays. (b) `[]` only (recommended). (c) Lists of scalar constants. Cost: the element grammar of every primitive a list may hold, with no adopter evidence beyond the empty list.

## Decisions

Accept, as a generic feature of the binding mapping constant.

- **LL-D1, the extent.** A: `[]` only, into a required `List<...>` input, as `ess/31` does for `sets:` (recommended: the reported need). B: also a list of scalar constants typed by the element type. Cost: element literals per primitive, and an `Optional<List<...>>` input stays open.
- **LL-D2, the format.** A: the next source format opens with it (policy 2; the newest open format if it is still unreleased when this lands) (recommended). B: no format. Cost: B breaks policy 2, a document using it reads as refused below the release that added it, with no format to say so.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Scope

- cited: `crates/specify/ess-domain/src/binding.rs` (`MappingSource`; the authored mapping source deserializer that names "an existing mapping string, a boolean, a number or closed {selection, path} object")
- inferred: `crates/specify/ess-compiler/src/ir.rs` and `resolve.rs` (the resolved mapping value)
- inferred: `crates/verify/ess-conformance/src/interpret/bindings.rs`, `crates/verify/ess-conformance/src/synthesize/binding_effects.rs`, `crates/generate/ess-synth/src/plan.rs` (the typed constant at each target)
- inferred: `crates/specify/ess-domain/src/system.rs` (format history row)
- cited: `website/docs/guides/specify/bindings-and-components.md` ("Fill a command input with a constant"), `website/docs/reference/formats.md`, `CHANGELOG.md`
- tests: `crates/specify/ess-domain/tests/`, `crates/verify/ess-conformance/tests/` (existing binaries)

## Source

A downstream, report of 2026-11-28 on ess 0.99.2, item 4 of a list of five binding gaps.
