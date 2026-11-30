---
format: aep.planning-md/3
id: story:a-duration-field-shows-the-time-between-two-instants-of-its-row-the-clock-standing-in-for-an-absent-end
kind: story
status: draft
title: A duration field shows the time between two instants of its row, the clock standing in for an absent end
tags:
- gap-p1
- gap-reports-2026-11-24
relations:
- serves: vision:O2
- depends_on: story:a-time-date-or-timestamp-field-declares-whether-it-is-drawn-in-utc-or-the-reader-s-local-zone
revision: 8
---
## Need

A support desk lists each ticket's wait, the time from `opened_at` to `answered_at`, which grows
with the clock while the ticket is unanswered. It also shows the handling time, from `answered_at` to
`closed_at`, which grows while the ticket is open. A field shows one value of its row. Nothing derives a
value from two fields and the clock, so each such column becomes a host slot.

- `Field` reads one `field` (`crates/ui/ess-ui/src/model.rs:2500-2546`). `as: duration` shows one
  number counted in `unit` (`website/docs/reference/ess-ui.md:1505-1506`).
- A model view field may compute `ended_at - started_at` (`expr:`, `ess/27`). `now` is refused as a
  value there, and in a view field from `ess/30` on (`website/docs/reference/spec-versions.md`, rows
  `ess/27` and `ess/30`). A view value is also fixed when the view is read, so it cannot grow.
- UI expressions have no arithmetic (`ess-ui.md:51-74`).
- Both renderers already keep a clock: React for refresh and live staleness
  (`crates/ui/ess-ui-react/templates/runtime/data.ts.tmpl:908-915`, `live.ts.tmpl:269-298`). Tests
  run both on one virtual clock (`crates/ui/ess-ui-test/src/clock.rs`; Playwright's page clock
  installed at zero, `crates/ui/ess-ui-test/src/playwright.rs:340`).

Minimal reproduction (fresh, not run here): rows `{opened_at: 1000, answered_at: null}` and
`{opened_at: 1000, answered_at: 4000}`, epoch milliseconds. No column can show `0:00:03` for the
second row and a growing time for the first.

The requester's proposal, restated: a field shows a duration between two fields, the clock
standing in for an unset one, written `{name: wait, between: [opened_at, answered_at], unset: now,
as: duration}`.

## Outcome

A column or record field `as: duration` may declare `since: <row field>`. It then shows the time
from the instant in `since` to the instant in `field`, both epoch milliseconds or ISO text, as
`h:mm:ss`. When `field` is absent, the field reads the clock and the shown value grows each second
while it is on screen. When `since` is absent, the cell is empty. Both renderers draw it, and an
`ess-ui-test/1` test pins it on the virtual clock.

## Acceptance

- Red first: `ess ui load` accepts `{name: wait, field: answered_at, since: opened_at, as:
  duration}`. Today it is refused as an unknown field. Case in `crates/ui/ess-ui/tests/`.
- Over the rows above, with the virtual clock at 61000 ms, the second row reads `0:00:03` and the
  first `0:01:00`. After the clock advances 5 s, the first reads `0:01:05`
  (`crates/ui/ess-ui-react/tests/value_formats.rs` with a fixed `Date.now`, and
  `crates/ui/ess-ui-tui/tests/value_formats.rs` through `App::advance`).
- An `ess-ui-test/1` case with a `play` step asserts the growing cell in both renderers through
  the existing `text` check.
- A row with no `since` value shows an empty cell. An instant that does not parse shows the raw
  value, as `as: timestamp` does.
- `since` on a field whose `as` is not `duration`, `since` beside `unit`, and `since` on a form
  field are refused at the field's path. With `--model`, `since` naming a field the view lacks is
  `row_fields`.
- The `ess-ui/1` reference lists `since` and says the clock stands in for an absent `field`.

## Fit review

Tree `bcfc51555`, read-only. Second report, G10.

1. **Need.** An elapsed time that is still running is a value about the row and the present. It
   must read the same in every renderer.
2. **Class.** *Gap*.
3. **Already expressible?** Half. Two present instants: the model view's `expr:` (`ess/27`). The
   running half: no. `now` is refused in a view field, and a view value does not grow.
4. **Fit.** No grid applies. It reuses `as: duration` and `field`. One key names the other instant.
   The model's `expr:` is the spelling of a derived value in the model. This key is narrower: the
   clock, which only a renderer has. So it does not repeat the model's construct. A general UI
   arithmetic (`answered_at - opened_at`) is not added: it would make the display expression a
   second expression language.
5. **Second adopter.** A parcel tracker shows the time in transit from `dispatched_at` to
   `delivered_at`, growing while the parcel travels.
6. **Cost.** One optional key in `ess-ui/1`. Without it a document keeps its meaning, so no new
   version. A per-second redraw while such a cell is shown: React re-renders only the cells that
   read the clock, and the terminal redraws on its existing tick.
7. **Considered.** (a) Change nothing: a host slot per column. (b) UI expression arithmetic with
   `now()`. (c) The requester's `between: [a, b], unset: now`: it names a list and a mode where one
   key and the existing `field` say the same. (d) Chosen: `since`.

**Covered finding: requirement 4 of a downstream page generator's report of 2026-11-25.** The same
need in its plain form: a column shows how long ago a row's instant was (an evaluation finished
20 s ago), growing each second, pinned on the virtual clock, with no row field that is always
absent. Read against this story (tree `2e055bcd0c`, read-only):

- Covered: the clock standing in for an absent end, the growth each second, the redraw, and the
  test on the virtual clock (Acceptance above). The requester says the plain case may be filed as an
  amendment of this story, and it is.
- Not covered: this story's start and end are two fields. `Field.field` is required
  (`crates/ui/ess-ui/src/model.rs:2506`), so time since one instant has no end field to leave
  absent: the row would need a field it never holds. That is the open decision EL-D1 below.
- Not adopted from the request: the example's wording ("20 s ago") is how a duration reads, which
  is looks. `ess-ui` is not extended for styling. The value is drawn by the duration rule
  (`h:mm:ss`, `website/docs/reference/ess-ui.md:1505`), and any other wording is not part of this
  story.
- Second adopter: a job list that shows the time since each job last reported.

## Decisions

**Accept, redesigned.** `field` is the end and `since` the start. Only an absent end reads the
clock.

- **SL-D6. How is a duration from two instants and the clock spelled?** (A) `since: <field>` on an
  `as: duration` field. An absent `field` reads the clock. (B) UI expression arithmetic with a
  `now()` form, in every `expr` position. (C) Decline: the application keeps a host slot per column.
  **Recommended: A.**

- **EL-D1. How is the time since one instant spelled, with no second field?** (A) `since: <field>`
  on an `as: duration` field that writes no `field`: the clock is the end, as for an absent end.
  `field` is then optional only beside `since`, `sortable` is refused on such a field, and the
  column that must sort by the instant keeps a second column. (B) A second `as` value that reads
  `field` as the instant and shows the time to the clock. It sorts by the instant, and it is a
  second spelling of a duration whose end is the clock, which the review's question 4 refuses.
  (C) UI expression arithmetic with a clock form, in every `expr` position. It conflicts with the
  reference's Expressions section (`website/docs/reference/ess-ui.md`, "Expressions": paths and a
  few operators, no computation) and with the fourth answer of this fit review. (D) Decline: the
  application keeps a host slot per column. **Recommended: A.** Open, the coordinator's. Would add to
  `ess-ui/1` under A: `field` optional beside `since` (waits for the owner's read before a release).

Would add to `ess-ui/1`: `since` on an `as: duration` `Field` (waits for the owner's read before a release).

## Scope

- cited: `crates/ui/ess-ui/src/model.rs` (`Field`), `crates/ui/ess-ui/src/path.rs` (beside `check_unit`)
- cited: `schemas/ui/ess-ui.schema.yaml` (`Field`)
- cited: `crates/ui/ess-ui-react/templates/runtime/fields.tsx.tmpl` (`duration` case 185-189)
- cited: `crates/ui/ess-ui-tui/src/view.rs` (`cell_value` 1895-1898)
- inferred: `crates/ui/ess-ui-react/src/emit.rs`; a clock hook in `core.tsx.tmpl`;
  `crates/ui/ess-ui-check/src/model.rs` (`row_fields` for `since`); an `ess-ui-test` case;
  `website/docs/reference/ess-ui.md`
- Size: M, about 520 changed lines.

## Depends on

`sl06-time-zone` (the same `Field`, `path.rs` checks and the instant reader, which this story
reuses).

## Source

A downstream application, 2026-11-24, second report, G10.

## Downstream report 2026-11-28 (ess-ui/1 requirement report)

A downstream that described an existing operator UI in `ess-ui/1` on 0.99.2 (received 2026-11-28) lists under `unmapped` a column format for an age, the time from an instant of the row to now, shown as `3 min ago`. That is the time since one instant with the clock as its end, the form EL-D1 decides. What this report adds is the way the age is shown: words in the largest whole unit, not `h:mm:ss`.

A column format for a time of day, which the same report lists, is released: `as: time` shows the time of day in UTC (`website/docs/reference/ess-ui.md`, Field, on `main` at `3dc2eabde1` and in 0.99.2).

- **EL-D2, how an age is shown.** A: `h:mm:ss`, as every `as: duration` field is shown. Cost: an age of three days reads `72:00:00`. B: a field with `since` and no end may say `shown: relative`, which writes the largest whole unit and `ago` (`3 min ago`, `2 h ago`, `4 d ago`) in both renderers, in the fixed English words the runtimes already write (recommended: one optional key on the construct EL-D1 adds, no second spelling of an age). C: change nothing: the column stays a host slot.

Acceptance added by this report: under EL-D2 B, a field `since: created_at` with `shown: relative` over a row created 180 s before the virtual clock reads `3 min ago` in both renderers, and an `ess-ui-test/1` test pins it.

## Requested again: how long ago (2026-11-30)

A downstream porting an operator console to `ess-ui/1`, which it renders with its own hand-built renderer (request of 2026-11-30, 19 items), asks in item 16, the fourth in its order, for relative time ("how long ago") for a timestamp. The requester's acceptance: `ess ui check` accepts a document that uses it, and the reference page shows it.

Facts, 0.99.22, a neutral collection:

- `{field: created_at, as: relative}`: `error enum_values pages/items/sections/list/columns/created_at: `relative` is not a value of `as`; the schema's `Field.as` lists audio, badge, bytes, choice, color, cron, date, date_range, duration, file, json, link, list, map, number, percent, rich_text, secret, tags, text, time, timestamp, toggle`.
- `{field: created_at, as: duration, since: created_at}`: `error document_loads pages/items/sections/list/columns/created_at: unknown field `since``.

EL-D1 A (`since: <instant field>` with no end, the clock the end) and EL-D2 B (`shown: relative`, `3 min ago`) cover it unchanged. It belongs in the document, not the renderer: the age of a row is a fact the clock and the row give, and what text a value reads as is the document's and pinned by `ess-ui-test/1` (`as`, `unit`, `scale`); how it looks is the renderer's and the tokens' (`docs/design/ui-style-tokens.md` § The gap). Acceptance added by this request: `ess ui check` accepts `{as: duration, since: created_at, shown: relative}`, and the reference shows `since` and `shown`.

## Schedule

After 0.99.25 (operator, 2026-11-30); rank from the adopter's order 13, 6, 1, 16, 19: rank 4 (item 16).

## Owed lines

2026-11-30: the id is owed to the requester (item 16). Not sent from the store.
