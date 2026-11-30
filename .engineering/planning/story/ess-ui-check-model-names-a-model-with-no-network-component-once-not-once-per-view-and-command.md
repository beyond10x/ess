---
format: aep.planning-md/3
id: story:ess-ui-check-model-names-a-model-with-no-network-component-once-not-once-per-view-and-command
kind: story
status: draft
title: ess ui check --model names a model with no network component once, not once per view and command
summary: 'Against a model with no reached_by: network component every read and command is refused on its own and the missing declaration is never named (downstream ess-ui/1 requirement report 2026-11-28)'
tags:
- ess-ui
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:ui-binding-contract
revision: 1
---
## Need

A downstream that described an existing operator UI in `ess-ui/1` (received 2026-11-28, on 0.99.2) checked its document against a model that declares no component `reached_by: network`. `ess ui check --model` refused every view the document reads, once per read, and never named the one declaration that was missing.

Reproduced on 0.99.9 with a neutral model (two bounded contexts `shop.stock` and `shop.audit`, one component `reached_by: in_process`) and a document of three sections, two of which read the same view `shop.stock.Items`:

```
error view_in_model pages/entries/sections/body/reads: view `shop.audit.Entries` is served by no `reached_by: network` component: nothing outside its process can reach it over HTTP
error view_in_model pages/items/sections/again/reads: view `shop.stock.Items` is served by no `reached_by: network` component: nothing outside its process can reach it over HTTP
error view_in_model pages/items/sections/body/reads: view `shop.stock.Items` is served by no `reached_by: network` component: nothing outside its process can reach it over HTTP
ui.yaml: 4 error(s), 3 warning(s)
```

With the component `reached_by: network` the three lines go. Each refusal is true, but the cause is one fact of the model, and the reporter's document, which reads 37 views, got a line for each read, each saying it again.

Facts, on `main` at `3dc2eabde1`:

- `crates/ui/ess-ui-check/src/model.rs:440-444` pushes `command_in_model` and `:478-481` pushes `view_in_model` for each named command and view that `self.served` does not hold; `unserved` (`:1828-1833`) writes the message.
- The served set is read from the model's `reached_by: network` components (`:1846` and `:1979`). Nothing counts how many of them there are.

## Outcome

When the model declares no component `reached_by: network`, `ess ui check --model` reports that once, at the document root, naming the model's components and their reach, and reports no `view_in_model` or `command_in_model` refusal of the unserved kind beside it. A model with at least one such component is checked as today: a view or command it leaves unserved is refused at each node that names it.

## Acceptance

1. Red first, in `crates/ui/ess-ui-check/tests/binding.rs`: the reproduction's model (no `reached_by: network` component) and a document that reads two views, one of them twice, and sends one command give exactly one error line for the unserved surface, at the document root, naming each component and its `reached_by`, and no unserved `view_in_model` or `command_in_model` line.
2. The same document against a model with one `reached_by: network` component that serves one of the two views gives the per-node refusals of today for the other view, byte for byte.
3. `ess ui check --format json` carries the one finding under its check id, so a tool reads it like any other.
4. A `view_in_model` refusal for a name the model does not declare is unchanged in both cases.
5. The `ess-ui/1` reference names the finding in its Checks table (schema and `website/docs/reference/ess-ui.md`, regenerated).
6. Every new test runs in 60 s or less and the `ess-ui-check` test step in 120 s or less.

## Fit review

Read-only, against `origin/main` at `3dc2eabde1` and the 0.99.9 release.

1. **Need.** A finding whose cause is one declaration of the model is reported once, naming that declaration. Minimal reproduction above. The requester proposed nothing beyond "name the missing declaration once".
2. **Class.** *Defect* of the diagnostics: the check reports a consequence per node and never its cause, which the reference's rule for `view_in_model` ("a view named resolves in the model, and a `reached_by: network` component serves it") does not ask for.
3. **Already expressible?** No: the author can only read the repeated message and infer the cause.
4. **Fit.** No language grid applies; no format key changes. Sibling: `command_in_model` has the same shape and is folded the same way. A model with some network component keeps per-node findings, because there the cause is per view.
5. **Second adopter.** A team that starts a UI document before it decides which component serves HTTP: its first check lists every view and command it names.
6. **Cost.** One new finding (a check id or a new message under `view_in_model`, UN-D1); the per-node output changes only for a model without a network component. No format version.
7. **Considered.** (a) Change nothing: correct but unreadable. (b) One finding at the root that replaces the per-node lines (recommended). (c) Keep the per-node lines and add the root line first: the cause is named, the volume stays.

## Decisions

Accept, redesigned: the need is taken as asked.

- **UN-D1, where the finding stands.** A: a new check id `model_serves_nothing`, error, at the document root, replacing the unserved per-node lines (recommended: one cause, one id, and a tool can tell it apart). B: one `view_in_model` line at the root. Cost: a check id whose subject is a node, used for the model. C: the root line plus the per-node lines (option c above).
- **UN-D2, exit status.** A: the root finding is an error, as the per-node refusals are today, so the exit status does not change (recommended). B: a warning. Cost: a document that cannot be served passes.
- Recommended: A, A. Not architecture and not a security boundary; taken on default if unanswered.

## Scope

- cited: `crates/ui/ess-ui-check/src/model.rs` (`command_ref` 435-446, `check` 459-481, `unserved` 1828-1833, served set 1846, 1979)
- cited: `crates/ui/ess-ui-check/tests/binding.rs` (unserved cases at 170-180 and 547-556)
- inferred: `schemas/ui/ess-ui.schema.yaml` (Checks), `website/docs/reference/ess-ui.md` (regenerated), `CHANGELOG.md`

## Source

A downstream that described an existing operator UI in `ess-ui/1`, requirement report of 2026-11-28, group 4, second ask.
