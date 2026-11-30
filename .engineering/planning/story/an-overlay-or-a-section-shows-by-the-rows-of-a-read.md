---
format: aep.planning-md/3
id: story:an-overlay-or-a-section-shows-by-the-rows-of-a-read
kind: story
status: draft
title: An overlay or a section appears and disappears by the rows of a read, without a user action
summary: An overlay opens only from an action and a visible expression reads no rows, so a prompt the server raises cannot appear and go by data (a consumer's UI report, item 3)
tags:
- backlog
- ess-ui
- external-request
- feature-request
- from-consumer-report
relations:
- serves: vision:O2
- informed_by: epic:ess-ui-renderer-neutral-ui
revision: 6
---
## Need

Some things on screen exist because of data, not because the user asked: an incoming request that
waits for an answer, a banner while a job is failing, a prompt another party raised. They appear
when a row exists (or a live event arrives) and go when it is gone.

`ess-ui/1` has two places where this could be said, and neither says it:

- an overlay is "shown on demand" and opened by an action (`opens`, `confirm`); its `visible` is an
  extra condition and opens nothing;
- a section's `visible` is an expression, and the expression forms
  (`website/docs/reference/ess-ui.md`, Binding expressions) read state, params, a row inside a
  collection, a selection, a channel field, shell state and the actor. None reads whether a read
  has rows, or a field of a row of another section.

Evidence: a consumer's UI document (2026-11-13, ess 0.94.0), item 3 of its collected report.

Base document for the reproductions (ess 0.94.0, brand-free): one entity `Request` with a
`Pending` state, a command `ApproveRequest {id}`, a view `PendingRequests` (fields `id`, `title`,
`state`), a page `requests.inbox` whose section `list` is a `collection` over that view, and a page
`requests.detail` with a param `id`. `ess ui check --model` on the base: `0 error(s), 0 warning(s)`.

Reproduction 1, a page overlay `prompt` (`kind: dialog`, `component: record` over
`PendingRequests`) with `visible: section.list.rows.count > 0`, and a journey test that opens the
page and expects the overlay's text:

```
ui check: 0 error(s), 0 warning(s)
failed ... expect at pages/requests.inbox/overlays/prompt: overlay prompt is not open
```

Reproduction 2, a section `banner` (`component: record` over the same view) with
`visible: row.state == Pending`, and the same with `visible: section.list.row.state == Pending`:

```
ui check: 0 error(s), 0 warning(s)
failed ... expect at pages/requests.inbox/sections/banner: section banner is not drawn
```

In all three the checker accepts an expression that no renderer can evaluate to true. That part is
the subject of `story:ui-check-resolves-the-root-and-section-of-every-binding-path` and
`story:a-visible-expression-resolves-its-row-and-actor-paths-wherever-an-action-stands`; this draft
is the missing capability, not the missing finding.

## What a design has to settle

- One spelling for "this read has a row" (and "has no row") that `visible` can use, on a section
  and on an overlay, and whether an overlay that is visible by data needs an opener at all.
- The read it stands on: the node's own `reads`, another section's, or a channel; and what a live
  event that removes the row does to an overlay the user is typing in.
- Loading and error states: a node that shows by data is neither shown nor hidden while its read
  is loading or has failed.
- The terminal renderer, the React project and `ess-ui-test/1` (`expect` at an overlay nothing
  opened).

## Acceptance (sketch, to be fixed by the fit review)

- With one row in the fixture the prompt is drawn on open; a played event (or a fixture change)
  that removes the row removes the prompt; with no row it is never drawn.
- The same holds for a section.
- An expression of this kind that names a read the node cannot see is refused by `ess ui check`
  with the node path.

## Fit review

Owed. This draft records the need and its reproduction only. It is an external request: the seven
questions of `.agents/skills/assessing-external-requests/SKILL.md` are answered here before the
story is accepted or dispatched, and the design below the need is chosen there, not in this draft.

## Reported again (2026-11-13)

The same need on an action, from a consumer's document on ess 0.94.0: an action's `visible`
cannot depend on whether another read returned rows. No reproduction of our own for the action;
the expression forms are the ones the Need section lists, so the spelling this draft asks for
("this read has a row") is asked for an action's `visible` too.

## Reported again (2026-11-28)

A downstream that described an existing operator UI in `ess-ui/1` on 0.99.2 (received 2026-11-28) lists under `unmapped` a section that hides itself while its read has no row: a panel of open alerts that is not drawn at all when there are none. It is this draft's need, for a section's own read.

Fact, on `main` at `3dc2eabde1` and since 0.99.2: `section.<name>.row` reads the first row of another section that reads, "absent while the section loads and when it is empty" (`website/docs/reference/ess-ui.md`, Expressions), so `visible: section.<other>.row` hides a section while another one is empty. A section's own `visible` cannot use its own row the same way without a rule for the read of a section that is not drawn, which is the second point under "What a design has to settle" above. The fit review owed above answers it for a section's own read too.

## Requested again: an empty section left out, and a fit review for a section's own read (2026-11-30)

A downstream porting an operator console to `ess-ui/1`, which it renders with its own hand-built renderer (request of 2026-11-30, 19 items), asks in item 12 to leave out an empty section: a section whose read answers no rows is not drawn at all. The requester's acceptance: `ess ui check` accepts a document that uses it, and the reference page shows it. This section answers the fit review owed above for a section's own read; the overlay and another read's rows stay open under "What a design has to settle".

Facts, 0.99.22, a neutral list page:

- `states: {empty: hide}`: `error document_loads pages/items/sections/list/states: invalid type: string "hide", expected struct EmptyState`. `states.loading` takes `skeleton`, `spinner` or `none` (`crates/ui/ess-ui/src/model.rs:1114-1140`); `states.empty` takes a record with a `message` only (`model.rs:1160-1168`).
- `visible: section.list.row` written on the section `list` itself: `0 error(s), 2 warning(s)` (fixture warnings), exit 0. A node that is not shown "applies no event and reads its view again when it is shown" (reference, Composite), so such a section, once hidden, never reads the row that would show it. The check accepts a form no renderer can honour.
- `visible: section.list.row` on another section checks with `0 error(s)` and hides that section while `list` is empty, as recorded on 2026-11-28 above.

Fit review, for a section's own read (read-only, `origin/main` at `7d3c8e4f28`, 0.99.22):

1. **Need.** A panel that exists only while it has rows. No spelling proposed.
2. **Class.** *Gap*, and a missing refusal for `visible` over its own row.
3. **Already expressible?** Only for another section's read (above); not for its own.
4. **Fit.** The empty state is where a section already says what it draws with no rows, and `none` is the value `loading` already takes for "draw nothing". The section stays mounted, keeps reading and applying live events, so it is drawn as soon as a row arrives; that is the rule `visible` cannot give. Siblings: a nested composite with its own read takes `states` only through its section, so it is not covered; a shared frame whose sections are all left out draws no frame.
5. **Second adopter.** A dashboard whose failed-jobs panel is absent while nothing failed.
6. **Cost.** One value of `states.empty` in `ess-ui/1`, additive; an older `ess` refuses it by name. One new refusal (`visible` over the section's own row, under `section_row`).
7. **Considered.** (a) Change nothing: an empty message is drawn. (b) `states: {empty: none}` (recommended). (c) `visible` over its own row with a rule that a hidden section keeps reading: it changes what `visible: false` means for every node.

- **ES-D1, spelling.** A: `states: {empty: none}`; while the read answers no rows the section is left out, frame and heading too, and it is drawn on the first row (recommended). B: (c) above. Cost: every hidden node would read.
- **ES-D2, the missing refusal.** A: `ess ui check` refuses `visible` that reads its own section's row, under `section_row`, at the section's path (recommended). B: leave it accepted.
- Recommended: A, A. Not architecture and not a security boundary; taken on default if unanswered.

Acceptance added by this request: `ess ui check` accepts `states: {empty: none}`; with no fixture rows both renderers draw nothing for the section, and a played event that adds a row draws it; `visible: section.<own name>.row` is refused under `section_row`; the reference shows `empty: none`.

## Schedule

After 0.99.25 (operator, 2026-11-30); rank from the adopter's order 13, 6, 1, 16, 19: rank 15 (item 12).

## Owed lines

2026-11-30: the id is owed to the requester (item 12). Not sent from the store.
