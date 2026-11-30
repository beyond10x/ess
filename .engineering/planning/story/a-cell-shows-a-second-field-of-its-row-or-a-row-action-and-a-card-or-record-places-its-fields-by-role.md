---
format: aep.planning-md/3
id: story:a-cell-shows-a-second-field-of-its-row-or-a-row-action-and-a-card-or-record-places-its-fields-by-role
kind: story
status: draft
title: A cell shows a second field of its row or a row action, and a card or a record places its fields by role
summary: A column, a card and a record show one value per field; a second value, an action in a cell and a title or subtitle role cannot be written (downstream ess-ui/1 requirement report 2026-11-28)
tags:
- ess-ui
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:a-column-or-record-field-opens-a-page-of-the-document-and-a-test-acts-on-that-cell
revision: 4
---
## Need

A downstream that described an existing operator UI in `ess-ui/1` (received 2026-11-28, on 0.99.2; 41 sections, 259 columns and fields) lists under `unmapped` three statements of one kind: a cell, a card or a record shows more of its row than one field, placed where the source UI puts it.

- a second field shown in the same cell: a name with the e-mail address under it, an amount with its currency;
- a row action shown as an icon inside a cell: a copy icon beside an identifier, an open icon beside a name;
- a key-value record placed by role: in a card or a record panel, one field is the title, one the subtitle, others small facts below.

Facts, on `main` at `3dc2eabde1` and in 0.99.9:

- A column is a `Field` with one `field` (`crates/ui/ess-ui/src/model.rs:2701-2745`, `deny_unknown_fields`); nothing places a second value or an action in its cell.
- A collection's `item` adds named nodes per row (`model.rs:1493`); both renderers draw them after the row's cells (CHANGELOG 0.99.8), not inside one.
- An action takes `as: icon` and `icon:` since 0.99.8, drawn in the row's actions, not in a column (`website/docs/reference/ess-ui.md`, Action).
- `style: cards` (`model.rs:1477`) and `record` with `fields` and `groups` (`model.rs:1634-1660`) list fields in order with their labels; no field says it is the title or the subtitle.

## Outcome

A column or record field may draw more than its own value: a second field of the row under or beside the value, and one or more of the section's row actions in the cell. A card or a record may name which of its fields is the title and which the subtitle. Both renderers draw the same structure, `ess ui check --model` holds every named field and action to the view and the section, and a document without the new keys draws the same bytes.

## Acceptance

1. Red first, `crates/ui/ess-ui-check/tests/`: with `--model`, a second field that is no field of the view and a cell action that names no row action of the section are refused at the column's node path.
2. A column over `name` that adds `email` draws both in one cell, in the generated React project (`crates/ui/ess-ui-react/tests/`) and in the terminal (`crates/ui/ess-ui-tui/tests/`); `ess ui test` reads both texts at the cell's path.
3. A column that holds the row action `copy` (`as: icon`) draws its icon in the cell; an `act` step at the action's path inside the cell runs it in both renderers.
4. A card collection whose fields name a title and a subtitle draws them first and in that order in both renderers; the other fields follow as today.
5. A document without the keys generates a React project identical to the one before, and the terminal draws the same screen.
6. The reference documents the keys (schema and `website/docs/reference/ess-ui.md`, regenerated). Every new test runs in 60 s or less, the step in 120 s or less.

## Fit review

Read-only, against `origin/main` at `3dc2eabde1` and the 0.99.9 release.

1. **Need.** A cell, a card or a record places several values and actions of its row in the places the reader expects. The requester proposed no syntax; the source UI's statements are the evidence.
2. **Class.** *Gap*: the placement cannot be written. A host slot draws it, but no check reaches a slot's insides.
3. **Already expressible?** In part. `item` adds nodes per row, drawn after the cells, so a second line under the name is not in the name's cell; a row action as an icon is drawn with the row's actions. Neither keeps the figure the reader sees in the specification, so the idiom is no answer by `docs/design/generic-language-features.md` § Policy, policy 1.
4. **Fit.** Vocabulary: the second value is a `Field` (it takes `as`, `labels`, `tone_by`), and the cell's actions name the section's `row_actions` by name, so no second action shape. Siblings: a column, a record field and a card field are all `Field`, so the keys sit on `Field` once. Targets: React and the terminal draw it; `ess ui check`, the generated reference and `ess ui test` read it; the graph editor and charts take no `Field` cells.
5. **Second adopter.** An order list whose customer column shows the name and the city under it, with an open icon beside the order number.
6. **Cost.** Optional keys on `Field` and one role key on a card's or record's fields, inside `ess-ui/1`, additive; an older `ess` refuses them by name. New findings for an unknown field and an unknown action. No ESS source format.
7. **Considered.** (a) Change nothing: each such cell stays a host slot or loses its second value. (b) Keys on `Field` that name further fields and row actions (recommended below). (c) A cell template: a list of nodes per column. More general, but every cell becomes a widget body and the column loses its sort and its label.

## Decisions

Accept, redesigned: the requester's statements are taken, the spelling is ESS's.

- **CE-D1, the second value.** A: `Field.also: [<Field>]`, further fields of the row drawn under the value in the same cell (recommended: reuses `Field`, so `as`, `labels` and `tone_by` work on the second value). B: `Field.secondary: <name>`, one more field name. Cost: no format for the second value.
- **CE-D2, an action in a cell.** A: `Field.actions: [<row action name>]`, naming row actions of the section, drawn in the cell and not again in the row's actions (recommended: one action, one place, and `ess ui test` reaches it at one path). B: a full `Action` inside the field. Cost: a second way to declare a row action.
- **CE-D3, a field's role in a card or a record.** A: `Field.role: title | subtitle`, at most one of each per card or record, refused twice by `ess ui check` (recommended: two roles, the ones the reports name). B: an open list of roles. Cost: words a renderer has to place without a rule.
- Recommended: A, A, A. Not architecture and not a security boundary; taken on default if unanswered.

## Scope

- cited: `crates/ui/ess-ui/src/model.rs` (`Field` 2701, `Collection` 1469, `Record` 1634), `schemas/ui/ess-ui.schema.yaml`
- cited: `crates/ui/ess-ui-check/src/model.rs` (field and action resolution), `crates/ui/ess-ui-check/src/rules.rs`
- inferred: `crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl`, `crates/ui/ess-ui-react/templates/runtime/core.tsx.tmpl`, `crates/ui/ess-ui-tui/src/app.rs`
- inferred: `website/docs/reference/ess-ui.md` (regenerated), `CHANGELOG.md`
- tests: `crates/ui/ess-ui-check/tests/`, `crates/ui/ess-ui-react/tests/`, `crates/ui/ess-ui-tui/tests/`

## Source

A downstream that described an existing operator UI in `ess-ui/1`, requirement report of 2026-11-28: group 1 (a second field in a cell, a record placed by role) and group 2 (a row action as an icon in a cell).

## Requested again: a meta role and a second line (2026-11-30)

A downstream porting an operator console to `ess-ui/1`, which it renders with its own hand-built renderer (request of 2026-11-30, 19 items), asks for item 4, fields placed by role (title, subtitle, meta), and item 14, a second line under a cell. The requester's acceptance: `ess ui check` accepts a document that uses it, and the reference page shows it.

Facts, 0.99.22, a neutral `style: cards` collection:

- `columns: [{field: title, role: title}, {field: owner, role: subtitle}, {field: state, role: meta}]`: `error document_loads pages/items/sections/list/columns/title: unknown field `role`, expected one of `field`, `name`, `label`, `as`, `unit`, `scale`, `choice`, `sortable`, `visible`, `binds`, `label_from`, `labels`, `tone`, `tone_by`, `suggests`, `note`, `help``.
- `columns: [{field: owner, also: [email]}, state]`: `unknown field `also``, the same expected list.

Item 14 is CE-D1 A as it stands. Item 4 names a third role, so CE-D3 is read again:

- **CE-D3, a field's role in a card or a record (revised 2026-11-30).** A: `Field.role: title | subtitle | meta`; at most one `title` and one `subtitle` per card or record, refused twice by `ess ui check`; any number of `meta` fields, drawn as small facts after the title and the subtitle in declaration order; fields without a role follow as today (recommended: the three roles the requester names, each with a placing rule). B: `title | subtitle` only. Cost: the small facts are drawn as ordinary labelled fields.
- Recommended: A, A, A. Not architecture and not a security boundary; taken on default if unanswered.

Acceptance added by this request: `ess ui check` accepts the two columns above under CE-D1 A and CE-D3 A; a card whose fields take the three roles draws title, subtitle, then the `meta` fields, in both renderers; the reference shows `role` and `also`.

## Schedule

After 0.99.25 (operator, 2026-11-30); rank from the adopter's order 13, 6, 1, 16, 19: rank 8 (item 4; item 14 is rank 16).

## Owed lines

2026-11-30: the id is owed to the requester (items 4 and 14). Not sent from the store.
