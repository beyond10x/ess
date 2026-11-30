---
format: aep.planning-md/3
id: story:a-label-map-named-for-a-type-labels-every-field-of-that-type
kind: story
status: draft
title: A label map named for a type labels every field of that type
summary: A label map applies only where a field names it, so the words for an enum are repeated per field and a forgotten one shows the raw value unchecked (downstream ess-ui/1 requirement report 2026-11-28)
tags:
- ess-ui
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
revision: 1
---
## Need

A downstream that described an existing operator UI in `ess-ui/1` (received 2026-11-28, on 0.99.2; 259 columns and fields) lists under `unmapped` a label map that applies to every field of its type: the source UI writes the words for each state of an enum once, and every table, record and badge that shows a value of that enum uses them.

Facts, on `main` at `3dc2eabde1` and in 0.99.9:

- `label_maps` at the document root are named maps from a value to a text (`crates/ui/ess-ui/src/model.rs:366-372`). A field or a badge uses one only by naming it in its own `labels` (`Field.labels`, `model.rs:2729`; badge `labels`, `model.rs:2577`).
- `ess ui check` warns `label_map_unused` for a map no `labels` names, and `label_map_refs` refuses an unknown name (`website/docs/reference/ess-ui.md`, Checks).
- So a document with 30 columns over one enum writes `labels: <map>` 30 times, and a column that forgets it shows the raw value with no finding.
- With `--model`, a choice over a model enum already shows each variant's display name (`ess-ui.md`, Short forms, `each_value_of_enum_type`); a column or a badge does not.

## Outcome

A document may say once which label map labels the values of a type, and every column, record field and badge whose value has that type shows those labels, unless it writes `labels` of its own. The type of a field is known from the document's `types` or, with `--model`, from the view's field. Both renderers draw the same words, and a document without the key draws the same bytes.

## Acceptance

1. Red first, `crates/ui/ess-ui-check/tests/`: a type named for a label map that is no type of the document and, with `--model`, of the model is refused at its node path; a label map's value that is no variant of the enum it labels is refused under `model_enum_values` with `--model`.
2. With `--model`, two columns and a badge over a view field of enum type `Stage`, none of which writes `labels`, show the words of the map named for `Stage`, in the generated React project and in the terminal; a fourth column that writes its own `labels` shows its own.
3. Without `--model` and without a document type, a field's type is unknown and the field shows the raw value, as today.
4. A document without the key generates the same React project and the same terminal screen. `label_map_unused` no longer warns for a map named for a type.
5. The reference documents the key. Every new test runs in 60 s or less, the step in 120 s or less.

## Fit review

Read-only, against `origin/main` at `3dc2eabde1` and the 0.99.9 release.

1. **Need.** The words for the values of a type are declared once and hold wherever a value of that type is shown. No syntax was proposed.
2. **Class.** *Convenience* with a correctness edge: it can be written today with `labels` on every field, but a forgotten one shows a raw value and no check finds it. The edge makes it a *gap* in what the check can hold.
3. **Already expressible?** Yes, per field: `labels: <map>` on each column, record field and badge. The idiom keeps the figure in the document but leaves its completeness unchecked.
4. **Fit.** Reuses `label_maps` as they are and the type names the document already resolves (`types`, the model's enums by the rules of `options`). Siblings: `tone_maps` have the same per-field naming (`tone_by.tones`) and the same question; this story does not open it, and LT-D2 says why.
5. **Second adopter.** An order system whose status enum appears in a list, a detail record, a dashboard and a badge in the header, all in the same words.
6. **Cost.** One optional root key inside `ess-ui/1`, additive, refused by name by an older `ess`. The renderers need each field's type; with `--model` the resolved document carries it.
7. **Considered.** (a) Change nothing: `labels` on every field. (b) A root key naming a label map per type (recommended). (c) With `--model`, show the model enum's display names by default: no key, but only for model enums, and a document checked without the model draws other words.

## Decisions

Accept, redesigned: the need is taken; the convenience is accepted because the check gains a completeness it cannot have today.

- **LT-D1, spelling.** A: a root key `type_labels: {<type name>: <label_maps entry>}`; a field's own `labels` wins (recommended: `label_maps` keep their shape, one line per type). B: a label map entry names its type, `label_maps: {stage: {type: Stage, labels: {…}}}`. Cost: a second shape for `label_maps`. C: option (c) above.
- **LT-D2, tone maps.** A: not in this story; `tone_maps` keep per-field naming until a report asks (recommended: no adopter asked, and a tone by type is a second decision). B: `type_tones` beside `type_labels`. Cost: a key nobody asked for.
- Recommended: A, A. Not architecture and not a security boundary; taken on default if unanswered.

## Scope

- cited: `crates/ui/ess-ui/src/model.rs` (`Document.label_maps` 366-372, `Field.labels` 2729, badge `labels` 2577), `schemas/ui/ess-ui.schema.yaml`
- cited: `crates/ui/ess-ui-check/src/model.rs` (`model_enum_values`, enum resolution of `options`)
- inferred: the loader's resolved document (`crates/ui/ess-ui/src/`), `crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl`, `crates/ui/ess-ui-tui/src/app.rs`
- inferred: `website/docs/reference/ess-ui.md` (regenerated), `CHANGELOG.md`
- tests: `crates/ui/ess-ui-check/tests/`, `crates/ui/ess-ui-react/tests/`, `crates/ui/ess-ui-tui/tests/`

## Source

A downstream that described an existing operator UI in `ess-ui/1`, requirement report of 2026-11-28, group 3 (a label map that applies to every field of its type).
