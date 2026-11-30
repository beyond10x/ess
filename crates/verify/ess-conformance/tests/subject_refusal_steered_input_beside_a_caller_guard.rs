//! An input steered past a refusal over the addressed row, beside a refusal comparing the same
//! input with the caller: `ReadInTurn` refuses `reader-not-the-caller` (`reader != caller.party`)
//! first, then `not-the-recipient` (`when_subject: to != input.reader`), and `unknown-turn` where
//! no turn `input.turn_id` names exists.
//!
//! For `unknown-turn` the reader was steered to the recipient the note holds, so that
//! `not-the-recipient` is refuted, and nothing decided `reader-not-the-caller` on that value: the
//! scenario was sent with a reader other than the caller's party, and the interpreter answered
//! `reader-not-the-caller`.
//!
//! `tests/fixtures/subject-refusal-steered-input-beside-a-caller-guard.yaml` is the brand-free
//! reproduction.

use std::collections::BTreeMap;

use ess_compiler::ir::EssIr;
use ess_compiler::{resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::{synthesize::Synthesis, AdmittedSuite, Runner};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;

const MODEL: &str =
    include_str!("fixtures/subject-refusal-steered-input-beside-a-caller-guard.yaml");

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}"));
    let spec = Specification::assemble([(
        Source::new("subject-refusal-steered-input-beside-a-caller-guard.yaml"),
        raw,
    )])
    .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

fn statuses(result: &Synthesis, target: &EssIr) -> BTreeMap<String, Status> {
    let admitted =
        AdmittedSuite::from_suite(&result.suite).unwrap_or_else(|error| panic!("{error}"));
    Runner::for_suite(admitted.suite())
        .run_admitted(&admitted, &Interpreted::for_model(target.clone()))
        .into_report()
        .scenarios
        .into_iter()
        .map(|run| (run.scenario.to_string(), run.status))
        .collect()
}

#[test]
fn every_scenario_of_reading_in_a_turn_passes_on_the_interpreter() {
    let model = ir(MODEL);
    let result = ess_conformance::synthesize::synthesize(&model);
    let ran = statuses(&result, &model);
    let failed: Vec<_> = ran
        .iter()
        .filter(|(_, status)| **status != Status::Passed)
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
    for id in [
        "inbox.p.ReadInTurn/outcome/reader-not-the-caller",
        "inbox.p.ReadInTurn/outcome/session-not-the-callers",
        "inbox.p.ReadInTurn/outcome/not-the-recipient",
        "inbox.p.ReadInTurn/outcome/unknown",
    ] {
        assert!(
            ran.contains_key(id),
            "{id}: {:#?}",
            ran.keys().collect::<Vec<_>>()
        );
    }
}
