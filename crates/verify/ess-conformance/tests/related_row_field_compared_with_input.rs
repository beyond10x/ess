//! A related row's field compared with an input, on a row the creating run arranges beside
//! another it reads: `PostNote` refuses `not-the-delegate` where `delegate != input.poster` on the
//! grant `input.grant_id` names, and reads the board `input.board_id` names too, whose creator
//! `OpenBoard` reads an `Optional` grant of its own.
//!
//! With that guard, synthesis arranged no posted note: `PostNote/posted` and every scenario that
//! archives a note were refused as reached by no input (ESS-SYNTH-004), and removing the guard
//! brought them back. Written `all: [defined(input.poster), delegate != input.poster]`, the
//! scenarios came back and failed on the interpreter: the note was posted for a grant whose
//! delegate is not the poster.
//!
//! `tests/fixtures/related-row-field-compared-with-input.yaml` is the brand-free reproduction.

use std::collections::BTreeMap;

use ess_compiler::ir::EssIr;
use ess_compiler::{resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::{synthesize::Synthesis, AdmittedSuite, Runner};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;

const MODEL: &str = include_str!("fixtures/related-row-field-compared-with-input.yaml");
const GUARD: &str = "          predicate: delegate != input.poster\n";

/// The scenarios a posted note is owed: its own, and each that arranges one to archive.
const POSTED: [&str; 5] = [
    "proxy.p.PostNote/outcome/posted",
    "proxy.p.PostNote/outcome/poster-unnamed",
    "proxy.p.ArchiveNote/outcome/archived",
    "proxy.p.Note/transition/archive/by/proxy.p.ArchiveNote/archived",
    "proxy.p.Note/state/Archived/refuses/proxy.p.ArchiveNote",
];

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(
        Source::new("related-row-field-compared-with-input.yaml"),
        raw,
    )])
    .unwrap_or_else(|errors| panic!("{errors}\n{text}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

/// The model with `not-the-delegate`'s predicate replaced by `guard`, or the branch dropped where
/// `guard` is `None`.
fn guarded(guard: Option<&str>) -> String {
    let out = match guard {
        Some(guard) => MODEL.replace(GUARD, &format!("          predicate: {guard}\n")),
        None => MODEL.replace(
            &format!(
                "      - name: not-the-delegate\n        when_related:\n          via: \
                 input.grant_id\n{GUARD}        error: proxy.p.NotTheDelegate\n"
            ),
            "",
        ),
    };
    assert_ne!(out, MODEL, "the fixture writes `{GUARD}`");
    out
}

/// Each scenario `text` synthesizes, run against its own interpreter, and the refusals.
fn synthesized(text: &str) -> (BTreeMap<String, Status>, Vec<String>) {
    let model = ir(text);
    let result = ess_conformance::synthesize::synthesize(&model);
    (statuses(&result, &model), refused(&result))
}

fn refused(result: &Synthesis) -> Vec<String> {
    result
        .refusals
        .iter()
        .map(|refusal| {
            format!(
                "{:?} {}: {}",
                refusal.scenario.as_ref().map(ToString::to_string),
                refusal.cause.code(),
                refusal.cause
            )
        })
        .collect()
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

fn not_passed(ran: &BTreeMap<String, Status>) -> Vec<(&String, &Status)> {
    ran.iter()
        .filter(|(_, status)| **status != Status::Passed)
        .collect()
}

#[test]
fn a_posted_note_is_arranged_beside_a_guard_comparing_the_grant_with_the_poster() {
    let (ran, refused) = synthesized(MODEL);
    let missing: Vec<_> = POSTED.iter().filter(|id| !ran.contains_key(**id)).collect();
    assert!(missing.is_empty(), "{missing:#?}\n{refused:#?}");
    assert!(
        ran.contains_key("proxy.p.PostNote/outcome/not-the-delegate"),
        "{:#?}",
        ran.keys().collect::<Vec<_>>()
    );
    let failed = not_passed(&ran);
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn the_guard_costs_no_scenario_the_model_without_it_has() {
    let (with, _) = synthesized(MODEL);
    let (without, _) = synthesized(&guarded(None));
    let lost: Vec<_> = without
        .keys()
        .filter(|id| !with.contains_key(*id))
        .collect();
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn a_guard_reading_the_poster_only_where_one_is_sent_passes_every_scenario() {
    let (ran, refused) = synthesized(&guarded(Some(
        "{all: [defined(input.poster), delegate != input.poster]}",
    )));
    let missing: Vec<_> = POSTED.iter().filter(|id| !ran.contains_key(**id)).collect();
    assert!(missing.is_empty(), "{missing:#?}\n{refused:#?}");
    let failed = not_passed(&ran);
    assert!(failed.is_empty(), "{failed:#?}");
}
