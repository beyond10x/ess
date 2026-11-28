---
format: aep.planning-md/3
id: story:an-action-is-drawn-off-while-a-condition-over-its-row-or-state-is-false
kind: story
status: draft
title: An action is drawn off while a condition over its row or state is false
summary: An action can be hidden by visible but not kept in place and off, as an approve button on an approved row (downstream ess-ui/1 requirement report 2026-11-28)
tags:
- ess-ui
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
revision: 1
---
## Need

A downstream that described an existing operator UI in `ess-ui/1` (received 2026-11-28, on 0.99.2; 19 commands) lists under `unmapped`, for several actions, a row state in which the action is off: the button stays where it is and cannot be pressed, as an approve button on a row that is already approved.

Facts, on `main` at `3dc2eabde1` and in 0.99.9:

- An action has `visible` (`crates/ui/ess-ui/src/model.rs:3215-3265`, `deny_unknown_fields`), which removes it; nothing keeps it drawn and off.
- The format already draws an action off in one case: an action with `loads` is "drawn disabled" until its read answers a row (`website/docs/reference/ess-ui.md`, Action, `loads`; since 0.99.8).
- A collection's `selection` takes `{mode, enabled: <expr>}` (`model.rs:1618`): the word for "on only while" exists for selection.
- The command's own guard refuses the send on such a row, so the reader learns it only after pressing.

## Outcome

An action may declare `enabled: <expr>`, read in the grammar of `visible` (row, selection, state, params, shell, actor, `loads`). While it is false the action is drawn off in its place and sends nothing; while it is true it behaves as today. Both renderers draw it the same way, `ess ui test` can assert it, and an action without the key is unchanged.

## Acceptance

1. Red first, `crates/ui/ess-ui-check/tests/`: `enabled` on an action is accepted, its paths are judged as `visible`'s are (`expr_paths`, `expr_roots`), and with `--model` a `row.<field>` the view lacks is refused at the action's node path.
2. A row action `approve` with `enabled: row.state == pending` is drawn off on a row in state `approved` and on on a row in state `pending`, in the generated React project (`disabled` on the button) and in the terminal (its key runs nothing, drawn as an action drawn off by `loads` is).
3. An `ess-ui-test/1` `act` step on the action drawn off fails with one reason in both renderers, and an `expect` step can assert that it is off.
4. An action without `enabled` generates the same React project and the same terminal screen.
5. The reference documents the key. Every new test runs in 60 s or less, the step in 120 s or less.

## Fit review

Read-only, against `origin/main` at `3dc2eabde1` and the 0.99.9 release.

1. **Need.** An action stays in view and cannot be used while a condition of its row or the page is false. No syntax was proposed.
2. **Class.** *Gap*: `visible` hides it, which moves every other action of the row; a reader cannot see that the action exists.
3. **Already expressible?** No. `visible: false` removes it; the guard of the command refuses after the press.
4. **Fit.** The key `enabled` is the word `selection` already uses for the same idea, an expression in the grammar `visible` reads; the off drawing is the one `loads` already defines. Siblings: a button primitive carries an `action`, a header action and a form's `actions` are actions, so all take it at once; a toggle's `checked` is unaffected.
5. **Second adopter.** A ticket list whose close action is off on a closed ticket and whose reopen action is off on an open one.
6. **Cost.** One optional key on `Action` inside `ess-ui/1`, additive, refused by name by an older `ess`. No ESS source format.
7. **Considered.** (a) Change nothing: `visible` hides it. (b) `enabled: <expr>` (recommended). (c) Derive it from the command's guards with `--model`: no extra key, but a guard over related rows or the actor cannot be judged in the client, and a document without a model would draw differently.

## Decisions

Accept, redesigned: the statement is taken, the spelling is ESS's.

- **AO-D1, spelling.** A: `enabled: <expr>` on `Action`, the word `selection` uses (recommended). B: `disabled_when: <expr>`. Cost: a second word and a negated sense beside `visible`.
- **AO-D2, a reason shown.** A: no reason text in this story; a later story may add one (recommended: the need is the state, and a text key is `story:pages-sections-and-actions-carry-a-text-for-authors`'s question). B: `enabled: {when, reason}`. Cost: a text key before its design.
- Recommended: A, A. Not architecture and not a security boundary; taken on default if unanswered.

## Scope

- cited: `crates/ui/ess-ui/src/model.rs` (`Action` 3215, `Selection` 1589-1620), `schemas/ui/ess-ui.schema.yaml`
- cited: `crates/ui/ess-ui-check/src/rules.rs` (expression paths), `crates/ui/ess-ui-check/src/model.rs` (`row_fields`)
- inferred: `crates/ui/ess-ui-react/templates/runtime/actions.tsx.tmpl`, `crates/ui/ess-ui-tui/src/app.rs`, `crates/ui/ess-ui-test/src/lib.rs`
- inferred: `website/docs/reference/ess-ui.md` (regenerated), `CHANGELOG.md`
- tests: `crates/ui/ess-ui-check/tests/`, `crates/ui/ess-ui-react/tests/`, `crates/ui/ess-ui-tui/tests/`

## Source

A downstream that described an existing operator UI in `ess-ui/1`, requirement report of 2026-11-28, group 2 (a row state in which the action is off).
