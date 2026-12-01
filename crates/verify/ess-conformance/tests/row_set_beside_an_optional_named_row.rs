//! A row-set refusal beside a related row an `Optional` input names: `PostNote` reads the grant
//! `input.grant_id` names (`not-the-delegate: delegate != input.poster`, `grant-not-active:
//! state != Active`) and refuses `not-a-member` over the members of the board, while
//! `poster-unnamed` refuses a send naming a grant without the caller's principal as poster.
//!
//! The input sent beside the grant was chosen anew on the values the grant holds, and the new
//! choice left `grant_id` out, which refutes `poster-unnamed` most simply. The revoked grant stood
//! arranged beside a send naming none, so `grant-not-active` was expected where the interpreter
//! answers `not-a-member`.
//!
//! `tests/fixtures/row-set-beside-an-optional-named-row.yaml` is the brand-free reproduction.

use std::collections::BTreeMap;

use ess_compiler::ir::EssIr;
use ess_compiler::{resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::{synthesize::Synthesis, AdmittedSuite, Runner};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;

const MODEL: &str = include_str!("fixtures/row-set-beside-an-optional-named-row.yaml");

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}"));
    let spec = Specification::assemble([(
        Source::new("row-set-beside-an-optional-named-row.yaml"),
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
fn every_scenario_beside_the_named_grant_passes_on_the_interpreter() {
    let model = ir(MODEL);
    let result = ess_conformance::synthesize::synthesize(&model);
    let ran = statuses(&result, &model);
    let failed: Vec<_> = ran
        .iter()
        .filter(|(_, status)| **status != Status::Passed)
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
    for id in [
        "proxyrs.p.PostNote/outcome/not-the-delegate",
        "proxyrs.p.PostNote/outcome/not-a-member",
        "proxyrs.p.PostNote/outcome/posted",
    ] {
        assert!(
            ran.contains_key(id),
            "{id}: {:#?}",
            ran.keys().collect::<Vec<_>>()
        );
    }
}
