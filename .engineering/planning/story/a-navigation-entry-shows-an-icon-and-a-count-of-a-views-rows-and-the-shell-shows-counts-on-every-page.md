---
format: aep.planning-md/3
id: story:a-navigation-entry-shows-an-icon-and-a-count-of-a-views-rows-and-the-shell-shows-counts-on-every-page
kind: story
status: draft
title: A navigation entry shows an icon and a count of a view's rows, and the shell shows counts on every page
summary: A page's menu entry has no icon and no count, and no counter stands in the frame every page shares (downstream ess-ui/1 requirement report 2026-11-28)
tags:
- ess-ui
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:an-entry-of-a-navigation-section-is-a-page-or-an-outside-address-in-one-ordered-list-so-a-menu-needs-no-stub
revision: 1
---
## Need

A downstream that described an existing operator UI in `ess-ui/1` (received 2026-11-28, on 0.99.2; 9 screens and a chat) lists under `unmapped` three statements about the frame every page shares:

- header counters: a count of a view's rows shown on every page (open alerts, waiting requests);
- a count on a navigation entry: the number of waiting rows beside the menu entry of the page that lists them;
- an icon per page in the menu.

Facts, on `main` at `3dc2eabde1` and in 0.99.9:

- A metric counts a read's rows (`aggregate: count`, `crates/ui/ess-ui/src/model.rs:2121`) and stands in a page header's `metrics` (`model.rs:1968`) or a section. A shell holds regions, preloads, guards, state and overlays (`model.rs:426-443`) and no metric; the region kinds (`model.rs:461`) have none that holds one.
- A page inherits a header from its page kind, so a custom kind per built-in kind can repeat the header metrics on its pages; a page of another kind does not show them.
- `NavSection` has `icon` (`model.rs:628-638`); a page's `NavEntry` has `label`, `synonyms` and `roles_today` only (`model.rs:671-681`), so an entry has neither an icon nor a count.
- `story:an-entry-of-a-navigation-section-is-a-page-or-an-outside-address-in-one-ordered-list-so-a-menu-needs-no-stub` (draft) gives a link entry an optional `icon`; a page entry still has none.

## Outcome

A shell may declare metrics shown on every page it frames, and a page's menu entry may declare an icon and a metric drawn beside its label. Each metric is the existing `metric` composite with its own `reads` (and `live`), checked against the model as every read is. Both renderers draw them; a document without the keys draws the same bytes.

## Acceptance

1. Red first, `crates/ui/ess-ui-check/tests/`: with `--model`, a shell metric or an entry metric whose read names no view of the model, or a field the view lacks, is refused at its node path (`shells/<s>/metrics/<m>`, `pages/<p>/nav/count`); an entry icon outside `icon.icons` is warned under `icon_names`.
2. A shell metric `aggregate: count` over a view with 3 fixture rows reads `3` on two pages of different kinds, in the generated React project and in the terminal; a live event that adds a row makes it `4` on the page shown.
3. A page entry with `nav: {icon: receipt, count: {component: metric, reads: …, aggregate: count}}` draws the icon and the count beside its label in both renderers; `ess ui test` reads the count at the entry's path.
4. A document without the keys generates the same React project and the same terminal screen.
5. The reference documents the keys. Every new test runs in 60 s or less, the step in 120 s or less.

## Fit review

Read-only, against `origin/main` at `3dc2eabde1` and the 0.99.9 release.

1. **Need.** Counts of rows that stay visible on every page and beside a menu entry, and an icon per entry. No syntax was proposed.
2. **Class.** *Gap* for the entry count and the shell counter; *gap* for the entry icon, whose sibling (`NavSection.icon`) exists.
3. **Already expressible?** Header counters in part: a custom page kind per built-in kind with the same `header.metrics`. It is a copy per kind, and a page of another kind loses the counters. The entry count and the entry icon: no.
4. **Fit.** Reuses `metric` with `reads`, `aggregate` and `live` as a header's `metrics` take it, so no second counter construct, and the existing checks (`view_in_model`, `row_fields`, `metric_aggregate`) apply where it stands. The icon reuses the closed `icon.icons` list and `icon_names`. Siblings: `NavSection.icon` and the link entry's `icon` of the related draft; a page entry gains the same key. A count on a section heading is not asked and stays out.
5. **Second adopter.** A support desk: unassigned tickets counted beside the Inbox entry and in the frame on every page.
6. **Cost.** Optional keys inside `ess-ui/1`: `Shell.metrics`, `NavEntry.icon`, `NavEntry.count`; additive, refused by name by an older `ess`. Reads that run on every page: the shell's metrics read once per shell, not per page.
7. **Considered.** (a) Change nothing: page kinds copy the header, the menu has no count. (b) The keys above (recommended). (c) A new region kind `status` holding nodes: more general, but the menu count still needs a key on the entry.

## Decisions

Accept, redesigned: the statements are taken, the spelling is ESS's.

- **NC-D1, where the shell's counters stand.** A: `Shell.metrics: [<metric node>]`, drawn by the shell beside the page header on every page (recommended: reuses the header's `metrics` shape one level up). B: a region kind `status` with nodes. Cost: a new region kind for one use.
- **NC-D2, the entry count.** A: `NavEntry.count: <metric node>`, a metric with its own read (recommended: the count is a read like any other, checked the same way). B: `NavEntry.count: <section path>`, the total of a section of the page. Cost: the page's read must run while another page is shown.
- **NC-D3, the entry icon.** A: `NavEntry.icon`, a name of `icon.icons`, as on `NavSection` (recommended). B: no icon on a page entry. Cost: the menu draws group icons only.
- Recommended: A, A, A. Not architecture and not a security boundary; taken on default if unanswered.

## Scope

- cited: `crates/ui/ess-ui/src/model.rs` (`Shell` 426, `NavSection` 628, `NavEntry` 671, `Header` 1945, `Metric` 2121), `schemas/ui/ess-ui.schema.yaml`
- cited: `crates/ui/ess-ui-check/src/model.rs` (view and row field checks)
- inferred: `crates/ui/ess-ui-react/templates/runtime/` (shell and navigation), `crates/ui/ess-ui-tui/src/app.rs`
- inferred: `website/docs/reference/ess-ui.md` (regenerated), `CHANGELOG.md`
- tests: `crates/ui/ess-ui-check/tests/`, `crates/ui/ess-ui-react/tests/`, `crates/ui/ess-ui-tui/tests/`

## Source

A downstream that described an existing operator UI in `ess-ui/1`, requirement report of 2026-11-28, group 3 (header counters, a count on a navigation entry, an icon per page).
