---
format: aep.planning-md/3
id: story:a-view-selects-rows-by-a-caller-attribute
kind: story
status: active
title: A view may select rows by an attribute of the caller
summary: caller.<attribute> in a view filter is ESS-VIEW-003 on 0.93.0 (adopter report)
tags:
- backlog
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-domain-language
revision: 11
transitions:
- {from: "draft", to: "proposed", at: "2026-11-30T01:31:18Z", actor: "human:timo", revision: 9}
- {from: "proposed", to: "active", at: "2026-11-30T01:31:19Z", actor: "human:timo", revision: 10}
---
## Need

A downstream adopter's reads answer "the rows of the caller's own account" or "the caller's own
row": the selection comes from who asks, not from a parameter. A view filter cannot read the
caller, so the caller's attribute must be modelled as a view parameter, which any caller could set
to another value. The adopter counts about 45 open notes on it.

Reproduced on 0.93.0 (`ess/37`; `view-paging.yaml` with the actor given
`attributes: [{name: desk, type: demo.jobs.JobType}]`, which validates, and the view's filter
changed to `type == caller.desk`):

```text
  - error[ESS-VIEW-003]: `caller.desk` reads `caller`, which is not a declared observable root; a view cannot select on something its source never observes
  `ess-domain` refuses this as `unobservable_fact`
```

Related: `story:caller-attributes-are-readable-in-a-when-related-predicate` and
`story:a-caller-attribute-is-compared-with-each-element-of-a-stored-list` cover command guards, not
views.

## Acceptance

- At a new source format a view `filter:` may compare a projected or source field with
  `caller.<attribute>` using `==` or `!=`, alone or under `all:`/`any:`. The view then declares
  which actors may read it, and every one of them declares the attribute.
- Synthesis reads the view as two callers whose attribute differs and expects each to see only its
  own rows; a target that answers the other caller's rows fails. A read with no caller is refused
  by name.
- `ess-http/1` routes such a view without a parameter for the attribute; OpenAPI lists none.
- A model without a caller read in a view keeps its IR bytes and its suite bytes.

## Related (2026-11-25)

A second adopter reports the same need from the HTTP binding (twentieth gap report, shape 1a): a view
parameter such as `account_id` that the real service takes from the bearer token becomes a query
parameter the service ignores and any caller can set. The binding binds a model parameter only from the
path, the query or the body, and no mapping from a caller attribute exists or is proposed
(`decision-blocker:the-caller-reaches-a-view-or-a-route-only-through-declared-attributes`, HC-D1,
security-marked, with the owner, fail-closed A: the caller stays a declared attribute, read in the
view filter, and the binding adds no source). This story is the model half of HC-D1 A. For a
command the same need is expressible since 0.38.0: the account is not an input, and the stored field is
set `{caller: account_id}` (`docs/design/caller-values.md:29`, `:44`).

Two additions follow from the report and wait for the decision:

- The one-row answer of such a view (`body: single`) needs `selects_identity` to count an identity
  compared with `caller.<attribute>` as a selection by identity, as it counts `param.<name>`
  (`crates/specify/ess-http/src/lib.rs:8807-8824`; the same widening for a literal is
  `story:a-single-view-may-select-its-row-by-a-literal-identity-and-a-literal-route-serves-it`, HB-D2).
- The "who am I" read (shape 1b) is `story:a-view-may-answer-the-row-that-describes-the-reading-actor`.

`story:a-view-may-scope-rows-to-the-reading-actor` (draft) is an older statement of this need (a protocol specification's
gap); the two are one feature, and the owner's pick under HC-D1 decides which survives.

## Fit review

A third requester (2026-11-29, a runtime that answers what ESS's interpreter answers) asks for tenant isolation on a read: a view returns only the rows of the proven caller's organization, through a view parameter bound from `caller.organization` or `caller.<attribute>` in a view filter. Assessed with `.agents/skills/assessing-external-requests/SKILL.md`; every output below is ess 0.99.22 on a neutral model (a note entity with an `org_id` field, an actor `Member` with the attribute `org_id`, a command that sets the field from `{caller: org_id}`, two organizations each opening one note).

1. **The need.** A read whose row set depends on who asks, with the selection coming from the credential and never from anything the caller sends. The requester's syntax (a view parameter bound from the caller, or `caller.<attribute>` in a filter) is theirs.
2. **Class: gap.** The write side is expressible since 0.38.0; the read side is not, and no idiom keeps the checked figure in the specification for an open set of tenants (question 3).
3. **What a view grant restricts today.** The whole view, by actor name, and nothing else. `may:` takes names, so a grant carries no row condition: a map in `may:` is refused as `invalid type: map, expected a string`. `Actor::may_read` is `self.may.contains(view)` (`crates/specify/ess-domain/src/actor.rs:180`); the interpreter's `read_grant` looks the reader up by actor name and never reads an attribute (`crates/verify/ess-conformance/src/interpret/command.rs:30-49`); the read request carries no caller attribute at all. `docs/design/view-grants.md` says the same: a view some actor names is read by the actors naming it, every other view is open. `docs/design/language-grids.md:53` closes the column: "Views read no caller; read authority is the view grant".
4. **Forms tried on 0.99.22.**
   - `filter: org_id == caller.org_id` on a view: refused as ESS-VIEW-003 (`unobservable_fact`), the text being "caller.org_id reads caller, which is not a declared observable root; a view cannot select on something its source never observes" (the caller root exists only where a command position declares it, `crates/specify/ess-domain/src/expression.rs:975-985`).
   - A view parameter `org_id` with `filter: org_id == param.org_id`, granted to `Member`: validates and runs; the two-organization scenario passes with the view read for organization a (`contains` its note, `excludes` the other's) and, as well, for organization b. The grant names the actor `Member`, not an organization, so any member passes any organization's id. That is a filter, not isolation: the figure that matters (who may see which rows) is outside the specification.
   - A grant carrying a row condition: refused as above.
   - A per-tenant view, one actor, one command and one view per tenant, the field set from a literal and the view filtered by that literal, each view granted to its own tenant's actor only: validates; the synthesized suite passes in the interpreter (`NotesOfA/grant/read/admitted/<actor of a>`, `NotesOfA/grant/read/denied`, the same for b) and an authored scenario holds that each view shows its own organization's rows and excludes the other's (9 of 9 scenarios passed). It isolates exactly the tenants the document names, and not a tenant the credential names at run time.
5. **A second adopter** needs it as soon as it has a multi-tenant read: the same shape is the "own rows" read of an account (`story:a-view-selects-rows-by-a-caller-attribute`'s own need, about 45 open notes of the first adopter), the protocol-side "a client sees only its own tasks" (`story:a-view-may-scope-rows-to-the-reading-actor`) and, in this request, an organization. Three unrelated reports of one feature.
6. **Where it sits: the view filter, not the grant.** A view row is visible when a predicate over the row and the caller holds. Two places could hold that predicate. A row condition on a grant would put a second predicate grammar beside the filter (the grant table is names only, `actor.rs`, one table for commands and views), would need its own synthesis (two callers, rows of both visible or not), IR, OpenAPI and diff vocabulary, and would leave the view's own filter unable to say what the view shows. The filter already is the predicate over the row, with `param.<name>`, source fields and a one-hop reference (`language-grids.md`, grid R, row "view `filter:`"); the caller is one more root in it, `==` and `!=` against a field of the same type, as in `when:` (`docs/design/caller-values.md`). The grant keeps its job: whether an actor may read the view at all. A view whose filter reads the caller is therefore read-granted, to actors that all declare the attribute at one type; a read with no caller is refused by name (the acceptance of this story).
7. **What `docs/design/language-grids.md` would change.** Grid R, row "view `filter:`", column "caller": "no" becomes "part: `==`/`!=` against a field (the new `ess/N`)"; the same cell of row "measure `where:`" is decided with it (a per-tenant count or sum is the neighbour of a per-tenant row list) and the row "view field" for a one-hop reference whose own field is the tenant (`<reference>.<field> == caller.<attribute>`, a tenant held on a parent row). The Target paragraph's "caller: every command position. Views read no caller; read authority is the view grant" becomes "every command position and the view filter; read authority stays the view grant". `docs/design/view-grants.md` gains a section for a view reading the caller. `docs/design/caller-values.md` gains the view position in its table.
8. **What else was considered.** Change nothing (the per-tenant view above; works for a closed tenant set and none else); the grant row condition (item 6); a binding that maps a parameter to a caller attribute (option B of HC-D1, security-marked, the owner's).
9. **Cost.** One format version (the row of the grids it opens), one diagnostic reworded (`ESS-VIEW-003` keeps refusing every root a view does not observe), IR and OpenAPI carry the caller reading (`x-ess-caller` on a read operation, as on a command), synthesis reads a view as two callers whose attribute differs, the interpreter and every generated target need the caller on a read.

Decision of the fit review: defer. The need is real (a gap) and the design that fits is the filter, not the grant and not a bound parameter (accept, redesigned, once decided); HC-D1 decides first whether the caller reaches a view at all (`decision-blocker:the-caller-reaches-a-view-or-a-route-only-through-declared-attributes`, open, owner). The story stays a draft. Nothing in the store schedules it for a format or a release.

## Decisions

**VC-D1: where "a view row is visible when a predicate over the row and the caller holds" sits (2026-11-29, third request).**

- A (recommended): the view filter reads the caller root, `==`/`!=` against a field, in a new `ess/N`; the view grant keeps deciding whether an actor reads the view at all, and a view reading the caller is read-granted only to actors that declare the attribute. Reuses the guard spelling `caller.<attribute>`, adds no grammar, and decides the grid R cells of `filter:` and `measure where:` together. Costs one format version and the caller on every read of every target.
- B: a row condition on the grant (`may:` takes a view with a predicate). Costs a second predicate grammar beside the filter, a grant table that is no longer names only, and its own synthesis, IR, OpenAPI and diff vocabulary; the view's filter still cannot say what the view shows.
- C: change nothing; the per-tenant view (one actor, command and view per tenant, literals) answers a closed set of tenants, and an open set stays outside the specification. Costs every multi-tenant read of an open set.

Recommended A. It is the model half of HC-D1 A and is not decided before it: whether the caller reaches a view at all is the owner's, security-marked.

**HC-D1 = A, the owner 2026-11-30 ("all as you recommend", relayed by the operator session).** The owner's pick for how a selection that comes from the caller is stated (`decision-blocker:the-caller-reaches-a-view-or-a-route-only-through-declared-attributes`). Option A as the decision names it: through declared actor attributes only. A view filter reads `caller.<attribute>` (this story), a command reads `{caller: <attribute>}` and the guards that exist (released since 0.38.0), and the HTTP binding carries no source for it: the route has no parameter for the attribute, OpenAPI lists none and names the attribute under `x-ess-caller`. The attribute arrives through the authentication port. Cost: a retrofit models the account as an attribute and drops the parameter; a model that kept the parameter keeps a free input.

What follows for this story: it is the model half of HC-D1 A and leaves draft. The caller stays a declared attribute, a view that reads it is read-granted only to actors that declare it, and the binding adds no source (options B and C of HC-D1 are not taken). Placement in a release is in `## Schedule`.

## Owed lines

Owed to the requester of tenant isolation on a read (2026-11-29, a runtime answering what the interpreter answers): the id is owed to the requester, `story:a-view-selects-rows-by-a-caller-attribute` (draft, behind the owner's HC-D1), with the answer of the fit review: no caller-bound parameter and no caller in a view filter on 0.99.22 (ESS-VIEW-003), a view grant restricts the whole view by actor name and no rows, and a per-tenant view with its own actor gives per-tenant rows for a closed set of tenants. Not sent from the store.

## Schedule

Release **0.99.25** (2026-11-30, after HC-D1 = A, the owner, relayed by the operator session), with the three caller-attribute stories: `story:caller-attributes-are-readable-in-a-when-related-predicate`, `story:a-caller-read-in-a-row-reading-guard-is-witnessed-by-two-callers` and `story:generated-targets-answer-a-caller-read-in-a-row-reading-guard`. A view filter is one more row-reading position of the caller column of grid R (`docs/design/language-grids.md`), so this story is implemented after those three, on branch `feat/caller-row-guards`. A release number is a target, not a promise: if 0.99.25 ships without this story, this section is changed with the reason.
