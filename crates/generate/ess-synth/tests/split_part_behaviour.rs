//! Generated behaviour decides a guard reading one part of a text cut at a separator (`ess/40`,
//! `docs/design/text-split-part.md`): `split_part(<text>, "<separator>", <position>)`, `str::split`
//! in Rust and `strings.Split` in Go, absent past the parts there are.
//!
//! The model is the conformance fixture: `EnterStep` acts on a unit whose identity carries its
//! plan before the first colon and refuses `other-plan` where `split_part(input.unit_id, ":", 1)`
//! is not the plan the input names; `Tag` refuses `reserved` where the first dotted part of a tag
//! is `sys`. It is emitted, built as its generated network entry point with no hand-written code,
//! and driven over a real socket through the suite the same model synthesizes: every scenario
//! passes. A faulty control that reads the last part instead of the first fails the suite. A part
//! of a computed text stays owed, named by the expression.

#[allow(dead_code)]
mod related_guard_served;
use related_guard_served as related;

use std::path::PathBuf;

use ess_compiler::ir::EssIr;
use ess_synth::{CapabilityKind, SynthesisDisposition, Target};

const FIXTURE: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/text-split-part.yaml");

/// The outcomes whose scenarios read a part.
const OUTCOMES: [&str; 4] = [
    "scoped.stage.EnterStep/outcome/entered",
    "scoped.stage.EnterStep/outcome/other-plan",
    "scoped.stage.Tag/outcome/reserved",
    "scoped.stage.Tag/outcome/tagged",
];

/// The faulty control: each call reads the last part instead of the first.
const LAST_PART: [(&str, &str); 2] = [("\":\", 1)", "\":\", -1)"), ("\".\", 1)", "\".\", -1)")];

/// The fixture, served by one network component accepting every command.
fn text() -> String {
    related::served(FIXTURE, "stage")
}

/// The emitted tree and built entry point of `text` for `target`, every command generated, with
/// the faulty control edited into the emitted behaviour before the build where `faulty`.
fn built(text: &str, target: Target, case: &str, faulty: bool) -> (EssIr, PathBuf, PathBuf) {
    let ir = related::model(text);
    let (root, synthesis) = related::emit(&ir, target, case);
    for command in ir.commands().keys() {
        assert_eq!(
            synthesis
                .plan
                .disposition_of(CapabilityKind::CommandBehavior, &command.to_string()),
            Some(&SynthesisDisposition::Generated),
            "{case}: `{command}` is generated:\n{}",
            synthesis.plan.to_markdown()
        );
    }
    let behaviour = related::behaviour_path(&root, target, "scoped");
    if faulty {
        for (from, to) in LAST_PART {
            related::mutate(&behaviour, from, to);
        }
    }
    let binary = related::build(&root, target, "scoped", "stage", false);
    (ir, root, binary)
}

/// The suite against the generated entry point of `target` passes, and against the faulty
/// control fails.
fn decides_the_part(target: Target, label: &str) {
    let text = text();
    let (ir, root, binary) = built(&text, target, label, false);
    let statuses = related::run(&ir, &binary);
    related::assert_passes(label, &statuses, &OUTCOMES);
    let _ = std::fs::remove_dir_all(&root);

    let faulty = format!("{label}-last-part");
    let (ir, root, binary) = built(&text, target, &faulty, true);
    let statuses = related::run(&ir, &binary);
    related::assert_fails(&faulty, &statuses);
    for command in ["EnterStep", "Tag"] {
        assert!(
            statuses.iter().any(|(id, status)| id.contains(command)
                && *status != ess_conformance::report::Status::Passed),
            "{faulty}: a behaviour reading the last part passes every `{command}` scenario: \
             {statuses:#?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn generated_rust_decides_one_part_of_a_text() {
    decides_the_part(Target::Rust, "split-part-rust");
}

#[test]
fn generated_go_decides_one_part_of_a_text() {
    if !related::go_available() {
        eprintln!("skipped: no Go toolchain");
        return;
    }
    decides_the_part(Target::Go, "split-part-go");
}

#[test]
fn a_part_of_a_computed_text_stays_owed_naming_it() {
    let guard = "split_part(tag, \".\", 1) == \"sys\"";
    let nested = "split_part(split_part(tag, \"/\", -1), \".\", 1) == \"sys\"";
    assert!(FIXTURE.contains(guard), "the fixture holds `{guard}`");
    let ir = related::model(&text().replacen(guard, nested, 1));
    for target in [Target::Rust, Target::Go] {
        let synthesis = ess_synth::synthesize_for(&ir, target).expect("the model synthesizes");
        match synthesis
            .plan
            .disposition_of(CapabilityKind::CommandBehavior, "scoped.stage.Tag")
        {
            Some(SynthesisDisposition::Obligation(owed)) => assert!(
                owed.reason
                    .describes()
                    .contains("split_part(split_part(tag, \"/\", -1), \".\", 1)"),
                "{target:?}: {}",
                owed.reason.describes()
            ),
            other => panic!("{target:?}: `scoped.stage.Tag` stays owed, not {other:?}"),
        }
    }
}
