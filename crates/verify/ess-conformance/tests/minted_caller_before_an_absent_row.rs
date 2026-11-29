//! `AddDoor` refuses `scope_id != caller.scope_id` first, then `exists: false` over the scope and
//! over an optional box, in a document under the one rule (ess/27): there every `exists: false`
//! answers after the input refusals. The scope exists only as the identity `OpenScope` mints while
//! the scenario runs, and a suite step sends its caller's attributes as literals, so no caller
//! carries that scope (`docs/design/caller-values.md`).
//!
//! The accepting and the closed-scope branches were refused for it as `ESS-SYNTH-026` (0.99.15,
//! 0.99.16); `box-missing` was written, sending the minted scope, because the precedence check
//! skipped every step requiring an `exists: false` branch on a command guarded by a related row,
//! as the order before the one rule read them first. Every target answered `not-callers-scope`.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/minted-caller-before-an-absent-row.yaml");

const BOX_MISSING: &str = "demo.gate.AddDoor/outcome/box-missing";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("gate.yaml"), raw)])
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
        verdicts.contains_key("demo.gate.AddDoor/outcome/not-callers-scope"),
        "the caller's refusal keeps its scenario: {:?}",
        verdicts.keys().collect::<Vec<_>>()
    );
}

/// `box-missing` is refused as its siblings are, `ESS-SYNTH-026`, naming the caller attribute the
/// minted scope is compared with.
#[test]
fn the_absent_row_branch_is_refused_as_a_minted_identity_compared() {
    let synthesis = synthesize(&ir(MODEL));
    assert!(
        !synthesis
            .suite
            .scenarios
            .keys()
            .any(|id| id.to_string() == BOX_MISSING),
        "{BOX_MISSING} is written although no caller can carry the minted scope"
    );
    let refusals: Vec<String> = synthesis
        .refusals
        .iter()
        .map(ToString::to_string)
        .filter(|text| text.contains("AddDoor/box-missing"))
        .collect();
    assert_eq!(refusals.len(), 1, "{:#?}", synthesis.refusals);
    assert!(
        refusals[0].starts_with("refusal[ESS-SYNTH-026]")
            && refusals[0].contains("caller.scope_id")
            && refusals[0].contains("`scope_id` is sent as an identity"),
        "the refusal is a minted identity compared with the caller: {}",
        refusals[0]
    );
}
