//! Adversary pass 1 against beyond10x/ess#273 (captured identities in event expectations).
//!
//! What the unit's own tests do not say:
//!
//! * a sweep over every model this repository carries, synthesized and run against the reference
//!   interpreter twice — as synthesized, and with the #273 identity comparisons taken out — so a
//!   comparison that fails a correct implementation shows up as a scenario only the first run fails;
//! * the same sweep reading the acceptance statement directly: every event field the outcome fills
//!   from an input that the scenario sent as a captured instance is compared with that instance;
//! * two instances of one entity type in one synthesized scenario (a ticket and its parent ticket),
//!   with faults that swap them;
//! * an authored scenario with two queues, and faults the unit's fixture does not apply (the other
//!   real queue, an Optional identity published as null, a zeroed identity, two identities swapped),
//!   run by the Rust runner and the emitted Go and TypeScript runtimes, each required to fail with
//!   the same check code;
//! * admission of the literal half of an identity-comparing expectation against its own shape.

mod support_corpus;
mod support_versions;

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;

use ess_compiler::ir::{EssIr, ResolvedPayloadValue};
use ess_compiler::resolve::compile;
use ess_compiler::source::SourceMap;
use ess_conformance::authored::{compile as compile_authored, Source};
use ess_conformance::interpret::Interpreted;
use ess_conformance::report::Status;
use ess_conformance::target::*;
use ess_conformance::{
    AdmittedSuite, ConformanceSuite, Runner, ScenarioStep, ScenarioValue, SuiteProvenance,
};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source as SpecSource;
use ess_primitives::node::Node;

const DESK: &str = include_str!("fixtures/captured-identities.yaml");
const TREE: &str = include_str!("fixtures/adversary-273-tree.yaml");
const GO_TARGET: &str = include_str!("fixtures/adversary-273-runtime.go");
const TS_TARGET: &str = include_str!("fixtures/adversary-273-runtime.mjs");

// ---- models ------------------------------------------------------------------------------------

fn assemble(files: Vec<(String, String)>) -> Option<EssIr> {
    let mut sources = SourceMap::new();
    let mut parsed = Vec::new();
    for (label, text) in files {
        let raw = RawSpecFile::parse(&text).ok()?;
        sources.insert(label.clone(), text);
        parsed.push((SpecSource::new(label), raw));
    }
    let spec = Specification::assemble(parsed).ok()?;
    compile(&spec, &sources).ok()
}

fn one(text: &str) -> EssIr {
    assemble(vec![("model.yaml".into(), text.into())]).expect("the model compiles")
}

fn directory(base: &Path) -> Option<EssIr> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut pending = vec![base.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).ok()? {
            let path = entry.ok()?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|it| it == "yaml") {
                found.push(path);
            }
        }
    }
    found.sort();
    assemble(
        found
            .into_iter()
            .map(|path| {
                (
                    path.strip_prefix(base).unwrap().display().to_string(),
                    std::fs::read_to_string(&path).unwrap(),
                )
            })
            .collect(),
    )
}

fn synthesized(ir: &EssIr) -> Option<ConformanceSuite> {
    catch_unwind(AssertUnwindSafe(|| {
        ess_conformance::synthesize::synthesize(ir).suite
    }))
    .ok()
}

fn statuses<T: ConformanceTarget>(
    suite: &ConformanceSuite,
    target: &T,
) -> BTreeMap<String, Status> {
    let admitted = AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}"));
    Runner::for_suite(suite)
        .run_admitted(&admitted, target)
        .into_report()
        .scenarios
        .into_iter()
        .map(|result| (result.scenario.to_string(), result.status))
        .collect()
}

/// The check codes of every failed check per scenario.
fn failed_codes<T: ConformanceTarget>(
    suite: &ConformanceSuite,
    target: &T,
) -> BTreeMap<String, BTreeSet<String>> {
    let admitted = AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}"));
    Runner::for_suite(suite)
        .run_admitted(&admitted, target)
        .into_report()
        .scenarios
        .into_iter()
        .map(|result| {
            let codes = result
                .checks
                .iter()
                .filter(|check| check.status != Status::Passed)
                .map(|check| check.code.to_string())
                .collect();
            (result.scenario.to_string(), codes)
        })
        .collect()
}

fn identity_comparisons(suite: &ConformanceSuite) -> usize {
    suite
        .scenarios
        .values()
        .flat_map(|scenario| &scenario.steps)
        .map(|step| match step {
            ScenarioStep::ExpectEventValues { payload, .. } => payload
                .values()
                .filter(|value| matches!(value, ScenarioValue::Instance { .. }))
                .count(),
            _ => 0,
        })
        .sum()
}

// ---- sweep: the reference interpreter ------------------------------------------------------------

/// The identity comparisons of the suites of `models` and the scenarios they fail on the reference
/// interpreter where the suite without them passes, each named with its model.
fn identity_comparisons_against_the_interpreter(
    models: &[(String, EssIr, ConformanceSuite)],
) -> (usize, Vec<String>) {
    let mut compared = 0;
    let mut swept = Vec::new();
    let mut offenders = Vec::new();
    for (name, ir, suite) in models {
        let identities = identity_comparisons(suite);
        if identities == 0 {
            continue;
        }
        let json = suite.to_canonical_json().expect("admitted");
        let without: ConformanceSuite =
            serde_json::from_str(&support_versions::without_captured_identities(&json)).unwrap();
        let run = |suite: &ConformanceSuite| {
            catch_unwind(AssertUnwindSafe(|| {
                statuses(suite, &Interpreted::for_model(ir.clone()))
            }))
            .ok()
        };
        let (Some(with), Some(before)) = (run(suite), run(&without)) else {
            continue;
        };
        compared += identities;
        swept.push(format!("{name}: {identities}"));
        for (scenario, status) in &with {
            let earlier = before.get(scenario);
            if *status != Status::Passed && earlier == Some(&Status::Passed) {
                offenders.push(format!("{name} {scenario}: {status:?}"));
            }
        }
    }
    eprintln!(
        "swept {} models, {compared} identity comparisons: {swept:#?}",
        swept.len()
    );
    (compared, offenders)
}

/// A comparison #273 added must never fail the reference implementation: every scenario the
/// interpreter fails with the comparisons in, it also fails with them taken out. Over every model
/// of [`every_synthesized_model`], read from the synthesized corpus (`tests/support_corpus`): synthesizing
/// them here took 81 s on the build node and 92.5 s on CI, over the 60 s test budget. The example
/// and fixture of [`the_sweeps_hold_over_the_billing_example_and_the_ticket_tree`] stay in the
/// default lane.
#[test]
#[ignore = "slow lane: reads every model's suite from the synthesized corpus"]
fn sweep_identity_comparisons_never_fail_the_reference_interpreter() {
    let (compared, offenders) =
        identity_comparisons_against_the_interpreter(&every_synthesized_model());
    assert!(compared > 0, "the sweep compared nothing");
    assert_eq!(
        offenders.len(),
        0,
        "identity comparisons failing the reference interpreter: {offenders:#?}"
    );
}

/// What the row `outcome` acts on holds in `read` as the scenario arranged it, where that is a
/// captured instance: the instance `sent` addresses for its identity, and for a stored field the
/// input the step creating that row copied into it unconverted. `before` is the scenario's steps
/// before the event expectation.
fn held_by_subject(
    ir: &EssIr,
    outcome: &ess_compiler::ir::ResolvedOutcome,
    sent: &BTreeMap<String, ScenarioValue>,
    before: &[ScenarioStep],
    read: &str,
) -> Option<ScenarioValue> {
    use ess_compiler::ir::{ResolvedEffect, ResolvedInstance};

    let subject = outcome
        .subject
        .as_ref()
        .filter(|subject| !matches!(subject.effect, ResolvedEffect::Creates))?;
    let ResolvedInstance::Supplied { field } = &subject.instance else {
        return None;
    };
    let addressed = sent.get(&field.name)?;
    let ScenarioValue::Instance { instance } = addressed else {
        return None;
    };
    if ir.entity(&subject.entity).identity.name == read {
        return Some(addressed.clone());
    }
    let captured = before.iter().rposition(|step| {
        matches!(step, ScenarioStep::CaptureInstance { instance: named, .. } if named == instance)
    })?;
    let created = before[..captured]
        .iter()
        .rposition(|step| matches!(step, ScenarioStep::ExecuteCommand { .. }))?;
    let (
        ScenarioStep::ExecuteCommand { command, input, .. },
        Some(ScenarioStep::ExpectOutcome { outcome: taken }),
    ) = (&before[created], before.get(created + 1))
    else {
        return None;
    };
    let creator = ir
        .commands()
        .values()
        .find(|it| it.name.to_string() == command.to_string())?
        .outcomes
        .iter()
        .find(|it| it.name.to_string() == taken.outcome.to_string())?;
    let copied = creator
        .sets
        .iter()
        .find(|it| it.target == read && it.conversion.is_none())?;
    let ResolvedPayloadValue::InputField { field: from, .. } = &copied.value else {
        return None;
    };
    input.get(from).cloned()
}

/// The fields of `event` whose declared type is the identity type of an entity of `ir`.
fn identity_typed_fields(ir: &EssIr, event: &str) -> BTreeSet<String> {
    let identities: Vec<_> = ir
        .entities()
        .values()
        .map(|entity| &entity.identity.type_ref)
        .collect();
    ir.events()
        .values()
        .filter(|declared| declared.name.to_string() == event)
        .flat_map(|declared| &declared.fields)
        .filter(|field| identities.contains(&&field.type_ref))
        .map(|field| field.name.clone())
        .collect()
}

/// The values an event step compares, by field: its typed values, or its literals.
fn expected_payload(step: &ScenarioStep) -> BTreeMap<String, ScenarioValue> {
    match step {
        ScenarioStep::ExpectEventValues { payload, .. } => payload.clone(),
        ScenarioStep::ExpectEvent { payload, .. } => payload
            .iter()
            .map(|(field, value)| (field.clone(), ScenarioValue::literal(value.clone())))
            .collect(),
        _ => BTreeMap::new(),
    }
}

/// The acceptance statement, read over every synthesized scenario of every model: an event field
/// the outcome fills from an input the scenario sent as a captured instance, or as a literal of an
/// entity's identity type, is compared with that value ("synthesis asserts the identity fields it
/// can determine").
#[test]
#[ignore = "slow lane: reads every model's suite from the synthesized corpus"]
fn sweep_every_input_identity_an_event_copies_is_compared() {
    let (checked, missed) = input_identities_an_event_copies(&every_synthesized_model());
    assert!(checked > 0, "the sweep found no input identity");
    // Binding scenarios (flow, delivery, mapping, on-failure, bounded retry, condition witnesses)
    // compare the identities of their trigger's event as command scenarios do
    // (story:binding-site-identity-comparisons), and so do the refusal witnesses
    // `<binding>/binding/refusal/<outcome>`, whichever publisher or trigger they send
    // (story:a-refusal-witness-compares-its-trigger-identities), the captured instances and the
    // literal ids they were sent alike. The one residue is outside that story: the trigger event of
    // the other binding scenarios compares a captured instance but not a literal id it was sent
    // (`expect_trigger_event`), pinned exactly so a new miss of any kind fails.
    assert_eq!(
        missed,
        literal_trigger_id_residue(),
        "identities an event copies from an input or its row and no step compares, beyond the \
         pinned literal-id residue of non-refusal binding scenarios; binding refusal witnesses \
         keep none (story:a-refusal-witness-compares-its-trigger-identities)"
    );
}

/// The two sweeps over the billing example and this file's ticket tree, synthesized here: the
/// default lane's share of what the slow lane reads over every model. Billing carries one model of
/// the pinned residue, so its misses are exactly that model's share of it.
#[test]
fn the_sweeps_hold_over_the_billing_example_and_the_ticket_tree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let billing = directory(&root.join("../../../examples/billing")).expect("billing compiles");
    let tree = assemble(vec![(
        "model.yaml".into(),
        std::fs::read_to_string(root.join("tests/fixtures/adversary-273-tree.yaml")).unwrap(),
    )])
    .expect("the ticket tree compiles");
    let models: Vec<(String, EssIr, ConformanceSuite)> = [
        ("examples/billing", billing),
        ("fixtures/adversary-273-tree.yaml", tree),
    ]
    .into_iter()
    .map(|(name, ir)| {
        let suite = synthesized(&ir).expect("synthesizes");
        (name.to_owned(), ir, suite)
    })
    .collect();
    let (compared, offenders) = identity_comparisons_against_the_interpreter(&models);
    assert!(compared > 0, "the sweep compared nothing");
    assert_eq!(offenders, Vec::<String>::new());
    let (checked, missed) = input_identities_an_event_copies(&models);
    assert!(checked > 0, "the sweep found no input identity");
    let residue: BTreeSet<String> = literal_trigger_id_residue()
        .into_iter()
        .filter(|miss| miss.starts_with("examples/billing "))
        .collect();
    assert!(!residue.is_empty(), "billing carries a pinned miss");
    assert_eq!(missed, residue);
}

/// Every model this file sweeps that synthesizes, with its suite, read from the synthesized
/// corpus (`tests/support_corpus`) and named by [`named`].
fn every_synthesized_model() -> Vec<(String, EssIr, ConformanceSuite)> {
    let models: Vec<(String, EssIr, ConformanceSuite)> =
        support_corpus::compiled_entries(&|label| named(label).is_some())
            .into_iter()
            .filter(|(entry, _)| entry.stage == "SYNTHESIZED")
            .map(|(entry, ir)| {
                let suite = entry.suite().expect("a synthesized model has its suite");
                (named(&entry.label).expect("kept"), ir, suite)
            })
            .collect();
    let names: BTreeSet<&str> = models.iter().map(|(name, ..)| name.as_str()).collect();
    for name in ["examples/billing", "fixtures/adversary-273-tree.yaml"] {
        assert!(names.contains(name), "the corpus holds {name}: {names:?}");
    }
    models
}

/// The name of the model of the corpus label `label`, where the sweeps read that model:
/// the example systems, every single-file specification fixture of this crate, and every system
/// directory among its fixtures and under `models/`.
fn named(label: &str) -> Option<String> {
    const EXAMPLES: [&str; 5] = [
        "billing",
        "gatepass",
        "oracle-fixture",
        "revision-pair/before",
        "revision-pair/after",
    ];
    if let Some(example) = label.strip_prefix("system-dir:examples/") {
        return EXAMPLES
            .contains(&example)
            .then(|| format!("examples/{example}"));
    }
    if let Some(file) = label.strip_prefix("crates/verify/ess-conformance/tests/fixtures/") {
        return (!file.contains('/')
            && std::path::Path::new(file)
                .extension()
                .is_some_and(|extension| extension == "yaml"))
        .then(|| format!("fixtures/{file}"));
    }
    if let Some(system) = label.strip_prefix("system-dir:crates/verify/ess-conformance/") {
        return system
            .starts_with("tests/fixtures/")
            .then(|| format!("system-dir:{system}"));
    }
    label
        .strip_prefix("system-dir:models/")
        .map(|system| format!("system-dir:../../../models/{system}"))
}

/// Every input identity an event of a suite of `models` copies, counted, and those no step
/// compares, each named with its model and scenario.
fn input_identities_an_event_copies(
    models: &[(String, EssIr, ConformanceSuite)],
) -> (usize, BTreeSet<String>) {
    let mut checked = 0;
    let mut missed = BTreeSet::new();
    for (name, ir, suite) in models {
        for (id, scenario) in &suite.scenarios {
            let mut input: Option<BTreeMap<String, ScenarioValue>> = None;
            let mut outcome = None;
            for (at, step) in scenario.steps.iter().enumerate() {
                match step {
                    ScenarioStep::ExecuteCommand { input: sent, .. } => {
                        input = Some(sent.clone());
                        outcome = None;
                    }
                    ScenarioStep::ExpectOutcome { outcome: taken } => {
                        outcome = Some(taken.clone());
                    }
                    ScenarioStep::ExpectEvent { event, .. }
                    | ScenarioStep::ExpectEventValues { event, .. } => {
                        let (Some(sent), Some(taken)) = (&input, &outcome) else {
                            continue;
                        };
                        let Some(command) = ir
                            .commands()
                            .values()
                            .find(|command| command.name.to_string() == taken.command.to_string())
                        else {
                            continue;
                        };
                        let Some(declared) = command
                            .outcomes
                            .iter()
                            .find(|it| it.name.to_string() == taken.outcome.to_string())
                        else {
                            continue;
                        };
                        let Some(payload) = declared
                            .payload
                            .iter()
                            .find(|payload| payload.event.to_string() == event.to_string())
                        else {
                            continue;
                        };
                        let compared = expected_payload(step);
                        let identity_typed = identity_typed_fields(ir, &event.to_string());
                        for field in payload.fields.iter().filter(|it| it.conversion.is_none()) {
                            // An input sent as a captured instance, the row the branch acts on, or
                            // an identity that row was created holding (story:binding-site-identity-comparisons).
                            let (from, value) = match &field.value {
                                ResolvedPayloadValue::InputField { field: from, .. } => {
                                    (format!("input `{from}`"), sent.get(from).cloned())
                                }
                                ResolvedPayloadValue::SubjectField { field: read, .. } => (
                                    format!("subject `{read}`"),
                                    held_by_subject(
                                        ir,
                                        declared,
                                        sent,
                                        &scenario.steps[..at],
                                        read,
                                    ),
                                ),
                                _ => continue,
                            };
                            // A captured instance, or a literal the scenario chose for a field of an
                            // entity's identity type: the id a trigger is sent naming no row
                            // (story:a-refusal-witness-compares-its-trigger-identities).
                            let value = match value {
                                Some(value @ ScenarioValue::Instance { .. }) => value,
                                Some(value @ ScenarioValue::Literal { .. })
                                    if identity_typed.contains(&field.target) =>
                                {
                                    value
                                }
                                _ => continue,
                            };
                            checked += 1;
                            if compared.get(&field.target) != Some(&value) {
                                missed.insert(format!(
                                    "{name} {id}: `{event}.{}` <- {from} = {value:?}",
                                    field.target
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    eprintln!("captured identities checked: {checked}");
    (checked, missed)
}

/// The misses the sweep keeps, outside story:a-refusal-witness-compares-its-trigger-identities:
/// a binding's flow, delivery, mapping and on-failure scenarios expect their trigger's event
/// through `expect_trigger_event`, which compares the instances the trigger was sent and not a
/// literal id it was sent.
fn literal_trigger_id_residue() -> BTreeSet<String> {
    let aspects = ["delivery", "flow", "mapping", "on-failure"];
    [
        (
            "examples/billing",
            "notify-on-invoice-created",
            &aspects[..],
            "billing.invoice.InvoiceCreated.account_id",
            "account_id",
            "00000000-0000-4000-8000-67229bae00fc",
        ),
        (
            "fixtures/binding-arrangement.yaml",
            "created-starts",
            &aspects[..3],
            "jobs.job.Created.job_id",
            "job_id",
            "00000000-0000-4000-8000-01b453fc1f5c",
        ),
        // The destination-arrangement fixtures: a refused binding keeps only its mapping scenario,
        // written with the plain trigger (story:a-binding-destination-arrangement-keeps-the-trigger-on-its-branch).
        (
            "fixtures/binding-destination-trigger-branch.yaml",
            "activate-on-announce",
            &aspects[2..3],
            "demo.acct.Announced.account_id",
            "account_id",
            "00000000-0000-4000-8000-84c4693db5ca",
        ),
        (
            "fixtures/binding-destination-trigger-branch.yaml",
            "activate-on-announce",
            &aspects[2..3],
            "demo.acct.Announced.note_id",
            "note_id",
            "00000000-0000-4000-8000-324a01f649fb",
        ),
        (
            "fixtures/binding-destination-trigger-branch-guard.yaml",
            "activate-on-announce",
            &aspects[2..3],
            "demo.acct.Announced.account_id",
            "account_id",
            "account_id",
        ),
        (
            "fixtures/binding-destination-trigger-branch-guard.yaml",
            "activate-on-announce",
            &aspects[2..3],
            "demo.acct.Announced.note_id",
            "note_id",
            "00000000-0000-4000-8000-324a01f649fb",
        ),
        (
            "system-dir:../../../models/toolchain",
            "check-on-tag",
            &aspects[..],
            "toolchain.release.TagPushed.tag",
            "tag",
            "tag",
        ),
        (
            "system-dir:tests/fixtures/set-effect-binding-causes",
            "sync-on-flag-set",
            &aspects[..],
            "demo.c.FlagSet.grant_id",
            "grant_id",
            "grant_id",
        ),
    ]
    .into_iter()
    .flat_map(|(model, binding, aspects, field, input, value)| {
        aspects.iter().map(move |aspect| {
            format!(
                "{model} {binding}/binding/{aspect}: `{field}` <- input `{input}` = Literal {{ \
                 value: Text({value:?}) }}"
            )
        })
    })
    .collect()
}

// ---- two instances of one entity type, synthesized -------------------------------------------

const CLOSE_TREE: &str = "tree.tickets.CloseTicket/outcome/closed";

/// The interpreter with one fault applied to the `TicketClosed` it publishes.
struct Faulty {
    inner: Interpreted,
    fault: &'static str,
    first_queue: std::cell::RefCell<Option<Node>>,
}

impl Faulty {
    fn new(ir: &EssIr, fault: &'static str) -> Self {
        Self {
            inner: Interpreted::for_model(ir.clone()),
            fault,
            first_queue: std::cell::RefCell::new(None),
        }
    }
}

fn swap(payload: &mut BTreeMap<String, Node>, left: &str, right: &str) {
    let a = payload.get(left).cloned().unwrap_or(Node::Null);
    let b = payload.get(right).cloned().unwrap_or(Node::Null);
    payload.insert(left.into(), b);
    payload.insert(right.into(), a);
}

impl ConformanceTarget for Faulty {
    fn identity(&self) -> Result<ImplementationIdentity, TargetError> {
        self.inner.identity()
    }
    fn begin_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        *self.first_queue.borrow_mut() = None;
        self.inner.begin_scenario(scenario)
    }
    fn end_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.inner.end_scenario(scenario)
    }
    fn execute_command(
        &self,
        request: SemanticCommandRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        let mut result = self.inner.execute_command(request)?;
        for event in &mut result.direct_events {
            let payload = &mut event.payload;
            match (self.fault, event.event.to_string().as_str()) {
                (_, "desk.tickets.QueueOpened") => {
                    let mut first = self.first_queue.borrow_mut();
                    if first.is_none() {
                        *first = payload.get("queue_id").cloned();
                    }
                }
                // Tree: the ticket and its parent, two instances of one entity type.
                ("swap-ticket-parent", "tree.tickets.TicketClosed") => {
                    swap(payload, "ticket_id", "parent_again");
                }
                ("swap-own-parent", "tree.tickets.TicketClosed") => {
                    swap(payload, "own", "parent_id");
                }
                ("parent-is-self", "tree.tickets.TicketClosed") => {
                    let own = payload.get("ticket_id").cloned().unwrap();
                    payload.insert("parent_again".into(), own);
                }
                // Desk.
                ("swap-queue", "desk.tickets.TicketClosed") => {
                    let first = self.first_queue.borrow().clone().unwrap();
                    payload.insert("queue_id".into(), first);
                }
                ("null-closed", "desk.tickets.TicketClosed") => {
                    payload.insert("closed".into(), Node::Null);
                }
                ("zero-ticket", "desk.tickets.TicketClosed") => {
                    payload.insert(
                        "ticket_id".into(),
                        Node::Text("00000000-0000-0000-0000-000000000000".into()),
                    );
                }
                ("swap-pair", "desk.tickets.TicketClosed") => {
                    swap(payload, "ticket_id", "queue_id");
                }
                _ => {}
            }
        }
        Ok(result)
    }
    fn query_view(&self, request: SemanticViewRequest) -> Result<SemanticViewResult, TargetError> {
        self.inner.query_view(request)
    }
    fn observe_events(
        &self,
        request: EventObservationRequest,
    ) -> Result<Vec<ObservedEvent>, TargetError> {
        self.inner.observe_events(request)
    }
    fn configure_external_outcome(
        &self,
        control: ExternalOutcomeControl,
    ) -> Result<(), TargetError> {
        self.inner.configure_external_outcome(control)
    }
    fn redeliver_event(&self, request: RedeliveryRequest) -> Result<(), TargetError> {
        self.inner.redeliver_event(request)
    }
}

#[test]
fn a_ticket_and_its_parent_are_compared_as_two_instances_and_a_swap_fails() {
    let ir = one(TREE);
    let suite = synthesized(&ir).expect("synthesizes");
    let (_, close) = suite
        .scenarios
        .iter()
        .find(|(id, _)| id.to_string() == CLOSE_TREE)
        .unwrap_or_else(|| {
            panic!(
                "no {CLOSE_TREE}: {:?}",
                suite.scenarios.keys().collect::<Vec<_>>()
            )
        });
    let compared = close
        .steps
        .iter()
        .find_map(|step| match step {
            ScenarioStep::ExpectEventValues { event, payload, .. }
                if event.to_string() == "tree.tickets.TicketClosed" =>
            {
                Some(payload.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("TicketClosed compares no identity: {:#?}", close.steps));
    let instance = |field: &str| match compared.get(field) {
        Some(ScenarioValue::Instance { instance }) => instance.to_string(),
        other => panic!("`{field}` is not compared with an instance: {other:?} in {compared:#?}"),
    };
    // The acceptance statement's three sources, on one event: the input identity, the subject's
    // own, and the related row's — here a second instance of the same entity type.
    let ticket = instance("ticket_id");
    assert_eq!(instance("own"), ticket);
    let parent = instance("parent_again");
    assert_ne!(parent, ticket);
    assert_eq!(instance("parent_id"), parent);

    let good = statuses(&suite, &Faulty::new(&ir, "good"));
    assert_eq!(good.get(CLOSE_TREE), Some(&Status::Passed), "{good:#?}");
    for fault in ["swap-ticket-parent", "swap-own-parent", "parent-is-self"] {
        let ran = statuses(&suite, &Faulty::new(&ir, fault));
        assert_eq!(
            ran.get(CLOSE_TREE),
            Some(&Status::Failed),
            "{fault}: {ran:#?}"
        );
    }
}

// ---- two queues, authored, every runner ----------------------------------------------------------

const TWO_QUEUES: &str = r"type: ess-scenario/1
domain: desk.tickets
scenario: close-a-ticket-filed-into-the-second-queue
summary: Closing a ticket names its own queue, not the other one.
arrange:
  - instance: first
    entity: desk.tickets.Queue
  - instance: second
    entity: desk.tickets.Queue
  - instance: t
    entity: desk.tickets.Ticket
timeline:
  - at: 2026-01-05T09:00:00Z
    command: desk.tickets.OpenQueue
    input: {label: front}
    outcome: opened
    capture: {instance: first, event: desk.tickets.QueueOpened, field: queue_id}
  - at: 2026-01-05T09:00:01Z
    command: desk.tickets.OpenQueue
    input: {label: back}
    outcome: opened
    capture: {instance: second, event: desk.tickets.QueueOpened, field: queue_id}
  - at: 2026-01-05T09:00:02Z
    command: desk.tickets.FileTicket
    input: {queue_id: {$instance: second}}
    outcome: filed
    capture: {instance: t, event: desk.tickets.TicketFiled, field: ticket_id}
  - at: 2026-01-05T09:00:03Z
    command: desk.tickets.CloseTicket
    input: {ticket_id: {$instance: t}}
    outcome: closed
    events:
      - event: desk.tickets.TicketClosed
        payload: {ticket_id: {$instance: t}, closed: {$instance: t}, queue_id: {$instance: second}}
";

const AUTHORED: &str = "desk.tickets/authored/close-a-ticket-filed-into-the-second-queue";

fn two_queues(ir: &EssIr) -> ConformanceSuite {
    let result = compile_authored(ir, &[Source::new("two.yaml", TWO_QUEUES)]);
    assert!(result.is_complete(), "{:#?}", result.refusals);
    let mut suite = ConformanceSuite::new(SuiteProvenance::of(ir));
    suite.scenarios = result.scenarios;
    suite.select_fresh_format_for(ir);
    suite
}

const DESK_FAULTS: [&str; 4] = ["swap-queue", "null-closed", "zero-ticket", "swap-pair"];

#[test]
fn rust_fails_every_desk_fault_with_the_payload_code() {
    let ir = one(DESK);
    let suite = two_queues(&ir);
    let good = statuses(&suite, &Faulty::new(&ir, "good"));
    assert_eq!(good.get(AUTHORED), Some(&Status::Passed), "{good:#?}");
    for fault in DESK_FAULTS {
        let codes = failed_codes(&suite, &Faulty::new(&ir, fault));
        let codes = codes.get(AUTHORED).cloned().unwrap_or_default();
        assert!(
            codes.contains("ESS-CF-PAYLOAD"),
            "{fault}: failed checks {codes:?}"
        );
    }
}

fn write_all(directory: &Path, artifacts: impl IntoIterator<Item = (String, String)>) {
    for (path, contents) in artifacts {
        let path = directory.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
}

/// Go and TypeScript, against the same faults, must fail the same scenario with the same code the
/// Rust runner reports.
#[test]
fn go_and_typescript_fail_every_desk_fault_with_the_payload_code() {
    let ir = one(DESK);
    let suite = two_queues(&ir);
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("adversary-273-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    write_all(
        &root,
        ess_conformance::go::emit(&suite)
            .unwrap_or_else(|error| panic!("{error}"))
            .into_iter()
            .map(|artifact| (artifact.path, artifact.contents)),
    );
    std::fs::write(
        root.join("go.mod"),
        "module example.invalid/desk\n\ngo 1.24\n",
    )
    .unwrap();
    std::fs::write(root.join("essconform/desk_test.go"), GO_TARGET).unwrap();
    write_all(
        &root.join("typescript"),
        ess_conformance::ts::emit(&suite)
            .unwrap_or_else(|error| panic!("{error}"))
            .into_iter()
            .map(|artifact| (artifact.path, artifact.contents)),
    );
    let ts = root.join("typescript/essconform");
    std::fs::write(ts.join("desk.mjs"), TS_TARGET).unwrap();
    std::fs::write(
        ts.join("runtime-test.tsconfig.json"),
        r#"{"extends":"./tsconfig.json","compilerOptions":{"types":[],"noCheck":true}}"#,
    )
    .unwrap();
    let compiled = Command::new("tsc")
        .args(["--project", "runtime-test.tsconfig.json"])
        .current_dir(&ts)
        .output()
        .expect("tsc");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stdout)
    );
    let mut problems = Vec::new();
    for fault in std::iter::once("good").chain(DESK_FAULTS) {
        for (tool, args, directory) in [
            ("go", vec!["test", "./essconform", "-count=1", "-v"], &root),
            ("node", vec!["--test", "desk.mjs"], &ts),
        ] {
            let output = Command::new(tool)
                .args(args)
                .env("ESS_IDENTITY_FAULT", fault)
                .env("ESS_REPORT_FORMAT", "2")
                .env("GOWORK", "off")
                .env("GOFLAGS", "-mod=mod")
                .env_remove("ESS_REPORT_OUT")
                .current_dir(directory)
                .output()
                .expect("toolchain");
            let log = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            std::fs::write(root.join(format!("{tool}-{fault}.log")), &log).unwrap();
            if output.status.success() != (fault == "good") {
                problems.push(format!(
                    "{tool} {fault}: exit {:?}\n{log}",
                    output.status.code()
                ));
            } else if fault != "good" && !log.contains("ESS-CF-PAYLOAD") {
                problems.push(format!(
                    "{tool} {fault}: failed without ESS-CF-PAYLOAD\n{log}"
                ));
            }
        }
    }
    assert_eq!(problems.len(), 0, "{}", problems.join("\n----\n"));
    std::fs::remove_dir_all(root).ok();
}

// ---- admission ---------------------------------------------------------------------------------

/// The literal half of an expectation is held to the step's own shape at admission
/// (`payload_agrees_with_its_shape`, `admission.rs:63`). A literal written beside no identity is an
/// `expect_event` and is checked; the same literal beside a captured identity is an
/// `expect_event_values` (#273) and must still be checked.
#[test]
fn the_literal_half_of_an_identity_comparing_expectation_is_held_to_its_shape() {
    let ir = one(DESK);
    let text = two_queues(&ir).to_canonical_json().unwrap();
    let mut document: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut tampered = 0;
    for scenario in document["scenarios"].as_object_mut().unwrap().values_mut() {
        for step in scenario["steps"].as_array_mut().unwrap() {
            if step["step"] == "expect_event_values" && step["event"] == "desk.tickets.TicketClosed"
            {
                // A Uuid-typed field holding a literal its declared shape does not admit.
                step["payload"]["queue_id"] =
                    serde_json::json!({"kind": "literal", "value": "not a uuid"});
                tampered += 1;
            }
        }
    }
    assert!(tampered > 0);
    let values = serde_json::to_string(&document).unwrap();
    // Control: the same literal in the pre-#273 `expect_event` form is refused.
    let legacy = support_versions::without_captured_identities(&values);
    let refused = AdmittedSuite::from_json(&legacy).expect_err("expect_event literal checked");
    assert!(refused.to_string().contains("shape"), "{refused}");
    assert!(
        AdmittedSuite::from_json(&values).is_err(),
        "a literal the shape does not admit is admitted once the event also compares an identity"
    );
}

// ---- the committed suites ------------------------------------------------------------------------

/// The interpreter publishing one event field wrongly: dropped, null, the nil UUID, or an identity
/// no run minted.
struct Mutated {
    inner: Interpreted,
    event: String,
    field: String,
    mode: &'static str,
}

impl ConformanceTarget for Mutated {
    fn identity(&self) -> Result<ImplementationIdentity, TargetError> {
        self.inner.identity()
    }
    fn begin_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.inner.begin_scenario(scenario)
    }
    fn end_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.inner.end_scenario(scenario)
    }
    fn execute_command(
        &self,
        request: SemanticCommandRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        let mut result = self.inner.execute_command(request)?;
        for event in &mut result.direct_events {
            if event.event.to_string() != self.event {
                continue;
            }
            match self.mode {
                "drop" => {
                    event.payload.remove(&self.field);
                }
                "null" => {
                    event.payload.insert(self.field.clone(), Node::Null);
                }
                "zero" => {
                    event.payload.insert(
                        self.field.clone(),
                        Node::Text("00000000-0000-0000-0000-000000000000".into()),
                    );
                }
                _ => {
                    event.payload.insert(
                        self.field.clone(),
                        Node::Text("00000000-0000-4000-8000-0000000000ff".into()),
                    );
                }
            }
        }
        Ok(result)
    }
    fn query_view(&self, request: SemanticViewRequest) -> Result<SemanticViewResult, TargetError> {
        self.inner.query_view(request)
    }
    fn observe_events(
        &self,
        request: EventObservationRequest,
    ) -> Result<Vec<ObservedEvent>, TargetError> {
        self.inner.observe_events(request)
    }
    fn configure_external_outcome(
        &self,
        control: ExternalOutcomeControl,
    ) -> Result<(), TargetError> {
        self.inner.configure_external_outcome(control)
    }
    // A refusal witness forces a bounded retry's refusal on every attempt and counts the attempts
    // (story:a-refusal-witness-compares-its-trigger-identities): forwarded, so a scenario that
    // does not compare the mutated field passes rather than stopping `unsupported`.
    fn configure_external_outcome_repeatedly(
        &self,
        control: ExternalOutcomeControl,
        times: std::num::NonZeroU32,
    ) -> Result<(), TargetError> {
        self.inner
            .configure_external_outcome_repeatedly(control, times)
    }
    fn observe_invocations(
        &self,
        request: InvocationObservationRequest,
    ) -> Result<Vec<ObservedInvocation>, TargetError> {
        self.inner.observe_invocations(request)
    }
    fn redeliver_event(&self, request: RedeliveryRequest) -> Result<(), TargetError> {
        self.inner.redeliver_event(request)
    }
}

/// Every identity the regenerated billing and gatepass suites compare is load-bearing: the scenario
/// that compares it passes the reference and fails it with that one field dropped, null, zeroed or
/// replaced by an identity no run minted.
#[test]
fn every_identity_the_committed_suites_compare_fails_when_dropped_nulled_zeroed_or_replaced() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut tried = 0;
    let mut survivors = Vec::new();
    for name in ["billing", "gatepass"] {
        let ir = directory(&root.join("examples").join(name)).expect("the example compiles");
        let text =
            std::fs::read_to_string(root.join("suites/generated").join(name).join("suite.json"))
                .unwrap();
        let suite: ConformanceSuite = serde_json::from_str(&text).unwrap();
        let good = statuses(&suite, &Interpreted::for_model(ir.clone()));
        let mut compared = BTreeSet::new();
        for (id, scenario) in &suite.scenarios {
            for step in &scenario.steps {
                if let ScenarioStep::ExpectEventValues { event, payload, .. } = step {
                    for (field, value) in payload {
                        if matches!(value, ScenarioValue::Instance { .. }) {
                            compared.insert((id.to_string(), event.to_string(), field.clone()));
                        }
                    }
                }
            }
        }
        assert!(!compared.is_empty(), "{name} compares no identity");
        for (id, event, field) in compared {
            // A scenario the reference interpreter cannot answer is not measured here.
            if good.get(&id) != Some(&Status::Passed) {
                eprintln!(
                    "not measured: {name} {id} {event}.{field}: {:?}",
                    good.get(&id)
                );
                continue;
            }
            for mode in ["drop", "null", "zero", "stranger"] {
                tried += 1;
                let target = Mutated {
                    inner: Interpreted::for_model(ir.clone()),
                    event: event.clone(),
                    field: field.clone(),
                    mode,
                };
                let ran = statuses(&suite, &target);
                if ran.get(&id) != Some(&Status::Failed) {
                    survivors.push(format!(
                        "{name} {id} {event}.{field} {mode}: {:?}",
                        ran.get(&id)
                    ));
                }
            }
        }
    }
    eprintln!("mutants tried: {tried}");
    assert_eq!(survivors.len(), 0, "{survivors:#?}");
}

// ---- binding scenarios, synthesized (story:binding-site-identity-comparisons) ------------------

const JOBS: &str = include_str!("fixtures/binding-arrangement.yaml");
const KICKED: &str = "jobs.job.Kicked";

/// Every binding scenario of `kicked-starts` that expects its trigger's `Kicked` holds the target
/// to the job the trigger was sent: the reference interpreter passes each, and a target that
/// publishes another id in `Kicked.job_id` — zeroed, or one no run minted — fails each. The
/// interpreter still delivers the binding the job it was sent, so only a comparison of the field
/// itself sees the fault.
#[test]
fn every_binding_scenario_fails_a_target_publishing_the_wrong_id_in_its_trigger_event() {
    let ir = one(JOBS);
    let suite = synthesized(&ir).expect("synthesizes");
    let expecting: Vec<String> = suite
        .scenarios
        .iter()
        .filter(|(id, _)| id.to_string().contains("kicked-starts/binding/"))
        .filter(|(_, scenario)| {
            scenario.steps.iter().any(|step| match step {
                ScenarioStep::ExpectEvent { event, .. }
                | ScenarioStep::ExpectEventValues { event, .. } => event.to_string() == KICKED,
                _ => false,
            })
        })
        .map(|(id, _)| id.to_string())
        .collect();
    assert!(
        expecting.len() >= 4,
        "flow, mapping, delivery and on-failure of `kicked-starts` expect `Kicked`: {expecting:#?}"
    );
    let good = statuses(&suite, &Interpreted::for_model(ir.clone()));
    for id in &expecting {
        assert_eq!(good.get(id), Some(&Status::Passed), "{id}: {good:#?}");
    }
    for mode in ["zero", "stranger"] {
        let target = Mutated {
            inner: Interpreted::for_model(ir.clone()),
            event: KICKED.into(),
            field: "job_id".into(),
            mode,
        };
        let ran = statuses(&suite, &target);
        let survivors: Vec<_> = expecting
            .iter()
            .filter(|id| ran.get(*id) != Some(&Status::Failed))
            .map(|id| format!("{id}: {:?}", ran.get(id)))
            .collect();
        assert!(
            survivors.is_empty(),
            "{mode}: binding scenarios passing a wrong `Kicked.job_id` \
             (story:binding-site-identity-comparisons): {survivors:#?}"
        );
    }
}

/// The refusal witnesses (`<binding>/binding/refusal/<outcome>`) hold the target to every identity
/// their trigger was sent (story:a-refusal-witness-compares-its-trigger-identities): on each
/// refusal-policy fixture the reference interpreter passes every one, and each of them fails a
/// target publishing another id — zeroed, or one no run minted — in any identity field of the
/// trigger's event. The fixtures cover a refusal answered through an arranged row the predicate
/// refuses (`not-flagged`) and one answered by a trigger naming no row (`missing`,
/// `grant-missing`), with and without a caller attribute. The interpreter still delivers the
/// binding the id it was sent, so only a comparison of the field itself sees the fault.
#[test]
fn every_binding_refusal_witness_fails_a_target_publishing_a_wrong_id_in_its_trigger_event() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut measured = 0;
    let mut survivors = Vec::new();
    for (dir, binding, event, fields) in [
        (
            "caller-binding-refusal/plain",
            "give-on-touched",
            "demo.d.Touched",
            &["grant_id"][..],
        ),
        (
            "caller-binding-refusal/attr",
            "give-on-touched",
            "demo.d.Touched",
            &["grant_id"][..],
        ),
        (
            "predicate-refusal-policy-arranged-row",
            "give-on-touched",
            "demo.d.Touched",
            &["grant_id"][..],
        ),
        (
            "binding-into-updating-command",
            "refresh-on-ticket-moved",
            "demo.b.TicketMoved",
            &["ticket_id", "grant_id"][..],
        ),
        (
            "binding-refusal-policy-swapped-caller",
            "refresh-on-ticket-moved",
            "demo.b.TicketMoved",
            &["ticket_id", "grant_id"][..],
        ),
    ] {
        let ir = directory(&fixtures.join(dir)).expect("the fixture compiles");
        assert_eq!(
            identity_typed_fields(&ir, event),
            fields.iter().map(|it| (*it).to_owned()).collect(),
            "{dir}: every identity field of `{event}` is mutated"
        );
        let suite = synthesized(&ir).expect("synthesizes");
        let prefix = format!("{binding}/binding/refusal/");
        let witnesses: Vec<String> = suite
            .scenarios
            .keys()
            .map(ToString::to_string)
            .filter(|id| id.starts_with(&prefix))
            .collect();
        assert!(
            !witnesses.is_empty(),
            "{dir}: `{binding}` has refusal witnesses"
        );
        let good = statuses(&suite, &Interpreted::for_model(ir.clone()));
        for id in &witnesses {
            assert_eq!(
                good.get(id),
                Some(&Status::Passed),
                "{dir} {id}: the reference interpreter passes every refusal witness: {good:#?}"
            );
        }
        for field in fields {
            for mode in ["zero", "stranger"] {
                let target = Mutated {
                    inner: Interpreted::for_model(ir.clone()),
                    event: event.into(),
                    field: (*field).into(),
                    mode,
                };
                let ran = statuses(&suite, &target);
                for id in &witnesses {
                    measured += 1;
                    if ran.get(id) != Some(&Status::Failed) {
                        survivors.push(format!(
                            "{dir} {id}: `{event}.{field}` {mode}: {:?}",
                            ran.get(id)
                        ));
                    }
                }
            }
        }
    }
    eprintln!("refusal witness mutants measured: {measured}");
    assert!(measured > 0, "no refusal witness was measured");
    assert!(
        survivors.is_empty(),
        "refusal witnesses passing a wrong id in an identity field of their trigger's event; each \
         witness must fail each one (story:a-refusal-witness-compares-its-trigger-identities): \
         {survivors:#?}"
    );
}
