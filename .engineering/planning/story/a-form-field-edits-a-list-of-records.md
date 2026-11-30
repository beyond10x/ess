---
format: aep.planning-md/3
id: story:a-form-field-edits-a-list-of-records
kind: story
status: active
title: A form field edits a list of records, and a column or record draws one
summary: 'as: list with fields: edits and shows a List of structs; bounds from the model''s .count invariant (UI adopter composition report, P1)'
tags:
- backlog
- external-request
- queue-0.93.0
relations:
- serves: vision:O2
- informed_by: epic:ess-ui-renderer-neutral-ui
scope:
- confidence: inferred
  path: crates/ui/ess-ui-check/src/model.rs
- confidence: inferred
  path: crates/ui/ess-ui-check/src/rules.rs
- confidence: inferred
  path: crates/ui/ess-ui-react/src/emit.rs
- confidence: inferred
  path: crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl
- confidence: inferred
  path: crates/ui/ess-ui-tui/src/view.rs
- confidence: inferred
  path: crates/ui/ess-ui/src/model.rs
- confidence: inferred
  path: docs/design
- confidence: inferred
  path: schemas/ui/ess-ui.schema.yaml
- confidence: inferred
  path: website/docs/reference/ess-ui.md
revision: 8
transitions:
- {from: "draft", to: "proposed", at: "2026-11-08T15:49:57Z", actor: "human:timo", revision: 3}
- {from: "proposed", to: "active", at: "2026-11-08T15:49:58Z", actor: "human:timo", revision: 4}
---
## Need

A command input often holds a list of records: opening hours as a list of `{open, close}` ranges, a
rule list of `{expression, operator, value}` rows, a list of prompt entries, a list of metrics. An
`ess-ui/1` form cannot edit one. `as: list` edits a list of scalars only: the React runtime draws
one text input per entry and writes the entry back as a string
(`crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl:241-268`), so an element that is a
record is shown as JSON text and saved as a string. The same list cannot be drawn as nested records
in a column or a record either. Every such list stays a hand-written host component.

Evidence: a UI adopter's collected report (2026-11-08) classified 531 gap lines of one manager front
end; a list field of records closes 29 of them (25 host-component lines, 4 checklist lines), second
after a composed read. 16 of the 38 lines of its largest host component (a step editor) are lists of
records, some nested (a weekday with its list of ranges).

Minimal reproduction (brand-free): a command `hours.SetWeek` whose input `ranges` is
`List<hours.Range>`, `hours.Range` a struct `{open: String, close: String}`. Writing the field
`{field: ranges, as: list, item: [open, close]}` in a form is refused by `ess ui check` (ess 0.90.0):
`error document_loads …/fields/ranges/item/open: the Composite shorthand accepts ref:
composite_kind, not open`. Without `item`, the form saves each range as a string.

## Fit review

Tree `b33454b88`, binary ess 0.90.0.

1. **Need.** A form edits, and a column or record shows, a `List` whose element is a struct: add,
   remove and move an entry, edit each entry's fields with the widgets those fields already have.
   Requester's proposed syntax, labelled as theirs: `{name: ranges, as: records, min: 0, max: 8,
   reorder: true, item: {fields: [...]}, add: {label: …}}`.
2. **Class.** *Gap*: the domain fact (a list of structured entries) is declared in the model and
   cannot be edited or shown by the UI document at all; the only route is a host slot, which no
   check reaches.
3. **Already expressible?** No. `as: list` is scalars only (fields.tsx.tmpl:241-268); `Field` has
   no key for an element's fields (`crates/ui/ess-ui/src/model.rs:2372-2408`); the check resolves
   enum variants and scalars only and returns `None` for a struct
   (`crates/ui/ess-ui-check/src/model.rs:2037-2068`); a nested `collection` reads a view, not a
   draft value (`model.rs:1227-1265`). Run above: refused.
4. **Fit.** Grid: this opens the whole "nested value in a field" column for `List<struct>` in every
   field position (form input, collection column, record field, tab field, form group field), not
   one cell. Vocabulary: the list stays `as: list` (no `records` widget beside it); the element's
   fields are written `fields:`, as a form, record, tab and form group already spell their fields
   (`model.rs:1392-1449`, `2600-2656`), each a `Field` checked against the element struct with
   `--model` as a form field is checked against the command input. Bounds come from the model's
   `.count` invariant on the input, not from an authored `min`/`max`, so the UI never states a
   second bound conformance does not check. Order: an ESS `List` is ordered, so moving an entry is
   offered; no `reorder` key (a collection's `reorder` names a command that saves the order,
   `model.rs:1382-1388`, a different thing). Nested: an element field may itself be `as: list` with
   `fields:`. Targets: React and the terminal renderer draw it; `ess ui check` checks it; the
   generated docs come from the schema; a target that cannot draw it refuses it by node path.
5. **Second adopter.** A shop's product form editing a list of `{name, price}` variants, each with
   a list of `{label, value}` attributes.
6. **Cost.** One optional key (`fields:`) on `Field`, admitted only beside `as: list`; additive in
   `ess-ui/1` as host slots were in 0.90.0; no ESS source format; no migration; new findings for a
   `fields:` on a non-list or naming no member of the element struct.
7. **Considered.** (a) change nothing: every list of records stays a host component. (b) the
   requester's `as: records` with authored `min`/`max`/`reorder`/`add`: a second widget name for a
   list, and bounds the model does not check. (c) chosen: `as: list` with `fields:`, bounds from the
   model's invariant.

## Decisions

**Accept, redesigned.** The need is adopted; the shape is changed: `as: list` + `fields:` instead
of `as: records` + `item:`; `min`/`max` read from the model's `.count` invariant instead of being
authored; no `reorder` key; the add button's text is the field's `label`. Design page under
`docs/design/` first.

## Acceptance

- `ess ui check` accepts a form field `{field: ranges, as: list, fields: [open, close]}`, and with
  `--model` refuses, by node path, an entry of `fields` that names no member of the element struct
  and a `fields:` on a field that is not `as: list` or whose element is not a struct.
- The generated React form shows one row per entry with an input per element field, add, remove
  and move up/down, and submits the command input as a JSON array of objects (a React test).
- A list whose element struct holds another `as: list` with `fields:` (weekday by ranges) edits and
  submits both levels.
- With `--model`, a `.count` invariant on the input disables remove at its minimum and add at its
  maximum in React; without an invariant, no bound is applied.
- A collection column or record field `as: list` with `fields:` draws each entry as a nested
  record, in React and in the terminal renderer.
- The terminal renderer edits the same list (add, remove, move, edit an entry's fields) in an
  `ess ui test` case.
- A document without `fields:` on any field keeps its generated React project byte-identical.
- The `ess-ui/1` reference (schema and `website/docs/reference/ess-ui.md`) documents the key.

## Scope

- `docs/design/` — new design page (inferred)
- `crates/ui/ess-ui/src/model.rs` — `Field.fields` (inferred)
- `schemas/ui/ess-ui.schema.yaml` — `Field.fields` (inferred)
- `crates/ui/ess-ui-check/src/model.rs`, `crates/ui/ess-ui-check/src/rules.rs` — element-struct
  checks (inferred)
- `crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl`, `crates/ui/ess-ui-react/src/emit.rs`
  (inferred)
- `crates/ui/ess-ui-tui/src/view.rs` (inferred)
- `website/docs/reference/ess-ui.md` (inferred)

## Reported cases (2026-11-13)

From a consumer's UI document, second collected report, reproduced on ess 0.94.0 with a document of
our own. Recorded here because the case is this story's class; the acceptance above or below is
not changed by this section, and the proposed line is taken up when the story is scoped.

Item 4, a list field of a row shown as rows. A row of a collection holds a list (the lines of an
order) and the consumer wants it drawn as rows under the row, with columns. A nested `collection`
reads a view only:

```
error document_loads pages/requests.inbox/sections/list/item/lines: `collection`: unknown field `rows`, expected one of `reads`, `columns`, `sort`, `style`, `selection`, `row_actions`, `bulk_actions`, `actions`, `expand`, `item`, `reorder`, `group_by`, `group_order`, `show_empty_groups`
error view_in_model pages/requests.inbox/sections/list/item/lines/reads: `row.lines` names no view of model `desk`
```

(`item: [{name: lines, component: collection, rows: row.lines, columns: [title]}]`, and the same
with `reads: row.lines`; `expand` answers as `item` does.) This story's `as: list` with `fields:` in
a column or a record field is the same need. What the report adds: the consumer expected the
element's fields as columns of a table under the row, in a row's `item` or `expand`.

Proposed acceptance line: a column or record field `as: list` with `fields:` standing in a row's
`expand` draws the list as a table, one element per line and one field per column, in both
renderers.

## Downstream report 2026-11-26

A downstream application reported on 0.99.2 (received 2026-11-26) that a list of records is drawn by the two renderers in two different ways, and that a path through a list means two things.

Facts, read on `main` at `c0b5f560cb`:

- `ess ui check --model` accepts a dotted field path through a list, `{field: lines.title}` over a view row whose `lines` is a list of records, with 0 errors (reported; not rerun here).
- React reads the member of every entry: `getPath` maps a segment over an array, so `lines.title` is the list of the titles (`crates/ui/ess-ui-react/templates/runtime/json.ts.tmpl:31-43`). The cell then goes through `formatValue`, which joins a list with `, ` and writes an object as JSON (`crates/ui/ess-ui-react/templates/runtime/core.tsx.tmpl:822-831`).
- The terminal prints nothing: `walk` asks a sequence for a member by name, finds none and returns an absent value (`crates/ui/ess-ui-tui/src/expr.rs:215-224`, `field_path` 229-237).
- The reference defines `field` as a name (`website/docs/reference/ess-ui.md:1511`) and says nothing of a path that crosses a list.

So one document gives a column of titles in the browser and an empty column in the terminal, and the checker accepts both.

The need, stated apart from any spelling: one rendering of a list of records shared by both renderers (a row per record, a member per column, a tone per member), or a path through a list that both renderers resolve alike. A second adopter: an order list whose rows hold their lines, or an inventory whose shelves hold their bins, each shown as a small table under the row.

This story is the one that covers the rendering half of the need: a column or record field `as: list` with `fields:` draws each entry as a nested record in both renderers, and the reported case above asks for the entries as a table (one element per line, one field per column) in a row's `expand`. What it does not cover is the path: a dotted path through a list is not `as: list` with `fields:`, so the divergence above stays whatever this story builds. The question is open as decision LR-D1; the other two stories of the report (`story:a-structured-value-reads-as-one-line-of-its-members-in-every-renderer`, `story:a-list-field-names-the-text-that-joins-its-items-in-every-renderer`) hold the facts and say they do not cover it.

- **LR-D1, a dotted path through a list.** A: `ess ui check` refuses a field path that crosses a list-typed field, naming the `as: list` with `fields:` form of this story as the way to show the members (recommended: fails closed, keeps `field` a name as the reference defines it, and leaves one rendering of a list of records, not two). Cost: a document that works in React today is refused; the terminal never drew it. B: both renderers resolve the path alike as the list of the members' values (React's reading; the terminal adopts it) and the cell draws that list by the rule for a list. Cost: a second way to show members, a path that reads many values where the reference says a name, and the terminal's `walk` and every consumer of `field_path` change. C: change nothing. Cost: one document, two drawings, and a checker that accepts both.
- Recommended A. Open with the owner; no format change in any option (the key set of `ess-ui/1` does not move).

Acceptance line added by this report: a document whose field path crosses a list gives the same result in both renderers, or is refused by `ess ui check` at the field's node path, under the pick of LR-D1; the acceptance of the story above holds either way.

Fact for LR-D1, from the downstream application whose documents raised it (2026-11-27): 3 dotted field paths that cross a list are in use in its documents. Option A refuses those 3 documents' paths at `ess ui check`, and option B reads each as a list of its members' values in both renderers; the count is the cost A puts on that one adopter and is not a reason for either option.

## Downstream report 2026-11-28 (ess-ui/1 requirement report)

A downstream that described an existing operator UI in `ess-ui/1` on 0.99.2 (9 screens and a chat, 37 views read, 41 sections; received 2026-11-28) lists two statements of its source UI under `unmapped` that belong to this story:

- a section that shows a list field of a row, the records one row holds, as rows under it: the rendering half this story owns (`as: list` with `fields:`);
- a nested field path in a column: a dotted name over a field that holds a record, read as one top-level field name (reported on 0.99.2; not rerun here).

Facts, read on `main` at `3dc2eabde1` and in the 0.99.9 release, whose generated reference is byte-identical to `main`'s: a column's `field` is a `name` (`website/docs/reference/ess-ui.md`, Field), and the page states no meaning for a path, through a list or through a record. LR-D1 asks the question for a path through a list only.

- **LR-D2, a dotted path through a record member.** A: both renderers read `a.b` as member `b` of the record field `a`, and `ess ui check --model` refuses a segment the record type does not declare, at the field's node path (recommended: a record member is one value, so the path names one cell, and it is the half LR-D1 leaves open). B: the path is refused as a path through a list is under LR-D1 A. Cost: a member shows only through a view field of its own. C: change nothing. Cost: the dotted name stays a top-level name in one renderer and a path in the other.

Acceptance added by this report: a column `{field: a.b}` over a row whose `a` is a record shows member `b` in both renderers, or `ess ui check` refuses it at the field's node path, under the pick of LR-D2.
