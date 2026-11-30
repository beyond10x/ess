---
format: aep.planning-md/3
id: story:a-creating-command-whose-guard-pins-a-member-of-a-struct-identity-gets-a-fresh-identity-from-the-free-members
kind: story
status: draft
title: A creating command whose guard pins one member of a struct identity gets a fresh identity from the members the guards leave free
summary: A guard holding a struct identity member to the caller or a literal leaves the creating command with no scenario, ESS-SYNTH-001 (0.99.14 to 0.99.22; downstream report 2026-11-30)
tags:
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-synthesis
- informed_by: story:a-caller-guard-over-a-stored-field-is-witnessed-where-the-creating-command-also-refuses-a-duplicate-across-rows
- informed_by: story:an-identity-may-be-a-composite-of-fields
revision: 1
---
## Need

A downstream report (2026-11-30, ess 0.99.14 and 0.99.22, worked around): a creating command whose
guard compares one member of a struct identity with a caller attribute gets no scenario at all. The
reporter's intent is a row unique per (tenant, key) that only a caller of that tenant may create.

Reproduced on a neutral model (`ess/37`) on ess 0.99.14 and 0.99.22:

```yaml
types:
  - name: repro.tiles.TileKey
    kind: struct
    fields: [{name: tenant_id, type: String}, {name: key, type: String}]
entities:
  - name: repro.tiles.Tile
    identity: {name: tile, type: repro.tiles.TileKey}
    fields: [{name: label, type: String}]
actors:
  - name: repro.tiles.Member
    attributes: [{name: tenant_id, type: String}]
commands:
  - name: repro.tiles.CreateTile
    input: [{name: tile, type: repro.tiles.TileKey}, {name: label, type: String}]
    outcomes:
      - name: other-tenant
        when: tile.tenant_id != caller.tenant_id
        error: repro.tiles.OtherTenant
      - name: taken
        existing_instance: true
        error: repro.tiles.Taken
      - name: created
        creates: repro.tiles.Tile
        instance: tile
        sets: {label: input.label}
```

with an event carrying `tile` and a view `AllTiles` projecting `tile` and `label`.

```text
refused: refusal[ESS-SYNTH-001]: outcome repro.tiles.CreateTile/created has no scenario `repro.tiles.CreateTile/outcome/created`
  no witness: `tile` is `repro.tiles.TileKey`, which has too few values inside the guards the input meets to name an identity no other scenario sends, so no instance is known to be new or unknown
0 scenario(s) (0 authored), 3 refusal(s)
```

The same `ESS-SYNTH-001` for `taken` and `other-tenant`. Controls on 0.99.22, one change each:

| guard of `other-tenant` | scenarios | refusals |
|---|---|---|
| `tile.tenant_id != caller.tenant_id` | 0 | 3 × ESS-SYNTH-001 |
| `tile.tenant_id != "home"` (a literal) | 0 | 3 × ESS-SYNTH-001 |
| `tile.tenant_id == "blocked"` | 3 | 0 |
| `owner != caller.tenant_id` over a flat input `owner` | 3 | 0 |
| no guard | 2 | 0 |

So the cause is not the caller: any guard that holds one member of a struct identity to a single
value on the branch's side (`!=` refusing all but one value) leaves no fresh identity, although the
other members have unbounded values.

Cause from code (`origin/main` b2953be3f4d): `fresh_identity` (`crates/verify/ess-conformance/src/synthesize.rs:19693`)
takes the witness at `Distinction::UNKNOWN`; where that breaks a guard, `guided_identity`
(`synthesize.rs:19637`) picks from `guided_values`, the guards' ladder of whole input values plus
numbers moved one step (`synthesize.rs:19588`, `19608`). For a struct the ladder holds only the
candidates an arrangement already sends, so every value is filtered out and `unguided` refuses
(`synthesize.rs:19674`). Nothing keeps the pinned member and varies a free one.

## Outcome

Where a guard the branch's input must meet pins a member of a struct identity, the fresh identity
keeps that member at the value the guard allows and takes a value no other scenario sends in a member
the guards leave free. `created`, `taken` and `other-tenant` are witnessed, the refusal by a caller
whose attribute differs from the member sent. A struct identity every member of which is pinned, and a
scalar identity pinned to one value, are still refused as today.

## Acceptance

1. The neutral model above committed under `.engineering/repro/<this story>/`: on the base,
   `ess verify conform synthesize` refuses all three outcomes of `CreateTile` with `ESS-SYNTH-001`
   ("too few values inside the guards").
2. Red first, in an existing `ess-conformance` test binary: synthesis writes
   `CreateTile/outcome/created`, `/taken` and `/other-tenant`; every `tile` sent on `created` carries
   the caller's `tenant_id` and a `key` no other scenario sends; `ess verify conform run --target
   interpreted --report-format 2` passes every scenario; the caller-swapped run draws a fresh `key`
   and keeps `tenant_id` equal to the swapped caller's.
3. The literal control (`tile.tenant_id != "home"`) is witnessed the same way.
4. A struct identity with every member pinned by the guards keeps its `ESS-SYNTH-001`, named.
5. A model without a guard over an identity member keeps its suite bytes; the byte-pin targets of
   `AGENTS.md` § Gate stay green or name this story beside a re-pin.
6. Every new test runs in 60 s or less; the model's synthesis time is reported before and after.

## Scope

- cited: crates/verify/ess-conformance/src/synthesize.rs
- inferred: crates/verify/ess-conformance/src/synthesize/caller.rs
- inferred: docs/design/caller-values.md

## Fit review

1. **Need.** A row keyed by (tenant, key), created only by a caller of its tenant, gets its create,
   duplicate and wrong-tenant scenarios. Findings covered: report part 1 (the guard over an identity
   member and a caller attribute) and the struct-identity route of
   part 3 (a row unique per (tenant, key)). The reporter proposed nothing; the workaround drops the guard.
2. **Class.** Gap in synthesis, near a defect: validation accepts the model and
   `docs/design/identity-changing-updates.md` § "A member of a struct identity is read the same way"
   reads a member wherever a whole identity is read; only the fresh-value search does not.
3. **Already expressible?** Only by a flat identity plus a cross-row duplicate check and a caller guard
   over a stored field, which is refused today:
   `story:a-caller-guard-over-a-stored-field-is-witnessed-where-the-creating-command-also-refuses-a-duplicate-across-rows`.
   The designed route for a key tuple is `unique:` (`story:an-identity-may-be-a-composite-of-fields`,
   active).
4. **Fit.** No vocabulary, no format. `fresh_identity` already guides a scalar identity a guard reads
   (beyond10x/ess#275) and draws a struct identity fresh in every member on the swapped run (#430);
   this joins the two: guide per member.
5. **Second adopter.** A shelf slot `{shelf, label}` whose create refuses a shelf outside a fixed set
   or the caller's own shelf.
6. **Cost.** No format, suite major or IR change; a suite that refused gains scenarios.
7. **Considered.** (a) Change nothing and document the flat-identity route: it depends on the
   step-55 story and loses the struct key. (b) Guide a struct identity per member (chosen).
   (c) Refuse by name with a hint toward `unique:`: honest, still no witness until that story ships.

## Decisions

Accept, redesigned: the need is the documented reading of an identity member, not a caller construct.
The covered parts share one cause, so one story; part 2 of the same report is a separate cause
(`story:an-entity-invariant-over-a-member-of-the-identity-a-branch-creates-holds-on-every-input-synthesis-sends`).
