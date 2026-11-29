//! `WakePool` refuses `when_subject: {predicate: rule.highest < 1}` first, then selects its branches
//! by the held state (`waking` in `Asleep`, `already` in `Waking` or `Awake`), and a group adds the
//! external refusal `over-quota`. The held-state branches answer before every external branch,
//! whatever the declaration order, so a forced `over-quota` answers only on a row no held-state
//! branch selects: one in `Retired`.
//!
//! A `when_subject:` sibling sends the external branch through the stored-row witness search,
//! which checked the siblings with a stored guard and passed every `when_subject_state:` sibling
//! by: it arranged the pool in `Awake`, its creation's state, and every target answered `already`.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/external-beside-held-state-and-subject-guard.yaml");

const OVER_QUOTA: &str = "demo.pool.WakePool/outcome/over-quota";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("pool.yaml"), raw)])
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

/// Every scenario synthesis writes for the model passes against the model itself, the forced
/// external refusal among them.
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
        verdicts.contains_key(OVER_QUOTA),
        "{OVER_QUOTA} keeps its scenario: {:?}",
        verdicts.keys().collect::<Vec<_>>()
    );
}

/// The forced refusal is sent for a pool moved to `Retired`, the one state no held-state branch
/// selects.
#[test]
fn the_forced_refusal_is_sent_for_a_row_no_held_state_branch_selects() {
    let synthesis = synthesize(&ir(MODEL));
    let scenario = synthesis
        .suite
        .scenarios
        .iter()
        .find(|(id, _)| id.to_string() == OVER_QUOTA)
        .map_or_else(
            || panic!("{OVER_QUOTA} is written"),
            |(_, scenario)| scenario,
        );
    let steps = serde_json::to_string(&scenario.steps).unwrap_or_else(|error| panic!("{error}"));
    assert!(
        steps.contains(r#""outcome":{"command":"demo.pool.RetirePool","outcome":"retired"}"#),
        "the pool is retired before the forced send: {steps}"
    );
}
