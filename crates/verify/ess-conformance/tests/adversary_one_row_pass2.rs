//! Pass 2 against `story:the-one-row-check-reads-the-instance-its-scenario-bound`.
//!
//! `one_row` decides a filtered view on the second run's row only where that run names the row
//! the scenario's last call addresses (`same_row`); otherwise only views without a filter carry
//! the snapshot, and with none left the scenario is withdrawn.
//!
//! * `create-or-update-stored-fields.yaml` with its one identity view filtered on `call_ref == ""`:
//!   0.94.0 files `reopened` with a one-row snapshot of `seat` read from that view, and the
//!   interpreter passes it. The scenario's last `SignIn` addresses `seat-3`, not the second run's
//!   `seat`, so `same_row` is false, the only view is filtered, and the whole scenario is
//!   withdrawn: a correct check, and the branch's scenario with it, lost.
//! * Over every model the repository holds: an updating branch beside an `unknown_instance:`
//!   creation that is withdrawn for the one-row check, or keeps its scenario without a snapshot from
//!   a filtered read-your-writes identity view, is listed. The default lane synthesizes only the
//!   models that hold such a branch; the slow lane reads every model from the synthesized corpus.

mod support_corpus;

use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{EntityHandle, EssIr, ResolvedCondition, ResolvedEffect, ResolvedInstance};
use ess_compiler::{resolve::compile, source::SourceMap};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::scenario::ConformanceSuite;
use ess_conformance::synthesize::{synthesize, Synthesis};
use ess_conformance::{AdmittedSuite, Runner};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use ess_domain::view::Consistency;

const MODEL: &str = include_str!(
    "../../../specify/ess-compiler/tests/fixtures/create-or-update-stored-fields.yaml"
);

const REOPENED: &str = "demo.desk.SignIn/outcome/reopened";

/// The fixture with its one view of the seats limited to those no call holds.
fn free_seats_only() -> String {
    let out = MODEL
        .replace(
            "  - name: demo.desk.Seats\n",
            "  - name: demo.desk.FreeSeats\n",
        )
        .replace(
            "    consistency: read_your_writes\n",
            "    consistency: read_your_writes\n    filter: call_ref == \"\"\n",
        );
    assert!(
        out.contains("filter: call_ref == \"\"") && out.contains("demo.desk.FreeSeats"),
        "the fixture's view is rewritten"
    );
    out
}

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let mut texts = SourceMap::new();
    texts.insert("model.yaml".to_owned(), text.to_owned());
    let spec = Specification::assemble([(Source::new("model.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}\n{text}"));
    compile(&spec, &texts).unwrap_or_else(|error| panic!("{error:?}"))
}

fn not_passed(ir: EssIr, suite: &ConformanceSuite) -> Vec<String> {
    let admitted = AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}"));
    let results: BTreeMap<String, (Status, Vec<String>)> = Runner::for_suite(admitted.suite())
        .run_admitted(&admitted, &Interpreted::for_model(ir))
        .into_report()
        .scenarios
        .into_iter()
        .map(|result| {
            let diagnostics = result
                .diagnostics()
                .map(|diagnostic| format!("{diagnostic:?}"))
                .collect();
            (result.scenario.to_string(), (result.status, diagnostics))
        })
        .collect();
    results
        .into_iter()
        .filter(|(_, (status, _))| *status != Status::Passed)
        .map(|(id, (status, diagnostics))| format!("{id}: {status:?} {diagnostics:?}"))
        .collect()
}

fn listing(synthesis: &Synthesis, id: &str) -> String {
    let steps = synthesis
        .suite
        .scenarios
        .iter()
        .find(|(key, _)| key.to_string() == id)
        .map_or_else(
            || "(not in the suite)".to_owned(),
            |(_, scenario)| {
                scenario
                    .steps
                    .iter()
                    .map(|step| {
                        serde_json::to_value(step)
                            .expect("a step serializes")
                            .to_string()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            },
        );
    let refused: Vec<String> = synthesis
        .refusals
        .iter()
        .filter(|refusal| {
            refusal
                .scenario
                .as_ref()
                .is_some_and(|scenario| scenario.to_string() == id)
        })
        .map(|refusal| format!("{:?}", refusal.cause))
        .collect();
    format!("{steps}\nrefusals: {refused:?}")
}

#[test]
fn adv2_one_row_filtered_only_view_keeps_the_reopened_check() {
    let model = ir(&free_seats_only());
    let result = synthesize(&model);
    let detail = listing(&result, REOPENED);
    assert!(
        result
            .suite
            .scenarios
            .keys()
            .any(|key| key.to_string() == REOPENED),
        "0.94.0 files `reopened` with a one-row snapshot from FreeSeats and the interpreter passes \
         it; here:\n{detail}"
    );
    let failed: Vec<String> = not_passed(model, &result.suite)
        .into_iter()
        .filter(|line| line.starts_with(&format!("{REOPENED}:")))
        .collect();
    assert_eq!(
        failed,
        Vec::<String>::new(),
        "the scenario of `reopened`:\n{detail}"
    );
}

/// The fixture this file starts from, by the label the repository walk gives it.
const FIXTURE: &str =
    "crates/specify/ess-compiler/tests/fixtures/create-or-update-stored-fields.yaml";

/// The text a refusal of a scenario for the one-row check carries.
const ONE_ROW_CHECK: &str = "one-row check";

/// An updating branch's scenario id, the entity it updates and that entity's identity field.
type Branch = (String, EntityHandle, String);

/// The updating branches beside an `unknown_instance:` creation of one entity: the only branches
/// [`one_row_losses`] reads, so a model without one has no line whatever its suite holds.
fn one_row_branches(ir: &EssIr) -> Vec<Branch> {
    let mut out = Vec::new();
    for command in ir.commands().values() {
        for creating in command.outcomes.iter().filter(|outcome| {
            outcome.condition == ResolvedCondition::UnknownInstance
                && outcome
                    .subject
                    .as_ref()
                    .is_some_and(|subject| subject.effect == ResolvedEffect::Creates)
        }) {
            let entity = &creating.subject.as_ref().expect("filtered").entity;
            let identity = &ir.entity(entity).identity.name;
            for updating in command.outcomes.iter().filter(|outcome| {
                outcome.subject.as_ref().is_some_and(|subject| {
                    &subject.entity == entity
                        && matches!(
                            subject.effect,
                            ResolvedEffect::Moves { .. } | ResolvedEffect::Updates
                        )
                        && matches!(subject.instance, ResolvedInstance::Supplied { .. })
                })
            }) {
                out.push((
                    format!("{}/outcome/{}", command.name, updating.name),
                    entity.clone(),
                    identity.clone(),
                ));
            }
        }
    }
    out
}

/// For each updating branch of `ir` beside an `unknown_instance:` creation ([`one_row_branches`]):
/// a line where its scenario is among `withdrawn`, the scenarios refused for the one-row check,
/// and one per filtered read-your-writes identity view of that entity its scenario in `suite`
/// takes no snapshot from, with the instance its snapshots name.
fn one_row_losses(
    ir: &EssIr,
    suite: &ConformanceSuite,
    withdrawn: &BTreeSet<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (id, entity, identity) in one_row_branches(ir) {
        if withdrawn.contains(&id) {
            out.push(format!("{id}: withdrawn for the one-row check"));
            continue;
        }
        let Some((_, scenario)) = suite
            .scenarios
            .iter()
            .find(|(key, _)| key.to_string() == id)
        else {
            continue;
        };
        let snapped: Vec<(String, String)> = scenario
            .steps
            .iter()
            .map(|step| serde_json::to_value(step).expect("a step serializes"))
            .filter(|step| step["step"] == "snapshot_subject")
            .map(|step| {
                (
                    step["view"].as_str().unwrap_or("?").to_owned(),
                    step["subject"][identity.as_str()]["instance"]
                        .as_str()
                        .unwrap_or("?")
                        .to_owned(),
                )
            })
            .collect();
        for view in ir.views().values().filter(|view| {
            view.source == entity
                && !view.is_aggregate()
                && view.filter.is_some()
                && view.params.is_empty()
                && view.consistency == Consistency::ReadYourWrites
                && view.field(&identity).is_some()
        }) {
            let name = view.name.to_string();
            if !snapped.iter().any(|(snap, _)| *snap == name) {
                out.push(format!(
                    "{id}: no snapshot from filtered {name}; snapshots {snapped:?}"
                ));
            }
        }
    }
    out
}

/// The scenarios `synthesis` refused for the one-row check.
fn withdrawn_by(synthesis: &Synthesis) -> BTreeSet<String> {
    synthesis
        .refusals
        .iter()
        .filter(|refusal| format!("{:?}", refusal.cause).contains(ONE_ROW_CHECK))
        .filter_map(|refusal| refusal.scenario.as_ref().map(ToString::to_string))
        .collect()
}

/// The losses of `synthesis` for the model `ir`, as [`one_row_losses`] lists them.
fn lost_in(ir: &EssIr, synthesis: &Synthesis) -> Vec<String> {
    one_row_losses(ir, &synthesis.suite, &withdrawn_by(synthesis))
}

/// The same check over the models the repository holds that have an updating branch beside an
/// `unknown_instance:` creation, synthesized here: every other model has no line whatever its suite
/// holds (`one_row_branches`), so this is the whole check of the slow-lane walk below without
/// synthesizing the other models, which took 67.8 s and was killed at 95 s on CI.
#[test]
fn adv2_one_row_no_model_with_the_branch_loses_a_one_row_snapshot() {
    let root = support_corpus::root();
    let models = support_corpus::models(&root);
    assert!(models.len() > 100, "the walk reads the repository's models");
    let shaped: Vec<(String, EssIr)> = models
        .into_iter()
        .filter(|(label, _)| !support_corpus::UNAFFORDABLE.contains(&label.as_str()))
        .filter_map(|(label, model)| support_corpus::compiled(model).ok().map(|ir| (label, ir)))
        .filter(|(_, ir)| !one_row_branches(ir).is_empty())
        .collect();
    let labels: Vec<&str> = shaped.iter().map(|(label, _)| label.as_str()).collect();
    assert!(
        labels.contains(&FIXTURE),
        "the walk finds the updating branch beside an `unknown_instance:` creation of the fixture \
         this file starts from; it found them in {labels:?}"
    );
    let lost: Vec<String> = shaped
        .iter()
        .flat_map(|(label, ir)| {
            lost_in(ir, &synthesize(ir))
                .into_iter()
                .map(move |line| format!("{label}: {line}"))
        })
        .collect();
    assert_eq!(lost, Vec::<String>::new());
}

/// Over every model the repository holds, its suite and refusals read from the synthesized corpus
/// (`tests/support_corpus`): synthesizing them all in the test took 67.8 s on CI and was killed at
/// its 95 s override in the 0.99.23 pull request, over the 60 s test budget.
/// [`adv2_one_row_no_model_with_the_branch_loses_a_one_row_snapshot`] keeps the check in the
/// default lane.
#[test]
#[ignore = "slow lane: reads every model's suite from the synthesized corpus"]
fn adv2_one_row_no_repository_model_loses_a_one_row_snapshot() {
    let models = support_corpus::compiled_entries(&|_| true);
    assert!(models.len() > 100, "the walk reads the repository's models");
    assert!(
        models.iter().any(|(entry, _)| entry.label == FIXTURE),
        "the walk reads the fixture this file starts from"
    );
    let panicked: Vec<String> = models
        .iter()
        .filter(|(entry, _)| entry.stage == "PANIC")
        .map(|(entry, _)| format!("{}: synthesis panicked: {:?}", entry.label, entry.panic))
        .collect();
    assert_eq!(panicked, Vec::<String>::new());
    let lost: Vec<String> = models
        .iter()
        .filter_map(|(entry, ir)| entry.suite().map(|suite| (entry, ir, suite)))
        .flat_map(|(entry, ir, suite)| {
            let withdrawn: BTreeSet<String> = entry
                .refusals
                .iter()
                .filter(|refusal| refusal.cause.contains(ONE_ROW_CHECK))
                .filter_map(|refusal| refusal.scenario.clone())
                .collect();
            one_row_losses(ir, &suite, &withdrawn)
                .into_iter()
                .map(move |line| format!("{}: {line}", entry.label))
        })
        .collect();
    assert_eq!(lost, Vec::<String>::new());
}
