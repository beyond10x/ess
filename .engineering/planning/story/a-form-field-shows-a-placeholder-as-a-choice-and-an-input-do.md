---
format: aep.planning-md/3
id: story:a-form-field-shows-a-placeholder-as-a-choice-and-an-input-do
kind: story
status: draft
title: A form field shows a placeholder, as a choice and an input do
summary: A form field has no placeholder while its siblings have one; the size limit stays the command's (downstream ess-ui/1 requirement report 2026-11-28)
tags:
- ess-ui
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:choices-filter-bars-and-forms-render-what-they-declare
revision: 1
---
## Need

A downstream that described an existing operator UI in `ess-ui/1` (received 2026-11-28, on 0.99.2) lists under `unmapped` two statements about a form field: a placeholder (the hint shown in an empty input) and a size limit (the most characters the input takes).

Facts, on `main` at `3dc2eabde1` and in 0.99.9:

- `placeholder` exists on a `choice` (`crates/ui/ess-ui/src/model.rs:1771`), a filter bar's `search` (`model.rs:1929`) and the `input` primitive (`model.rs:2661`). A form's inputs are `Field`s (`model.rs:2701-2745`, `deny_unknown_fields`), which have none.
- The size limit is the command's: "Field types, required-ness, validation and error messages come from the command; the form chooses order, grouping and widgets" (`schemas/ui/ess-ui.schema.yaml:655-657`, form). A text length invariant on the input's type is the model's statement of it, and it is projected as min and max length (`story:a-text-length-invariant-is-projected-as-min-and-max-length`, implemented).

## Outcome

A form field may declare `placeholder: <text>`, drawn in the empty input by both renderers, as a choice and an input already draw theirs. The size limit stays out of the document by design: it is read from the command's input type and stays unmapped in `ess-ui/1`.

## Acceptance

1. Red first, `crates/ui/ess-ui-check/tests/`: `placeholder` on a form field is accepted; on a column or a record field, which take no input, it is refused at the field's node path.
2. A form field `{field: title, placeholder: Short summary}` shows `Short summary` in its empty input in the generated React project (the input's `placeholder` attribute) and in the terminal (drawn as the `input` primitive draws its placeholder), and not once the input holds a value.
3. A form without the key generates the same React project and the same terminal screen.
4. The reference documents the key on `Field` and repeats, beside it, that limits come from the command. Every new test runs in 60 s or less, the step in 120 s or less.

## Fit review

Read-only, against `origin/main` at `3dc2eabde1` and the 0.99.9 release.

1. **Need.** An empty form input shows a hint text. A size limit on the input. No syntax was proposed.
2. **Class.** The placeholder: *gap* on a sibling (a choice and an input have it, a form field has not). The size limit: neither; it is a fact of the command's input and belongs to the model.
3. **Already expressible?** The placeholder: no. The size limit: yes, as a length invariant on the input's type in the model, which the form reads; a second limit in the UI document could contradict it.
4. **Fit.** `placeholder: <string>` is the key and shape `choice`, `search` and `input` use. A size limit in the UI would break the form's rule that validation comes from the command (the schema text above), so it is refused as a key.
5. **Second adopter.** A sign-up form whose e-mail input shows `name@example.com` while empty.
6. **Cost.** One optional key on `Field` inside `ess-ui/1`, additive, refused by name by an older `ess`.
7. **Considered.** (a) Change nothing. (b) `placeholder` on a form `Field` (recommended). (c) The placeholder from the command input's `example` in the model, with `--model`: no key, but an example is a test value, not a hint, and a document checked without the model draws none.

## Decisions

Accept the placeholder as asked; the size limit stays unmapped by design.

- **PH-D1, where `placeholder` is allowed.** A: on a `Field` that is a form input (a form's `fields`, `groups`, `tabs`, a filter bar's `inputs`), refused on a column and a record field (recommended: only an input is ever empty and editable). B: on every `Field`, ignored where nothing is edited. Cost: a key that silently does nothing.
- **PH-D2, the size limit.** A: no key; the document's reference says where the limit comes from (recommended: the form's rule). B: a `max_length` on a form field, checked against the model's invariant. Cost: a second statement of a model fact.
- Recommended: A, A. Not architecture and not a security boundary; taken on default if unanswered.

## Scope

- cited: `crates/ui/ess-ui/src/model.rs` (`Field` 2701, `Choice.placeholder` 1771, `FilterSearch.placeholder` 1929, `Input.placeholder` 2661), `schemas/ui/ess-ui.schema.yaml` (form 650-660, Field)
- inferred: `crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl`, `crates/ui/ess-ui-tui/src/app.rs`, `crates/ui/ess-ui-check/src/rules.rs`
- inferred: `website/docs/reference/ess-ui.md` (regenerated), `CHANGELOG.md`
- tests: `crates/ui/ess-ui-check/tests/`, `crates/ui/ess-ui-react/tests/`, `crates/ui/ess-ui-tui/tests/`

## Source

A downstream that described an existing operator UI in `ess-ui/1`, requirement report of 2026-11-28, group 3 (a size limit and a placeholder on a form field).
