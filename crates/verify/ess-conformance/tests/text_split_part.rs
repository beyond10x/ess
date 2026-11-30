//! A guard reading one part of a text cut at a separator is witnessed both ways (`ess/40`,
//! `docs/design/text-split-part.md`).
//!
//! A unit's identity carries its plan before the first colon. `EnterStep` acts on the unit, reads
//! the plan by identity and refuses `other-plan` where `split_part(input.unit_id, ":", 1)` is not
//! the plan the input names; `Tag` refuses `reserved` where the first dotted part of a tag is
//! `sys`. Synthesis arranges the unit under a text of two parts and the plan under its first part
//! for the accepting branch and under another identity for the refusal; it composes a tag around
//! the literal, and a decoy holding it as the second part. The interpreted target passes every
//! scenario; a target that compares the whole text and one that reads the last part fail. The
//! suite is the same document for the Rust, Go and TypeScript runners, and each admits it.
use std::collections::BTreeMap;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::{
    interpret::Interpreted, report::Status, synthesize::synthesize, target::ConformanceTarget,
    AdmittedSuite, ConformanceSuite, Runner, ScenarioStep, ScenarioValue,
};
use ess_domain::{
    spec::{RawSpecFile, Specification},
    system::Source,
};
use ess_primitives::node::Node;

const MODEL: &str = include_str!("fixtures/text-split-part.yaml");
const GUARD: &str = "split_part(input.unit_id, \":\", 1) != input.plan_id";
const TAG_GUARD: &str = "split_part(tag, \".\", 1) == \"sys\"";

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}"));
    let spec = Specification::assemble([(Source::new("scoped.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

fn run<T: ConformanceTarget>(suite: &ConformanceSuite, target: &T) -> BTreeMap<String, String> {
    let admitted = AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}"));
    Runner::for_suite(admitted.suite())
        .run_admitted(&admitted, target)
        .into_report()
        .scenarios
        .into_iter()
        .map(|run| {
            let passed = matches!(run.status, Status::Passed);
            (
                run.scenario.to_string(),
                if passed {
                    "passed".to_owned()
                } else {
                    format!("{:?} {:?}", run.status, run.checks)
                },
            )
        })
        .collect()
}

fn failing(statuses: &BTreeMap<String, String>) -> Vec<&str> {
    statuses
        .iter()
        .filter(|(_, status)| *status != "passed")
        .map(|(id, _)| id.as_str())
        .collect()
}

/// The text a value sends: a literal, or the identity an earlier step of the scenario bound.
fn text(value: Option<&ScenarioValue>, bound: &BTreeMap<String, String>) -> String {
    match value {
        Some(ScenarioValue::Literal {
            value: Node::Text(text),
        }) => text.clone(),
        Some(ScenarioValue::Instance { instance }) => bound
            .get(&instance.to_string())
            .cloned()
            .unwrap_or_else(|| format!("unbound {instance}")),
        other => format!("{other:?}"),
    }
}

/// Every `command` the suite sends, as the texts of `fields`, with the outcome the step after it
/// requires. An instance is read as the identity the command that created it was sent: every
/// creating branch of the model publishes its input identity.
fn sent(suite: &ConformanceSuite, command: &str, fields: &[&str]) -> Vec<(Vec<String>, String)> {
    let mut found: Vec<(Vec<String>, String)> = Vec::new();
    for scenario in suite.scenarios.values() {
        let mut open = false;
        let mut bound: BTreeMap<String, String> = BTreeMap::new();
        let mut last = BTreeMap::new();
        for step in &scenario.steps {
            match step {
                ScenarioStep::CaptureInstance {
                    instance, field, ..
                } => {
                    let identity = text(last.get(field), &bound);
                    bound.insert(instance.to_string(), identity);
                }
                ScenarioStep::ExecuteCommand {
                    command: sent,
                    input,
                    ..
                } => {
                    last.clone_from(input);
                    open = sent.to_string() == command;
                    if open {
                        let values = fields
                            .iter()
                            .map(|field| text(input.get(*field), &bound))
                            .collect();
                        found.push((values, String::new()));
                    }
                }
                ScenarioStep::ExpectOutcome { outcome } if open => {
                    if let Some(last) = found.last_mut() {
                        last.1 = outcome.to_string();
                    }
                    open = false;
                }
                _ => {}
            }
        }
    }
    found
}

#[test]
fn the_part_of_an_identity_is_witnessed_both_ways_and_decided_by_the_interpreted_target() {
    let model = ir(MODEL);
    let text = serde_json::to_string(&model).unwrap();
    assert!(
        text.contains(r#"{"expr":"split_part(input.unit_id, \":\", 1)"}"#),
        "the IR carries the canonical expression: {text}"
    );
    let synthesis = synthesize(&model);
    assert!(synthesis.refusals.is_empty(), "{:#?}", synthesis.refusals);

    // The unit the command acts on is created under a text of two parts, so the part read is not
    // the whole text; the plan is created under its first part for `entered`, and under another
    // identity for `other-plan`.
    let entered = sent(
        &synthesis.suite,
        "scoped.stage.EnterStep",
        &["plan_id", "unit_id"],
    );
    let outcome = |name: &str| format!("scoped.stage.EnterStep/{name}");
    let parts = |text: &str| text.split(':').map(str::to_owned).collect::<Vec<_>>();
    assert!(
        entered.iter().any(|(values, expected)| {
            let unit = parts(&values[1]);
            *expected == outcome("entered")
                && unit.len() == 2
                && unit[0] == values[0]
                && unit[1] != values[0]
        }),
        "`entered` is sent a unit of two parts, the plan first and another value last: {entered:#?}"
    );
    assert!(
        entered.iter().any(|(values, expected)| {
            let unit = parts(&values[1]);
            *expected == outcome("other-plan") && unit.len() == 2 && unit[0] != values[0]
        }),
        "`other-plan` is sent a unit of two parts whose first is another plan: {entered:#?}"
    );

    // An input the command reads is composed around the literal: the refusal on a tag of two
    // parts, `sys` first, and the decoy holding `sys` as its second part accepted.
    let tags = sent(&synthesis.suite, "scoped.stage.Tag", &["tag"]);
    assert!(
        tags.iter().any(|(values, expected)| {
            expected == "scoped.stage.Tag/reserved"
                && values[0].starts_with("sys.")
                && values[0].len() > 4
        }),
        "`reserved` is sent a tag of two parts, `sys` first: {tags:#?}"
    );
    assert!(
        tags.iter()
            .any(|(values, expected)| expected == "scoped.stage.Tag/tagged"
                && values[0].contains(".sys")),
        "`tagged` is sent a tag holding `sys` as another part: {tags:#?}"
    );

    let statuses = run(&synthesis.suite, &Interpreted::for_model(model));
    assert!(failing(&statuses).is_empty(), "{statuses:#?}");

    // A target deciding by the whole text, or by the last part, decides some witness the other way.
    for (fault, guard, tag_guard) in [
        (
            "the whole text",
            "input.unit_id != input.plan_id",
            "tag == \"sys\"",
        ),
        (
            "the last part",
            "split_part(input.unit_id, \":\", -1) != input.plan_id",
            "split_part(tag, \".\", -1) == \"sys\"",
        ),
    ] {
        let faulty = ir(&MODEL.replace(GUARD, guard).replace(TAG_GUARD, tag_guard));
        let statuses = run(&synthesis.suite, &Interpreted::for_model(faulty));
        let failed = failing(&statuses);
        for command in ["EnterStep", "Tag"] {
            assert!(
                failed.iter().any(|id| id.contains(command)),
                "a target reading {fault} passes every `{command}` scenario: {statuses:#?}"
            );
        }
    }

    for (runner, emitted) in [
        (
            "go",
            ess_conformance::go::emit(&synthesis.suite).map(|files| files.len()),
        ),
        (
            "typescript",
            ess_conformance::ts::emit(&synthesis.suite).map(|files| files.len()),
        ),
    ] {
        assert!(
            emitted.is_ok(),
            "the {runner} runner admits the suite: {emitted:?}"
        );
    }
}

/// A predicate over the related row that reads the input naming that row, and the input naming
/// the row the command acts on, is decided on the identities the send carries: the plan's and the
/// unit's as they were created. Before, `entered` was asserted on an input whose `plan_id` equalled
/// its `unit_id`, then sent naming a plan created under another identity, and the model refused
/// it `other-plan`.
#[test]
fn a_predicate_reading_the_input_naming_the_related_row_is_decided_on_the_rows_sent() {
    let model = ir(&MODEL
        .replace(GUARD, "input.unit_id != input.plan_id")
        .replace(TAG_GUARD, "tag == \"sys\""));
    let synthesis = synthesize(&model);
    assert!(synthesis.refusals.is_empty(), "{:#?}", synthesis.refusals);
    let entered = sent(
        &synthesis.suite,
        "scoped.stage.EnterStep",
        &["plan_id", "unit_id"],
    );
    for outcome in ["entered", "other-plan"] {
        assert!(
            entered
                .iter()
                .any(|(_, expected)| *expected == format!("scoped.stage.EnterStep/{outcome}")),
            "`{outcome}` is witnessed: {entered:#?}"
        );
    }
    let statuses = run(&synthesis.suite, &Interpreted::for_model(model));
    assert!(failing(&statuses).is_empty(), "{statuses:#?}");
}
