---
format: aep.planning-md/3
id: story:an-entity-invariant-over-a-member-of-the-identity-a-branch-creates-holds-on-every-input-synthesis-sends
kind: story
status: draft
title: An entity invariant that reads the identity a branch creates holds on every input synthesis sends
summary: An invariant over a struct identity member is left out of the creating branch's input constraints, so the suite sends inputs the model's own interpreter refuses (0.99.14 to 0.99.22; downstream report 2026-11-30)
tags:
- defect
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-synthesis
- informed_by: story:a-creating-command-whose-guard-pins-a-member-of-a-struct-identity-gets-a-fresh-identity-from-the-free-members
revision: 2
---
## Need

A downstream report (2026-11-30, ess 0.99.14 and 0.99.22, worked around): with a struct identity and an
entity invariant tying one of its members to a flat input field, synthesis refuses nothing but sends
inputs that break the invariant. The suite expects `created` and then the invariant, so no
implementation that follows the model can pass it.

Reproduced on a neutral model (`ess/37`) on ess 0.99.14 and 0.99.22:

```yaml
types:
  - name: repro.tiles.TileKey
    kind: struct
    fields: [{name: tenant_id, type: String}, {name: key, type: String}]
entities:
  - name: repro.tiles.Tile
    identity: {name: tile, type: repro.tiles.TileKey}
    fields: [{name: label, type: String}, {name: tenant_id, type: String}]
    invariants:
      - tenant_id == tile.tenant_id
actors:
  - name: repro.tiles.Member
    attributes: [{name: tenant_id, type: String}]
commands:
  - name: repro.tiles.CreateTile
    input:
      - {name: tile, type: repro.tiles.TileKey}
      - {name: tenant_id, type: String}
      - {name: label, type: String}
    outcomes:
      - name: other-tenant
        when: tenant_id != caller.tenant_id
        error: repro.tiles.OtherTenant
      - name: taken
        existing_instance: true
        error: repro.tiles.Taken
      - name: created
        creates: repro.tiles.Tile
        instance: tile
        sets: {label: input.label, tenant_id: input.tenant_id}
```

with an event carrying `tile` and a view `AllTiles` projecting `tile`, `label` and `tenant_id`.
Synthesis: 4 scenarios, 0 refusals. `CreateTile/outcome/created` sends `tenant_id: "tenant_id-262145"`
beside a `tile` whose `tenant_id` member is `"tile.tenant_id-1048592"`, and
`Tile/invariant/after/CreateTile/created` expects `created` and then `satisfies tenant_id ==
tile.tenant_id` on the view. The model's own interpreter refuses every scenario:

```text
ESS-CF-TARGET: invoking `repro.tiles.CreateTile` failed: the model's own outcome leaves `repro.tiles.Tile` `Map({"key": Text("tile.key-1048592"), "tenant_id": Text("tile.tenant_id-1048592")})` violating its invariant `tenant_id == tile.tenant_id`
4 scenarios: 0 passed, 0 failed, 4 error, 0 unsupported
```

Control on 0.99.22: the same invariant over two flat fields both copied from the input
(`tenant_id == home`, `sets: {tenant_id: input.tenant_id, home: input.home}`) is honest: synthesis
refuses the two scenarios it cannot satisfy with `ESS-SYNTH-003` ("no candidate of the 1 tried
satisfies `Tile` invariant `tenant_id == home`"), and the interpreter passes the 2 it writes.

Cause from code (`origin/main` b2953be3f4d): `outcome_constraints`
(`crates/verify/ess-conformance/src/witness.rs:5985`) moves an invariant onto the input only through the
branch's `sets:` copies (`witness.rs:6015`); a read of the identity, which the branch binds through
`instance:`, is unmapped, and an invariant with an unmapped read is left out "rather than half-read"
(`witness.rs:5984`, `6048`). So neither the candidate search nor `invariant_broken_by`
(`witness.rs:6698`) holds the input to it, and the suite sends what the invariant refuses.

## Outcome

An entity invariant that reads the identity, whole or a member, is held on the input of a creating
branch through its `instance:` input, as a read of a field copied by `sets:` is. Synthesis sends only
inputs that satisfy it, or refuses the scenario with `ESS-SYNTH-003` naming the invariant. No suite
it writes expects an outcome the model's own interpreter refuses as an invariant breach.

## Acceptance

1. The neutral model above committed under `.engineering/repro/<this story>/`: on the base,
   `ess verify conform run --target interpreted --report-format 2` over the synthesized suite ends
   with 4 errors naming the invariant.
2. Red first, in an existing `ess-conformance` test binary: every `CreateTile` input in the synthesized
   suite sends `tenant_id` equal to `tile.tenant_id`, and the interpreted run passes every scenario.
3. An invariant that reads only the identity (`tile.tenant_id == "home"`, 4 of 4 scenarios in error on
   0.99.22 today) is held the same way.
4. Where no input can satisfy the invariant, the scenario is refused with `ESS-SYNTH-003` naming it,
   as the flat-field control is.
5. A model without an invariant over its identity keeps its suite bytes; the byte-pin targets of
   `AGENTS.md` § Gate stay green or name this story beside a re-pin.
6. Every new test runs in 60 s or less; the model's synthesis time is reported before and after.

## Scope

- cited: crates/verify/ess-conformance/src/witness.rs
- inferred: crates/verify/ess-conformance/src/synthesize.rs

## Fit review

1. **Need.** A synthesized suite never contradicts the model it comes from. Finding covered: report
   part 2 (synthesized inputs break a declared invariant over a struct identity member).
2. **Class.** Defect: the model's own interpreter refuses the suite synthesis wrote from that model;
   beyond10x/ess#234 holds a branch's input to the invariants it copies into, and the identity is
   copied too.
3. **Already expressible?** The model is valid and the intent is plain; the workaround drops the
   invariant.
4. **Fit.** No vocabulary, no format. Extends `outcome_constraints`' mapping by the `instance:` binding.
5. **Second adopter.** Any entity keyed by a struct whose invariant ties a stored field to a member,
   such as an order line `{order_id, line_no}` holding `order_id == line.order_id`.
6. **Cost.** No format or IR change; suites of affected models change (scenarios that sent breaking
   inputs send satisfying ones, or are refused).
7. **Considered.** (a) Refuse such an invariant in validation: it is a valid statement. (b) Map the
   identity read through `instance:` (chosen). (c) Refuse the scenario whenever an invariant is left
   out: honest but loses witnesses the mapping gives.

## Decisions

Accept as a defect. Separate cause from report part 1
(`story:a-creating-command-whose-guard-pins-a-member-of-a-struct-identity-gets-a-fresh-identity-from-the-free-members`).
