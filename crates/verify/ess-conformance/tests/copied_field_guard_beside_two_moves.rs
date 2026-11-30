//! `Request` creates a lease that copies its workspace's `sharing` (`{related: {via:
//! input.workspace_id, field: sharing}}`), behind a guard that the workspace exists. `Grant` moves
//! the lease to `Live` in two branches: `granted-exclusive` where the workspace the lease stores is
//! `Exclusive`, and `granted-shared` otherwise. `Propose` refuses a lease whose copied `sharing`
//! is `SharedReadOnly` (`read-only`).
//!
//! Synthesis arranged `read-only` on a lease requested on a `SharedReadOnly` workspace and then
//! moved it to `Live` through `granted-exclusive`, whose guard it met on a second lease requested
//! on an `Exclusive` workspace: the scenario expected the copied `sharing` to be `SharedReadOnly`
//! where the lease it sent held `Exclusive`, and `Propose` answered `proposed` against the
//! interpreted target. Every scenario written must pass.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = r"format: ess/37
system: demo
version: v1
domain: demo.leases
types:
  - {name: demo.leases.WorkspaceId, kind: newtype, of: Uuid}
  - {name: demo.leases.LeaseId, kind: newtype, of: Uuid}
  - {name: demo.leases.ProposalId, kind: newtype, of: Uuid}
  - {name: demo.leases.Sharing, kind: enum, variants: [Exclusive, SharedReadOnly, SharedReadWrite]}
entities:
  - name: demo.leases.Workspace
    identity: {name: workspace_id, type: demo.leases.WorkspaceId}
    fields:
      - {name: sharing, type: demo.leases.Sharing}
    lifecycle:
      initial: Ready
      states: [Ready]
      terminal: [Ready]
  - name: demo.leases.Lease
    identity: {name: lease_id, type: demo.leases.LeaseId}
    fields:
      - {name: workspace_id, type: demo.leases.WorkspaceId}
      - {name: sharing, type: demo.leases.Sharing}
    relations:
      - {name: workspace, kind: references, target: demo.leases.Workspace, cardinality: one, via: workspace_id}
    lifecycle:
      initial: Requested
      states: [Requested, Live]
      terminal: [Live]
      transitions:
        - {name: grant, from: [Requested], to: Live}
  - name: demo.leases.Proposal
    identity: {name: proposal_id, type: demo.leases.ProposalId}
    fields:
      - {name: lease_id, type: demo.leases.LeaseId}
    relations:
      - {name: lease, kind: references, target: demo.leases.Lease, cardinality: one, via: lease_id}
    lifecycle:
      initial: Proposed
      states: [Proposed]
      terminal: [Proposed]
actors:
  - name: demo.leases.Agent
    may: [demo.leases.Create, demo.leases.Request, demo.leases.Grant, demo.leases.Propose]
events:
  - name: demo.leases.Created
    fields:
      - {name: workspace_id, type: demo.leases.WorkspaceId}
  - name: demo.leases.Requested
    fields:
      - {name: lease_id, type: demo.leases.LeaseId}
  - name: demo.leases.Granted
    fields:
      - {name: lease_id, type: demo.leases.LeaseId}
  - name: demo.leases.Proposed
    fields:
      - {name: proposal_id, type: demo.leases.ProposalId}
errors:
  - name: demo.leases.UnknownWorkspace
  - name: demo.leases.UnknownLease
  - name: demo.leases.NotLive
  - name: demo.leases.ReadOnly
  - name: demo.leases.StateConflict
commands:
  - name: demo.leases.Create
    input:
      - {name: sharing, type: demo.leases.Sharing}
    outcomes:
      - name: created
        creates: demo.leases.Workspace
        instance: workspace_id
        sets: {sharing: input.sharing}
        emits: [demo.leases.Created]
        payload:
          demo.leases.Created: {workspace_id: {generated: true}}
  - name: demo.leases.Request
    input:
      - {name: workspace_id, type: demo.leases.WorkspaceId}
    outcomes:
      - name: unknown-workspace
        when_related: {via: input.workspace_id, exists: false}
        error: demo.leases.UnknownWorkspace
      - name: requested
        creates: demo.leases.Lease
        instance: lease_id
        sets:
          workspace_id: input.workspace_id
          sharing: {related: {via: input.workspace_id, field: sharing}}
        emits: [demo.leases.Requested]
        payload:
          demo.leases.Requested: {lease_id: {generated: true}}
  - name: demo.leases.Grant
    input:
      - {name: lease_id, type: demo.leases.LeaseId}
    outcomes:
      - name: unknown
        unknown_instance: true
        error: demo.leases.UnknownLease
      - name: granted-exclusive
        when_related: {via: workspace_id, predicate: sharing == Exclusive}
        moves: demo.leases.Lease.grant
        instance: lease_id
        emits: [demo.leases.Granted]
        payload:
          demo.leases.Granted: {lease_id: input.lease_id}
      - name: granted-shared
        moves: demo.leases.Lease.grant
        instance: lease_id
        emits: [demo.leases.Granted]
        payload:
          demo.leases.Granted: {lease_id: input.lease_id}
      - name: wrong-state
        wrong_state: true
        error: demo.leases.StateConflict
  - name: demo.leases.Propose
    input:
      - {name: lease_id, type: demo.leases.LeaseId}
    outcomes:
      - name: no-lease
        when_related: {via: input.lease_id, exists: false}
        error: demo.leases.UnknownLease
      - name: not-live
        when_related: {via: input.lease_id, predicate: state != Live}
        error: demo.leases.NotLive
      - name: read-only
        when_related: {via: input.lease_id, predicate: sharing == SharedReadOnly}
        error: demo.leases.ReadOnly
      - name: proposed
        creates: demo.leases.Proposal
        instance: proposal_id
        sets: {lease_id: input.lease_id}
        emits: [demo.leases.Proposed]
        payload:
          demo.leases.Proposed: {proposal_id: {generated: true}}
views:
  - name: demo.leases.Leases
    source: demo.leases.Lease
    consistency: read_your_writes
    fields:
      - {name: lease_id, type: demo.leases.LeaseId}
      - {name: workspace_id, type: demo.leases.WorkspaceId}
      - {name: sharing, type: demo.leases.Sharing}
      - {name: state, type: demo.leases.Lease.State}
";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("leases.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

fn verdicts(suite: &ConformanceSuite, model: EssIr) -> BTreeMap<String, (Status, String)> {
    let admitted = AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}"));
    Runner::for_suite(admitted.suite())
        .run_admitted(&admitted, &Interpreted::for_model(model))
        .into_report()
        .scenarios
        .into_iter()
        .map(|result| {
            let detail = format!("{result:#?}");
            (result.scenario.to_string(), (result.status, detail))
        })
        .collect()
}

/// The lease `read-only` is sent holds the copied `sharing` the scenario expects: every scenario
/// written passes against the model itself, and `read-only` is among them.
#[test]
fn a_copied_field_guard_is_arranged_through_the_move_its_row_selects() {
    let synthesis = synthesize(&ir(MODEL));
    let verdicts = verdicts(&synthesis.suite, ir(MODEL));
    assert!(
        verdicts.contains_key("demo.leases.Propose/outcome/read-only"),
        "read-only is written: {:?}",
        verdicts.keys().collect::<Vec<_>>()
    );
    let failed: Vec<_> = verdicts
        .iter()
        .filter(|(_, (status, _))| *status != Status::Passed)
        .inspect(|(_, (_, detail))| eprintln!("{detail}"))
        .map(|(id, (status, _))| (id.as_str(), *status))
        .collect();
    assert_eq!(failed, Vec::new());
}
