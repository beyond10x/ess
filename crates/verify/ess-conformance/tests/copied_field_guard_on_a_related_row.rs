//! `RequestGrant` refuses a space that does not exist (`unknown-space`, a `when_related:` guard) and
//! otherwise creates a grant that copies the space's `mode` (`{related: {via: input.space_id,
//! field: mode}}`). `Submit` refuses a draft under a grant whose copied `mode` is `ReadOnly`.
//!
//! Synthesis arranged the grant through the related-row search, which checks the space exists but
//! leaves the copied `mode` undetermined, and searched for a copy only where the creating command
//! has no related-row guard. So no grant was arranged for `Submit` at all: `submitted`,
//! `read-only` and `not-active` were refused (ESS-SYNTH-003), and with `submitted` every scenario
//! of a draft (ESS-SYNTH-004).

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/copied-field-guard-on-related-row.yaml");

const WRITTEN: [&str; 5] = [
    "demo.grants.Submit/outcome/submitted",
    "demo.grants.Submit/outcome/read-only",
    "demo.grants.Submit/outcome/not-active",
    "demo.grants.Approve/outcome/approved",
    "demo.grants.Draft/transition/approve/by/demo.grants.Approve/approved",
];

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("grants.yaml"), raw)])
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

/// The grant `Submit` needs is arranged through its space, so the guards over the copied field
/// and every scenario of a draft are written, and each passes against the model itself.
#[test]
fn a_guard_over_a_field_copied_from_a_guarded_related_row_is_arranged() {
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
