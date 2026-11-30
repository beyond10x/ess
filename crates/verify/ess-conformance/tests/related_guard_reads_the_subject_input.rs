//! `Approve` names a change (its subject) and a review. It refuses a review of another change
//! (`other-change`: `change_id != input.change_id`, read through the review the input names) and,
//! after it, a review of another head (`other-head`: `head != input.head`). A review of the change
//! is filed by `File`, which refuses a change that does not exist or holds another head.
//!
//! Synthesis decided `other-head` on a review of another change and an input naming that other
//! change, then sent the input naming the subject it arranged, a change created after the review:
//! the review of another change answered `other-change` first, and the scenario expecting
//! `other-head` failed against the interpreted target. Every scenario written must pass.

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
domain: demo.reviews
types:
  - {name: demo.reviews.ChangeId, kind: newtype, of: Uuid}
  - {name: demo.reviews.ReviewId, kind: newtype, of: Uuid}
entities:
  - name: demo.reviews.Change
    identity: {name: change_id, type: demo.reviews.ChangeId}
    fields:
      - {name: head, type: String}
      - {name: approved_head, type: Optional<String>}
    lifecycle:
      initial: Open
      states: [Open]
      terminal: [Open]
  - name: demo.reviews.Review
    identity: {name: review_id, type: demo.reviews.ReviewId}
    fields:
      - {name: change_id, type: demo.reviews.ChangeId}
      - {name: head, type: String}
    relations:
      - {name: change, kind: references, target: demo.reviews.Change, cardinality: one, via: change_id}
    lifecycle:
      initial: Filed
      states: [Filed]
      terminal: [Filed]
actors:
  - name: demo.reviews.Agent
    may: [demo.reviews.Open, demo.reviews.File, demo.reviews.Approve]
events:
  - name: demo.reviews.Opened
    fields:
      - {name: change_id, type: demo.reviews.ChangeId}
  - name: demo.reviews.Reviewed
    fields:
      - {name: review_id, type: demo.reviews.ReviewId}
  - name: demo.reviews.Approved
    fields:
      - {name: change_id, type: demo.reviews.ChangeId}
errors:
  - name: demo.reviews.UnknownChange
  - name: demo.reviews.UnknownReview
  - name: demo.reviews.StaleHead
  - name: demo.reviews.NotApproving
commands:
  - name: demo.reviews.Open
    input:
      - {name: change_id, type: demo.reviews.ChangeId}
      - {name: head, type: String}
    outcomes:
      - name: opened
        creates: demo.reviews.Change
        instance: change_id
        sets: {head: input.head}
        emits: [demo.reviews.Opened]
        payload:
          demo.reviews.Opened: {change_id: input.change_id}
  - name: demo.reviews.File
    input:
      - {name: review_id, type: demo.reviews.ReviewId}
      - {name: change_id, type: demo.reviews.ChangeId}
      - {name: head, type: String}
    outcomes:
      - name: unknown-change
        when_related: {via: input.change_id, exists: false}
        error: demo.reviews.UnknownChange
      - name: stale-head
        when_related: {via: input.change_id, predicate: head != input.head}
        error: demo.reviews.StaleHead
      - name: filed
        creates: demo.reviews.Review
        instance: review_id
        sets: {change_id: input.change_id, head: input.head}
        emits: [demo.reviews.Reviewed]
        payload:
          demo.reviews.Reviewed: {review_id: input.review_id}
  - name: demo.reviews.Approve
    input:
      - {name: change_id, type: demo.reviews.ChangeId}
      - {name: review_id, type: demo.reviews.ReviewId}
      - {name: head, type: String}
    outcomes:
      - name: unknown-change
        unknown_instance: true
        error: demo.reviews.UnknownChange
      - name: stale-head
        when_subject:
          predicate: head != input.head
        error: demo.reviews.StaleHead
      - name: unknown-review
        when_related: {via: input.review_id, exists: false}
        error: demo.reviews.UnknownReview
      - name: other-change
        when_related: {via: input.review_id, predicate: change_id != input.change_id}
        error: demo.reviews.NotApproving
      - name: other-head
        when_related: {via: input.review_id, predicate: head != input.head}
        error: demo.reviews.NotApproving
      - name: approved
        updates: demo.reviews.Change
        instance: change_id
        sets: {approved_head: input.head}
        emits: [demo.reviews.Approved]
        payload:
          demo.reviews.Approved: {change_id: input.change_id}
";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("reviews.yaml"), raw)])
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

/// A guard over the review comparing it with the input that names the subject is decided on the
/// identity that input is sent with: every scenario written passes against the model itself, and
/// the refusal of a review of another change is among them.
#[test]
fn a_related_row_compared_with_the_subjects_input_is_decided_on_the_subject_sent() {
    let synthesis = synthesize(&ir(MODEL));
    let verdicts = verdicts(&synthesis.suite, ir(MODEL));
    assert!(
        verdicts.contains_key("demo.reviews.Approve/outcome/other-change"),
        "other-change is written: {:?}",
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
