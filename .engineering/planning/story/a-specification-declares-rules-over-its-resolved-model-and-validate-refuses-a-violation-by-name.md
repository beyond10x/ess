---
format: aep.planning-md/3
id: story:a-specification-declares-rules-over-its-resolved-model-and-validate-refuses-a-violation-by-name
kind: story
status: draft
title: A specification declares rules over its resolved model, and validate refuses a violation by name
summary: Layers and assertions over the resolved model are checked by a script beside the specification today; three repositories keep a copy (downstream report 2026-11-28)
tags:
- downstream-report
- gap
- issues-2026-11-28
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-domain-language
revision: 3
---
## Outcome

A specification declares rules over its own resolved model, and `ess specify validate` refuses a model that
breaks one, naming the rule and the declarations that break it. Six rule kinds are named, each a check a
downstream keeps today as a script beside its specification:

1. **layers**: domains are grouped into ordered layers; a reference from a domain of one layer to a domain of a
   higher layer is refused by name, and so is a reference cycle among the domains of one layer;
2. a command takes no input of a named type;
3. an actor may run exactly a named set of commands;
4. a component accepts every command of the system and owns every domain;
5. an enum has exactly the declared events;
6. an outcome of a named command has a guard reading a named input declared before it.

A model that breaks none of them validates as it does today, with the same IR bytes. A model without rules is
unchanged.

## Need

A downstream consumer replaces shell checks over its specification with one `ess` step. Its report says three
repositories keep a copied script for the layer check, and a further set of assertions over the compiled model
(the five after layers above). Today none of it is in the language. `ess specify validate` checks that every
reference resolves and not which way it points: a search of `docs/design/`, `website/docs/reference/` and
`CHANGELOG.md` on `main` finds no layer, no rule document and no assertion over the resolved model (the word
"layer" there names protocol, generated-code and persistence layers).

Reproduction in neutral words: a system of three domains, `base`, `mid` and `top`, where `base` declares a type
and `top` uses it through `mid`; a change that makes a `base` command take an input of a type declared in `top`
is refused by no rule, because no rule about direction exists; the check that would refuse it is a shell script over `ess specify compile --format json`.

Requester's proposal, labelled as theirs: layers declared in `ess-inputs.yaml`, and a query document over the
resolved IR run by `ess specify validate` or `ess verify`, failing by name, with the five assertions above.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need, apart from the syntax.** A specification's structural policy (which direction domains may depend on
   one another, which commands an actor may run, which guard must precede an outcome) is checked by a script that
   is not part of the specification, so the figure a reader trusts is not the figure `ess` checks. The proposal
   is theirs.
2. **Class.** Gap in the tooling, not in the domain language: no domain fact is inexpressible, and the checks
   run outside `ess`. Three repositories keep the same layer script, which is the second-adopter evidence of
   question 5.
3. **Already expressible?** Only outside the specification: `ess specify compile --format json` writes the
   resolved IR, and a script over it can check each rule. That is an idiom, and under skill question 3 and
   `docs/design/generic-language-features.md` § Policy, policy 1 it is no answer, because the checked figure
   sits outside what `ess` validates and what `ess verify diff` compares. `ess specify inspect <name>` reads one
   declaration, not a rule over the whole model.
4. **Fit.** A rule reads the resolved model only, so no target (Rust, Go, TypeScript, web, the interpreter,
   synthesis, generated docs, the entity runtime) reads it: each ignores a rules document and its IR bytes do not
   move. `ess verify diff` does not classify a changed rules document as a change of the model (RR-D3 B would
   add that). The siblings of "a rule over the model" are the existing validation refusals; a rule kind that
   duplicates one (an undeclared reference) is not offered.
5. **Second adopter.** A second system with two layers (a core and its adapters) wants the same direction rule;
   a system that must never accept a secret-typed input on a public command wants rule 2; a system that grants
   an audit actor only read commands wants rule 3. All three are written with no downstream name.
6. **Cost.** One new authored document format (`ess-rules/1`) and, under RR-D1 A, `ess-inputs/3` to list it; one
   diagnostic code per RR-D4; a design page; a reference page; the rules checked in `validate`'s summary and
   `--format json`. No change to IR bytes, to a generated artifact or to a suite.
7. **Considered.** (a) Change nothing: the script stays outside the specification. (b) A closed catalog of named
   rule kinds (recommended). (c) A general expression language over the IR: it covers every assertion and
   costs a second expression language to document, version, diff and keep deterministic.

## Decisions

Accept, redesigned: the need is real; the proposed keys in `ess-inputs.yaml` and an open-ended query document are
the two options of RR-D1 and RR-D2.

- **RR-D1, where the rules live.**
  - A (recommended): a document `ess-rules/1` listed under a new `rules:` list of `ess-inputs/3`; layers are its
    first rule kind. Costs two new formats; keeps the manifest a list of selections, which it is today.
  - B: keys of `ess-inputs.yaml` itself (`layers:` and the rest), as proposed. Costs one format, and puts
    model policy into the file that selects files.
  - C: change nothing. Fails closed (nothing is checked).
- **RR-D2, the vocabulary.**
  - A (recommended): a closed catalog of named rule kinds, the six above, each with its own refusal text; an
    unknown kind is refused by name, so a rule is never silently skipped. Costs a release for each new kind.
  - B: a general assertion language over the resolved IR. Costs a second expression language and its
    determinism, diff and documentation obligations.
  - C: the catalog now; a general language only when a rule outside the catalog is reported twice.
  A and B refuse an unknown rule; B can express rules nobody has reviewed.
- **RR-D3, where a rule is checked.**
  - A (recommended): `ess specify validate` only, because a rule reads the specification, not a target.
  - B: `validate`, and `ess verify diff` reports an added, removed or changed rule as its own change class.
    Costs a diff classification and a version of the diff format.
- **RR-D4, the refusal.**
  - A (recommended): a new validation code `rule_violated` and one `ESS-RULE-nnn` per rule kind, each naming the
    rule, its document and the declarations. Costs the pins of a new `ValidationCode` (`AGENTS.md`, "A new
    `ValidationCode` or diagnostic moves pins").
  - B: reuse `conflicting_declaration`. Costs a message that calls a policy breach a declaration conflict.
- Recommended: A, A, A, A. Not architecture; taken on default if unanswered.

**Requester input, 2026-11-28 21:20 CET.** The requesting downstream answered: RR-D1 = A, the recommended option (a rules document listed in `ess-inputs/3`); RR-D2: the closed catalogue covers its five assertions, so option B (a general assertion language) is not needed. Recorded as requester input, not as a decision of the owner; the story stays a draft until the operator accepts it.

## Acceptance

Each case runs in 60 s or less.

1. Red first, `crates/specify/ess-domain/tests/rules.rs` (new): a three-domain model with a `layers` rule and a
   reference from `base` to `top` is refused naming the rule, both domains and both layers; the same model with
   the reference reversed validates.
2. A reference cycle between two domains of one layer is refused, naming the domains in order; a cycle across
   layers is the upward reference of case 1.
3. Each of rules 2 to 6 has a model that breaks it and is refused naming the rule and the declaration, and a
   model that keeps it and validates.
4. A rules document naming an unknown rule kind, a layer with an undeclared domain, or a rule naming an
   undeclared command, actor, component or enum is refused by name.
5. A model with a rules document that it satisfies has the same IR bytes (`ess specify compile`) and the same
   generated bytes as without; `validate`'s summary counts the rules checked, and `--format json` lists each
   with its verdict.
6. A rules document below the format that adds it is refused naming the format; an old reader refuses
   `ess-inputs/3` by format (`AGENTS.md`, "Determinism and formats").

## Scope

- inferred: `crates/specify/ess-domain/src/` (the rule checks over the resolved model)
- inferred: `crates/specify/ess-domain/tests/rules.rs`
- cited: `crates/edge/ess-cli/src/input_discovery.rs` (the `ess-inputs` manifest)
- cited: `crates/edge/ess-cli/src/main.rs` (`validate`)
- inferred: `schemas/generated/ess.schema.json`, `website/docs/reference/formats.md`,
  `website/docs/reference/diagnostics.md`, `website/docs/guides/specify/layout-and-validation.md`
- inferred: `docs/design/rules-over-the-resolved-model.md` (new; a construct is a design page before it is code)
- inferred: `CHANGELOG.md`

## Owed lines

Owed to the requesting downstream (G1 and G2 of its report of 2026-11-28): the release line when the story ships. Not sent: that session was stopped on 2026-11-28 22:21 CET and a message restarts a stopped session. No release carries the story.
