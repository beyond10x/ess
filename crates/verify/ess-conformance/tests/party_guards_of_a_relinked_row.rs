//! `Drop` reads the line a note's stored `line_id` names, so synthesis arranges a line that selects
//! the branch and points the note at it by rewriting the `Post` that created the note. `Post`
//! relates the line its input names to two other inputs before storing it (`sender-not-a-party`,
//! `recipient-not-a-party`), so the rewritten `Post` could be refused where the arranged line does
//! not hold its parties. Here it holds them: the caller opened the line, so `party_a` is the
//! caller's party, and `Post` is sent from and to that same party. The rewritten `Post` is accepted
//! and `Drop` keeps its scenarios.
//!
//! `MoveTag` has the same shape where the rewrite is refused: `PlaceTag` refuses a closed shelf and
//! a slot the shelf does not hold, and the shelf arranged for `MoveTag` is closed or holds other
//! slots. Those scenarios stay refused.
//!
//! Every scenario synthesis writes passes against the model it was synthesized from.

use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::synthesize::synthesize;
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

const MODEL: &str = include_str!("fixtures/party-guards-of-a-relinked-row.yaml");

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("lines.yaml"), raw)])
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

/// The note is pointed at a line the caller opened, which holds the parties `Post` names, so
/// `Drop`'s branches keep their scenarios, and each passes.
#[test]
fn a_relinked_row_holding_the_related_inputs_keeps_its_scenarios() {
    let synthesis = synthesize(&ir(MODEL));
    let verdicts = verdicts(&synthesis.suite, ir(MODEL));
    for kept in [
        "demo.lines.Drop/outcome/dropped",
        "demo.lines.Drop/outcome/kept-line",
        "demo.lines.Note/transition/drop/by/demo.lines.Drop/dropped",
    ] {
        let verdict = verdicts.get(kept).map(|(status, _)| *status);
        assert_eq!(
            verdict,
            Some(Status::Passed),
            "{kept} is written and passes: {:#?}",
            synthesis
                .refusals
                .iter()
                .map(ToString::to_string)
                .filter(|text| text.contains("Drop"))
                .collect::<Vec<_>>()
        );
    }
}

/// A shelf the rewritten `PlaceTag` would refuse is never linked: `MoveTag`'s scenarios stay
/// refused, and no written scenario fails.
#[test]
fn a_relinked_row_the_creating_act_refuses_stays_refused() {
    let synthesis = synthesize(&ir(MODEL));
    let verdicts = verdicts(&synthesis.suite, ir(MODEL));
    let failed: Vec<_> = verdicts
        .iter()
        .filter(|(_, (status, _))| *status != Status::Passed)
        .inspect(|(_, (_, detail))| eprintln!("{detail}"))
        .map(|(id, (status, _))| (id.as_str(), *status))
        .collect();
    assert_eq!(failed, Vec::new());
    for refused in [
        "demo.lines.MoveTag/outcome/moved",
        "demo.lines.MoveTag/outcome/shelf-closed",
    ] {
        assert!(
            !verdicts.contains_key(refused),
            "{refused} is written although the rewritten `PlaceTag` is refused"
        );
    }
}

/// No refusal of the model is the precedence alarm `ESS-SYNTH-019`, whose help calls it a defect in
/// ess, or `ESS-SYNTH-026`: no row here is created under a minted identity a literal is compared
/// with, so every refusal is one the model's own guards explain (0.99.16).
#[test]
fn no_refusal_is_a_precedence_alarm_or_a_minted_identity_comparison() {
    let synthesis = synthesize(&ir(MODEL));
    let alarms: Vec<String> = synthesis
        .refusals
        .iter()
        .filter(|refusal| {
            ["ESS-SYNTH-019", "ESS-SYNTH-026"].contains(&refusal.code().to_string().as_str())
        })
        .map(ToString::to_string)
        .collect();
    assert_eq!(alarms, Vec::<String>::new());
}
