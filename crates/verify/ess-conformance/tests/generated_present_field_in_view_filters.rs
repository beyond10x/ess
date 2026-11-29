//! A branch writes `pause_until: {generated: true, present: true}`: the row holds a value the
//! target mints, which no scenario knows, and it is never absent. One view selects rows with
//! `not defined(pause_until)`, another rows with `defined(pause_until)` and `pause_until <= now`.
//!
//! Synthesis read the field as absent after the mint: the scenario of the branch required the row
//! in the first view and out of the second, and a later refusal's scenario, arranged through that
//! branch, snapshotted the row in the first view, where it is not. Every target that mints a value
//! failed them, the model's own interpreter first.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{
    AdmittedSuite, ConformanceSuite, Runner, ScenarioStep, ScenarioValue, ViewExpectation,
};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/generated-present-field-in-view-filters.yaml");

const PAUSING: &str = "demo.crew.RecordLeft/outcome/left-pausing";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("crew.yaml"), raw)])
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

/// Every scenario synthesis writes for the model passes against the model itself, the branch that
/// mints and the refusal arranged through it among them.
#[test]
fn every_written_scenario_passes_against_its_own_model() {
    let synthesis = synthesize(&ir(MODEL));
    let verdicts = verdicts(&synthesis.suite, ir(MODEL));
    let failed: Vec<_> = verdicts
        .iter()
        .filter(|(_, (status, _))| *status != Status::Passed)
        .inspect(|(_, (_, detail))| eprintln!("{detail}"))
        .map(|(id, (status, _))| (id.as_str(), *status))
        .collect();
    assert_eq!(failed, Vec::new());
    for kept in [PAUSING, "demo.crew.RecordLeft/outcome/empty"] {
        assert!(
            verdicts.contains_key(kept),
            "{kept} keeps its scenario: {:?}",
            verdicts.keys().collect::<Vec<_>>()
        );
    }
}

/// The minting branch's scenario still says where the row is: out of the view that selects the
/// field absent. A view whose filter reads the minted value itself is not claimed either way.
#[test]
fn the_minting_branch_requires_the_row_out_of_the_absent_view() {
    let synthesis = synthesize(&ir(MODEL));
    let scenario = synthesis
        .suite
        .scenarios
        .iter()
        .find(|(id, _)| id.to_string() == PAUSING)
        .map_or_else(|| panic!("{PAUSING} is written"), |(_, scenario)| scenario);
    let claims = |view: &str| -> Vec<&ViewExpectation> {
        scenario
            .steps
            .iter()
            .filter_map(|step| match step {
                ScenarioStep::ExpectView {
                    view: read,
                    expectation,
                } if read.to_string() == view => Some(expectation),
                _ => None,
            })
            .collect()
    };
    let below = claims("demo.crew.CrewsBelowWanted");
    assert!(
        below.iter().any(|claim| matches!(
            claim,
            ViewExpectation::Excludes { fields }
                if matches!(fields.get("crew_id"), Some(ScenarioValue::Instance { .. }))
        )),
        "the row is required out of the view selecting the field absent: {below:#?}"
    );
    assert!(
        !below
            .iter()
            .any(|claim| matches!(claim, ViewExpectation::Contains { .. })),
        "no claim puts the row in the view selecting the field absent: {below:#?}"
    );
    let due = claims("demo.crew.PausesDue");
    assert!(
        !due.iter()
            .any(|claim| matches!(claim, ViewExpectation::Excludes { .. })),
        "the view ordering the minted value against now is not claimed: {due:#?}"
    );
}
