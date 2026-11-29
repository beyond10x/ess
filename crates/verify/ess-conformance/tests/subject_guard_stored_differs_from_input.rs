//! A command on its own subject row refuses first when a stored field is defined and differs from
//! the field its input names (`when_subject: {all: [defined(ref_id), ref_id != input.ref_id]}`),
//! after a refusal over another stored field (`verdict != Pending`). `File` creates the row with
//! `ref_id` and `verdict` set from its input, and is refused unless the grant its input names holds
//! both the `kind` and the `scope` the input sends; `Give` creates the grant behind an input guard
//! of its own. `Approve` also refuses an Optional delegation no row carries (`when_related`).
//!
//! Synthesis kept only the row the plain witness of `File` leaves (`verdict: Allow`, no `ref_id`):
//! every input chosen toward the guards of `Approve` was sent against a grant arranged for the
//! plain witness, whose `kind` and `scope` it did not hold, and was dropped. So the refusal over
//! `ref_id` and the approval were refused with ESS-SYNTH-003 ("no candidate … satisfies … stored
//! `ref_id,verdict` selecting this branch, over the rows 1 bounded arrangements left").
//!
//! With those rows arranged, the approval's further row — `ref_id` held and sent equal, refuting
//! the mismatch through its comparison alone — was sent naming a delegation no step created, so
//! the interpreter answered `unknown-delegation` where the scenario expects `approved`.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = r"format: ess/27
system: demo
version: v1
domain: demo.approvals
types:
  - {name: demo.approvals.RefId, kind: newtype, of: Uuid}
  - {name: demo.approvals.GrantId, kind: newtype, of: Uuid}
  - {name: demo.approvals.DelegationId, kind: newtype, of: Uuid}
  - name: demo.approvals.Verdict
    kind: enum
    variants: [Allow, Deny, Pending]
  - name: demo.approvals.Kind
    kind: enum
    variants: [Read, Search, Edit, Execute, Network, Spawn, Message, Plan, Delete, Other]
entities:
  - name: demo.approvals.Delegation
    identity: {name: delegation_id, type: demo.approvals.DelegationId}
    fields:
      - {name: active, type: Boolean}
    lifecycle:
      initial: Live
      states: [Live]
      terminal: [Live]
  - name: demo.approvals.Grant
    identity: {name: grant_id, type: demo.approvals.GrantId}
    fields:
      - {name: kind, type: demo.approvals.Kind}
      - {name: scope, type: String}
      - {name: expires_at, type: Timestamp}
      - {name: granted_at, type: Timestamp}
      - {name: effect, type: demo.approvals.Verdict}
    lifecycle:
      initial: Active
      states: [Active]
      terminal: [Active]
  - name: demo.approvals.Request
    identity: {name: request_id, type: Uuid}
    fields:
      - {name: kind, type: demo.approvals.Kind}
      - {name: scope, type: String}
      - {name: verdict, type: demo.approvals.Verdict}
      - {name: ref_id, type: Optional<demo.approvals.RefId>}
    lifecycle:
      initial: Open
      states: [Open, Approved]
      terminal: [Approved]
      transitions:
        - {name: approve, from: [Open], to: Approved}
errors:
  - name: demo.approvals.Expired
    fields: []
  - name: demo.approvals.NoGrant
    fields: []
  - name: demo.approvals.NotPending
    fields: []
  - name: demo.approvals.RefMismatch
    fields: []
  - name: demo.approvals.UnknownDelegation
    fields: []
events:
  - name: demo.approvals.Delegated
    fields:
      - {name: delegation_id, type: demo.approvals.DelegationId}
  - name: demo.approvals.Granted
    fields:
      - {name: grant_id, type: demo.approvals.GrantId}
  - name: demo.approvals.Filed
    fields:
      - {name: request_id, type: Uuid}
  - name: demo.approvals.Approved
    fields:
      - {name: ref_id, type: Optional<demo.approvals.RefId>}
commands:
  - name: demo.approvals.Delegate
    input:
      - {name: active, type: Boolean}
    outcomes:
      - name: delegated
        creates: demo.approvals.Delegation
        instance: delegation_id
        sets: {active: input.active}
        emits: [demo.approvals.Delegated]
        payload:
          demo.approvals.Delegated:
            delegation_id: {generated: true}
  - name: demo.approvals.Give
    input:
      - {name: kind, type: demo.approvals.Kind}
      - {name: scope, type: String}
      - {name: expires_at, type: Timestamp}
      - {name: effect, type: demo.approvals.Verdict}
      - {name: at, type: Timestamp}
    outcomes:
      - name: already-expired
        when: expires_at <= at
        error: demo.approvals.Expired
      - name: granted
        creates: demo.approvals.Grant
        instance: grant_id
        sets:
          kind: input.kind
          scope: input.scope
          expires_at: input.expires_at
          granted_at: input.at
          effect: input.effect
        emits: [demo.approvals.Granted]
        payload:
          demo.approvals.Granted:
            grant_id: {generated: true}
  - name: demo.approvals.File
    input:
      - {name: grant_id, type: demo.approvals.GrantId}
      - {name: kind, type: demo.approvals.Kind}
      - {name: scope, type: String}
      - {name: verdict, type: demo.approvals.Verdict}
      - {name: ref_id, type: Optional<demo.approvals.RefId>}
    outcomes:
      - name: no-grant
        when_related: {via: input.grant_id, exists: false}
        error: demo.approvals.NoGrant
      - name: grant-does-not-cover
        when_related: {via: input.grant_id, predicate: {any: [kind != input.kind, scope != input.scope]}}
        error: demo.approvals.NoGrant
      - name: filed
        creates: demo.approvals.Request
        instance: request_id
        sets:
          kind: input.kind
          scope: input.scope
          verdict: input.verdict
          ref_id: input.ref_id
        emits: [demo.approvals.Filed]
        payload:
          demo.approvals.Filed:
            request_id: {generated: true}
  - name: demo.approvals.Approve
    input:
      - {name: request_id, type: Uuid}
      - {name: delegation, type: Optional<demo.approvals.DelegationId>}
      - {name: ref_id, type: Optional<demo.approvals.RefId>}
    outcomes:
      - name: not-pending
        when_subject: {predicate: verdict != Pending}
        error: demo.approvals.NotPending
      - name: ref-mismatch
        when_subject: {predicate: {all: [defined(ref_id), ref_id != input.ref_id]}}
        error: demo.approvals.RefMismatch
      - name: unknown-delegation
        when_related: {via: input.delegation, exists: false}
        error: demo.approvals.UnknownDelegation
      - name: approved
        moves: demo.approvals.Request.approve
        instance: request_id
        emits: [demo.approvals.Approved]
        payload:
          demo.approvals.Approved:
            ref_id: input.ref_id
views:
  - name: demo.approvals.Requests
    source: demo.approvals.Request
    consistency: read_your_writes
    fields:
      - {name: request_id, type: Uuid}
      - {name: state, type: demo.approvals.Request.State}
      - {name: verdict, type: demo.approvals.Verdict}
      - {name: ref_id, type: Optional<demo.approvals.RefId>}
";

const WRITTEN: [&str; 5] = [
    "demo.approvals.Approve/outcome/not-pending",
    "demo.approvals.Approve/outcome/ref-mismatch",
    "demo.approvals.Approve/outcome/unknown-delegation",
    "demo.approvals.Approve/outcome/approved",
    "demo.approvals.Request/transition/approve/by/demo.approvals.Approve/approved",
];

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("approvals.yaml"), raw)])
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

/// The refusal over the stored field, the refusal before it and the approval are each written,
/// nothing about `Approve` is refused for want of a row, and every scenario passes against the
/// model itself.
#[test]
fn a_stored_field_that_differs_from_the_input_is_arranged() {
    let synthesis = synthesize(&ir(MODEL));
    let refused: Vec<String> = synthesis
        .refusals
        .iter()
        .map(ToString::to_string)
        .filter(|refusal| refusal.contains("ESS-SYNTH-003") || refusal.contains("ESS-SYNTH-004"))
        .collect();
    assert_eq!(refused, Vec::<String>::new());
    let verdicts = verdicts(&synthesis.suite, ir(MODEL));
    for id in WRITTEN {
        assert!(
            verdicts.contains_key(id),
            "{id} is written: {:?}",
            verdicts.keys().collect::<Vec<_>>()
        );
    }
    let failed: Vec<_> = verdicts
        .iter()
        .filter(|(_, (status, _))| *status != Status::Passed)
        .inspect(|(_, (_, detail))| eprintln!("{detail}"))
        .map(|(id, (status, _))| (id.as_str(), *status))
        .collect();
    assert_eq!(failed, Vec::new());
}
