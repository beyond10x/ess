//! A run sent with a reference the caller chose is not driven again with that reference left out.
//!
//! `Connect` reads the depot, the bays it joins and an `Optional` bay it runs over, and refuses a
//! bay of another depot by comparing it with the input, so no bay leaves `connected` to answer
//! whatever the input: its strict search refuses at the rows beside, and so does its own
//! scenario. The row-set refusal of `Inspect` steers the creation of a route through `Connect`
//! with one chosen input after another, each naming the bay the route runs over. A run that left
//! that reference out was driven after each of those refusals, though it is not the run the
//! caller chose and the input sent as chosen names the bay. On a specification of that shape it
//! took about three quarters of a synthesis and found no scenario.
//!
//! The synthesis of this model keeps its suite and drives no run with a reference left out (136
//! before), a work count rather than a clock.

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::synthesize::{left_out_runs, synthesize};
use ess_domain::{
    spec::{RawSpecFile, Specification},
    system::Source,
};

/// The suite, the same with those runs and without them.
const SCENARIOS: &[&str] = &[
    "demo.yard.Build/outcome/built",
    "demo.yard.Build/outcome/depot-closed",
    "demo.yard.Build/outcome/no-such-depot",
    "demo.yard.Close/outcome/closed",
    "demo.yard.Connect/outcome/depot-closed",
    "demo.yard.Connect/outcome/no-such-depot",
    "demo.yard.Connect/outcome/no-such-from",
    "demo.yard.Connect/outcome/no-such-over",
    "demo.yard.Connect/outcome/no-such-to",
    "demo.yard.Connect/outcome/same-bay",
    "demo.yard.Depot/state/Closed/refuses/demo.yard.Close",
    "demo.yard.Depot/transition/close/by/demo.yard.Close/closed",
    "demo.yard.Inspect/outcome/clear",
    "demo.yard.Inspect/outcome/closed",
    "demo.yard.Inspect/outcome/no-such-depot",
    "demo.yard.Open/outcome/opened",
    "demo.yard.Seal/outcome/no-such-depot",
];

const MODEL: &str = r"format: ess/37
system: demo
version: v1
domain: demo.yard
summary: Bays in a depot, joined by routes, some through a third bay; a depot is inspected for heavy routes left open.
types:
  - {name: demo.yard.DepotId, kind: newtype, of: Uuid}
  - {name: demo.yard.BayId, kind: newtype, of: Uuid}
  - {name: demo.yard.RouteId, kind: newtype, of: Uuid}
  - {name: demo.yard.Size, kind: enum, variants: [Small, Medium, Large]}
  - {name: demo.yard.Load, kind: enum, variants: [Light, Heavy]}
entities:
  - name: demo.yard.Depot
    identity: {name: depot_id, type: demo.yard.DepotId}
    fields:
      - {name: label, type: String}
    relations:
      - {name: bays, kind: owns, target: demo.yard.Bay, cardinality: many, via: depot_id}
      - {name: routes, kind: owns, target: demo.yard.Route, cardinality: many, via: depot_id}
    lifecycle:
      initial: Open
      states: [Open, Closed]
      terminal: [Closed]
      transitions:
        - {name: close, from: [Open], to: Closed}
  - name: demo.yard.Bay
    identity: {name: bay_id, type: demo.yard.BayId}
    fields:
      - {name: depot_id, type: demo.yard.DepotId}
      - {name: size, type: demo.yard.Size}
      - {name: sealed, type: Boolean}
    lifecycle: {initial: Built, states: [Built], terminal: [Built]}
  - name: demo.yard.Route
    identity: {name: route_id, type: demo.yard.RouteId}
    fields:
      - {name: depot_id, type: demo.yard.DepotId}
      - {name: from_id, type: demo.yard.BayId}
      - {name: to_id, type: demo.yard.BayId}
      - {name: load, type: demo.yard.Load}
      - {name: to_size, type: demo.yard.Size}
      - {name: over_id, type: Optional<demo.yard.BayId>}
    relations:
      - {name: from, kind: references, target: demo.yard.Bay, cardinality: one, via: from_id}
      - {name: to, kind: references, target: demo.yard.Bay, cardinality: one, via: to_id}
    lifecycle: {initial: Open, states: [Open], terminal: [Open]}
errors:
  - {name: demo.yard.NoSuchDepot, summary: No depot carries this identity., fields: []}
  - {name: demo.yard.NoSuchBay, summary: No bay carries this identity., fields: []}
  - {name: demo.yard.DepotClosed, summary: The depot is closed., fields: []}
  - {name: demo.yard.ForeignBay, summary: The bay lies in another depot., fields: []}
  - {name: demo.yard.SameBay, summary: A route joins two bays., fields: []}
  - {name: demo.yard.TooSmall, summary: A heavy load needs a large bay., fields: []}
  - {name: demo.yard.RouteExists, summary: The bays are joined already., fields: []}
  - {name: demo.yard.HeavyLeft, summary: A heavy route is still open in the depot., fields: []}
events:
  - name: demo.yard.DepotOpened
    fields: [{name: depot_id, type: demo.yard.DepotId}]
  - name: demo.yard.DepotShut
    fields: [{name: depot_id, type: demo.yard.DepotId}]
  - name: demo.yard.BayBuilt
    fields: [{name: bay_id, type: demo.yard.BayId}]
  - name: demo.yard.BaySealed
    fields: [{name: bay_id, type: demo.yard.BayId}]
  - name: demo.yard.RouteJoined
    fields: [{name: route_id, type: demo.yard.RouteId}]
actors:
  - name: demo.yard.Keeper
    may: [demo.yard.Open, demo.yard.Close, demo.yard.Build, demo.yard.Seal, demo.yard.Connect, demo.yard.Inspect]
commands:
  - name: demo.yard.Open
    input:
      - {name: label, type: String}
    outcomes:
      - name: opened
        creates: demo.yard.Depot
        instance: depot_id
        sets: {label: input.label}
        emits: [demo.yard.DepotOpened]
        payload: {demo.yard.DepotOpened: {depot_id: {generated: true}}}
  - name: demo.yard.Close
    input:
      - {name: depot_id, type: demo.yard.DepotId}
    outcomes:
      - name: closed
        moves: demo.yard.Depot.close
        instance: depot_id
        emits: [demo.yard.DepotShut]
        payload: {demo.yard.DepotShut: {depot_id: input.depot_id}}
  - name: demo.yard.Build
    input:
      - {name: bay_id, type: demo.yard.BayId}
      - {name: depot_id, type: demo.yard.DepotId}
      - {name: size, type: demo.yard.Size}
    outcomes:
      - name: no-such-depot
        when_related: {via: input.depot_id, exists: false}
        error: demo.yard.NoSuchDepot
      - name: depot-closed
        when_related: {via: input.depot_id, predicate: state == Closed}
        error: demo.yard.DepotClosed
      - name: built
        creates: demo.yard.Bay
        instance: bay_id
        sets: {depot_id: input.depot_id, size: input.size, sealed: false}
        emits: [demo.yard.BayBuilt]
        payload: {demo.yard.BayBuilt: {bay_id: input.bay_id}}
  - name: demo.yard.Seal
    input:
      - {name: depot_id, type: demo.yard.DepotId}
      - {name: bay_id, type: demo.yard.BayId}
    outcomes:
      - name: no-such-bay
        unknown_instance: true
        error: demo.yard.NoSuchBay
      - name: no-such-depot
        when_related: {via: input.depot_id, exists: false}
        error: demo.yard.NoSuchDepot
      - name: missing-bay
        when_related: {via: input.bay_id, exists: false}
        error: demo.yard.NoSuchBay
      - name: foreign-bay
        when_related: {via: input.bay_id, predicate: depot_id != input.depot_id}
        error: demo.yard.ForeignBay
      - name: depot-closed
        when_related: {via: input.depot_id, predicate: state == Closed}
        error: demo.yard.DepotClosed
      - name: sealed
        updates: demo.yard.Bay
        instance: bay_id
        sets: {sealed: true}
        emits: [demo.yard.BaySealed]
        payload: {demo.yard.BaySealed: {bay_id: input.bay_id}}
  - name: demo.yard.Connect
    input:
      - {name: depot_id, type: demo.yard.DepotId}
      - {name: from_id, type: demo.yard.BayId}
      - {name: to_id, type: demo.yard.BayId}
      - {name: load, type: demo.yard.Load}
      - {name: over_id, type: Optional<demo.yard.BayId>}
    outcomes:
      - name: same-bay
        when: from_id == to_id
        error: demo.yard.SameBay
      - name: no-such-depot
        when_related: {via: input.depot_id, exists: false}
        error: demo.yard.NoSuchDepot
      - name: no-such-from
        when_related: {via: input.from_id, exists: false}
        error: demo.yard.NoSuchBay
      - name: no-such-to
        when_related: {via: input.to_id, exists: false}
        error: demo.yard.NoSuchBay
      - name: no-such-over
        when_related: {via: input.over_id, exists: false}
        error: demo.yard.NoSuchBay
      - name: depot-closed
        when_related: {via: input.depot_id, predicate: state == Closed}
        error: demo.yard.DepotClosed
      - name: foreign-from
        when_related: {via: input.from_id, predicate: depot_id != input.depot_id}
        error: demo.yard.ForeignBay
      - name: foreign-to
        when_related: {via: input.to_id, predicate: depot_id != input.depot_id}
        error: demo.yard.ForeignBay
      - name: foreign-over
        when_related: {via: input.over_id, predicate: depot_id != input.depot_id}
        error: demo.yard.ForeignBay
      - name: too-small
        when_related:
          via: input.to_id
          predicate:
            all:
              - input.load == Heavy
              - size != Large
        error: demo.yard.TooSmall
      - name: joined-already
        when_related:
          entity: demo.yard.Route
          where:
            all:
              - from_id == input.from_id
              - to_id == input.to_id
              - load == input.load
          exists: true
        error: demo.yard.RouteExists
      - name: connected
        creates: demo.yard.Route
        instance: route_id
        sets:
          depot_id: input.depot_id
          from_id: input.from_id
          to_id: input.to_id
          load: input.load
          to_size: {related: {via: input.to_id, field: size}}
          over_id: input.over_id
        emits: [demo.yard.RouteJoined]
        payload: {demo.yard.RouteJoined: {route_id: {generated: true}}}
  - name: demo.yard.Inspect
    input:
      - {name: depot_id, type: demo.yard.DepotId}
    outcomes:
      - name: no-such-depot
        when_related: {via: input.depot_id, exists: false}
        error: demo.yard.NoSuchDepot
      - name: closed
        when_related: {via: input.depot_id, predicate: state == Closed}
        error: demo.yard.DepotClosed
      - name: heavy-left
        when_related:
          entity: demo.yard.Route
          where:
            all:
              - depot_id == input.depot_id
              - load == Heavy
              - to_size == Large
          exists: true
        error: demo.yard.HeavyLeft
      - {name: clear, accepts: nothing}
views:
  - name: demo.yard.Routes
    source: demo.yard.Route
    consistency: read_your_writes
    fields:
      - {name: route_id, type: demo.yard.RouteId}
      - {name: from_id, type: demo.yard.BayId}
      - {name: to_id, type: demo.yard.BayId}
      - {name: load, type: demo.yard.Load}
";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("yard.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}\n{text}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

#[test]
fn a_run_with_a_chosen_reference_is_not_driven_again_without_it() {
    let ir = ir(MODEL);
    let (synthesis, driven) = left_out_runs(|| synthesize(&ir));
    let ids: Vec<String> = synthesis
        .suite
        .scenarios
        .keys()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        ids, SCENARIOS,
        "the suite moved\nrefusals: {:#?}",
        synthesis.refusals
    );
    assert_eq!(
        driven, 0,
        "{driven} runs were driven with a reference the caller chose left out"
    );
}
