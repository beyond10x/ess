//! Only a command or view that can observe a one-time value gets a disclosure cell
//! (`docs/design/one-time-response-values.md`, "Which follow-ups can observe a value").
//!
//! The model issues a secret with a key. `LabelKey` updates the key, `WriteNote` reads a key row
//! through its related guard, and the view `Keys` projects keys: each can observe the value. The
//! shelf commands and the view `Shelves` never touch a key: before the rule each of them got a
//! follow-up and a read cell, written or refused, and the synthesis paid for every one.
use ess_compiler::{resolve::compile, source::SourceMap, EssIr};
use ess_conformance::{report::Status, ScenarioId};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};
use std::collections::BTreeSet;

const MODEL: &str = include_str!("fixtures/one-time-observers/model.yaml");

fn model(text: &str) -> EssIr {
    let spec = Specification::assemble([(
        Source::new("system.yaml"),
        RawSpecFile::parse(text).unwrap(),
    )])
    .unwrap();
    compile(&spec, &SourceMap::new()).unwrap()
}

/// The command or view a disclosure cell follows the origin with, from its id:
/// `<origin>/disclosure/<outcome>/<field>/<aspect>/<name>/…/as/…`, or `None` for the origin's own
/// origin, retry and rotation cells.
fn followed_by(id: &ScenarioId) -> Option<String> {
    let ScenarioId::Disclosure { .. } = id else {
        return None;
    };
    let text = id.to_string();
    let parts: Vec<&str> = text.split('/').collect();
    match parts.get(4) {
        Some(&("command" | "denied" | "read")) => parts.get(5).map(|name| (*name).to_owned()),
        _ => None,
    }
}

#[test]
fn a_command_or_view_that_cannot_observe_the_value_gets_no_disclosure_cell() {
    let ir = model(MODEL);
    let synthesis = ess_conformance::synthesize(&ir);

    let written: Vec<&ScenarioId> = synthesis
        .suite
        .scenarios
        .keys()
        .filter(|id| matches!(id, ScenarioId::Disclosure { .. }))
        .collect();
    let refused: Vec<&ScenarioId> = synthesis
        .refusals
        .iter()
        .filter_map(|refusal| refusal.scenario.as_ref())
        .filter(|id| matches!(id, ScenarioId::Disclosure { .. }))
        .collect();
    let followed: BTreeSet<String> = written
        .iter()
        .chain(&refused)
        .filter_map(|id| followed_by(id))
        .collect();
    let expected: BTreeSet<String> = [
        "vault.api.IssueKey",
        "vault.api.Keys",
        "vault.api.LabelKey",
        "vault.api.WriteNote",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(
        followed, expected,
        "cells written: {written:#?}\ncells refused: {refused:#?}"
    );

    // Every branch of a command that can observe the value keeps its cell, written or refused.
    for branch in [
        "IssueKey/issued",
        "LabelKey/unknown",
        "LabelKey/labelled",
        "WriteNote/unknown-key",
        "WriteNote/written",
    ] {
        let suffix = format!("/command/vault.api.{branch}/as/anonymous");
        assert!(
            written
                .iter()
                .chain(&refused)
                .any(|id| id.to_string().ends_with(&suffix)),
            "no cell for {branch}: {written:#?}"
        );
    }
    assert_eq!(
        (written.len(), refused.len()),
        (8, 1),
        "cells written: {written:#?}\ncells refused: {refused:#?}"
    );

    let admitted = ess_conformance::AdmittedSuite::from_suite(&synthesis.suite).unwrap();
    let target = ess_conformance::interpret::Interpreted::for_model(ir.clone());
    let report = ess_conformance::Runner::for_suite(admitted.suite())
        .run_admitted(&admitted, &target)
        .into_report();
    let failed: Vec<_> = report
        .scenarios
        .iter()
        .filter(|scenario| scenario.status != Status::Passed)
        .map(|scenario| (scenario.scenario.to_string(), scenario.status))
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
}
