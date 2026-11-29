//! `DefineLink` refuses a link whose gateway serves another region than the one the input names
//! (`region-not-served`: the gateway's stored `region_id` differs from `input.region_id`), beside
//! `exists: false` guards on both the gateway and the region the input names. `OpenGateway`
//! creates a gateway for a region that must exist.
//!
//! Synthesis arranged no gateway whose `region_id` is the region the input names, so `defined`
//! and `region-not-served` were refused (ESS-SYNTH-003), and with `defined` every scenario of a
//! link (ESS-SYNTH-004).

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/related-field-equals-input.yaml");

const WRITTEN: [&str; 5] = [
    "demo.links.DefineLink/outcome/defined",
    "demo.links.DefineLink/outcome/region-not-served",
    "demo.links.DefineLink/outcome/unknown-region",
    "demo.links.RetireLink/outcome/retired",
    "demo.links.Link/transition/retire/by/demo.links.RetireLink/retired",
];

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("links.yaml"), raw)])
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

/// The gateway `DefineLink` is sent for serves the region its input names, so both branches over
/// the gateway's field and every scenario of a link are written, and each passes against the
/// model itself.
#[test]
fn a_related_field_equal_to_an_input_is_arranged() {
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
