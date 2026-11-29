//! A branch of `Submit` compares a stored field of the plan its input names with another input
//! (`plan-of-other-area`: `area_id != input.area_id`). The plan's `area_id` is a literal, the one
//! `CreatePlan` accepts from its caller (`area_id != caller.area_id`), and the area `Submit` names
//! must exist, so it is sent as the area `OpenArea` mints while the scenario runs. A minted identity
//! is never a literal the suite writes, so that branch answers first, and a scenario that expects
//! `Submit` to answer `requested` for that pair is one the model itself refuses.
//!
//! `HoldSlot` has the same shape over a list: the site it names must exist, so it is sent as the
//! site `DeclareSite` created, whose identity is the literal that step was sent, and the plan's
//! `sites` are the literals its creation was sent, which do not hold it (`site-not-in-plan`).
//!
//! Synthesis must not write such a scenario: every scenario it writes passes against the model it
//! was synthesized from, and the one it cannot write is refused naming the branch that answers
//! first.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/minted-identity-beside-a-stored-literal.yaml");

const REQUESTED: &str = "demo.plans.Submit/outcome/requested";
const HELD: &str = "demo.plans.HoldSlot/outcome/held";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("plans.yaml"), raw)])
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

/// Every scenario synthesis writes for the model passes against the model itself, and the
/// refusals that are reachable keep their scenarios.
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
    for kept in [
        "demo.plans.Submit/outcome/plan-of-other-area",
        "demo.plans.Submit/outcome/unknown-area",
        "demo.plans.Submit/outcome/unknown-plan",
        "demo.plans.CreatePlan/outcome/created",
        "demo.plans.HoldSlot/outcome/site-not-in-plan",
        "demo.plans.HoldSlot/outcome/unknown-site",
    ] {
        assert!(
            verdicts.contains_key(kept),
            "{kept} keeps its scenario: {:?}",
            verdicts.keys().collect::<Vec<_>>()
        );
    }
}

/// The branch no arrangement reaches is refused, naming the branch that answers first and the
/// minted identity it is decided over.
#[test]
fn the_unreachable_branch_is_refused_naming_the_branch_first() {
    let synthesis = synthesize(&ir(MODEL));
    assert!(
        !synthesis
            .suite
            .scenarios
            .keys()
            .any(|id| id.to_string() == REQUESTED),
        "{REQUESTED} is written although the plan's area is a literal and the area sent is minted"
    );
    let refusals: Vec<String> = synthesis
        .refusals
        .iter()
        .map(ToString::to_string)
        .filter(|text| text.contains("Submit/requested"))
        .collect();
    assert_eq!(refusals.len(), 1, "{:#?}", synthesis.refusals);
    assert!(
        refusals[0].contains("plan-of-other-area") && refusals[0].contains("<minted identity>"),
        "the refusal names the branch answering first and the minted input: {}",
        refusals[0]
    );
    assert_minted_identity_refusal(
        &refusals[0],
        "`area_id` and `plan_id` are sent as an identity",
    );
}

/// The slot no arrangement reaches is refused too, naming the branch over the plan's list that
/// answers first.
#[test]
fn the_unreachable_slot_is_refused_naming_the_list_branch() {
    let synthesis = synthesize(&ir(MODEL));
    assert!(
        !synthesis
            .suite
            .scenarios
            .keys()
            .any(|id| id.to_string() == HELD),
        "{HELD} is written although the site sent is not among the plan's sites"
    );
    let refusals: Vec<String> = synthesis
        .refusals
        .iter()
        .map(ToString::to_string)
        .filter(|text| text.contains("HoldSlot/held"))
        .collect();
    assert_eq!(refusals.len(), 1, "{:#?}", synthesis.refusals);
    assert!(
        refusals[0].contains("site-not-in-plan"),
        "the refusal names the branch answering first: {}",
        refusals[0]
    );
    assert_minted_identity_refusal(&refusals[0], "`plan_id` is sent as an identity");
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
