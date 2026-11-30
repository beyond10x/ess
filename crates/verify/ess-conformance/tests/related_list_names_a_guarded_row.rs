//! `Request` refuses a missing tool (`no-tool`), a missing revision (`no-rev`) and a tool the
//! revision's `tools` list does not name (`not-listed`), and otherwise records the call. The list
//! holds identities of tools, and the tool the input names must itself exist.
//!
//! Synthesis arranged the revision with a list of one fresh identity and then sent a tool that is
//! not in it, so `not-listed` answered where the scenario expected `requested`.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/related-list-names-a-guarded-row.yaml");

const REQUESTED: &str = "demo.calls.Request/outcome/requested";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("calls.yaml"), raw)])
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

/// Every scenario synthesis writes for the model passes against the model itself, `requested`
/// among them.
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
    assert!(
        verdicts.contains_key(REQUESTED),
        "{REQUESTED} keeps its scenario: {:?}",
        verdicts.keys().collect::<Vec<_>>()
    );
}

/// The revision `requested` is sent for lists the identity of the tool the call names.
#[test]
fn the_revision_lists_the_tool_the_call_names() {
    let synthesis = synthesize(&ir(MODEL));
    let scenario = synthesis
        .suite
        .scenarios
        .iter()
        .find(|(id, _)| id.to_string() == REQUESTED)
        .map_or_else(
            || panic!("{REQUESTED} is written"),
            |(_, scenario)| scenario,
        );
    let steps = serde_json::to_value(&scenario.steps).unwrap_or_else(|error| panic!("{error}"));
    let steps = steps.as_array().map_or(&[][..], Vec::as_slice);
    let sent = |command: &str| {
        steps
            .iter()
            .find(|step| step["step"] == "execute_command" && step["command"] == command)
            .map_or(serde_json::Value::Null, |step| step["input"].clone())
    };
    // The call names the tool as a captured instance: the identity its creator was sent.
    let instance = sent("demo.calls.Request")["tool_id"]["instance"].clone();
    let captured = steps
        .iter()
        .position(|step| step["step"] == "capture_instance" && step["instance"] == instance)
        .unwrap_or_else(|| panic!("{instance} is captured"));
    let tool = steps[..captured]
        .iter()
        .rev()
        .find(|step| step["step"] == "execute_command")
        .map_or(serde_json::Value::Null, |step| {
            step["input"]["tool_id"]["value"].clone()
        });
    let listed = sent("demo.calls.PublishRev")["tools"]["value"].clone();
    assert!(
        listed.as_array().is_some_and(|tools| tools.contains(&tool)),
        "the revision lists {tool}: {listed}"
    );
}
