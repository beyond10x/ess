//! A guard compares an input with a caller attribute (`tenant_id != caller.tenant_id`), and the only
//! value of that input that reaches the accepting branch is an identity the target mints while the
//! scenario runs: the tenant `CreateTenant` creates. A suite step sends its caller's attributes as
//! literals (`docs/design/caller-values.md`, "Authored scenarios"), so no caller can carry that
//! identity, and a scenario that expects `AddMember` to answer `added` for it is one the model
//! itself refuses with `not-callers-tenant`.
//!
//! Synthesis must not write such a scenario: every scenario it writes passes against the model it
//! was synthesized from, and a branch it cannot reach is refused with a reason that names the caller.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/caller-tenant-of-a-created-row.yaml");

const ADDED: &str = "demo.tenancy.AddMember/outcome/added";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("tenancy.yaml"), raw)])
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

/// Every scenario synthesis writes for the model passes against the model itself.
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
        verdicts.contains_key("demo.tenancy.AddMember/outcome/not-callers-tenant"),
        "the caller's refusal keeps its scenario: {:?}",
        verdicts.keys().collect::<Vec<_>>()
    );
}

/// The accepting branch is refused, and the refusal names the caller attribute no literal can
/// carry.
#[test]
fn the_unreachable_branch_is_refused_naming_the_caller() {
    let synthesis = synthesize(&ir(MODEL));
    assert!(
        !synthesis
            .suite
            .scenarios
            .keys()
            .any(|id| id.to_string() == ADDED),
        "{ADDED} is written although no caller can carry the minted tenant"
    );
    let refusals: Vec<String> = synthesis
        .refusals
        .iter()
        .map(ToString::to_string)
        .filter(|text| text.contains("AddMember/added"))
        .collect();
    assert_eq!(refusals.len(), 1, "{:#?}", synthesis.refusals);
    assert!(
        refusals[0].contains("caller.tenant_id"),
        "the refusal names the caller attribute: {}",
        refusals[0]
    );
    assert_minted_identity_refusal(&refusals[0], "`tenant_id` is sent as an identity");
}

/// The refusal is `ESS-SYNTH-026`, a guard comparing a minted identity with a literal of the suite,
/// and not `ESS-SYNTH-019`, whose help calls the refusal a defect in ess: the specification is
/// sound, and the help names what its author can do (0.99.16).
fn assert_minted_identity_refusal(refusal: &str, minted: &str) {
    assert!(
        refusal.starts_with("refusal[ESS-SYNTH-026]"),
        "the refusal has its own code: {refusal}"
    );
    assert!(
        refusal.contains(minted),
        "the refusal names the minted input ({minted}): {refusal}"
    );
    assert!(
        refusal.contains("help: no literal of the suite equals an identity the target mints")
            && refusal.contains("authored scenario (ess-scenario/5)")
            && !refusal.contains("defect in ess"),
        "the help names the author's repair: {refusal}"
    );
}
