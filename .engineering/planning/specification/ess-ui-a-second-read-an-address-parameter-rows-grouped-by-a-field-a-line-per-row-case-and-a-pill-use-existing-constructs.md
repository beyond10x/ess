---
format: aep.planning-md/3
id: specification:ess-ui-a-second-read-an-address-parameter-rows-grouped-by-a-field-a-line-per-row-case-and-a-pill-use-existing-constructs
kind: specification
status: draft
title: A second read beside a section, a read parameter from the address, rows grouped by a field, a line per row case and a pill use existing ess-ui/1 constructs; widths, cutting and wrapping are a renderer's
summary: Answers items 7 (in part), 8, 9, 10 (in part), 18 (on one page) and 19 of a downstream ess-ui/1 request of 2026-11-30 with the existing idioms, and says why column width, cutting and wrapping stay with the renderer
tags:
- ess-ui
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
revision: 1
---
## Idiom

Answers the items of a downstream's `ess-ui/1` request of 2026-11-30 (19 items, an operator console ported to `ess-ui/1` and rendered by the downstream's own hand-built renderer) that `ess-ui/1` already states, and the ones that belong to a renderer. The other items are stories; `## Covered elsewhere` names them.

**A second view in one section (item 8)** is two sections in one shared frame: `layout: {columns: [{name: main, frame: shared, title: Work, sections: [list, other]}]}`, each section with its own `reads` (`docs/design/ui-collapsed-groups-and-shared-frames.md`). Each keeps its own loading, failure and emptiness, which is why a section has one read (reference, Section: "the section, not the page, is the unit of loading"); `reads` written twice in one section is refused. A nested composite with a read of its own in the section's `children` is the second form: `children: [{name: other, component: collection, reads: {view: desk.Other}, columns: [title]}]`.

**A section parameter taken from the address (item 9)** is a page parameter, always in the path: `params: {queue: string}` on the page and `reads: {view: desk.Items, params: {queue: params.queue}}` on the section. A value in the query string is page state stored in the URL: `state: {queue: {type: string, class: page_state, store: url, pinned: true}}` and `params: {queue: state.queue}`.

**Rows folded by a field (item 10, first half)** is `group_by: <field>` on the collection, with `group_order` and `show_empty_groups`. Grouping by day and closed groups are a story (below).

**A line on a row chosen by the row's case (item 7, read as a line in the row)** is an `item` node with a `visible` over the row: `item: [{name: blocked, primitive: text, text: Waiting for a reply, style: caption, visible: row.state == blocked}]`, one node per case. A text shown after a command ran, per case, is the notice story (below).

**An operator task list on a page (item 18, on one page)** is a collection over the task view with a toggle action: `{component: collection, style: list, reads: {view: desk.Tasks}, columns: [text], row_actions: [{name: done, does: desk.CompleteTask, bind: {id: row.id}, as: toggle, checked: row.done, label: Done}]}`. Beside every page it is the region story (below); there is no to-do kind.

**A pill (item 19, in part)** is `as: badge` on a column or record field, toned by `tone_by` (a tone map) or `tone`.

## Renderer's, not the document's (item 19, the rest)

Column width, cutting a long value and keeping it on one line are not stated in an `ess-ui/1` document. The line, from `docs/design/ui-style-tokens.md` § The gap: "An `ess-ui/1` document says what a node means and never how it looks." What text a value reads as is the document's and is pinned by `ess-ui-test/1` (`as`, `unit`, `scale`); how wide a column is, where a long value is cut and whether it wraps follow from the width of the screen, the renderer and the theme (`tokens`, `themes`). The store already kept "column width declarations in the `ess-ui/1` grammar" out of scope (`story:a-short-text-column-is-not-truncated-while-the-table-has-room`), and the stock React runtime wraps text cells at spaces while the terminal sizes columns to its box. A renderer the downstream builds itself chooses widths, cutting and wrapping from the field's `as`, its type and the room it has; `layout.columns[].width` (`narrow`, `normal`, `wide`) stays a hint for page columns only.

## Covered elsewhere

- item 1: `story:a-navigation-entry-shows-an-icon-and-a-count-of-a-views-rows-and-the-shell-shows-counts-on-every-page` (with items 2 and 17);
- items 3 and 18: `story:a-shell-region-holds-sections-of-its-own-drawn-beside-every-page-it-frames`;
- items 4 and 14: `story:a-cell-shows-a-second-field-of-its-row-or-a-row-action-and-a-card-or-record-places-its-fields-by-role`;
- item 5: `story:a-choice-takes-its-options-from-a-list-field-of-its-row-so-an-action-offers-one-control-per-option-the-row-allows`;
- item 6: `story:an-action-holds-its-command-for-a-declared-window-the-reader-may-undo-before-anything-is-sent`;
- item 7: `story:an-action-a-confirm-and-a-form-name-the-notice-text-of-each-outcome-of-their-command-with-the-row-s-fields-at-hand`;
- items 10 (by day) and 11: `story:a-collections-groups-may-start-collapsed-and-rows-may-be-grouped-by-the-day-of-an-instant`;
- item 12: `story:an-overlay-or-a-section-shows-by-the-rows-of-a-read`;
- item 13: `story:an-action-is-drawn-off-while-a-condition-over-its-row-or-state-is-false`;
- item 15: `story:a-column-or-record-field-opens-a-page-of-the-document-and-a-test-acts-on-that-cell`;
- item 16: `story:a-duration-field-shows-the-time-between-two-instants-of-its-row-the-clock-standing-in-for-an-absent-end`.

## Evidence

ess 0.99.22 (release archive, `SHA256SUMS` checked), 2026-11-30, a neutral document (app `desk`, a list page `items` and a detail page `item`), `ess ui check --path <file>`, each exit 0 with `0 error(s)` and only `fixture_per_view` warnings:

- item 8, shared frame (sections `filters`, `list`, `other` in one `frame: shared` column): `0 error(s), 3 warning(s)`; nested collection in `children`: `0 error(s), 3 warning(s)`; `reads` twice in one section: `error document_loads pages/items/sections/list: the key `reads` is written twice`;
- item 9, page parameter `params.queue` in the read: `0 error(s), 2 warning(s)`; URL-stored page state `state.queue`: `0 error(s), 2 warning(s)`;
- item 10, `group_by: state`: `0 error(s), 2 warning(s)`;
- item 7, an `item` text with `visible: row.state == blocked` on a `style: list` collection: `0 error(s), 2 warning(s)`;
- item 18, the task collection with a toggle action: `0 error(s), 3 warning(s)`;
- item 19, `{field: state, as: badge}`: `0 error(s), 2 warning(s)`; `{field: title, width: narrow, wrap: false}`: `error document_loads pages/items/sections/list/columns/title: unknown field `width``.

Seen on the way, not part of the request: a read parameter `{queue: url.query.queue}` also checks with `0 error(s)`, though the reference names `url.query.<name>` for guards only (Expressions).
