//! Bounded arrangement of a row to a goal over its stored fields.
//!
//! One strategy for both `when_subject:` shapes — `{field, equals}` (ess/6) runs here as the
//! one-leaf predicate `field == equals` — rewritten in the four parts
//! `docs/design/cross-record-and-stored-field-guards.md` ("Conformance: arranging a row to a goal")
//! names:
//!
//! 1. **Goal-directed input choice through `sets:` mappings.** Every guarded branch's stored-field
//!    predicate is translated through a driver's `sets:` input mappings onto that driver's input,
//!    and the witness search of [`candidates`] is asked for inputs over the translation — so the
//!    creating command is sent `weight_kg: 21` because the guard compares with `20`. A driver's own
//!    guards still have to select its outcome. A literal `sets:` is a fixed point; a field written
//!    through a conversion, or from nothing the search can set, is not arrangeable and the branch
//!    is refused with `ESS-SYNTH-001` naming it.
//! 2. **Goal values from the guard's own literals**, by the rule [`candidates`] already applies to
//!    input: a number at `n`, `n + 1`, `n - 1`, `0` and `-1`, an enum at each variant, a
//!    `Timestamp` at the instant written and a second either side.
//! 3. **A typed fact source over the arranged row**: the determined values are bound against the
//!    entity's declared fields and evaluated by the one evaluator validation and the runners use,
//!    so an `Integer` compares as a number and a `Timestamp` by its instant.
//! 4. **A bounded search** whose node is the lifecycle state crossed with how every guarded
//!    branch's predicate — and each of its leaves — decides over the row. Two arrangements that
//!    decide everything alike are one node; the cap of 64 nodes stays.
//!
//! Where several arranged rows reach the branch at one depth, the one whose values satisfy the
//! most leaves of the guards, and then sit on the most of their literals, is taken: a success
//! beside `service == Express and weight_kg > 20` is witnessed with an Express parcel of 20 kg, the
//! boundary, so an implementation that refuses every Express parcel fails it.
use super::{
    absorb, candidates, created, decides, flatten, has_subject_guards, invoke, invoke_with,
    map_paths, not_emitted, require, shows, state_default, supply, when, ActorRef, Arrangement,
    AssertionStyle, BTreeMap, BTreeSet, CommandRef, Distinction, Driver, EntityHandle, EntityRef,
    EntitySpec, EssIr, EssSemanticRef, FactPath, InstanceNeed, OutcomeRef, Predicate,
    QualifiedName, RefusalCause, ResolvedCommand, ResolvedCondition, ResolvedEffect,
    ResolvedInstance, ResolvedOutcome, ResolvedPayloadValue, ResolvedSubject, ScenarioStep,
    ScenarioValue, Setup, Truth, ViewExpectation, ViewRef, WitnessGap,
};
use ess_domain::command::OutcomeName;
use ess_domain::entity::Cardinality;
use ess_primitives::facts::Number;
use ess_primitives::node::Node;
use ess_primitives::predicate::{CompareKind, CompareOp, Operand};

use crate::synthesis_seeds::SeedRecord;

/// The most search nodes one arrangement visits before it refuses.
const MAX_NODES: usize = 64;

/// Whether any branch of this command reads the existing subject's stored fields.
pub(super) fn uses(command: &ResolvedCommand) -> bool {
    command.outcomes.iter().any(|outcome| {
        matches!(
            outcome.condition,
            ResolvedCondition::SubjectField { .. } | ResolvedCondition::SubjectPredicate { .. }
        )
    })
}

/// Whether any branch of this command uses the ess/9 predicate form.
pub(super) fn uses_predicate(command: &ResolvedCommand) -> bool {
    command.outcomes.iter().any(|outcome| {
        matches!(
            outcome.condition,
            ResolvedCondition::SubjectPredicate { .. }
        )
    })
}

/// What a branch requires of the stored fields, as one predicate over them.
pub(super) fn stored(condition: &ResolvedCondition) -> Option<Predicate> {
    match condition {
        ResolvedCondition::SubjectPredicate { predicate, .. } => Some(predicate.clone()),
        ResolvedCondition::SubjectField { field, equals, .. } => Some(Predicate::Compare {
            kind: CompareKind::Value,
            left: Operand::Fact(FactPath::new(field).ok()?),
            op: CompareOp::Eq,
            right: Operand::Literal(ess_primitives::facts::FactValue::text(equals.clone())),
        }),
        ResolvedCondition::When { .. }
        | ResolvedCondition::SubjectState { .. }
        | ResolvedCondition::StateChange { .. }
        | ResolvedCondition::Otherwise
        | ResolvedCondition::ExternalWhen { .. }
        | ResolvedCondition::External { .. }
        | ResolvedCondition::ExternalSubject { .. }
        | ResolvedCondition::Related { .. }
        | ResolvedCondition::RelatedSet { .. }
        | ResolvedCondition::WrongState
        | ResolvedCondition::UnknownInstance
        | ResolvedCondition::InputAbsent
        | ResolvedCondition::ExistingInstance => None,
    }
}

/// The rows a narrowed external branch may answer for (`external:` beside `when_subject:`,
/// ess/29): its stored-field predicate. Not a selection: the provider decides the branch, so it is
/// read apart from the guarded branches, only where that branch is witnessed. `None` for any other
/// branch.
pub(super) fn narrowing(condition: &ResolvedCondition) -> Option<&Predicate> {
    match condition {
        ResolvedCondition::ExternalSubject { predicate, .. } => Some(predicate),
        _ => None,
    }
}

/// The input eligibility of an external branch: the `when:` beside `external:`, also on a narrowed
/// one (ess/29). `None` for an unguarded external branch and every other branch.
pub(super) fn external_input(condition: &ResolvedCondition) -> Option<&Predicate> {
    match condition {
        ResolvedCondition::ExternalWhen { predicate, .. } => Some(predicate),
        ResolvedCondition::ExternalSubject { input, .. } => input.as_ref(),
        _ => None,
    }
}

/// What a branch requires of the input.
fn input_guard(condition: &ResolvedCondition) -> Option<&Predicate> {
    match condition {
        ResolvedCondition::When { predicate } => Some(predicate),
        ResolvedCondition::SubjectField { predicate, .. } => predicate.as_ref(),
        ResolvedCondition::SubjectPredicate { input, .. } => input.as_ref(),
        _ => None,
    }
}

/// The existing subject a subject-fact command reads: the one its subject-bearing branches name.
pub(super) fn common(command: &ResolvedCommand) -> Option<&ResolvedSubject> {
    command
        .outcomes
        .iter()
        .filter_map(|outcome| outcome.subject.as_ref())
        .find(|subject| matches!(subject.instance, ResolvedInstance::Supplied { .. }))
}

/// Whether this strategy arranges the scenario for `outcome`.
///
/// Every branch of a command reading stored fields that an arranged row decides: the guarded ones,
/// the default and any input-guarded sibling — including a refusal that names no subject of its
/// own and reads the command's. Faults, wrong-state refusals and replays keep their own families.
/// The creating half of a create-or-update pair (ess/25, beyond10x/ess#530) reads no row: the
/// existence step selects it on an identity no row carries, so it is filed as every creation is.
pub(super) fn routes(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    uses(command)
        && outcome.replays.is_none()
        && !super::existence::creates_unknown(outcome)
        && !matches!(
            outcome.condition,
            ResolvedCondition::External { .. }
                | ResolvedCondition::ExternalWhen { .. }
                | ResolvedCondition::ExternalSubject { .. }
                | ResolvedCondition::WrongState
        )
        && (outcome.subject.is_some() || common(command).is_some())
        && !reads_identity(command, outcome)
}

/// Whether `outcome` is an input-guarded refusal whose guard reads the identity field that names
/// the subject (beyond10x/ess#178): `id-required: ticket_id == ""`.
///
/// No arranged row can be sent for it, because sending the row replaces the value its own guard
/// admits with the row's identity. It is sent as a plain invocation, with the input its guard
/// admits, and is taken before any row would be read.
pub(super) fn reads_identity(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    let Some(guard) = super::is_input_guarded_refusal(outcome)
        .then(|| when(outcome))
        .flatten()
    else {
        return false;
    };
    let Some(ResolvedInstance::Supplied { field }) =
        common(command).map(|subject| &subject.instance)
    else {
        return false;
    };
    guard
        .fact_paths()
        .iter()
        .any(|path| path.namespace() == field.name)
}

/// The subject this outcome's scenario arranges: its own, or the one its siblings name.
pub(super) fn reading<'a>(
    command: &'a ResolvedCommand,
    outcome: &'a ResolvedOutcome,
) -> Option<&'a ResolvedSubject> {
    outcome
        .subject
        .as_ref()
        .filter(|subject| matches!(subject.instance, ResolvedInstance::Supplied { .. }))
        .or_else(|| common(command))
}

/// The branches that compete for selection: everything but the default and the families decided
/// elsewhere.
///
/// An `unknown_instance:` answer is one of those families: it is taken for an identity no row
/// carries, never for a row the arrangement built, and counting it beside the guarded branches
/// made every row select two of them.
fn guarded(command: &ResolvedCommand) -> impl Iterator<Item = &ResolvedOutcome> {
    command.outcomes.iter().filter(|branch| {
        !state_default(branch)
            && !matches!(
                branch.condition,
                ResolvedCondition::External { .. }
                    | ResolvedCondition::ExternalWhen { .. }
                    | ResolvedCondition::ExternalSubject { .. }
                    | ResolvedCondition::WrongState
                    | ResolvedCondition::UnknownInstance
                    | ResolvedCondition::InputAbsent
                    | ResolvedCondition::ExistingInstance
                    // Under the one rule (ess/27) a related row is read after the stored row's
                    // fields, at step 4: its branches are the related row's family's.
                    | ResolvedCondition::Related { .. }
                    | ResolvedCondition::RelatedSet { .. }
            )
    })
}

/// Every guarded branch's stored-field predicate, in declaration order.
fn hints(command: &ResolvedCommand) -> Vec<Predicate> {
    guarded(command)
        .filter_map(|branch| stored(&branch.condition))
        .collect()
}

/// `hints`, with each comparison between a stored field and a function of the command's input
/// (`ess/27`, beyond10x/ess#584) grounded on that input's plain witness: `challenge != base64url(…
/// input.verifier …)` adds `challenge == <the value the plain verifier computes>`, whose literal is a
/// value the row is tried at. The function has no inverse a candidate search could walk, so the row
/// is arranged to the value the input it is sent with computes, and the guard is decided both ways
/// on that input: the row holding it, and the row holding any other value.
fn with_calls(ir: &EssIr, command: &ResolvedCommand, mut hints: Vec<Predicate>) -> Vec<Predicate> {
    let mut found = Vec::new();
    for hint in &hints {
        leaves(hint, &mut found);
    }
    let calls: Vec<(FactPath, &ess_primitives::predicate::Derived, CompareKind)> = found
        .iter()
        .filter_map(|leaf| {
            let Predicate::Compare {
                left, right, kind, ..
            } = leaf
            else {
                return None;
            };
            match (left, right) {
                (Operand::Fact(stored), Operand::Derived(derived))
                | (Operand::Derived(derived), Operand::Fact(stored))
                    if matches!(derived, ess_primitives::predicate::Derived::Call(_))
                        && input_path(stored).is_none() =>
                {
                    Some((stored.clone(), derived, *kind))
                }
                _ => None,
            }
        })
        .collect();
    if calls.is_empty() {
        return hints;
    }
    let Ok(plain) = crate::witness::fields(ir, &command.input, Distinction::PLAIN) else {
        return hints;
    };
    for (stored, derived, kind) in calls {
        let Some(read) = input_path(derived.parent()) else {
            continue;
        };
        let Some(value) = derived.value_with(&|path| {
            if path != derived.parent() {
                return None;
            }
            node_at(&plain, read.segments()).and_then(super::fact_value)
        }) else {
            continue;
        };
        let grounded = Predicate::Compare {
            kind,
            left: Operand::Fact(stored),
            op: CompareOp::Eq,
            right: Operand::Literal(value),
        };
        if !hints.contains(&grounded) {
            hints.push(grounded);
        }
    }
    hints
}

/// The stored fields any guarded branch of this command reads, in name order.
pub(super) fn guarded_fields(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
) -> BTreeSet<String> {
    read_fields(ir, entity, &hints(command))
}

/// The stored fields one predicate reads.
pub(super) fn read_by(
    ir: &EssIr,
    entity: &EntityHandle,
    predicate: &Predicate,
) -> BTreeSet<String> {
    read_fields(ir, entity, std::slice::from_ref(predicate))
}

/// The stored fields these predicates read, in name order.
fn read_fields(ir: &EssIr, entity: &EntityHandle, predicates: &[Predicate]) -> BTreeSet<String> {
    let declared = ir.entity(entity);
    predicates
        .iter()
        .flat_map(Predicate::fact_paths)
        .map(|path| path.namespace().to_owned())
        .filter(|root| declared.fields.iter().any(|field| &field.name == root))
        .collect()
}

fn missing(entity: &EntityHandle, field: &str, reason: &'static str) -> RefusalCause {
    RefusalCause::NoWitness(WitnessGap {
        path: format!("{entity}.{field}"),
        type_ref: entity.to_string(),
        reason,
    })
}

/// How one stored-field predicate decides over the arranged row.
///
/// Only the values the arrangement determined as literals are bound, and bound against the
/// entity's declared fields, so each is read at its declared type. A predicate reading a field the
/// arrangement did not determine is `Unknown` — never decided against an absent binding, because
/// the row does hold *something* there and the specification does not say what — except an
/// `Optional` field `unwritten` names, which no step since the row's creation wrote: that one holds
/// nothing, and is bound as absent (beyond10x/ess#239).
///
/// `held` is the lifecycle state the row rests in, which a predicate reading `state` decides over
/// (ess/18, beyond10x/ess#204); without it such a predicate is `Unknown`, for the same reason.
pub(super) fn row_truth(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
    held: Option<&super::StateName>,
    predicate: &Predicate,
) -> Truth {
    row_truth_with(ir, entity, settled, unwritten, held, predicate, None)
}

/// Whether a stored-field predicate reads the held lifecycle state as `state` (ess/18,
/// beyond10x/ess#204): the bare path, which no declared field can shadow.
pub(super) fn reads_held_state(ir: &EssIr, entity: &EntityHandle, predicate: &Predicate) -> bool {
    !ir.entity(entity)
        .fields
        .iter()
        .any(|field| field.name == EntitySpec::STATE)
        && ess_domain::command::subject_fact::reads_state(predicate)
}

/// What [`state_answered_rows`] gives: the steps, what they depend on, and the stored fields the
/// rows were selected on that no view observes (beyond10x/ess#496).
pub(super) type StateAnswered = (
    Vec<ScenarioStep>,
    BTreeSet<EssSemanticRef>,
    BTreeSet<String>,
);

/// The rows a wrong state `held` of `command` is answered on by guarded branches reading `state`
/// (ess/18, beyond10x/ess#204): for each such branch whose stored predicate is not false with
/// `state` bound to `held` alone, in declaration order, a row of `entity` arranged in `held` under a
/// distinction of its own, observed there, and sent an input the branch is selected by on it.
///
/// Guarded branches select before `wrong_state:` applies (the #192 ruling), so these rows belong in
/// the state's `<entity>/state/<S>/refuses/<command>` scenario beside the plain wrong-state row,
/// which is witnessed only where some input still reaches it. Every step asserts the branch taken
/// and its error or its absence; the branch's effects are its own outcome scenario's.
///
/// `Ok` with no steps where no guarded branch reads `state`. A branch that may be selected in `held`
/// and that no bounded arrangement reaches refuses the whole with that cause: the state is never
/// left silently unwitnessed. The third part is the stored fields those rows were selected on and
/// no view observes (beyond10x/ess#496).
pub(super) fn state_answered_rows(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    held: &super::StateName,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Result<StateAnswered, RefusalCause> {
    let ir = models.arrangement;
    let mut steps = Vec::new();
    let mut source = BTreeSet::new();
    let mut unobserved = BTreeSet::new();
    let Ok(path) = FactPath::new(EntitySpec::STATE) else {
        return Ok((steps, source, unobserved));
    };
    let mut facts = ess_primitives::facts::FactStore::new();
    facts.set_if_absent(
        path,
        ess_primitives::facts::FactValue::text(held.to_string()),
    );
    let hints = hints(command);
    let command_ref = CommandRef::new(command.name.clone());
    let mut rows = 0;
    for branch in guarded(command) {
        let Some(predicate) = stored(&branch.condition) else {
            continue;
        };
        if !reads_held_state(ir, entity, &predicate)
            || predicate.evaluate(&facts) == Truth::False
            || reading(command, branch).is_none_or(|subject| &subject.entity != entity)
        {
            continue;
        }
        rows += 1;
        let (mut arrangement, input) = search(
            ir,
            entity,
            actors,
            &hints,
            Distinction::further(rows),
            "state",
            |node| {
                if &node.state != held {
                    return Ok(None);
                }
                reach_at(ir, command, branch, entity, node)
            },
        )?;
        let observed =
            observe_published(ir, entity, &read_by(ir, entity, &predicate), &arrangement)?
                .into_steps(&mut source, &mut unobserved);
        models.mark(
            super::caller::InvocationPhase::Arrange,
            &mut arrangement.steps,
        );
        steps.extend(arrangement.steps);
        steps.extend(observed);
        source.extend(arrangement.source);
        unobserved.extend(arrangement.unobserved);
        let outcome_ref = OutcomeRef::new(command_ref.clone(), branch.name.clone());
        let supplied = supply(
            ir,
            command,
            &input,
            reading(command, branch),
            Some(&arrangement.instance),
            &BTreeMap::new(),
        );
        steps.push(ScenarioStep::ExecuteCommand {
            caller: std::collections::BTreeMap::new(),
            command: command_ref.clone(),
            actor: actors.get(&command.name).cloned(),
            input: supplied.clone(),
        });
        steps.push(ScenarioStep::ExpectOutcome {
            outcome: outcome_ref.clone(),
        });
        match &branch.error {
            Some(error) => {
                // The row rests in `held`, which `{subject: state}` reads (ess/23).
                let before = super::with_held_state(ir, &arrangement.settled, entity, Some(held));
                steps.push(super::expect_error(ir, branch, error, &supplied, &before));
                steps.push(ScenarioStep::ExpectNoEvents);
            }
            None => steps.push(ScenarioStep::ExpectNoError),
        }
        source.insert(outcome_ref.into());
    }
    models.mark(super::caller::InvocationPhase::Act, &mut steps);
    Ok((steps, source, unobserved))
}

/// [`row_truth`], with the command's input bound under `input.` for a predicate that compares the
/// row with it (beyond10x/ess#157). Without an input such a comparison is `Unknown`, which is what
/// the search and the boundary goals see: the row alone does not decide it.
pub(super) fn row_truth_with(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
    held: Option<&super::StateName>,
    predicate: &Predicate,
    input: Option<(&ResolvedCommand, &BTreeMap<String, Node>)>,
) -> Truth {
    evaluate_row(
        ir, entity, settled, unwritten, held, predicate, input, false,
    )
}

/// [`row_truth_with`] for a branch's whole stored guard, read the way the target selects a branch:
/// only true takes it (beyond10x/ess#234).
///
/// A guard that stays `Unknown` only because a fact it reads is absent from a row the arrangement
/// knows whole — an `Optional` field no step wrote ([`row_truth`], #239), a member of a struct
/// held there, or an `Optional` input member the witness leaves out — is the specification's own
/// unknown, which every target reads as not taken: it is `False` here. An `Unknown` the arrangement
/// caused — a field it did not determine, an ordering no scale decides — stays `Unknown`. Never
/// for a leaf or conjunct of a guard: under `not` the specification's unknown stays unknown.
pub(super) fn guard_truth_with(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
    held: Option<&super::StateName>,
    predicate: &Predicate,
    input: Option<(&ResolvedCommand, &BTreeMap<String, Node>)>,
) -> Truth {
    evaluate_row(ir, entity, settled, unwritten, held, predicate, input, true)
}

/// ess/29, beyond10x/ess#727: where the plain input of a sibling `outcome` that no guard selects
/// leaves a narrowed external branch's subject guard undecided or true (a quantifier over an empty
/// list), the fields of `sent` changed to an input the branch's own `when:` admits and its subject
/// guard refutes, with that branch. The sibling still takes the row, whatever the provider says, so
/// a target that skips the subject guard answers the forced branch instead and fails. Only a
/// sibling nothing guards is moved, only a field its payload does not source, and only where every
/// other branch's input guard stays refuted.
#[allow(clippy::too_many_arguments)]
pub(super) fn near_miss<'a>(
    ir: &EssIr,
    command: &'a ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    state: &super::StateName,
    sent: &BTreeMap<String, Node>,
) -> Option<(&'a ResolvedOutcome, BTreeMap<String, Node>)> {
    if !matches!(outcome.condition, ResolvedCondition::Otherwise) {
        return None;
    }
    let branch = command.outcomes.iter().find(|branch| {
        narrowing(&branch.condition).is_some() && external_input(&branch.condition).is_some()
    })?;
    let guard = narrowing(&branch.condition)?;
    let own = external_input(&branch.condition)?;
    let sourced = format!("{:?}{:?}", outcome.payload, outcome.error_payload);
    let others: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter(|other| other.name != branch.name && other.name != outcome.name)
        .filter_map(|other| input_guard(&other.condition))
        .collect();
    let rivals: Vec<Predicate> = guarded(command)
        .filter(|other| other.name != branch.name && other.name != outcome.name)
        .filter_map(|other| stored(&other.condition))
        .collect();
    candidates(ir, command, &[own], Distinction::PLAIN)
        .ok()?
        .into_iter()
        .find_map(|candidate| {
            let changed: BTreeMap<String, Node> = candidate
                .into_iter()
                .filter(|(field, value)| {
                    sent.get(field).is_some_and(|held| held != value)
                        && !sourced.contains(&format!("\"{field}\""))
                })
                .collect();
            if changed.is_empty() {
                return None;
            }
            let mut input = sent.clone();
            input.extend(changed.clone());
            let facts = crate::input::flatten_partial(ir, command, &input).ok()?;
            if !decides(&facts, &[own], true).ok()? || !decides(&facts, &others, false).ok()? {
                return None;
            }
            // A guard reading an input left unbound stays undecided: absent is not false.
            let refuted = |predicate: &Predicate| {
                let bound = predicate.fact_paths().iter().all(|path| {
                    !matches!(path.segments(), [root, field, ..]
                        if root == ess_domain::command::subject_fact::INPUT_NAMESPACE
                            && !input.contains_key(field))
                });
                bound
                    && guard_truth_with(
                        ir,
                        entity,
                        settled,
                        &BTreeSet::new(),
                        Some(state),
                        predicate,
                        Some((command, &input)),
                    ) == Truth::False
            };
            // Every other guarded branch's whole guard, the row part included, must stay refuted:
            // an input another branch's subject guard selects is answered by that branch.
            (refuted(guard) && rivals.iter().all(refuted)).then_some(changed)
        })
        .map(|changed| (branch, changed))
}

/// Whether every leaf of `predicate` that `facts` leave `Unknown` reads a fact they hold absent:
/// a `null` or left-out value under a root they bind, never an `input.` path without an input.
fn unknown_by_absence(predicate: &Predicate, facts: &RowAndInput<'_>) -> bool {
    let mut found = Vec::new();
    leaves(predicate, &mut found);
    let absent = |path: &&FactPath| {
        (facts.input.is_some() || input_path(path).is_none())
            && ess_primitives::facts::FactSource::fact(facts, path).is_none()
            && !ess_primitives::facts::FactSource::present(facts, path)
    };
    found
        .iter()
        .all(|leaf| leaf.evaluate(facts) != Truth::Unknown || leaf.fact_paths().iter().any(absent))
}

/// `predicate` decided leaf by leaf, each leaf by `leaf` and `and`, `or` and `not` by Kleene's
/// three-valued logic, as [`Predicate::evaluate`] combines them.
///
/// [`evaluate_row`] leaves a whole predicate `Unknown` where any field it reads holds a value
/// synthesis does not know (a generated one); read leaf by leaf, that field leaves only its own
/// leaves unknown, and the leaves with known values decide wherever they can.
fn leafwise(predicate: &Predicate, leaf: &dyn Fn(&Predicate) -> Truth) -> Truth {
    match predicate {
        Predicate::All(children) => children
            .iter()
            .fold(Truth::True, |truth, child| truth.and(leafwise(child, leaf))),
        Predicate::Any(children) => children
            .iter()
            .fold(Truth::False, |truth, child| truth.or(leafwise(child, leaf))),
        Predicate::Not(inner) => leafwise(inner, leaf).not(),
        other => leaf(other),
    }
}

thread_local! {
    /// How many stored fields of arranged rows were bound to facts on this thread ([`fields_bound`]).
    static FIELDS_BOUND: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `run` returns, and how many stored fields of arranged rows were bound to facts on this
/// thread while it ran.
pub(super) fn fields_bound<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = FIELDS_BOUND.with(std::cell::Cell::get);
    let out = run();
    (out, FIELDS_BOUND.with(std::cell::Cell::get) - before)
}

/// The count of [`FIELDS_BOUND`] on this thread.
pub(super) fn taken_fields_bound() -> u64 {
    FIELDS_BOUND.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`FIELDS_BOUND`] on this thread.
pub(super) fn add_fields_bound(more: u64) {
    FIELDS_BOUND.with(|it| it.set(it.get() + more));
}

thread_local! {
    /// How many times [`hinted`] was asked on this thread, and how many times it made its inputs
    /// ([`inputs_made`]).
    static INPUTS_MADE: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

/// What `run` returns, how many times an arranging branch's inputs toward a goal were asked for on
/// this thread while it ran, and how many times they were made.
pub(super) fn inputs_made<R>(run: impl FnOnce() -> R) -> (R, u64, u64) {
    let (asked, made) = INPUTS_MADE.with(std::cell::Cell::get);
    let out = run();
    let (now_asked, now_made) = INPUTS_MADE.with(std::cell::Cell::get);
    (out, now_asked - asked, now_made - made)
}

/// How many times [`hinted`] was asked and how many times it made its inputs on this thread
/// ([`INPUTS_MADE`]).
pub(super) fn taken_inputs_made() -> (u64, u64) {
    INPUTS_MADE.with(std::cell::Cell::get)
}

/// Adds `more`, the askings and the makings, to the counts of [`INPUTS_MADE`] on this thread.
pub(super) fn add_inputs_made(more: (u64, u64)) {
    INPUTS_MADE.with(|work| {
        let (asked, made) = work.get();
        work.set((asked + more.0, made + more.1));
    });
}

/// What of a stored row's binding no predicate changes, bound once for every predicate decided over
/// the row ([`evaluate_row`]).
///
/// A predicate reads one or two of a row's fields, and binding the whole row again for each — every
/// field, nested lists included — made each decision cost the width of the row, while a search
/// decides many guards, hints and leaves over every row it meets. What one predicate binds
/// otherwise is bound beside it ([`RowFacts`]).
struct BoundRow {
    /// The value each field holds: a literal the arrangement settled, a `now_offset` read at the
    /// reference instant the guards are decided at, `null` for an `Optional` field no step wrote.
    values: BTreeMap<String, Node>,
    /// The fields holding a row the arrangement made, and which row.
    instances: Vec<(String, super::InstanceName)>,
    /// `values`, bound against the entity's declared fields.
    bound: crate::input::BoundFields,
    /// The values naming no declared field (a settled identity), which the binding refuses unless a
    /// predicate leaves them out or binds them at a field of their own.
    stray: Vec<String>,
}

impl BoundRow {
    fn new(
        ir: &EssIr,
        entity: &EntityHandle,
        settled: &BTreeMap<String, super::Determined>,
        unwritten: &BTreeSet<String>,
    ) -> Self {
        let declared = ir.entity(entity);
        let mut values: BTreeMap<String, Node> = settled
            .iter()
            .filter_map(|(name, determined)| match &determined.value {
                ScenarioValue::NowOffset { seconds } => crate::now_offset::reference()
                    .plus_seconds(*seconds)
                    .map(|instant| (name.clone(), Node::Text(instant.to_rfc3339()))),
                other => other
                    .as_literal()
                    .map(|value| (name.clone(), value.clone())),
            })
            .collect();
        // An `Optional` field no step of the arrangement wrote holds nothing (beyond10x/ess#239):
        // the row as its creator left it, which `{exists: false}` and `not defined()` select.
        for field in unwritten {
            if !settled.contains_key(field) {
                values.insert(field.clone(), Node::Null);
            }
        }
        let instances = settled
            .iter()
            .filter_map(|(name, determined)| match &determined.value {
                ScenarioValue::Instance { instance } => Some((name.clone(), instance.clone())),
                _ => None,
            })
            .collect();
        let bound = crate::input::bind_fields(ir, &declared.fields, &values);
        let stray: Vec<String> = values
            .keys()
            .filter(|name| !declared.fields.iter().any(|field| &field.name == *name))
            .cloned()
            .collect();
        count_bound(values.len() - stray.len());
        Self {
            values,
            instances,
            bound,
            stray,
        }
    }
}

/// Counts `fields` stored fields bound to facts ([`fields_bound`]).
fn count_bound(fields: usize) {
    let fields = u64::try_from(fields).unwrap_or(u64::MAX);
    FIELDS_BOUND.with(|count| count.set(count.get().saturating_add(fields)));
}

/// The rows bound for one model ([`bound_row`]), and the inputs [`hinted`] offered for it, kept
/// with the memory [`super::made`] keeps for the model ([`row_memory`]).
///
/// It was one memory per thread, for the model asked last, started again whenever another model
/// was asked: a caller reading and the readings beside it are models of their own, and synthesis
/// moves between them. On a downstream specification of 782 scenarios it started again 559 times,
/// dropping 56,045 bound rows and the inputs of 3,083 branches, and the inputs were made afresh
/// 28,295 times, each a witness search. Kept with the model's own memory, it lasts as long as that
/// memory does, parked with it between two syntheses of a reading, and no model reads another's.
#[derive(Default)]
struct RowMemory {
    /// The rows bound so far, by [`row_key`].
    rows: std::collections::HashMap<u64, Vec<KeptRow>>,
    /// How many rows `rows` holds.
    kept: usize,
    /// The inputs [`hinted`] offered, by entity and branch, each with its hints and distinction.
    hinted: BTreeMap<String, Vec<KeptInputs>>,
}

/// The [`RowMemory`] of `ir`, kept with what [`super::made`] keeps for it; `None` where `ir` is not
/// the model remembered innermost.
fn row_memory(ir: &EssIr) -> Option<std::rc::Rc<std::cell::RefCell<RowMemory>>> {
    super::made::kept(ir, "bound rows", || {
        std::cell::RefCell::new(RowMemory::default())
    })
}

/// One row [`RowMemory`] keeps: what it was bound from, and the binding.
struct KeptRow {
    entity: EntityHandle,
    settled: Vec<(String, ScenarioValue)>,
    unwritten: BTreeSet<String>,
    row: std::rc::Rc<BoundRow>,
}

impl KeptRow {
    fn holds(
        &self,
        entity: &EntityHandle,
        settled: &BTreeMap<String, super::Determined>,
        unwritten: &BTreeSet<String>,
    ) -> bool {
        self.entity == *entity
            && self.settled.len() == settled.len()
            && self.unwritten == *unwritten
            && self
                .settled
                .iter()
                .zip(settled)
                .all(|((name, value), (other, determined))| {
                    name == other && *value == determined.value
                })
    }
}

/// At most this many rows are kept for a model; past it the memory starts again.
const MAX_KEPT_ROWS: usize = 4096;

/// The binding of the row `settled` and `unwritten` describe: kept for the model `made` remembers
/// innermost, so every predicate decided over the row reads one binding; bound anew for any other.
fn bound_row(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
) -> std::rc::Rc<BoundRow> {
    let Some(memory) = row_memory(ir) else {
        return std::rc::Rc::new(BoundRow::new(ir, entity, settled, unwritten));
    };
    let key = row_key(entity, settled, unwritten);
    let known = memory
        .borrow()
        .rows
        .get(&key)
        .and_then(|rows| {
            rows.iter()
                .find(|kept| kept.holds(entity, settled, unwritten))
        })
        .map(|kept| std::rc::Rc::clone(&kept.row));
    if let Some(known) = known {
        return known;
    }
    let row = std::rc::Rc::new(BoundRow::new(ir, entity, settled, unwritten));
    let mut memory = memory.borrow_mut();
    if memory.kept >= MAX_KEPT_ROWS {
        memory.rows.clear();
        memory.kept = 0;
    }
    memory.kept += 1;
    memory.rows.entry(key).or_default().push(KeptRow {
        entity: entity.clone(),
        settled: settled
            .iter()
            .map(|(name, determined)| (name.clone(), determined.value.clone()))
            .collect(),
        unwritten: unwritten.clone(),
        row: std::rc::Rc::clone(&row),
    });
    row
}

/// A hash of what a row is bound from. Rows of one hash are told apart by [`KeptRow::holds`], so
/// two equal values hashing apart cost a second binding, never a wrong one.
fn row_key(
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    entity.hash(&mut hasher);
    for (name, determined) in settled {
        name.hash(&mut hasher);
        std::mem::discriminant(&determined.value).hash(&mut hasher);
        match &determined.value {
            ScenarioValue::Literal { value } => hash_node(value, &mut hasher),
            ScenarioValue::NowOffset { seconds } => seconds.hash(&mut hasher),
            ScenarioValue::Instance { instance } => instance.hash(&mut hasher),
            _ => {}
        }
    }
    unwritten.hash(&mut hasher);
    hasher.finish()
}

fn hash_node(node: &Node, hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    std::mem::discriminant(node).hash(hasher);
    match node {
        Node::Null => {}
        Node::Bool(value) => value.hash(hasher),
        Node::Number(number) => number.get().to_bits().hash(hasher),
        Node::Text(text) => text.hash(hasher),
        Node::Seq(items) => {
            items.len().hash(hasher);
            for item in items {
                hash_node(item, hasher);
            }
        }
        Node::Map(members) => {
            members.len().hash(hasher);
            for (name, value) in members {
                name.hash(hasher);
                hash_node(value, hasher);
            }
        }
    }
}

/// An arranged row as one predicate reads it: the row's binding ([`BoundRow`]), with the fields the
/// predicate binds otherwise — left out, or bound to a value of their own — read from `overlay`
/// alone. A field's facts all lie under its name, so whole fields are replaced.
struct RowFacts<'a> {
    ir: &'a EssIr,
    fields: &'a [ess_compiler::ir::ResolvedField],
    base: &'a ess_primitives::facts::FactStore,
    own: &'a BTreeMap<String, Option<Node>>,
    overlay: ess_primitives::facts::FactStore,
}

impl RowFacts<'_> {
    fn store(&self, path: &FactPath) -> &ess_primitives::facts::FactStore {
        if self.own.contains_key(path.namespace()) {
            &self.overlay
        } else {
            self.base
        }
    }
}

impl ess_primitives::facts::FactSource for RowFacts<'_> {
    fn fact(&self, path: &FactPath) -> Option<ess_primitives::facts::FactValue> {
        self.store(path).fact(path)
    }

    fn present(&self, path: &FactPath) -> bool {
        self.store(path).present(path)
    }

    fn scales(&self) -> &ess_primitives::facts::Scales {
        self.base.scales()
    }

    fn orders_as_instant(&self, path: &FactPath) -> bool {
        crate::input::declared_as(
            self.ir,
            self.fields,
            path,
            ess_domain::types::Primitive::Timestamp,
        )
    }

    fn orders_text_by_bytes(&self, path: &FactPath) -> bool {
        !crate::input::declared_as(
            self.ir,
            self.fields,
            path,
            ess_domain::types::Primitive::Duration,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_row(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
    held: Option<&super::StateName>,
    predicate: &Predicate,
    input: Option<(&ResolvedCommand, &BTreeMap<String, Node>)>,
    as_guard: bool,
) -> Truth {
    evaluate_row_flat(
        ir, entity, settled, unwritten, held, predicate, input, None, as_guard,
    )
}

/// [`evaluate_row`], with `input` already flattened as `flat` where the caller holds it.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)] // One row bound once, then each override in order.
fn evaluate_row_flat(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    unwritten: &BTreeSet<String>,
    held: Option<&super::StateName>,
    predicate: &Predicate,
    input: Option<(&ResolvedCommand, &BTreeMap<String, Node>)>,
    flat: Option<&crate::InputFacts<'_>>,
    as_guard: bool,
) -> Truth {
    let declared = ir.entity(entity);
    let row = bound_row(ir, entity, settled, unwritten);
    // What this predicate binds otherwise than the row: a field left out (`None`), or bound to a
    // value of its own.
    let mut own: BTreeMap<String, Option<Node>> = BTreeMap::new();
    // A stored instant the predicate orders against the current time is held only as a
    // `now_offset` its creator was sent, read at the reference instant the guards are decided at
    // (ess/22, A3); a literal one would be decided at the reference and not at a run, so it is
    // left undetermined, as a generated one is.
    for (path, _) in crate::now_offset::now_compared(predicate)
        .into_iter()
        .filter(|(_, whole)| *whole)
    {
        let root = path.namespace();
        if declared.fields.iter().any(|field| field.name == root)
            && matches!(
                settled.get(root).map(|determined| &determined.value),
                Some(ScenarioValue::Literal { value }) if *value != Node::Null
            )
        {
            own.insert(root.to_owned(), None);
        }
    }
    let holds = |own: &BTreeMap<String, Option<Node>>, name: &str| {
        own.get(name)
            .map_or_else(|| row.values.contains_key(name), Option::is_some)
    };
    // A field holding a row the arrangement made — the review a later `updates:` stored — holds a
    // value, whichever identity that row is given: `defined()` is decided on it, and every other
    // reading stays undecided (beyond10x/ess#553).
    for (name, instance) in &row.instances {
        if !holds(&own, name) && only_defined(predicate, name) {
            if let Some(token) = row_token(ir, &declared.fields, name, instance) {
                own.insert(name.clone(), Some(token));
            }
        }
    }
    // A link to the owner compared with an input naming an arranged owner is bound as that
    // owner's token, which the input carries too (beyond10x/ess#193).
    if let Some((command, sent)) = input {
        own.extend(
            link_facts(ir, command, entity, settled, predicate, sent)
                .into_iter()
                .map(|(name, token)| (name, Some(token))),
        );
    }
    for path in predicate.fact_paths() {
        let root = path.namespace();
        if declared.fields.iter().any(|field| field.name == root) && !holds(&own, root) {
            return Truth::Unknown;
        }
    }
    let mut fields = std::borrow::Cow::Borrowed(declared.fields.as_slice());
    // The identity, where the steps settled it and the predicate reads it, whole or a member of a
    // struct identity: a row-set selector over the identity (ess/23, beyond10x/ess#429, #463) reads
    // the row's own key. A predicate that does not read it is decided without it: the settled key
    // is not a stored field, and binding it there would leave every such predicate unknown.
    let identity = &declared.identity.name;
    if identity_selectors(ir) && holds(&own, identity) {
        if reads_key(predicate, identity) {
            fields.to_mut().push(declared.identity.clone());
            let value = own
                .get(identity)
                .cloned()
                .flatten()
                .or_else(|| row.values.get(identity).cloned());
            own.insert(identity.clone(), value);
        } else {
            own.insert(identity.clone(), None);
        }
    }
    // The held state is bound as `state` at the lifecycle's own type, beside the stored fields.
    if reads_held_state(ir, entity, predicate) {
        let Some(held) = held else {
            return Truth::Unknown;
        };
        fields.to_mut().push(declared.state_field());
        own.insert(
            EntitySpec::STATE.to_owned(),
            Some(Node::Text(held.to_string())),
        );
    }
    // What binding the row and these values together refuses: a field no fact path names, a value
    // not of its field's type, a value naming no field. The fields bound otherwise are bound here.
    if row.bound.unnameable
        || row.bound.refused.iter().any(|name| !own.contains_key(name))
        || row.stray.iter().any(|name| !own.contains_key(name))
    {
        return Truth::Unknown;
    }
    let values: BTreeMap<String, Node> = own
        .iter()
        .filter_map(|(name, value)| value.clone().map(|value| (name.clone(), value)))
        .collect();
    let overlay = if values.is_empty() {
        ess_primitives::facts::FactStore::new()
    } else {
        let bound: Vec<ess_compiler::ir::ResolvedField> = fields
            .iter()
            .filter(|field| values.contains_key(&field.name))
            .cloned()
            .collect();
        count_bound(values.len());
        let Ok(store) =
            crate::input::bind(ir, &bound, &values, crate::input::Completeness::Partial)
        else {
            return Truth::Unknown;
        };
        store
    };
    let row = RowFacts {
        ir,
        fields: &fields,
        base: &row.bound.facts,
        own: &own,
        overlay,
    };
    // An input that does not bind whole (an instance identity the scenario names, beyond10x/ess#727)
    // is bound leaf by leaf from `ess/23`, and a leaf it leaves out is undecided: never read as
    // absent, so a guard over it is not taken for false. Below `ess/23` such an input leaves the
    // predicate undecided, so the document keeps the suite it synthesized, refusals included.
    let mut partial = false;
    let input = match input {
        Some((command, values)) if reads_input(ir, entity, predicate) => match flat {
            Some(facts) => Some(std::borrow::Cow::Borrowed(facts)),
            None => match flatten(ir, command, values) {
                Ok(facts) => Some(std::borrow::Cow::Owned(facts)),
                Err(_) if !identity_selectors(ir) => return Truth::Unknown,
                Err(_) => match crate::input::flatten_partial(ir, command, values) {
                    Ok(facts) => {
                        partial = true;
                        Some(std::borrow::Cow::Owned(facts))
                    }
                    Err(_) => return Truth::Unknown,
                },
            },
        },
        _ => None,
    };
    let facts = RowAndInput { row, input };
    match predicate.evaluate(&facts) {
        Truth::Unknown if as_guard && !partial && unknown_by_absence(predicate, &facts) => {
            Truth::False
        }
        truth => truth,
    }
}

/// Whether a row-set selector over the identity is read as the row's key (ess/23, beyond10x/ess#429):
/// from `ess/23` only, so an `ess/22` document whose selector reads the identity keeps the suite it
/// synthesized, refusals included.
pub(super) fn identity_selectors(ir: &EssIr) -> bool {
    ir.format().major() >= ess_domain::system::FormatVersion::V23.major()
}

/// Whether `predicate` reads the identity named `identity`: the whole of it, or a member of a
/// struct identity (beyond10x/ess#463). Every identity gate of a row-set selector asks this.
pub(super) fn reads_key(predicate: &Predicate, identity: &str) -> bool {
    predicate
        .fact_paths()
        .iter()
        .any(|path| path.namespace() == identity)
}

/// The distinction the second owner a link comparison names is arranged under: past every further
/// instance an arrangement or a view's companion rows number (those stop at
/// [`MAX_CANDIDATES`](super::MAX_CANDIDATES)), so its name is never one they capture as well.
const OTHER_OWNER: Distinction = Distinction::further(super::MAX_CANDIDATES + 1);

/// Every `==` or `!=` a guarded branch's stored predicate writes between the row's link to its
/// owner and an input field of the owner's identity type (beyond10x/ess#193): the input field, and
/// the link field it is compared with.
///
/// `account_id != input.account_id` asks whether the caller names the owner the row was filed
/// under. Neither side is a value the specification spells — the owner is the instance the
/// arrangement created, and the caller names one — so the input is sent as an arranged instance:
/// the row's own owner, or a second one arranged beside it ([`linked_inputs`]).
pub(super) fn links(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    let Some(owned) = ir.owner_of(entity) else {
        return out;
    };
    let Some(link) = ir
        .entity(entity)
        .fields
        .iter()
        .find(|field| field.name == owned.via)
    else {
        return out;
    };
    let mut found = Vec::new();
    for hint in hints(command).iter().chain(&related_over(command, entity)) {
        leaves(hint, &mut found);
    }
    for leaf in found.iter().filter(|leaf| reads_input(ir, entity, leaf)) {
        let Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq | CompareOp::Ne,
            right: Operand::Fact(right),
            ..
        } = leaf
        else {
            continue;
        };
        for (row, other) in [(left, right), (right, left)] {
            let Some(sent) = input_path(other).filter(|sent| sent.segments().len() == 1) else {
                continue;
            };
            let typed = command
                .input
                .iter()
                .find(|field| field.name == sent.namespace())
                .is_some_and(|field| field.type_ref.required() == link.type_ref.required());
            if typed && row.segments().len() == 1 && row.namespace() == link.name {
                out.insert((sent.namespace().to_owned(), link.name.clone()));
            }
        }
    }
    out
}

/// Every predicate a `when_related:` branch of `command` holds of a row of `entity`, in declaration
/// order (beyond10x/ess#271): the related row is compared with the input as a subject row is, so a
/// link comparison over it is one [`links`] names too. Empty for every command reading no related
/// row of `entity`, which keeps the candidates, and so the suites, it had.
fn related_over(command: &ResolvedCommand, entity: &EntityHandle) -> Vec<Predicate> {
    command
        .outcomes
        .iter()
        // From ess/28 every row an `all:` branch lists.
        .flat_map(|outcome| outcome.condition.related_predicates())
        .filter(|(_, read, _)| *read == entity)
        .map(|(_, _, predicate)| predicate.clone())
        .collect()
}

/// Whether any of `predicates` holds a link comparison of `command` ([`links`]): an `==` or `!=`
/// between the row's link to its owner and the input naming an owner. Such a predicate is decided
/// only with the input bound, so every search toward it runs over [`linked_inputs`] (beyond10x/ess
/// #193). A goal over it past [`MAX_BOUNDARIES`] is refused, and so is one the bounded search did not
/// reach where an input naming an arranged owner left it undecided ([`goal_input`]); one every
/// candidate decided and no bounded row meets adds no row, as for every other guard.
fn compares_link(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    predicates: &[Predicate],
) -> bool {
    let pairs = links(ir, command, entity);
    if pairs.is_empty() {
        return false;
    }
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    let pair = |row: &FactPath, other: &FactPath| {
        pairs.iter().any(|(sent, field)| {
            row.segments().len() == 1
                && row.namespace() == field
                && input_path(other).is_some_and(|rest| rest.segments() == [sent.clone()])
        })
    };
    found.iter().any(|leaf| {
        matches!(
            leaf,
            Predicate::Compare {
                left: Operand::Fact(left),
                op: CompareOp::Eq | CompareOp::Ne,
                right: Operand::Fact(right),
             .. } if pair(left, right) || pair(right, left)
        )
    })
}

/// For each of `inputs`, whether an undecided goal on it counts as one the search could not decide:
/// an input naming an arranged owner ([`linked`]), or any input where none of them names one. A
/// plain candidate beside inputs that name an owner leaves a link comparison undecided by
/// construction, and says nothing about whether the goal's row exists.
fn naming_owner(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    inputs: &[BTreeMap<String, Node>],
) -> Vec<bool> {
    let names: Vec<bool> = inputs
        .iter()
        .map(|input| !linked(ir, command, entity, &arrangement.settled, input).is_empty())
        .collect();
    let any = names.contains(&true);
    names.into_iter().map(|named| named || !any).collect()
}

/// The value an input field naming `instance` is chosen at while the search decides a link
/// comparison: a token of the instance at the field's type, which no two instances share. It is
/// never sent — [`prepare`] sends the instance itself in its place, through `Setup::bound`.
pub(super) fn token(
    ir: &EssIr,
    command: &ResolvedCommand,
    field: &str,
    instance: &super::InstanceName,
) -> Option<Node> {
    let path = FactPath::new(field).ok()?;
    let declared = |primitive| crate::input::declared_as(ir, &command.input, &path, primitive);
    let text = format!("instance:{instance}");
    if declared(ess_domain::types::Primitive::Uuid) {
        Some(Node::Text(crate::witness::uuid_of(&text)))
    } else if declared(ess_domain::types::Primitive::String) {
        Some(Node::Text(text))
    } else {
        None
    }
}

/// The owner a link comparison's other side names, and what it is called: an instance of the
/// entity that owns `entity`, arranged under [`OTHER_OWNER`].
fn other_owner(ir: &EssIr, entity: &EntityHandle) -> Option<(EntityHandle, super::InstanceName)> {
    let owned = ir.owner_of(entity)?;
    let name = super::instance_name(&ir.entity(&owned.owner).name, OTHER_OWNER);
    Some((owned.owner, name))
}

/// The arranged owner each link input of `input` names, by input field: the row's own owner, or
/// the [`other_owner`], where the input carries its [`token`]. A field carrying anything else — a
/// literal nobody assigned — names no owner, and the comparison stays undecided.
fn linked(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    input: &BTreeMap<String, Node>,
) -> BTreeMap<String, super::InstanceName> {
    let other = other_owner(ir, entity).map(|(_, name)| name);
    let mut out = BTreeMap::new();
    for (sent, field) in links(ir, command, entity) {
        let Some(ScenarioValue::Instance { instance: own }) =
            settled.get(&field).map(|held| &held.value)
        else {
            continue;
        };
        let Some(value) = input.get(&sent) else {
            continue;
        };
        let known: Vec<(&super::InstanceName, Option<Node>)> = std::iter::once(own)
            .chain(other.iter().filter(|other| *other != own))
            .map(|name| (name, token(ir, command, &sent, name)))
            .collect();
        // Two owners whose tokens coincide cannot be told apart, so neither is named.
        if let [(_, first), (_, second)] = known.as_slice() {
            if first == second {
                continue;
            }
        }
        if let Some((name, _)) = known
            .iter()
            .find(|(_, token)| token.as_ref() == Some(value))
        {
            out.insert(sent, (*name).clone());
        }
    }
    out
}

/// The link fields [`row_truth_with`] binds for `predicate` and this input: each link whose input
/// names an arranged owner, at the row's own owner's [`token`] — where `predicate` reads the link
/// and that input only in `==` or `!=` between the two, or the link in `defined()`. Anything else
/// asked of either — an ordering, a literal, a text test — is a question about the identity's
/// value, which no token answers, and leaves the predicate `Unknown` as before.
fn link_facts(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    predicate: &Predicate,
    input: &BTreeMap<String, Node>,
) -> BTreeMap<String, Node> {
    let named = linked(ir, command, entity, settled, input);
    let mut out = BTreeMap::new();
    for (sent, field) in links(ir, command, entity) {
        let Some(ScenarioValue::Instance { instance: own }) =
            settled.get(&field).map(|held| &held.value)
        else {
            continue;
        };
        if !named.contains_key(&sent) || !only_compared(ir, entity, predicate, &field, &sent) {
            continue;
        }
        if let Some(token) = token(ir, command, &sent, own) {
            out.insert(field, token);
        }
    }
    out
}

/// Whether every leaf of `predicate` reading the row's `field` is `defined(field)`
/// (beyond10x/ess#553).
fn only_defined(predicate: &Predicate, field: &str) -> bool {
    let mut found = Vec::new();
    leaves(predicate, &mut found);
    found.iter().all(|leaf| match leaf {
        Predicate::Defined(path) if path.namespace() == field => path.segments().len() == 1,
        other => !other
            .fact_paths()
            .into_iter()
            .any(|path| path.namespace() == field),
    })
}

/// A value of the stored `field` standing for the arranged row `instance`, as [`token`] gives one
/// for an input field.
fn row_token(
    ir: &EssIr,
    fields: &[ess_compiler::ir::ResolvedField],
    field: &str,
    instance: &super::InstanceName,
) -> Option<Node> {
    let path = FactPath::new(field).ok()?;
    let declared = |primitive| crate::input::declared_as(ir, fields, &path, primitive);
    let text = format!("instance:{instance}");
    if declared(ess_domain::types::Primitive::Uuid) {
        Some(Node::Text(crate::witness::uuid_of(&text)))
    } else if declared(ess_domain::types::Primitive::String) {
        Some(Node::Text(text))
    } else {
        None
    }
}

/// Whether every leaf of `predicate` reading the row's `field` or `input.<sent>` is an `==` or `!=`
/// between exactly those two, or `defined(field)`.
fn only_compared(
    ir: &EssIr,
    entity: &EntityHandle,
    predicate: &Predicate,
    field: &str,
    sent: &str,
) -> bool {
    let mut found = Vec::new();
    leaves(predicate, &mut found);
    let row = |path: &FactPath| path.segments().len() == 1 && path.namespace() == field;
    let input =
        |path: &FactPath| input_path(path).is_some_and(|rest| rest.segments() == [sent.to_owned()]);
    let touches = |path: &FactPath| {
        path.namespace() == field
            || (reads_input(ir, entity, predicate)
                && input_path(path).is_some_and(|rest| rest.namespace() == sent))
    };
    found.iter().all(|leaf| match leaf {
        Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq | CompareOp::Ne,
            right: Operand::Fact(right),
            ..
        } if (row(left) && input(right)) || (input(left) && row(right)) => true,
        Predicate::Defined(path) if row(path) => true,
        other => !other.fact_paths().into_iter().any(&touches),
    })
}

/// Whether a stored-field predicate compares the row with the command's input: a path rooted at
/// `input.`, where the entity declares no field of that name (beyond10x/ess#157).
pub(super) fn reads_input(ir: &EssIr, entity: &EntityHandle, predicate: &Predicate) -> bool {
    let namespace = ess_domain::command::subject_fact::INPUT_NAMESPACE;
    !ir.entity(entity)
        .fields
        .iter()
        .any(|field| field.name == namespace)
        && predicate
            .fact_paths()
            .iter()
            .any(|path| path.namespace() == namespace && path.segments().len() > 1)
}

/// The path under `input.` a stored-field predicate reads, as the input path it names.
fn input_path(path: &FactPath) -> Option<FactPath> {
    let (root, rest) = path.segments().split_first()?;
    (root == ess_domain::command::subject_fact::INPUT_NAMESPACE && !rest.is_empty())
        .then(|| FactPath::from_segments(rest))
}

/// The arranged row, and the input a scenario sends read under `input.`: the one fact source a
/// stored-field predicate over both is evaluated against, each half at its declared types.
struct RowAndInput<'a> {
    row: RowFacts<'a>,
    input: Option<std::borrow::Cow<'a, crate::InputFacts<'a>>>,
}

impl RowAndInput<'_> {
    fn split(&self, path: &FactPath) -> Option<(&crate::InputFacts<'_>, FactPath)> {
        let input = self.input.as_deref()?;
        input_path(path).map(|rest| (input, rest))
    }
}

impl ess_primitives::facts::FactSource for RowAndInput<'_> {
    fn fact(&self, path: &FactPath) -> Option<ess_primitives::facts::FactValue> {
        match self.split(path) {
            Some((input, rest)) => input.fact(&rest),
            None => self.row.fact(path),
        }
    }

    /// `defined()` over an `Optional` struct, list or map reads the presence the row or the input
    /// recorded for it, which no fact carries (beyond10x/ess#176).
    fn present(&self, path: &FactPath) -> bool {
        match self.split(path) {
            Some((input, rest)) => input.present(&rest),
            None => self.row.present(path),
        }
    }

    /// Without an input, whether one holds a field is not known: `defined(input.poster)` is
    /// undecided there, as a comparison with it is, never false. Read as absent, a guard
    /// `all: [defined(input.poster), delegate != input.poster]` was taken as refuted on every row
    /// for every input, and a row it selects for the input later sent was arranged beside the run.
    fn observed_presence(&self, path: &FactPath) -> Option<bool> {
        if self.input.is_none() && input_path(path).is_some() {
            return None;
        }
        Some(self.present(path))
    }

    fn scales(&self) -> &ess_primitives::facts::Scales {
        self.row.scales()
    }

    fn orders_as_instant(&self, path: &FactPath) -> bool {
        match self.split(path) {
            Some((input, rest)) => input.orders_as_instant(&rest),
            None => self.row.orders_as_instant(path),
        }
    }

    fn orders_text_by_bytes(&self, path: &FactPath) -> bool {
        match self.split(path) {
            Some((input, rest)) => input.orders_text_by_bytes(&rest),
            None => self.row.orders_text_by_bytes(path),
        }
    }

    /// The reference instant every guard of the decision is decided at, a stored row's ordering
    /// against `now` included (ess/22, A3): the instant each `now_offset` a row holds is read
    /// from, as an input guard's is ([`crate::now_offset::reference`]).
    fn now(&self) -> Option<ess_primitives::time::Rfc3339Instant> {
        Some(crate::now_offset::reference())
    }
}

/// `predicate` with every comparison between the row and the input replaced by `Always`: what the
/// arranging branches' input search is handed, because an `input.` path names nothing of theirs.
fn without_input(ir: &EssIr, entity: &EntityHandle, predicate: &Predicate) -> Predicate {
    match predicate {
        Predicate::All(children) => Predicate::All(
            children
                .iter()
                .map(|child| without_input(ir, entity, child))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .iter()
                .map(|child| without_input(ir, entity, child))
                .collect(),
        ),
        Predicate::Not(inner) => Predicate::Not(Box::new(without_input(ir, entity, inner))),
        leaf if reads_input(ir, entity, leaf) => Predicate::Always,
        other => other.clone(),
    }
}

/// Every comparison between the row and the input, grounded on this arrangement: the stored side
/// replaced by the value the row holds, the input side by the input path it names. Handed to the
/// candidate search beside the command's own guards, its literals are the values the input is
/// tried at — the row's value, and by rule 3 its neighbours — so one candidate names the stored
/// value and another does not, and the guard is witnessed both ways (beyond10x/ess#157). A
/// comparison inside a quantifier over a stored list or map is grounded once per element the row
/// holds ([`ground_leaf`], beyond10x/ess#240).
pub(super) fn grounded(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    predicates: &[Predicate],
) -> Vec<Predicate> {
    grounded_in(ir, entity, settled, predicates, None)
}

/// Every `defined(input.x)` the predicates over the row read, as the input guard `defined(x)`:
/// handed to the candidate search, it offers an input leaving `x` out, which grounding never
/// does because a presence test has no value to ground. `not defined(input.tenant)` is decided
/// only on an input without `tenant`.
pub(super) fn input_presence(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
) -> Vec<Predicate> {
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    let mut presence: Vec<Predicate> = Vec::new();
    for leaf in found {
        if let Predicate::Defined(path) = &leaf {
            if reads_input(ir, entity, &leaf) {
                if let Some(path) = input_path(path) {
                    let guard = Predicate::Defined(path);
                    if !presence.contains(&guard) {
                        presence.push(guard);
                    }
                }
            }
        }
    }
    presence
}

/// `defined(f)` for every stored field `f` of the row a comparison with the input reads:
/// handed to the row search as hints, they steer a creator toward a row holding `f`, which the
/// comparison itself never does because its input side names nothing of the creator's
/// ([`without_input`]). `tenant != input.tenant` is decided only on a row holding a tenant.
pub(super) fn compared_presence(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
) -> Vec<Predicate> {
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    let mut presence: Vec<Predicate> = Vec::new();
    for leaf in found {
        if !matches!(leaf, Predicate::Compare { .. }) || !reads_input(ir, entity, &leaf) {
            continue;
        }
        for path in leaf.fact_paths() {
            if input_path(path).is_some() {
                continue;
            }
            let guard = Predicate::Defined(path.clone());
            if !presence.contains(&guard) {
                presence.push(guard);
            }
        }
    }
    presence
}

/// `defined(f)` for every `Optional` stored field `f` of `entity` that one of `guards`, the stored
/// guards of a command, compares with the input in a leaf and never tests for presence:
/// `tenant != input.tenant` is decided only where both sides hold a value, and a row leaving
/// `tenant` out leaves it `Unknown`, which every target reads as not taken and the interpreter
/// reports unsupported. Handed to the row search as hints, they steer it to a row holding the
/// field, so no side of the comparison reads an absence: the addressed subject's and every related
/// row's alike. A guard that tests the field for presence itself (`all: [defined(tenant), …]`) is
/// decided on a row leaving it out, and adds nothing.
pub(super) fn plain_presence(
    ir: &EssIr,
    entity: &EntityHandle,
    guards: &[Predicate],
) -> Vec<Predicate> {
    let optional = |path: &FactPath| {
        ir.entity(entity)
            .fields
            .iter()
            .any(|field| field.name == path.namespace() && field.type_ref.is_optional())
    };
    let mut presence: Vec<Predicate> = Vec::new();
    for predicate in guards {
        let mut found = Vec::new();
        leaves(predicate, &mut found);
        let tested: Vec<&FactPath> = found
            .iter()
            .filter_map(|leaf| match leaf {
                Predicate::Defined(path) => Some(path),
                _ => None,
            })
            .collect();
        for guard in compared_presence(ir, entity, std::slice::from_ref(predicate)) {
            let Predicate::Defined(path) = &guard else {
                continue;
            };
            if optional(path) && !tested.contains(&path) && !presence.contains(&guard) {
                presence.push(guard);
            }
        }
    }
    presence
}

/// [`grounded`] the other way round: every comparison between the row and an input field `fixed`
/// already holds, the input side replaced by the value held there and the stored side left the
/// field it reads. Handed to the stored-row search as hints, its literals are the values the row
/// is tried at, so a row on either side of `team != input.key.team` is reached where the input's
/// `key` is a captured instance whose value the arrangement fixed (beyond10x/ess#521).
pub(super) fn grounded_on_input(
    ir: &EssIr,
    entity: &EntityHandle,
    fixed: &BTreeMap<String, Node>,
    predicates: &[Predicate],
) -> Vec<Predicate> {
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    let held = |path: &FactPath| -> Option<Operand> {
        let path = input_path(path)?;
        let (root, rest) = path.segments().split_first()?;
        let mut node = fixed.get(root.as_str())?;
        for segment in rest {
            let Node::Map(entries) = node else {
                return None;
            };
            node = entries.get(segment)?;
        }
        super::fact_value(node).map(Operand::Literal)
    };
    found
        .iter()
        .filter(|leaf| reads_input(ir, entity, leaf))
        .filter_map(|leaf| {
            // A quantifier over a stored collection comparing its elements with the input —
            // `exists entry in entries: entry.action == input.action` — keeps its collection and
            // binder, its body's input side replaced by the value held there: the row is steered
            // toward a collection holding an element that matches the input already chosen.
            if let Predicate::Exists(quantified) | Predicate::Forall(quantified) = leaf {
                quantified.over.fact()?;
                let body = held_in_body(&quantified.body, &held)?;
                let quantified = Box::new(ess_primitives::predicate::Quantified {
                    over: quantified.over.clone(),
                    bind: quantified.bind.clone(),
                    body,
                });
                return Some(if matches!(leaf, Predicate::Exists(_)) {
                    Predicate::Exists(quantified)
                } else {
                    Predicate::Forall(quantified)
                });
            }
            let Predicate::Compare {
                left,
                op,
                right,
                kind,
            } = leaf
            else {
                return None;
            };
            let side = |operand: &Operand| match operand {
                Operand::Fact(path) if input_path(path).is_some() => held(path),
                Operand::Fact(_) | Operand::Literal(_) => Some(operand.clone()),
                _ => None,
            };
            let (left, right) = (side(left)?, side(right)?);
            matches!(
                (&left, &right),
                (Operand::Fact(_), Operand::Literal(_)) | (Operand::Literal(_), Operand::Fact(_))
            )
            .then(|| Predicate::Compare {
                left,
                op: *op,
                right,
                kind: *kind,
            })
        })
        .collect()
}

/// A quantifier's body for [`grounded_on_input`]: each comparison's input side replaced by the
/// value `held` gives it, and every fact and literal kept. `None` where the body reads an input
/// field nothing holds, compares a computed operand, or reads the input in a leaf other than a
/// comparison.
fn held_in_body(
    body: &Predicate,
    held: &dyn Fn(&FactPath) -> Option<Operand>,
) -> Option<Predicate> {
    let reads = |predicate: &Predicate| {
        predicate
            .fact_paths()
            .iter()
            .any(|path| input_path(path).is_some())
    };
    match body {
        Predicate::All(children) => children
            .iter()
            .map(|child| held_in_body(child, held))
            .collect::<Option<Vec<_>>>()
            .map(Predicate::All),
        Predicate::Any(children) => children
            .iter()
            .map(|child| held_in_body(child, held))
            .collect::<Option<Vec<_>>>()
            .map(Predicate::Any),
        Predicate::Not(inner) => {
            held_in_body(inner, held).map(|inner| Predicate::Not(Box::new(inner)))
        }
        Predicate::Compare {
            left,
            op,
            right,
            kind,
        } => {
            let side = |operand: &Operand| match operand {
                Operand::Fact(path) if input_path(path).is_some() => held(path),
                Operand::Fact(_) | Operand::Literal(_) => Some(operand.clone()),
                _ => None,
            };
            Some(Predicate::Compare {
                left: side(left)?,
                op: *op,
                right: side(right)?,
                kind: *kind,
            })
        }
        other => (!reads(other)).then(|| other.clone()),
    }
}

/// [`grounded_on_input`] for a comparison over the row that reads `input.<field>`, `field` the
/// input the row is sent through: that input is the identity the row is created under, so it is
/// read as the row's identity, and every other input it reads is held at the value `fixed` gives
/// it, a function of one such input evaluated there. With `unit_id` fixed at `a:b`,
/// `split_part(input.unit_id, ":", 1) != input.plan_id` becomes `"a" != <identity>`: handed to
/// the row search as a hint, it steers the row's creator onto the identity `a` and beside it, so
/// the predicate is decided both ways on a row the send names (`docs/design/text-split-part.md`).
/// A comparison reading an input nothing holds, or neither side of it the identity, grounds
/// nothing.
pub(super) fn grounded_on_identity(
    ir: &EssIr,
    entity: &EntityHandle,
    fixed: &BTreeMap<String, Node>,
    predicates: &[Predicate],
    field: &str,
) -> Vec<Predicate> {
    let identity = FactPath::from_segments(vec![ir.entity(entity).identity.name.clone()]);
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    let names_row = |path: &FactPath| {
        input_path(path).is_some_and(|rest| rest.segments() == [field.to_owned()])
    };
    let held = |path: &FactPath| -> Option<ess_primitives::facts::FactValue> {
        let path = input_path(path)?;
        let (root, rest) = path.segments().split_first()?;
        let mut node = fixed.get(root.as_str())?;
        for segment in rest {
            let Node::Map(entries) = node else {
                return None;
            };
            node = entries.get(segment)?;
        }
        super::fact_value(node)
    };
    let side = |operand: &Operand| -> Option<Operand> {
        match operand {
            Operand::Fact(path) if names_row(path) => Some(Operand::Fact(identity.clone())),
            Operand::Fact(path) if input_path(path).is_some() => held(path).map(Operand::Literal),
            Operand::Derived(derived) if names_row(derived.parent()) => {
                Some(Operand::Derived(derived.with_parent(identity.clone())))
            }
            Operand::Derived(derived) if input_path(derived.parent()).is_some() => {
                derived.value_with(&held).map(Operand::Literal)
            }
            Operand::Offset(offset) if input_path(&offset.base).is_some() => None,
            other => Some(other.clone()),
        }
    };
    found
        .iter()
        .filter_map(|leaf| {
            let Predicate::Compare {
                left,
                op,
                right,
                kind,
            } = leaf
            else {
                return None;
            };
            let reads_row = [left, right]
                .into_iter()
                .filter_map(Operand::fact_path)
                .any(names_row);
            if !reads_row || !reads_input(ir, entity, leaf) {
                return None;
            }
            Some(Predicate::Compare {
                left: side(left)?,
                op: *op,
                right: side(right)?,
                kind: *kind,
            })
        })
        .collect()
}

/// What [`grounded`] leaves out and a quantifier over the command's input grounds: its body's
/// comparisons with the row, the stored side replaced by the value the row holds and the element
/// left the input element it reads (beyond10x/ess#516). `not (exists audience in input.aud:
/// audience == {fact: client_id})` grounds `exists audience in aud: audience == <client_id held>`,
/// and the candidate search, which reads a quantifier's body on a one-element list, tries the
/// list holding the row's value. Empty where `predicates` have no such quantifier.
fn grounded_over_input(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    predicates: &[Predicate],
) -> Vec<Predicate> {
    let plain = grounded(ir, entity, settled, predicates);
    grounded_in(ir, entity, settled, predicates, Some(&[]))
        .into_iter()
        .filter(|predicate| !plain.contains(predicate))
        .collect()
}

/// [`grounded`], with a quantifier over the input grounded too where `free` is given
/// ([`grounded_over_input`]).
fn grounded_in(
    ir: &EssIr,
    entity: &EntityHandle,
    settled: &BTreeMap<String, super::Determined>,
    predicates: &[Predicate],
    free: Option<&[&str]>,
) -> Vec<Predicate> {
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    let mut out = Vec::new();
    for leaf in found.iter().filter(|leaf| reads_input(ir, entity, leaf)) {
        ground_leaf(settled, &[], free, leaf, &mut out);
    }
    out
}

/// The input path `path` reads, where it reads one: an element of a quantifier over the input
/// (`free`) as itself, an `input.` path as the path under it. `None` for a stored read, including
/// one rooted at a binder over a stored collection (`bound`), which the innermost binder decides.
fn input_side(path: &FactPath, bound: &[(&str, &Node)], free: &[&str]) -> Option<FactPath> {
    let root = path.namespace();
    if bound.iter().any(|(name, _)| *name == root) {
        return None;
    }
    if free.contains(&root) {
        return Some(path.clone());
    }
    input_path(path)
}

/// The value the row holds at `path`, reading a quantifier's binder as the element it is bound to
/// (innermost first): a struct member by name, a list element by its ordinal.
fn held_node(
    settled: &BTreeMap<String, super::Determined>,
    bound: &[(&str, &Node)],
    path: &FactPath,
) -> Option<Node> {
    let (root, rest) = path.segments().split_first()?;
    let mut node = match bound.iter().rev().find(|(name, _)| name == root) {
        Some((_, element)) => *element,
        None => settled.get(root)?.value.as_literal()?,
    };
    for segment in rest {
        node = match node {
            Node::Map(entries) => entries.get(segment)?,
            Node::Seq(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(node.clone())
}

/// A byte length of an input stays the byte length of that input; one of a stored text is the number
/// the row's text measures, or grounds nothing where the row holds none (decision 11).
fn ground_derived(
    settled: &BTreeMap<String, super::Determined>,
    bound: &[(&str, &Node)],
    free: &[&str],
    derived: &ess_primitives::predicate::Derived,
) -> Option<Operand> {
    let parent = derived.parent();
    match input_side(parent, bound, free) {
        Some(rest) => Some(Operand::Derived(derived.with_parent(rest))),
        None => derived
            .value_with(&|path| {
                held_node(settled, bound, path)
                    .as_ref()
                    .and_then(super::fact_value)
            })
            .map(Operand::Literal),
    }
}

/// One leaf of a row/input comparison, grounded on the row: a comparison with its stored side
/// replaced by the value held there; a quantifier over a stored collection once per element the row
/// holds, its binder read as that element (beyond10x/ess#240). A map's elements are its values in
/// key order — what the quantifier binds — and a list's its elements, so `exists r in
/// redirect_uris: r == input.application` over a row holding `{k: v}` grounds `v == application`,
/// and the input is tried at `v`, which satisfies it, and at its neighbours, which do not. An empty
/// collection grounds nothing: the input cannot move a quantifier over it.
///
/// A quantifier over the input is grounded only where `free` is given ([`grounded_over_input`]):
/// once, its body's leaves grounded with its binder in `free` — read as the input element it
/// names — and each wrapped in the quantifier again, over the input path.
#[allow(clippy::too_many_lines)]
fn ground_leaf(
    settled: &BTreeMap<String, super::Determined>,
    bound: &[(&str, &Node)],
    free: Option<&[&str]>,
    leaf: &Predicate,
    out: &mut Vec<Predicate>,
) {
    let binders = free.unwrap_or_default();
    let side = |operand: &Operand| -> Option<Operand> {
        match operand {
            Operand::Fact(path) => match input_side(path, bound, binders) {
                Some(rest) => Some(Operand::Fact(rest)),
                None => held_node(settled, bound, path)
                    .as_ref()
                    .and_then(super::fact_value)
                    .map(Operand::Literal),
            },
            // An offset of an input stays an offset of that input; one of a stored value is the
            // value it names (A2), or grounds nothing where the row holds no such value.
            Operand::Offset(offset) => {
                let base = &offset.base;
                match input_side(base, bound, binders) {
                    Some(rest) => Some(Operand::Offset(ess_primitives::predicate::OffsetOperand {
                        base: rest,
                        direction: offset.direction,
                        magnitude: offset.magnitude,
                    })),
                    None => held_node(settled, bound, base)
                        .as_ref()
                        .and_then(super::fact_value)
                        .and_then(|value| offset.value_at(&value))
                        .map(Operand::Literal),
                }
            }
            Operand::Derived(derived) => ground_derived(settled, bound, binders, derived),
            Operand::Literal(value) => Some(Operand::Literal(value.clone())),
        }
    };
    match leaf {
        Predicate::Compare {
            left,
            op,
            right,
            kind,
        } => {
            if let (Some(left), Some(right)) = (side(left), side(right)) {
                // A held value against an offset of an input (`upper == input.to + 5`) is the input
                // against the held value moved back (`to == upper - 5`), with the operator turned
                // round: one input leaf against a literal, whose boundary the ladders try exactly
                // and a unit either side (A2). Where the moved value is past what the type holds,
                // nothing is grounded.
                let (left, op, right) = match (left, right) {
                    (Operand::Literal(held), Operand::Offset(offset)) => {
                        let Some(bound) = offset.reversed(offset.base.clone()).value_at(&held)
                        else {
                            return;
                        };
                        (
                            Operand::Fact(offset.base.clone()),
                            turned(*op),
                            Operand::Literal(bound),
                        )
                    }
                    (left, right) => (left, *op, right),
                };
                // Only a comparison the input takes part in steers the input.
                if matches!(left, Operand::Fact(_))
                    || matches!(right, Operand::Fact(_) | Operand::Offset(_))
                {
                    out.push(Predicate::Compare {
                        kind: *kind,
                        left,
                        op,
                        right,
                    });
                }
            }
        }
        Predicate::TextMatch {
            path,
            op,
            value: ess_primitives::predicate::TextOperand::Fact { path: operand, .. },
        } if !bound.iter().any(|(name, _)| *name == operand.namespace()) => {
            ground_text_operand(settled, bound, binders, path, *op, operand, out);
        }
        // A calendar window over the command's input (`at: input.<path>`) steers the input as a
        // window over that input path: its boundaries are the values the input is tried at
        // (`docs/design/calendar-window-guards.md`). One over a stored field reads no input.
        Predicate::Window(window) => {
            if let Some(rest) = window
                .at
                .fact_path()
                .and_then(|path| input_side(path, bound, binders))
            {
                out.push(Predicate::Window(Box::new(window.map_path(|_| rest))));
            }
        }
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            // A test over another entity's rows (ess/27) is no fact of the subject or the input,
            // and validation keeps it out of a subject guard: nothing is grounded.
            let Some(collection) = quantified.over.fact() else {
                return;
            };
            let bind = quantified.bind.as_str();
            if let Some(over) = free.and_then(|free| input_side(collection, bound, free)) {
                // The binder shadows any outer one of its name.
                let inner: Vec<(&str, &Node)> = bound
                    .iter()
                    .copied()
                    .filter(|(name, _)| *name != bind)
                    .collect();
                let mut elements: Vec<&str> = binders.to_vec();
                elements.push(bind);
                let mut body = Vec::new();
                leaves(&quantified.body, &mut body);
                let mut grounded = Vec::new();
                for leaf in &body {
                    ground_leaf(settled, &inner, Some(&elements), leaf, &mut grounded);
                }
                let universal = matches!(leaf, Predicate::Forall(_));
                out.extend(grounded.into_iter().map(|body| {
                    let quantified = Box::new(ess_primitives::predicate::Quantified {
                        over: ess_primitives::predicate::Collection::Fact(over.clone()),
                        bind: bind.to_owned(),
                        body,
                    });
                    if universal {
                        Predicate::Forall(quantified)
                    } else {
                        Predicate::Exists(quantified)
                    }
                }));
                return;
            }
            let elements = match held_node(settled, bound, collection) {
                Some(Node::Map(entries)) => entries.into_values().collect(),
                Some(Node::Seq(items)) => items,
                _ => Vec::new(),
            };
            let mut body = Vec::new();
            leaves(&quantified.body, &mut body);
            // The element binder shadows an input one of its name.
            let unbound: Option<Vec<&str>> =
                free.map(|free| free.iter().copied().filter(|name| *name != bind).collect());
            for element in &elements {
                let mut inner = bound.to_vec();
                inner.push((bind, element));
                for leaf in &body {
                    ground_leaf(settled, &inner, unbound.as_deref(), leaf, out);
                }
            }
        }
        _ => {}
    }
}

/// A held text against an input (`phone starts_with {input: prefix}`, beyond10x/ess#200), grounded
/// on the row: the input tried at a text the operator holds of against the held one, and at one
/// that differs from it at the deciding character. No predicate spells "a prefix of", so the two
/// are grounded as the values the input is tried at.
fn ground_text_operand(
    settled: &BTreeMap<String, super::Determined>,
    bound: &[(&str, &Node)],
    free: &[&str],
    path: &FactPath,
    op: ess_primitives::predicate::TextOp,
    operand: &FactPath,
    out: &mut Vec<Predicate>,
) {
    let (Some(input), Some(Node::Text(held))) = (
        input_side(operand, bound, free),
        held_node(settled, bound, path),
    ) else {
        return;
    };
    let values: Vec<ess_primitives::facts::FactValue> = [
        crate::witness::text_operand_witness(op, &held),
        crate::witness::text_operand_refutation(op, &held),
    ]
    .into_iter()
    .flatten()
    .map(ess_primitives::facts::FactValue::text)
    .collect();
    if !values.is_empty() {
        out.push(Predicate::AnyOf {
            path: input,
            values,
        });
    }
}

/// `op` with its two sides swapped: `a < b` is `b > a`.
fn turned(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Lt => CompareOp::Gt,
        CompareOp::Le => CompareOp::Ge,
        CompareOp::Gt => CompareOp::Lt,
        CompareOp::Ge => CompareOp::Le,
        other => other,
    }
}

/// The distinction the second and third entries of a spread collection are built at, past every
/// further instance an arrangement numbers ([`MAX_CANDIDATES`](super::MAX_CANDIDATES)) and the
/// second owner ([`OTHER_OWNER`]), so an entry never repeats a value another row of the scenario
/// holds. A row at distinction `d` takes `SPREAD + 2d` and `SPREAD + 2d + 1`.
const SPREAD: usize = 2 * (super::MAX_CANDIDATES + 2);

/// The quantifiers of `predicates` whose collection is stored on the row and whose body compares
/// an element with the command's input (beyond10x/ess#240): the leaves [`spread`] arranges several
/// entries for and [`witnesses_elements`] holds a scenario to.
fn elementwise(ir: &EssIr, entity: &EntityHandle, predicates: &[Predicate]) -> Vec<Predicate> {
    let declared = ir.entity(entity);
    let mut found = Vec::new();
    for predicate in predicates {
        leaves(predicate, &mut found);
    }
    found.retain(|leaf| match leaf {
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            quantified.over.fact().is_some_and(|over| {
                input_path(over).is_none()
                    && declared
                        .fields
                        .iter()
                        .any(|field| field.name == over.namespace())
            }) && reads_input(ir, entity, leaf)
        }
        _ => false,
    });
    found
}

/// Whether any of `predicates` is an [`elementwise`] quantifier.
pub(super) fn has_elementwise(ir: &EssIr, entity: &EntityHandle, predicates: &[Predicate]) -> bool {
    !elementwise(ir, entity, predicates).is_empty()
}

/// Whether the row `node` and `input` witness every [`elementwise`] quantifier of `predicates`
/// element by element (beyond10x/ess#240).
///
/// A quantifier one element decides — an `exists` that holds, a `forall` that fails — must read
/// otherwise over the collection's first element alone, over its last alone, and as the other
/// quantifier, so a target reading only the first value, only the last, or `forall` for `exists`
/// (and the reverse) answers this scenario wrongly. One the whole collection decides — an `exists`
/// that fails, a `forall` that holds — must hold two or more elements, so it is not decided by one
/// value standing in for all of them. A quantifier the row does not decide is not held to either.
pub(super) fn witnesses_elements(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    predicates: &[Predicate],
    node: &Arrangement,
    input: &BTreeMap<String, Node>,
) -> bool {
    let truth = |settled: &BTreeMap<String, super::Determined>, leaf: &Predicate| {
        row_truth_with(
            ir,
            entity,
            settled,
            &node.unwritten,
            Some(&node.state),
            leaf,
            Some((command, input)),
        )
    };
    elementwise(ir, entity, predicates).iter().all(|leaf| {
        let (Predicate::Forall(quantified) | Predicate::Exists(quantified)) = leaf else {
            return true;
        };
        // [`elementwise`] keeps a stored collection only.
        let Some(over) = quantified.over.fact() else {
            return true;
        };
        let exists = matches!(leaf, Predicate::Exists(_));
        let held = truth(&node.settled, leaf);
        let count = match held_node(&node.settled, &[], over) {
            Some(Node::Map(entries)) => entries.len(),
            Some(Node::Seq(items)) => items.len(),
            _ => return true,
        };
        let one_decides = match held {
            Truth::True => exists,
            Truth::False => !exists,
            Truth::Unknown => return true,
        };
        if !one_decides {
            return count >= 2;
        }
        let other = if exists {
            Predicate::Forall(quantified.clone())
        } else {
            Predicate::Exists(quantified.clone())
        };
        let differs = |truth: Truth| truth != held && truth != Truth::Unknown;
        differs(truth(&node.settled, &other))
            && [false, true].into_iter().all(|last| {
                one_element(&node.settled, over, last)
                    .is_some_and(|settled| differs(truth(&settled, leaf)))
            })
    })
}

/// `settled` with the stored collection at `path` cut to its first element, or its `last` — a map
/// to its first or last entry in key order, the order a quantifier walks it in.
fn one_element(
    settled: &BTreeMap<String, super::Determined>,
    path: &FactPath,
    last: bool,
) -> Option<BTreeMap<String, super::Determined>> {
    let (root, rest) = path.segments().split_first()?;
    let mut out = settled.clone();
    let held = out.get_mut(root)?;
    let mut value = held.value.as_literal()?.clone();
    let mut at = &mut value;
    for segment in rest {
        at = match at {
            Node::Map(members) => members.get_mut(segment)?,
            _ => return None,
        };
    }
    match at {
        Node::Map(entries) => {
            let kept = if last {
                entries.pop_last()?
            } else {
                entries.pop_first()?
            };
            *entries = BTreeMap::from([kept]);
        }
        Node::Seq(items) => {
            let kept = if last {
                items.pop()?
            } else {
                items.first()?.clone()
            };
            *items = vec![kept];
        }
        _ => return None,
    }
    held.value = ScenarioValue::Literal { value };
    Some(out)
}

/// Inputs for `driver` that write each stored collection an [`elementwise`] quantifier of `hints`
/// reads with several entries rather than the witness's one (beyond10x/ess#240): the witness input
/// at `distinction`, with the collection's input set to three entries in three shapes — every value
/// distinct, every value the first, and the first value either side of another. Over those an
/// `exists` finds a row where the one matching value is neither first nor last, a `forall` one where
/// several values all satisfy it and one where the one failing value sits in the middle, which is
/// what [`witnesses_elements`] asks of the row a scenario is arranged on.
///
/// The further entries are the witnesses at [`SPREAD`], so no value repeats one another row holds.
/// Empty where no such quantifier reads a field `driver` writes from its input, or where the input
/// cannot hold two distinct entries (a map keyed by a `Boolean` holds two at most).
fn spread(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    hints: &[Predicate],
    distinction: Distinction,
) -> Vec<BTreeMap<String, Node>> {
    let quantifiers = elementwise(ir, entity, hints);
    if quantifiers.is_empty() {
        return Vec::new();
    }
    let mapping = mapped(driver.outcome);
    let guards: Vec<&Predicate> = driver
        .command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    let at = |distinction: Distinction| {
        candidates(ir, driver.command, &guards, distinction)
            .ok()?
            .into_iter()
            .next()
    };
    let Some(base) = at(distinction) else {
        return Vec::new();
    };
    let further = [
        at(Distinction::further(SPREAD + 2 * distinction.get())),
        at(Distinction::further(SPREAD + 2 * distinction.get() + 1)),
    ];
    let mut shapes = vec![base.clone(), base.clone(), base.clone()];
    let mut written = BTreeSet::new();
    for leaf in &quantifiers {
        let (Predicate::Forall(quantified) | Predicate::Exists(quantified)) = leaf else {
            continue;
        };
        let Some(over) = quantified.over.fact() else {
            continue;
        };
        let Some(sent) = mapping.get(over.namespace()) else {
            continue;
        };
        let mut path: Vec<String> = sent.split('.').map(str::to_owned).collect();
        path.extend(over.segments()[1..].iter().cloned());
        if !written.insert(path.clone()) {
            continue;
        }
        let witnesses = std::iter::once(Some(&base))
            .chain(further.iter().map(Option::as_ref))
            .flatten()
            .filter_map(|input| node_at(input, &path));
        let Some(collections) = spread_collection(witnesses) else {
            continue;
        };
        for (shape, collection) in shapes.iter_mut().zip(collections) {
            set_at(shape, &path, collection);
        }
    }
    if written.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<BTreeMap<String, Node>> = Vec::new();
    for shape in shapes {
        if shape != base && !out.contains(&shape) {
            out.push(shape);
        }
    }
    out
}

/// The three collections [`spread`] writes, from the first entry of each witness collection: every
/// value distinct, every value the first, and the first value either side of the second. `None`
/// where the witnesses give fewer than two distinct entries — a map's keys collide, or every value
/// is one value.
fn spread_collection<'n>(witnesses: impl Iterator<Item = &'n Node>) -> Option<[Node; 3]> {
    let mut keys = BTreeSet::new();
    let mut values = Vec::new();
    let mut map = false;
    for collection in witnesses {
        match collection {
            Node::Map(entries) => {
                map = true;
                if let Some((key, value)) = entries.first_key_value() {
                    if keys.insert(key.clone()) {
                        values.push(value.clone());
                    }
                }
            }
            Node::Seq(items) => values.extend(items.first().cloned()),
            _ => {}
        }
    }
    let (first, middle) = match values.as_slice() {
        [first, middle, ..] if values.iter().any(|value| value != first) => {
            (first.clone(), middle.clone())
        }
        _ => return None,
    };
    let odd = (0..values.len())
        .map(|index| {
            if index == 1 {
                middle.clone()
            } else {
                first.clone()
            }
        })
        .collect();
    let layouts = [values.clone(), vec![first; values.len()], odd];
    Some(layouts.map(|layout| {
        if map {
            Node::Map(keys.iter().cloned().zip(layout).collect())
        } else {
            Node::Seq(layout)
        }
    }))
}

/// The node at `path` in a command input, through struct members.
fn node_at<'a>(input: &'a BTreeMap<String, Node>, path: &[String]) -> Option<&'a Node> {
    let (root, rest) = path.split_first()?;
    let mut node = input.get(root)?;
    for segment in rest {
        node = match node {
            Node::Map(members) => members.get(segment)?,
            _ => return None,
        };
    }
    Some(node)
}

/// `input` with the node at `path` replaced, where every step to it exists.
fn set_at(input: &mut BTreeMap<String, Node>, path: &[String], value: Node) {
    let Some((root, rest)) = path.split_first() else {
        return;
    };
    let Some(mut node) = input.get_mut(root) else {
        return;
    };
    for segment in rest {
        node = match node {
            Node::Map(members) => match members.get_mut(segment) {
                Some(member) => member,
                None => return,
            },
            _ => return,
        };
    }
    *node = value;
}

/// The inputs tried against `arrangement` for one command reading stored fields: the witness
/// search over the command's own guards, and over every row/input comparison grounded on the row.
fn inputs_for(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
    let grounded = grounded(ir, entity, &arrangement.settled, &hints(command));
    let over_input = grounded_over_input(ir, entity, &arrangement.settled, &hints(command));
    let mut guards: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    guards.extend(grounded.iter());
    guards.extend(over_input.iter());
    let mut inputs =
        candidates(ir, command, &guards, Distinction::PLAIN).map_err(RefusalCause::NoWitness)?;
    inputs = beside_another(ir, command, &over_input, inputs);
    // The row was arranged from plain witnesses, so a plain input may carry the very value the row
    // holds on every candidate — a text has no neighbour rule 3 could offer. A further witness
    // starts every leaf from another base value, which is the input a comparison with the row
    // needs for its other side. Only where such a comparison exists: every other command keeps the
    // candidates, and so the suites, it had. Each further witness is tried first with the example
    // back at every leaf no decision tells apart, as a further creation sends it.
    if !grounded.is_empty() {
        if let Ok(further) = candidates(ir, command, &guards, Distinction::further(1)) {
            for witness in further {
                inputs.extend(super::exampled_witness(
                    ir, entity, command, &guards, &witness,
                ));
                inputs.push(witness);
            }
        }
    }
    Ok(inputs)
}

/// `inputs` with, first, each list an input quantifier of `over_input` ([`grounded_over_input`])
/// ranges over holding one more element the quantifier's body refutes, ahead of the list's own:
/// an empty list becomes `[other]` and `[held]` becomes `[other, held]`, then `inputs` as they were
/// (story:guard-tests-list-membership). So a branch the row's value in the list selects is sent it
/// behind another element, and one its absence selects a non-empty list, and a target that ignores
/// the list, tests only that it is empty, or reads only its first element answers one of them
/// wrongly. `inputs` unchanged where `over_input` is empty or no such element is found.
fn beside_another(
    ir: &EssIr,
    command: &ResolvedCommand,
    over_input: &[Predicate],
    inputs: Vec<BTreeMap<String, Node>>,
) -> Vec<BTreeMap<String, Node>> {
    let refuted = |input: &BTreeMap<String, Node>, leaf: &Predicate| {
        flatten(ir, command, input)
            .ok()
            .and_then(|facts| decides(&facts, &[leaf], false).ok())
            .unwrap_or(false)
    };
    let mut others: Vec<(Vec<String>, Node)> = Vec::new();
    for leaf in over_input {
        let (Predicate::Exists(quantified) | Predicate::Forall(quantified)) = leaf else {
            continue;
        };
        let Some(over) = quantified.over.fact() else {
            continue;
        };
        let path = over.segments().to_vec();
        if others.iter().any(|(written, _)| *written == path) {
            continue;
        }
        let far =
            candidates(ir, command, &[leaf], Distinction::further(SPREAD)).unwrap_or_default();
        let other = far.iter().find_map(|input| match node_at(input, &path) {
            Some(Node::Seq(items)) if items.len() == 1 && refuted(input, leaf) => {
                items.first().cloned()
            }
            _ => None,
        });
        if let Some(other) = other {
            others.push((path, other));
        }
    }
    if others.is_empty() {
        return inputs;
    }
    let mut out: Vec<BTreeMap<String, Node>> = Vec::new();
    for input in &inputs {
        let mut widened = input.clone();
        for (path, other) in &others {
            if let Some(Node::Seq(items)) = node_at(input, path) {
                if !items.contains(other) {
                    let mut items = items.clone();
                    items.insert(0, other.clone());
                    set_at(&mut widened, path, Node::Seq(items));
                }
            }
        }
        if !out.contains(&widened) {
            out.push(widened);
        }
    }
    for input in inputs {
        if !out.contains(&input) {
            out.push(input);
        }
    }
    out
}

/// [`inputs_for`], and each of them once more for every link comparison ([`links`]) on a row whose
/// link holds an arranged owner (beyond10x/ess#193): sent naming that owner, and — for each link
/// in turn — naming the [`other_owner`] instead. So an `!=` and an `==` between the link and the
/// input are each decided both ways, and a branch on either side is reached.
///
/// Only [`prepare`] offers these, because only it sends the owner named in their place: every other
/// arrangement keeps the candidates, and so the suites, it had.
fn linked_inputs(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
    let inputs = inputs_for(ir, command, entity, arrangement)?;
    Ok(naming_owners(
        ir,
        command,
        entity,
        arrangement,
        inputs,
        &BTreeMap::new(),
    ))
}

/// `inputs`, and each of them once more for every link comparison ([`links`]) on a row whose link
/// holds an arranged owner: sent naming that owner, and — for each link in turn — naming the
/// [`other_owner`] instead ([`linked_inputs`]). A caller offering these sends the owner each names
/// through `Setup::bound` ([`bind_links`]); the related-row search does (beyond10x/ess#271).
///
/// A link input `pins` holds is already bound to an arranged owner, and is sent naming that one
/// whatever the search chose ([`bind_pinned`]). So it is offered only on the side that owner is
/// on: the row's own owner's token where the row was filed under the pinned owner, else the
/// [`other_owner`]'s, which stands for the pinned owner — both differ from the row's own.
pub(super) fn naming_owners(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    mut inputs: Vec<BTreeMap<String, Node>>,
    pins: &BTreeMap<String, super::InstanceName>,
) -> Vec<BTreeMap<String, Node>> {
    let owned: Vec<(String, &super::InstanceName)> = links(ir, command, entity)
        .into_iter()
        .filter_map(
            |(sent, field)| match &arrangement.settled.get(&field)?.value {
                ScenarioValue::Instance { instance } => Some((sent, instance)),
                _ => None,
            },
        )
        .collect();
    if owned.is_empty() {
        return inputs;
    }
    let other = other_owner(ir, entity).map(|(_, name)| name);
    let mut more = Vec::new();
    for input in &inputs {
        let mut same = input.clone();
        for (sent, own) in &owned {
            let named = match pins.get(sent) {
                Some(held) if held != *own => other.as_ref(),
                _ => Some(*own),
            };
            if let Some(token) = named.and_then(|named| token(ir, command, sent, named)) {
                same.insert(sent.clone(), token);
            }
        }
        more.push(same.clone());
        for (sent, _) in owned.iter().filter(|(sent, _)| !pins.contains_key(sent)) {
            if let Some(token) = other
                .as_ref()
                .and_then(|other| token(ir, command, sent, other))
            {
                let mut apart = same.clone();
                apart.insert(sent.clone(), token);
                more.push(apart);
            }
        }
    }
    // A token that is not a value of the field's type (a text newtype narrower than the token) is
    // not a candidate: the comparison then stays undecided and is refused as it was.
    inputs.extend(
        more.into_iter()
            .filter(|input| flatten(ir, command, input).is_ok()),
    );
    inputs
}

/// [`reach_at`] over [`linked_inputs`]. Only an input `accept` takes of the row is offered.
fn reach_linked(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    accept: &dyn Fn(&Arrangement, &BTreeMap<String, Node>) -> bool,
    order: Order,
) -> Result<Option<BTreeMap<String, Node>>, RefusalCause> {
    let Some(key) = super::made::remembers(ir)
        .then(|| selected_key(ir, command, entity, arrangement, order))
        .flatten()
    else {
        for input in linked_inputs(ir, command, entity, arrangement)? {
            if selects(ir, command, entity, arrangement, &input, order)?
                .is_some_and(|branch| branch.name == outcome.name)
                && accept(arrangement, &input)
            {
                return Ok(Some(input));
            }
        }
        return Ok(None);
    };
    let known = super::made::selections(ir, key, || {
        let before = super::related_guard::cuts();
        let inputs = linked_inputs(ir, command, entity, arrangement);
        Selections {
            inputs,
            cuts: super::related_guard::cuts().saturating_sub(before),
            picked: std::cell::RefCell::new(Vec::new()),
        }
    });
    super::related_guard::add_cuts(known.cuts);
    let inputs = known.inputs.as_ref().map_err(Clone::clone)?;
    for (index, input) in inputs.iter().enumerate() {
        let read = known.picked.borrow().get(index).cloned();
        let picked = if let Some((picked, cuts)) = read {
            super::related_guard::add_cuts(cuts);
            picked
        } else {
            let before = super::related_guard::cuts();
            let picked = selects(ir, command, entity, arrangement, input, order)
                .map(|branch| branch.map(|branch| branch.name.clone()));
            let cuts = super::related_guard::cuts().saturating_sub(before);
            let mut kept = known.picked.borrow_mut();
            if kept.len() == index {
                kept.push((picked.clone(), cuts));
            }
            picked
        };
        if picked?.is_some_and(|name| name == outcome.name) && accept(arrangement, input) {
            return Ok(Some(input.clone()));
        }
    }
    Ok(None)
}

/// The inputs [`reach_linked`] offers one row for one command, and the branch [`selects`] picks
/// for each, as far as a branch asked: every branch of the command asks the same, and only which
/// branch it looks for differs. Kept for the length of a synthesis ([`super::made::selections`]).
pub(super) struct Selections {
    /// The inputs, [`linked_inputs`].
    inputs: Result<Vec<BTreeMap<String, Node>>, RefusalCause>,
    /// How many searches for a row beside were cut while they were made, counted as cut again
    /// when they are read back ([`super::related_guard::cuts`]).
    cuts: usize,
    /// The branch picked for each input so far, in input order, and the searches it cut.
    picked: std::cell::RefCell<Vec<Picked>>,
}

/// The branch [`selects`] picked for one input ([`Selections`]), and how many searches for a row
/// beside it cut.
type Picked = (Result<Option<OutcomeName>, RefusalCause>, usize);

/// The key [`Selections`] are remembered by: the command, the row, the order, and every
/// thread-local the inputs read, as [`reached_key`] keys a search. `None` for a command the model
/// does not declare as such (one projected for a related guard).
fn selected_key(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    order: Order,
) -> Option<super::memo_key::Key> {
    ir.commands()
        .get(&command.name)
        .is_some_and(|declared| std::ptr::eq(declared, command))
        .then(|| {
            super::memo_key::of(format_args!(
                "{}|{entity:?}|{order:?}|{arrangement:?}|{}|{:?}|{}|{}|{}",
                command.name,
                held_key(ir),
                super::earlier_runs::captured(),
                crate::witness::under_test_read_key(),
                super::related_guard::open_key(),
                super::dropped_key(),
            ))
        })
}

/// The owners the chosen `input` names through a link comparison, as `Setup::bound` sends them, and
/// the second owner arranged where it names that one and `present` says this scenario has not
/// arranged it yet (beyond10x/ess#193). An owner that cannot be arranged refuses the branch, naming
/// it: its side of the guard would otherwise go unwitnessed.
///
/// The second owner is given a row of `entity` of its own ([`row_under`]), so the owner the refused
/// side names holds rows too, just not this one: a target asking whether the named owner holds
/// *any* row, rather than this row, fails. Not under a `cardinality: one` owner relation where
/// `outcome`, the branch sent, writes the link from an input naming the second owner
/// ([`files_under`]): the branch then files this row under that owner, which would hold two, a
/// state the relation says no owner reaches.
#[allow(clippy::too_many_arguments)]
pub(super) fn bind_links(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    arrangement: &mut Arrangement,
    input: &BTreeMap<String, Node>,
    present: &mut bool,
) -> Result<BTreeMap<String, super::InstanceName>, RefusalCause> {
    let bound = linked(ir, command, entity, &arrangement.settled, input);
    let crowded = ir.owner_of(entity).is_some_and(|owned| {
        owned.relation.cardinality == Cardinality::One
            && other_owner(ir, entity)
                .is_some_and(|(_, other)| files_under(outcome, owned.via, &bound, &other))
    });
    if let Some((owner, other)) = other_owner(ir, entity)
        .filter(|(_, other)| !*present && bound.values().any(|named| named == other))
    {
        let initial = ir.entity(&owner).lifecycle.initial.clone();
        let arranged = super::arrange_first(
            ir,
            &owner,
            std::slice::from_ref(&initial),
            actors,
            OTHER_OWNER,
            &[entity],
        )
        .map_err(|reason| RefusalCause::InstanceRequired {
            entity: EntityRef::from(&owner),
            need: InstanceNeed::InState { state: initial },
            reason,
        })?;
        assert_eq!(
            arranged.instance, other,
            "an owner is named after its entity and distinction"
        );
        arrangement.steps.extend(arranged.steps);
        arrangement.source.extend(arranged.source);
        if let Some(row) = (!crowded)
            .then(|| row_under(ir, entity, actors, &arranged.instance, &arranged.state))
            .flatten()
        {
            arrangement.steps.extend(row.steps);
            arrangement.source.extend(row.source);
        }
        *present = true;
    }
    Ok(bound)
}

/// The link inputs of `command` over rows of `entity` ([`links`]) that `bound` already binds to an
/// arranged owner — the subject's own identity, or the owner of a subject being created — by field
/// (beyond10x/ess#271). A search deciding a link comparison sends these naming that owner: choosing
/// another would send one owner while the row was arranged against a second.
pub(super) fn link_pins(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    bound: &BTreeMap<String, super::InstanceName>,
) -> BTreeMap<String, super::InstanceName> {
    links(ir, command, entity)
        .into_iter()
        .filter_map(|(sent, _)| Some((sent.clone(), bound.get(&sent)?.clone())))
        .collect()
}

/// [`bind_links`] where `pins` holds link inputs already bound ([`link_pins`]): a pinned input the
/// search chose naming the [`other_owner`] is sent naming the pinned owner instead, which differs
/// from the row's own just as the other owner does, and the other owner is then not arranged for
/// it. The pinned owner is given a row of `entity` of its own ([`row_under`]), as the other owner
/// would have been, so a target asking whether the named owner holds *any* row fails. A pinned
/// input the search chose naming the row's own owner names the pinned one only where the row was
/// filed under it; the caller searched for such a row ([`naming_owners`]), and anything else is
/// refused as unarranged, never sent.
#[allow(clippy::too_many_arguments)]
pub(super) fn bind_pinned(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    arrangement: &mut Arrangement,
    input: &BTreeMap<String, Node>,
    pins: &BTreeMap<String, super::InstanceName>,
) -> Result<BTreeMap<String, super::InstanceName>, RefusalCause> {
    let other = other_owner(ir, entity).map(|(_, name)| name);
    let chosen = linked(ir, command, entity, &arrangement.settled, input);
    // The other owner is arranged only for a link no pin speaks for; its row is then named as the
    // pinned owner's would be, so the pinned owner is given none.
    let elsewhere = chosen
        .iter()
        .any(|(sent, named)| !pins.contains_key(sent) && Some(named) == other.as_ref());
    let mut present = !elsewhere;
    let mut bound = bind_links(
        ir,
        command,
        outcome,
        entity,
        actors,
        arrangement,
        input,
        &mut present,
    )?;
    let own = super::owner_of_row(ir, entity, &arrangement.settled).map(|(_, own)| own.clone());
    // The initial state of an owner that may hold several rows: only such a one is given a row of
    // its own beside the one the scenario reads.
    let shared = ir
        .owner_of(entity)
        .filter(|owned| owned.relation.cardinality == Cardinality::Many)
        .map(|owned| ir.entity(&owned.owner).lifecycle.initial.clone());
    let mut given = elsewhere;
    for (sent, held) in pins {
        let apart = own.as_ref() != Some(held);
        match chosen.get(sent) {
            Some(named) if apart && Some(named) == own.as_ref() => {
                return Err(super::related_guard::unarranged());
            }
            Some(named) if apart && !given && Some(named) == other.as_ref() => {
                if let Some(row) = shared
                    .as_ref()
                    .and_then(|state| row_under(ir, entity, actors, held, state))
                {
                    arrangement.steps.extend(row.steps);
                    arrangement.source.extend(row.source);
                    given = true;
                }
            }
            _ => {}
        }
        bound.insert(sent.clone(), held.clone());
    }
    Ok(bound)
}

/// Whether `outcome` writes the link field `via` from an input that `bound` sends as `owner`: the
/// branch files the row it names under that owner.
fn files_under(
    outcome: &ResolvedOutcome,
    via: &str,
    bound: &BTreeMap<String, super::InstanceName>,
    owner: &super::InstanceName,
) -> bool {
    outcome.sets.iter().any(|set| {
        set.target == via
            && matches!(
                &set.value,
                ResolvedPayloadValue::InputField { field, .. }
                    if bound.get(field) == Some(owner)
            )
    })
}

/// One row of `entity` created under the arranged `owner`, named under [`OTHER_OWNER`], by the
/// first creating branch that names the owner from its input and can be run — `None` where none
/// can. The owner holds no row before it, so a `cardinality: one` relation admits this one; the
/// caller ([`bind_links`]) does not ask for it where the branch it sends would then file a second
/// row under the same owner.
fn row_under(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    owner: &super::InstanceName,
    owner_state: &super::StateName,
) -> Option<Arrangement> {
    let via = ir.owner_of(entity)?.via;
    let all = super::drivers_of(ir, entity);
    let drivers = all.as_slice();
    drivers
        .iter()
        .filter(|driver| matches!(driver.effect, ResolvedEffect::Creates))
        .find_map(|creator| {
            let field = creator
                .outcome
                .sets
                .iter()
                .find_map(|set| match &set.value {
                    // A path (ess/22, A4) reads inside a literal, which holds no owner's reference.
                    ResolvedPayloadValue::InputField { field, .. }
                        if set.target == via
                            && set.conversion.is_none()
                            && !ess_domain::command::input_path::is_path(field) =>
                    {
                        Some(field.clone())
                    }
                    _ => None,
                })?;
            let under = (
                field,
                Arrangement {
                    instance: owner.clone(),
                    state: owner_state.clone(),
                    steps: super::Steps::default(),
                    source: BTreeSet::new(),
                    settled: BTreeMap::new(),
                    unwritten: BTreeSet::new(),
                    unobserved: BTreeSet::new(),
                },
            );
            super::created_owned(
                ir,
                entity,
                creator,
                actors,
                OTHER_OWNER,
                &[],
                Some(&under),
                None,
            )
            .ok()
        })
}

/// How [`selects`] answers a row and input on which several guarded branches hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// No branch: the search goes on to a row and input on which exactly one is selected, so a
    /// witness never depends on the order a target reads its branches in. Every search runs this
    /// way first.
    Unique,
    /// The first the precedence plan reads, as the precedence order states (`docs/design/cross-
    /// record-and-stored-field-guards.md`, "The precedence order", steps 2 and 5; beyond10x/ess#217;
    /// declaration order within a phase): only where no row and input selects the branch alone —
    /// `held-for-promotion: result == Healthy` beside a `when_subject:`, declared before
    /// `promoted: result == Healthy` (beyond10x/ess#278).
    FirstDeclared,
    /// [`Order::FirstDeclared`] on a row of any state, one no move of the command starts from
    /// included: a refusal its stored guard selects there answers before `wrong_state:` does, in
    /// the same phase (beyond10x/ess#192, #472), so the row is not the wrong-state family's.
    Overlap,
}

/// Which branch this command selects for the row `arrangement` holds and this input: the only one
/// selected, or under [`Order::FirstDeclared`] the first the precedence plan reads of several.
///
/// A row whose state no move of the command starts from is the wrong-state family's
/// ([`refusal_witness`]) and is not answered here, although its stored fields do select a guarded
/// branch there. An `Unknown` stored fact selects no branch, and never the default.
fn selects<'a>(
    ir: &EssIr,
    command: &'a ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    input: &BTreeMap<String, Node>,
    order: Order,
) -> Result<Option<&'a ResolvedOutcome>, RefusalCause> {
    super::made::picking();
    let wrong = order != Order::Overlap
        && ir
            .wrong_states(command)
            .get(&entity)
            .is_some_and(|states| states.contains(&arrangement.state));
    // A guarded branch is selected before `wrong_state` applies (beyond10x/ess#192), and one
    // whose predicate reads `state` (ess/18, #204) may name a state no move starts from: such a
    // row is answered here when that branch is the one it selects. Every other wrong-state row is
    // the wrong-state family's, as before.
    let reads_state = |branch: &ResolvedOutcome| {
        stored(&branch.condition).is_some_and(|predicate| reads_held_state(ir, entity, &predicate))
    };
    if wrong && !guarded(command).any(reads_state) {
        return Ok(None);
    }
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    let mut selected = Vec::new();
    for branch in guarded(command) {
        // Under the one rule (ess/27) a literal held-state guard sits beside the stored-field ones
        // at step 3: it holds where it admits the row's state.
        if !super::admits_held_state(&branch.condition, &arrangement.state) {
            continue;
        }
        if let Some(predicate) = stored(&branch.condition) {
            // The input is flattened once above, for every branch.
            match evaluate_row_flat(
                ir,
                entity,
                &arrangement.settled,
                &arrangement.unwritten,
                Some(&arrangement.state),
                &predicate,
                Some((command, input)),
                Some(&facts),
                true,
            ) {
                Truth::True => {}
                Truth::False => continue,
                Truth::Unknown => return Ok(None),
            }
        }
        if let Some(guard) = input_guard(&branch.condition) {
            if !decides(&facts, &[guard], true)? {
                continue;
            }
        }
        selected.push(branch);
    }
    // A branch the precedence plan reads before both the held state and the accepting branches —
    // an input-guarded refusal, taken before any accepting branch it overlaps (beyond10x/ess#178)
    // — answers first, so where one is selected the branches beside it the plan reads in the
    // held-state or accepting phase are not.
    if selected.len() > 1 {
        let first: Vec<&ResolvedOutcome> = selected
            .iter()
            .copied()
            .filter(|branch| {
                super::precedence::first_before_held_and_accepting(ir.format(), command, &[branch])
                    .is_some()
            })
            .collect();
        if !first.is_empty() {
            selected = first;
        }
    }
    // Under [`Order::FirstDeclared`] the one the precedence plan reads first answers.
    let pick = match (selected.as_slice(), order) {
        ([], _) => command.outcomes.iter().find(|branch| state_default(branch)),
        ([only], _) => Some(*only),
        (several, Order::FirstDeclared | Order::Overlap) => first_read(ir, command, several),
        (_, Order::Unique) => None,
    };
    if wrong && !pick.is_some_and(reads_state) {
        return Ok(None);
    }
    Ok(pick.filter(|branch| {
        branch
            .subject
            .as_ref()
            .and_then(|subject| subject.effect.transition())
            .is_none_or(|transition| transition.from.contains(&arrangement.state))
    }))
}

/// Of `several` branches of `command`, the one the precedence plan, built in the IR's format, reads
/// before every other ([`precedence::answers_before`](super::precedence::answers_before)).
fn first_read<'a>(
    ir: &EssIr,
    command: &'a ResolvedCommand,
    several: &[&'a ResolvedOutcome],
) -> Option<&'a ResolvedOutcome> {
    several.iter().copied().find(|branch| {
        let before = super::precedence::answers_before(ir.format(), command, branch);
        !several
            .iter()
            .any(|other| before.iter().any(|earlier| earlier.name == other.name))
    })
}

/// Whether an input alone selects `outcome` of a command that reads no stored field.
pub(super) fn input_selects(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    input: &BTreeMap<String, Node>,
) -> Result<bool, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    let mut selected = Vec::new();
    for branch in guarded(command) {
        let Some(guard) = when(branch) else {
            continue;
        };
        if decides(&facts, &[guard], true)? {
            selected.push(branch);
        }
    }
    if selected
        .iter()
        .any(|branch| super::is_input_guarded_refusal(branch))
    {
        selected.retain(|branch| super::is_input_guarded_refusal(branch));
    }
    let pick = match selected.as_slice() {
        [] => command.outcomes.iter().find(|branch| state_default(branch)),
        [only] => Some(*only),
        _ => None,
    };
    Ok(pick.is_some_and(|branch| branch.name == outcome.name))
}

/// The input an identity no row carries is sent with to reach `outcome` of a command whose branches
/// read stored fields of the addressed row (beyond10x/ess#554): one its own input guard admits,
/// where it declares one, and every refusal decided by the input alone refutes. The stored halves
/// decide nothing here, because the addressed row's existence answers before any of them is read.
pub(super) fn unknown_input(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let guards: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    let own: Vec<&Predicate> = input_guard(&outcome.condition).into_iter().collect();
    let refusals: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter(|branch| branch.name != outcome.name && super::is_input_guarded_refusal(branch))
        .filter(|branch| stored(&branch.condition).is_none())
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    for input in
        candidates(ir, command, &guards, Distinction::PLAIN).map_err(RefusalCause::NoWitness)?
    {
        let facts = flatten(ir, command, &input).map_err(RefusalCause::WitnessRejected)?;
        if decides(&facts, &own, true)? && decides(&facts, &refusals, false)? {
            return Ok(input);
        }
    }
    Err(RefusalCause::StrategyWithoutGuard {
        strategy: outcome.test_strategy,
    })
}

/// The row and input a wrong-state scenario sends a command reading stored fields
/// (beyond10x/ess#173, #192): an input the moving branch `outcome`'s own input guard admits, where
/// it declares one, sent to a row in `state` on which no sibling branch is selected.
///
/// A guarded branch is selected in any state before `wrong_state` applies — the stored fields do
/// select there (`docs/design/cross-record-and-stored-field-guards.md`, *Wrong state*; Entity
/// Runtime orders guarded branches before the wrong-state one). So every sibling is missed:
///
/// * a branch guarded by its input alone — a plain `when:`, an input-guarded refusal (#178) — only
///   through its input;
/// * a branch guarded by the stored row alone — `held: when_subject: history == Pending` — only
///   through the row, which must decide its guard false;
/// * a branch that needs both — a `when:` beside a `when_subject:` — through either: its input half
///   refuted, or, where no candidate refutes every input half, its subject half decided false by
///   the row. `already-confirmed: history == Confirmed, token != ""` beside `token-required: token
///   == ""` is missed by `token != ""` on a row whose `history` is not `Confirmed`.
///
/// A sibling that moves the subject along a transition not starting from `state` needs no
/// refuting: selected or not, the move is the wrong-state answer — while its stored guard decides
/// on the row. One that is `Unknown` there because the row leaves a field it reads absent stops
/// selection before the wrong-state answer, so the row must hold that field, unless `outcome` is
/// declared before the sibling and selected first. A guard reading such a field counts as unknown
/// unless the leaves with known values decide it ([`leafwise`]): a generated field leaves its own
/// leaves unknown, and on the target it may leave the guard unknown too. And missing every sibling
/// is not enough:
/// `outcome`'s own stored guard holds on the row, since where it is false the next branch selected
/// answers — an exempt sibling whose guards hold, or else the default — and that is the
/// wrong-state answer only where it too moves the subject from another state
/// (story:wrong-state-witness-unknown-and-own-stored-guards).
///
/// A candidate refuting every input half is preferred, so a witness that already did stays the one
/// it was. The row is `arrangement` where it serves, and otherwise the first row in `state` the
/// declared drivers leave that does — found by the search [`prepare`] arranges subject-fact
/// branches with, steered by the command's own stored guards. Where no row serves, the scenario is
/// refused (ESS-SYNTH-003, naming the guards) rather than written to depend on evaluation order.
/// Every stored guard the witness relies on the row to refute is observed before the command, as
/// [`prepare`] observes it: the row is a fact the scenario is about, not one it assumes. The own
/// guard and an exempt sibling's fields are not, so a row that already served keeps its bytes; a
/// target holding other values there answers otherwise and fails the scenario's outcome.
#[allow(clippy::too_many_arguments)]
pub(super) fn refusal_witness(
    ir: &EssIr,
    entity: &EntityHandle,
    state: &super::StateName,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    arrangement: Arrangement,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    distinction: Distinction,
) -> Result<(Arrangement, BTreeMap<String, Node>), RefusalCause> {
    let (mut arrangement, input, relied) =
        match refusal_input(ir, entity, &arrangement, command, outcome, distinction) {
            Ok((input, relied)) => (arrangement, input, relied),
            Err(cause) => {
                let hints = hints(command);
                let found = search(
                    ir,
                    entity,
                    actors,
                    &hints,
                    Distinction::PLAIN,
                    "state",
                    |node| {
                        if &node.state != state {
                            return Ok(None);
                        }
                        Ok(refusal_input(ir, entity, node, command, outcome, distinction).ok())
                    },
                );
                let Ok((row, (input, relied))) = found else {
                    return Err(cause);
                };
                (row, input, relied)
            }
        };
    if !relied.is_empty() {
        let fields = read_fields(ir, entity, &relied);
        observe_published(ir, entity, &fields, &arrangement)?.onto(&mut arrangement);
    }
    Ok((arrangement, input))
}

/// The row and input an external branch of a command reading stored fields is witnessed on
/// (beyond10x/ess#464).
///
/// Its provider forced, an external branch answers only where no sibling answers before it: an
/// input-guarded refusal, an accepting `when:` declared before it (beyond10x/ess#217), and every
/// branch the stored row selects — `when_subject:`, with its `when:` where it declares one —
/// whatever its declaration order, since the held state is read before accepting and external
/// branches (`docs/design/cross-record-and-stored-field-guards.md`, "The precedence order", step
/// 4). A witness no such sibling claims is answered alike under that order and under the model
/// interpreter's declaration order.
///
/// `setup` and `input` are the plain witness, kept where they are such a witness: a scenario no
/// guard claimed keeps its bytes. Otherwise the row and input are searched for together, by the
/// search [`prepare`] arranges the guarded branches with, on a row in a state the branch's move
/// starts from, and every stored field the guards read is observed before the command. Where no
/// row and input serve, the scenario is refused naming the siblings that claim it
/// (`ESS-SYNTH-003`).
pub(super) fn external_witness(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    setup: Setup,
    input: BTreeMap<String, Node>,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    let Some(subject) = reading(command, outcome) else {
        return Ok((setup, input));
    };
    let entity = &subject.entity;
    // ess/29: a narrowed branch keeps its declared place among the held-state branches, so it is
    // witnessed, where any row and input allow, on one a held-state branch declared after it
    // selects too: a target answering it after those branches answers the later one there.
    if narrowing(&outcome.condition).is_some() {
        if let Ok(found) = external_witness_searched(ir, command, outcome, actors, subject, true) {
            return Ok(found);
        }
    }
    if let (Some(instance), Some(state)) = (&setup.instance, &setup.before) {
        let plain = Arrangement {
            instance: instance.clone(),
            state: state.clone(),
            steps: super::Steps::default(),
            source: BTreeSet::new(),
            settled: setup.settled.clone(),
            unwritten: BTreeSet::new(),
            unobserved: BTreeSet::new(),
        };
        if leaves_external(ir, command, outcome, entity, &plain, &input)? {
            return Ok((setup, input));
        }
    }
    external_witness_searched(ir, command, outcome, actors, subject, false)
}

/// The search half of [`external_witness`]: a row and input the external branch answers on once
/// forced, arranged and observed. With `later`, only one on which a held-state branch the
/// precedence plan reads after it selects too ([`claimed_later`]).
fn external_witness_searched(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    subject: &ResolvedSubject,
    later: bool,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    let entity = &subject.entity;
    let fields = read_fields(ir, entity, &hints(command));
    // The branch's own guard, read over the row where a sibling compares the inputs it reads with
    // stored fields, steers the rows searched toward one an input it admits can match.
    let mut hints = hints(command);
    hints.extend(own_guard_on_row(command, outcome));
    // ess/29: a narrowed branch is taken only on a row its subject guard selects.
    hints.extend(narrowing(&outcome.condition).cloned());
    let fields = match narrowing(&outcome.condition) {
        Some(narrowed) => {
            let mut fields = fields;
            fields.extend(read_fields(ir, entity, std::slice::from_ref(narrowed)));
            fields
        }
        None => fields,
    };
    let label = fields.iter().cloned().collect::<Vec<_>>().join(",");
    if let Some(refusal) = unarrangeable(ir, entity, &fields) {
        return Err(refusal);
    }
    let moves_from = |state: &super::StateName| {
        outcome
            .subject
            .as_ref()
            .and_then(|own| own.effect.transition())
            .is_none_or(|transition| transition.from.contains(state))
    };
    let tried = std::cell::Cell::new(0usize);
    let searched = search(
        ir,
        entity,
        actors,
        &hints,
        Distinction::PLAIN,
        &label,
        |node| {
            if !moves_from(&node.state) {
                return Ok(None);
            }
            for input in external_inputs(ir, command, outcome, entity, node)? {
                tried.set(tried.get() + 1);
                if leaves_external(ir, command, outcome, entity, node, &input)?
                    && (!later || claimed_later(ir, command, outcome, entity, node, &input)?)
                {
                    return Ok(Some(input));
                }
            }
            Ok(None)
        },
    );
    let (mut arrangement, input) = match searched {
        Ok(found) => found,
        Err(cause) if tried.get() == 0 => return Err(cause),
        Err(_) => {
            return Err(external_claimed(
                ir.format(),
                command,
                outcome,
                entity,
                tried.get(),
            ))
        }
    };
    // Its writes moved off what the row holds, as every plain witness's are (beyond10x/ess#161),
    // where the moved input still leaves the branch to answer.
    let input = super::freshened_external(
        ir,
        command,
        outcome,
        input,
        (Some(&arrangement.state), &arrangement.settled),
        &|moved| {
            leaves_external(ir, command, outcome, entity, &arrangement, moved).unwrap_or(false)
                && (!later
                    || claimed_later(ir, command, outcome, entity, &arrangement, moved)
                        .unwrap_or(false))
        },
    );
    let bound = bind_links(
        ir,
        command,
        outcome,
        entity,
        actors,
        &mut arrangement,
        &input,
        &mut false,
    )?;
    observe_prepared(ir, entity, fields, false, &mut arrangement)?;
    Ok((external_setup(outcome, subject, arrangement, bound), input))
}

/// Whether a branch the stored row selects, which the precedence plan reads after `outcome`, is
/// selected for the row `arrangement` holds and `input` too (ess/29): its stored guard true on the
/// row and its input guard, where it has one, true of the input.
fn claimed_later(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    input: &BTreeMap<String, Node>,
) -> Result<bool, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    for branch in guarded(command) {
        if !super::precedence::answers_before(ir.format(), command, branch)
            .iter()
            .any(|earlier| earlier.name == outcome.name)
        {
            continue;
        }
        let Some(predicate) = stored(&branch.condition) else {
            continue;
        };
        if guard_truth_with(
            ir,
            entity,
            &arrangement.settled,
            &arrangement.unwritten,
            Some(&arrangement.state),
            &predicate,
            Some((command, input)),
        ) != Truth::True
        {
            continue;
        }
        let holds = match input_guard(&branch.condition) {
            Some(guard) => decides(&facts, &[guard], true)?,
            None => true,
        };
        if holds {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The setup of an external branch [`external_witness`] found `arrangement` for, its links
/// `bound`. A branch naming no subject of its own — an external refusal — is sent naming the row
/// its siblings read, `subject`, which it leaves as it was.
fn external_setup(
    outcome: &ResolvedOutcome,
    subject: &ResolvedSubject,
    arrangement: Arrangement,
    mut bound: BTreeMap<String, super::InstanceName>,
) -> Setup {
    if outcome.subject.is_none() {
        if let ResolvedInstance::Supplied { field } = &subject.instance {
            bound.insert(field.name.clone(), arrangement.instance);
        }
        // A complete external refusal (ess/26, beyond10x/ess#587) reads the row back, so the
        // state and fields it was left in are kept for its snapshot; below ess/26 nothing is.
        let complete = outcome.complete_refusal;
        return Setup {
            steps: arrangement.steps.into(),
            bound,
            source: arrangement.source,
            unobserved: arrangement.unobserved,
            before: complete.then_some(arrangement.state),
            settled: if complete {
                arrangement.settled
            } else {
                BTreeMap::new()
            },
            ..Setup::none()
        };
    }
    let after = match outcome.subject.as_ref().map(|own| &own.effect) {
        Some(ResolvedEffect::Deletes) => None,
        effect => Some(effect.and_then(ResolvedEffect::transition).map_or_else(
            || arrangement.state.clone(),
            |transition| transition.to.clone(),
        )),
    };
    Setup {
        related_row: BTreeMap::new(),
        steps: arrangement.steps.into(),
        instance: Some(arrangement.instance),
        bound,
        source: arrangement.source,
        after,
        before: Some(arrangement.state),
        settled: arrangement.settled,
        unobserved: arrangement.unobserved,
    }
}

/// The external branch's own guard (`when:` beside `external:`) read over the row it is taken on,
/// where every input it reads is one a sibling's stored guard compares with a stored field:
/// `revision > 5` beside `stale: revision != input.revision` is `revision > 5` of the row. A
/// witness the sibling does not claim sends the row's value, so only a row the guard admits has
/// one. `None` for any other branch.
fn own_guard_on_row(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> Option<Predicate> {
    let predicate = external_input(&outcome.condition)?;
    let mut compared: BTreeMap<FactPath, FactPath> = BTreeMap::new();
    for hint in hints(command) {
        let mut found = Vec::new();
        leaves(&hint, &mut found);
        for leaf in found {
            let Predicate::Compare {
                left: Operand::Fact(left),
                right: Operand::Fact(right),
                ..
            } = &leaf
            else {
                continue;
            };
            match (input_path(left), input_path(right)) {
                (Some(sent), None) => {
                    compared.entry(sent).or_insert_with(|| right.clone());
                }
                (None, Some(sent)) => {
                    compared.entry(sent).or_insert_with(|| left.clone());
                }
                _ => {}
            }
        }
    }
    predicate
        .fact_paths()
        .iter()
        .all(|path| compared.contains_key(path))
        .then(|| {
            map_paths(predicate, &|path| {
                compared.get(path).cloned().unwrap_or_else(|| path.clone())
            })
        })
}

/// The row after one route step through an external `driver` of a command reading stored fields
/// (beyond10x/ess#464): run with the first input [`external_inputs`] offers on which no sibling
/// the row selects claims it ([`leaves_external`]). `None` for a driver that is not external, or
/// where every input is claimed. [`step`] never takes one, since no row selects it; the ordinary
/// arrangement asks for this only where nothing else reaches the state.
pub(super) fn external_step(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Option<Arrangement> {
    if !matches!(
        driver.outcome.condition,
        ResolvedCondition::External { .. }
            | ResolvedCondition::ExternalWhen { .. }
            | ResolvedCondition::ExternalSubject { .. }
    ) {
        return None;
    }
    let inputs = external_inputs(ir, driver.command, driver.outcome, entity, arrangement).ok()?;
    inputs
        .into_iter()
        .find(|input| {
            leaves_external(
                ir,
                driver.command,
                driver.outcome,
                entity,
                arrangement,
                input,
            )
            .unwrap_or(false)
        })
        .map(|input| {
            advanced(
                ir,
                driver,
                arrangement,
                actors,
                &input,
                Vec::new(),
                false,
                &Follow::default(),
            )
        })
}

/// `ESS-SYNTH-003` for [`external_witness`]: every branch the stored row selects, with its guards,
/// as what claimed each of the `tried` inputs on every row searched.
fn external_claimed(
    format: ess_domain::system::FormatVersion,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    tried: usize,
) -> RefusalCause {
    let claiming: Vec<String> = answered_before(format, command, outcome)
        .into_iter()
        .filter_map(|branch| {
            let held = stored(&branch.condition)?;
            Some(match input_guard(&branch.condition) {
                Some(guard) => format!("`{}` ({held} and {guard})", branch.name),
                None => format!("`{}` ({held})", branch.name),
            })
        })
        .collect();
    RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "`{}` forced on a `{entity}` row it is taken on, sent an input no branch the stored \
             row selects claims: none of {}",
            outcome.name,
            claiming.join(", ")
        ),
        tried,
        cut: 0,
    }
}

/// The inputs [`external_witness`] tries on `arrangement`'s row: [`linked_inputs`]'s, searched
/// over the external branch's own input guard as well, so an input it admits is among them.
fn external_inputs(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
    let own = external_input(&outcome.condition);
    let narrowed = narrowing(&outcome.condition);
    if own.is_none() && narrowed.is_none() {
        return linked_inputs(ir, command, entity, arrangement);
    }
    // ess/29, beyond10x/ess#727: a narrowed branch is witnessed on a row its subject guard selects,
    // so its comparisons with the input are grounded on the row as a guarded branch's are, a
    // quantifier over the input included.
    let mut reads = hints(command);
    reads.extend(narrowed.cloned());
    let grounded = grounded(ir, entity, &arrangement.settled, &reads);
    let over_input = match narrowed {
        Some(_) => grounded_over_input(ir, entity, &arrangement.settled, &reads),
        None => Vec::new(),
    };
    let mut guards: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    guards.extend(own);
    guards.extend(grounded.iter());
    guards.extend(over_input.iter());
    let mut inputs =
        candidates(ir, command, &guards, Distinction::PLAIN).map_err(RefusalCause::NoWitness)?;
    if !grounded.is_empty() {
        if let Ok(further) = candidates(ir, command, &guards, Distinction::further(1)) {
            inputs.extend(further);
        }
    }
    Ok(naming_owners(
        ir,
        command,
        entity,
        arrangement,
        inputs,
        &BTreeMap::new(),
    ))
}

/// The branches of `command` competing for selection ([`guarded`]) that the precedence plan reads
/// before `outcome` ([`precedence::answers_before`](super::precedence::answers_before)), in
/// declaration order. For an external branch under the precedence order, every branch the stored
/// row selects: those sit in the held-state phase, read before the accepting one.
fn answered_before<'c>(
    format: ess_domain::system::FormatVersion,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Vec<&'c ResolvedOutcome> {
    let competing: BTreeSet<&OutcomeName> = guarded(command).map(|branch| &branch.name).collect();
    super::precedence::answers_before(format, command, outcome)
        .into_iter()
        .filter(|branch| competing.contains(&branch.name))
        .collect()
}

/// Whether the external branch `outcome`, its provider forced, answers `command` sent `input` for
/// the row `arrangement` holds ([`external_witness`]): its own guard holds; no input-guarded
/// refusal and no accepting `when:` the precedence plan reads before it claims the input; no
/// branch the stored row selects that the plan reads before it is selected, whatever its
/// declaration order ([`answered_before`]), a stored guard the row leaves undecided counting as
/// selected; no branch the held state selects that the plan reads before it admits the row's state
/// without the input refuting its guard; and the row rests in a state its move starts from.
fn leaves_external(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    input: &BTreeMap<String, Node>,
) -> Result<bool, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    if let Some(predicate) = external_input(&outcome.condition) {
        if !decides(&facts, &[predicate], true)? {
            return Ok(false);
        }
    }
    // ess/29: a narrowed branch answers only on a row its subject guard selects.
    if let Some(narrowed) = narrowing(&outcome.condition) {
        if guard_truth_with(
            ir,
            entity,
            &arrangement.settled,
            &arrangement.unwritten,
            Some(&arrangement.state),
            narrowed,
            Some((command, input)),
        ) != Truth::True
        {
            return Ok(false);
        }
    }
    let refusals: Vec<&Predicate> = super::sibling_refusals(ir.format(), command, outcome)
        .filter_map(when)
        .collect();
    if !decides(&facts, &refusals, false)?
        || super::claimed_by(
            &facts,
            &super::earlier_accepting(ir.format(), command, outcome),
        )
    {
        return Ok(false);
    }
    for branch in answered_before(ir.format(), command, outcome) {
        let Some(predicate) = stored(&branch.condition) else {
            continue;
        };
        match guard_truth_with(
            ir,
            entity,
            &arrangement.settled,
            &arrangement.unwritten,
            Some(&arrangement.state),
            &predicate,
            Some((command, input)),
        ) {
            Truth::False => continue,
            Truth::Unknown => return Ok(false),
            Truth::True => {}
        }
        let refuted = match input_guard(&branch.condition) {
            Some(guard) => decides(&facts, &[guard], false)?,
            None => false,
        };
        if !refuted {
            return Ok(false);
        }
    }
    // A branch the held state selects (`when_subject_state:`, `when_state_changes:`) answers every
    // row resting in a state it admits before an external branch, whatever its declaration order,
    // unless the input refutes its own guard (beyond10x/ess#464). It has no stored guard, so the
    // loop above passed it by, and a row was arranged in its creation's state where such a branch
    // answered first.
    for branch in super::held_state_before(ir.format(), command, outcome, &arrangement.state) {
        let refuted = match super::held_state_guard(branch) {
            Some(guard) => decides(&facts, &[guard], false)?,
            None => false,
        };
        if !refuted {
            return Ok(false);
        }
    }
    Ok(outcome
        .subject
        .as_ref()
        .and_then(|own| own.effect.transition())
        .is_none_or(|transition| transition.from.contains(&arrangement.state)))
}

/// The input [`refusal_witness`] sends to `arrangement`'s row, and the stored guards of the
/// siblings it misses through that row rather than through its input: every row-only sibling's,
/// and a mixed sibling's where its input half holds.
///
/// Where no candidate serves that way, a moving branch with a stored guard is tried as selected
/// first on the row, which an accepting sibling declared after it then need not be refuted against
/// (beyond10x/ess#278).
fn refusal_input(
    ir: &EssIr,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    distinction: Distinction,
) -> Result<(BTreeMap<String, Node>, Vec<Predicate>), RefusalCause> {
    refusal_input_also(ir, entity, arrangement, command, outcome, &[], distinction)
}

/// The held-state input refusals of `command` (beyond10x/ess#454): a refusal naming no subject of
/// its own, selected by the addressed row — `when_subject:` or `when_subject_state:` — together
/// with an input guard, which is returned beside it. Step 4 of the precedence order
/// (`docs/design/cross-record-and-stored-field-guards.md`, "The precedence order"): it answers
/// after existence, and on a row its stored guard rules out, not at all.
pub(super) fn held_input_refusals(
    command: &ResolvedCommand,
) -> impl Iterator<Item = (&ResolvedOutcome, &Predicate)> {
    command.outcomes.iter().filter_map(|outcome| {
        if outcome.error.is_none() || outcome.subject.is_some() || outcome.replays.is_some() {
            return None;
        }
        let guard = match &outcome.condition {
            ResolvedCondition::SubjectPredicate { .. } | ResolvedCondition::SubjectField { .. } => {
                input_guard(&outcome.condition)
            }
            ResolvedCondition::SubjectState { predicate, .. } => predicate.as_ref(),
            _ => None,
        }?;
        Some((outcome, guard))
    })
}

/// The overlap sends of a wrong-state row (beyond10x/ess#454): for each held-state input refusal
/// ([`held_input_refusals`]) with a stored guard, an input its input guard admits, sent to the
/// row `arrangement` holds in a state its stored guard rules out. The wrong-state answer is
/// required there, so a target that checks the input before it reads the held state fails.
///
/// Each input is chosen as [`refusal_input`] chooses the plain one — `outcome`'s own input guard
/// held and every sibling missed, through its input or through the row — with the refusal's input
/// guard held as well, so the row is what refutes the refusal. Returned with the stored guards the
/// send relies on the row for; a refusal no candidate serves that way, or whose input is the plain
/// one, adds nothing.
pub(super) fn held_state_overlaps(
    ir: &EssIr,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    plain: &BTreeMap<String, Node>,
) -> Vec<(BTreeMap<String, Node>, Vec<Predicate>)> {
    let mut found: Vec<(BTreeMap<String, Node>, Vec<Predicate>)> = Vec::new();
    for (refusal, guard) in held_input_refusals(command) {
        if stored(&refusal.condition).is_none() {
            continue;
        }
        let Ok((input, relied)) = refusal_input_also(
            ir,
            entity,
            arrangement,
            command,
            outcome,
            &[guard],
            Distinction::PLAIN,
        ) else {
            continue;
        };
        if &input != plain && found.iter().all(|(other, _)| other != &input) {
            found.push((input, relied));
        }
    }
    found
}

/// The stored fields a held-state overlap send relies on the row for, observed before it where
/// some field is read: the row is a fact the send is about, as [`refusal_witness`] observes it.
/// What no view observes is added to `unobserved` (beyond10x/ess#496).
pub(super) fn observe_relied(
    ir: &EssIr,
    entity: &EntityHandle,
    relied: &[Predicate],
    arrangement: &Arrangement,
    unobserved: &mut BTreeSet<String>,
) -> Result<(Vec<ScenarioStep>, BTreeSet<EssSemanticRef>), RefusalCause> {
    let fields = read_fields(ir, entity, relied);
    if fields.is_empty() {
        return Ok((Vec::new(), BTreeSet::new()));
    }
    let mut source = BTreeSet::new();
    let steps =
        observe_published(ir, entity, &fields, arrangement)?.into_steps(&mut source, unobserved);
    Ok((steps, source))
}

/// [`refusal_input`], with every guard in `also` required to hold beside `outcome`'s own.
///
/// Where no candidate serves, the search is run once more with candidates also drawn over every
/// quantifier across the input that the row must refute, or that `outcome`'s own stored guard
/// needs to hold, grounded on the row ([`grounded_over_input`], beyond10x/ess#516,
/// beyond10x/ess#726): `audience-mismatch: not (exists audience in
/// input.aud: audience == {fact: client_id})` is refuted only by a list holding the row's
/// `client_id`, which no candidate drawn from the input guards alone carries. Only then, so a
/// witness the first search found stays the one it was.
fn refusal_input_also(
    ir: &EssIr,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    also: &[&Predicate],
    distinction: Distinction,
) -> Result<(BTreeMap<String, Node>, Vec<Predicate>), RefusalCause> {
    refusal_input_from(
        ir,
        entity,
        arrangement,
        command,
        outcome,
        also,
        distinction,
        None,
    )
    .or_else(|cause| {
        refusal_input_from(
            ir,
            entity,
            arrangement,
            command,
            outcome,
            also,
            distinction,
            Some(cause),
        )
    })
}

/// The search behind [`refusal_input_also`]. `retried` is the first search's refusal: given, the
/// candidates over the input quantifiers the row must refute are tried after the first search's,
/// and where there are none `retried` is the answer.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)]
fn refusal_input_from(
    ir: &EssIr,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    also: &[&Predicate],
    distinction: Distinction,
    retried: Option<RefusalCause>,
) -> Result<(BTreeMap<String, Node>, Vec<Predicate>), RefusalCause> {
    let mut own: Vec<&Predicate> = input_guard(&outcome.condition).into_iter().collect();
    own.extend(also.iter().copied());
    // A listed-state refusal answers, in declaration order, on any row in a listed state: only the
    // siblings declared before it can take the row first, so only those are refuted. The default
    // wrong-state refusal answers last and has every sibling refuted.
    let declared_before = |other: &ResolvedOutcome| {
        !matches!(outcome.condition, ResolvedCondition::SubjectState { .. })
            || command
                .outcomes
                .iter()
                .take_while(|branch| branch.name != outcome.name)
                .any(|branch| branch.name == other.name)
    };
    let branches: Vec<&ResolvedOutcome> = command
        .outcomes
        .iter()
        .filter(|other| other.name != outcome.name && !state_default(other))
        .filter(|other| declared_before(other))
        .filter(|other| input_guard(&other.condition).is_some())
        .collect();
    let siblings: Vec<&Predicate> = branches
        .iter()
        .filter_map(|other| input_guard(&other.condition))
        .collect();
    // A sibling selected by the stored row alone — `held: when_subject: history == Pending` — is
    // taken in any state before `wrong_state` applies, and no input refutes it: only the row can.
    // A sibling moving the subject along a transition that does not start from the row's state is
    // answered by `wrong_state` whether or not its guard selects it — Entity Runtime lowers no
    // held-state guard onto a stored-field branch, and a move from a state it does not leave is the
    // wrong-state answer — so the row need not refute it (`rushed: urgent and not fast` on the row
    // `rush` itself left in `Rushed`); it need only decide its guard (`selection` below).
    let answered_by_state = |other: &ResolvedOutcome| {
        other
            .subject
            .as_ref()
            .and_then(|own| own.effect.transition())
            .is_some_and(|transition| !transition.from.contains(&arrangement.state))
    };
    let row_only: Vec<&ResolvedOutcome> = guarded(command)
        .filter(|other| other.name != outcome.name && input_guard(&other.condition).is_none())
        .filter(|other| declared_before(other))
        .filter(|other| stored(&other.condition).is_some() && !answered_by_state(other))
        .collect();
    // What the row must refute, where the input leaves it to the row: every row-only sibling's
    // stored guard, and a mixed sibling's where its input half holds.
    let halves: Vec<Predicate> = row_only
        .iter()
        .chain(&branches)
        .filter_map(|other| stored(&other.condition))
        .collect();
    // The row the stored guards read is the command's subject; a row of another entity decides
    // none of them.
    let on_row = common(command).is_some_and(|subject| &subject.entity == entity);
    let falsified = |branch: &ResolvedOutcome, input: &BTreeMap<String, Node>| {
        stored(&branch.condition).filter(|predicate| {
            on_row
                && guard_truth_with(
                    ir,
                    entity,
                    &arrangement.settled,
                    &arrangement.unwritten,
                    Some(&arrangement.state),
                    predicate,
                    Some((command, input)),
                ) == Truth::False
        })
    };
    // A branch answered by state — the attempted one or a sibling — whose stored guard holds the
    // command's input to a calendar window (`docs/design/calendar-window-guards.md`) is sent an
    // input inside that window where one exists: the branch is then selected and answered by the
    // wrong state, which is the answer whichever of the two a target takes first. Outside the
    // window the command's default would answer instead.
    let windowed: Vec<Predicate> = if on_row {
        guarded(command)
            .filter(|other| answered_by_state(other))
            .filter_map(|other| stored(&other.condition))
            .filter(|predicate| {
                predicate.windows().iter().any(|window| {
                    window
                        .at
                        .fact_path()
                        .is_some_and(|path| input_path(path).is_some())
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let position = |branch: &ResolvedOutcome| {
        command
            .outcomes
            .iter()
            .position(|other| other.name == branch.name)
    };
    let own_stored = stored(&outcome.condition);
    // Missing every sibling is not yet the wrong-state answer: a target taking the branches in
    // Entity Runtime's order (input-guarded refusals, the other guarded branches in declaration
    // order, the default, `wrong_state` last; `admit_state` answers a selected move from a state no
    // move leaves) answers with it only where it selects a move. So, on the row
    // (story:wrong-state-witness-unknown-and-own-stored-guards):
    //
    // * `outcome`'s own stored guard holds, or it is false there and a move from another state
    //   still answers: a sibling exempt above whose guards hold, or the default — `confirmed:
    //   history == Pending` beside a preserving `waiting` default is sent only to a `Pending` row;
    // * no sibling exempt above is `Unknown` there for a field the row leaves absent, which stops
    //   selection (`OutcomeUnobservable`) before the wrong-state answer — unless `outcome`,
    //   selected on the row, is declared before it and so taken first. A guard reading such a field
    //   counts as stopping selection unless the leaves with known values decide it: a field the
    //   target fills with a value synthesis does not know (a generated one) may leave it unknown
    //   on the target as well, as `code == "zzz" or note == "x"` is wherever `code` is not `zzz`
    //   (review-result:adversary-d350-u3-pass-1). A guard reading no empty field, `Unknown` here
    //   only for such a value, is decided true or false by the target: true selects the sibling's
    //   move from another state, false passes selection on to the branches the point above tests.
    //
    // Returned: whether the own guard lost the row, and the sibling guards left `Unknown` by
    // absence. Asked only of a candidate that otherwise serves, so a refusal it did not cause keeps
    // its words.
    let default_moves_away = command
        .outcomes
        .iter()
        .any(|branch| state_default(branch) && answered_by_state(branch));
    let selection = |input: &BTreeMap<String, Node>,
                     facts: &crate::InputFacts<'_>|
     -> Result<(bool, Vec<Predicate>), RefusalCause> {
        if !on_row {
            return Ok((false, Vec::new()));
        }
        let truth = |predicate: &Predicate, as_guard: bool| {
            evaluate_row(
                ir,
                entity,
                &arrangement.settled,
                &arrangement.unwritten,
                Some(&arrangement.state),
                predicate,
                Some((command, input)),
                as_guard,
            )
        };
        // A field the row leaves empty: never written by the arrangement, or set to `null`.
        let empty = |name: &str| match arrangement.settled.get(name) {
            Some(determined) => determined.value.as_literal() == Some(&Node::Null),
            None => arrangement.unwritten.contains(name),
        };
        let absent = |predicate: &Predicate| {
            (truth(predicate, false) == Truth::Unknown && truth(predicate, true) == Truth::False)
                || (predicate
                    .fact_paths()
                    .iter()
                    .any(|path| empty(path.namespace()))
                    && leafwise(predicate, &|leaf| truth(leaf, false)) == Truth::Unknown)
        };
        let own_truth = own_stored
            .as_ref()
            .map(|predicate| (truth(predicate, false), absent(predicate)));
        let own_selected = guarded(command).any(|branch| branch.name == outcome.name)
            && own_truth.is_none_or(|(own, _)| own == Truth::True);
        let mut moves_on = default_moves_away;
        let mut unknown = Vec::new();
        for branch in guarded(command) {
            if branch.name == outcome.name || !answered_by_state(branch) {
                continue;
            }
            let Some(predicate) = stored(&branch.condition) else {
                continue;
            };
            if let Some(guard) = input_guard(&branch.condition) {
                if decides(facts, &[guard], false)? {
                    continue;
                }
            }
            moves_on |= truth(&predicate, false) == Truth::True;
            if own_selected && position(branch) > position(outcome) {
                continue;
            }
            if absent(&predicate) && !unknown.contains(&predicate) {
                unknown.push(predicate);
            }
        }
        let own_fails = own_truth.is_some_and(|(own, by_absence)| match own {
            Truth::True => false,
            Truth::False => !moves_on,
            Truth::Unknown => !moves_on || by_absence,
        });
        Ok((own_fails, unknown))
    };
    let mut own_lost = false;
    let mut undecided: Vec<Predicate> = Vec::new();
    let mut lost_at_selection = |(fails, guards): (bool, Vec<Predicate>)| {
        own_lost |= fails;
        let lost = fails || !guards.is_empty();
        for guard in guards {
            if !undecided.contains(&guard) {
                undecided.push(guard);
            }
        }
        lost
    };
    let mut row_guards: Vec<Predicate> = if on_row { halves.clone() } else { Vec::new() };
    row_guards.extend(windowed.iter().cloned());
    // The retry also grounds the branch's own stored guard on the row, which must hold there:
    // `admitted: forall c in requires: exists g in input.granted: g == c` refused by the wrong
    // state is selected only by a `granted` holding every stored element (beyond10x/ess#726).
    let mut retry_guards = row_guards.clone();
    if let (true, Some(own)) = (on_row, &own_stored) {
        if !retry_guards.contains(own) {
            retry_guards.push(own.clone());
        }
    }
    let over_input = match &retried {
        Some(_) => grounded_over_input(ir, entity, &arrangement.settled, &retry_guards),
        None => Vec::new(),
    };
    if let (Some(cause), true) = (&retried, over_input.is_empty()) {
        return Err(cause.clone());
    }
    let (mut inputs, mut cut) =
        refusal_candidates(ir, entity, arrangement, command, &row_guards, distinction)?;
    if let Some(cause) = retried {
        let grounded = grounded(ir, entity, &arrangement.settled, &retry_guards);
        let guards: Vec<&Predicate> = command
            .outcomes
            .iter()
            .filter_map(|branch| input_guard(&branch.condition))
            .chain(&grounded)
            .chain(&over_input)
            .collect();
        let Ok(more) = candidates(ir, command, &guards, distinction) else {
            return Err(cause);
        };
        cut = cut.max(crate::witness::cut_short(
            ir,
            command,
            &guards,
            distinction,
            false,
        ));
        let more: Vec<_> = more
            .into_iter()
            .filter(|input| !inputs.contains(input))
            .collect();
        if more.is_empty() {
            return Err(cause);
        }
        inputs.extend(more);
    }
    if !windowed.is_empty() {
        let inside = |input: &BTreeMap<String, Node>| {
            windowed.iter().all(|predicate| {
                guard_truth_with(
                    ir,
                    entity,
                    &arrangement.settled,
                    &arrangement.unwritten,
                    Some(&arrangement.state),
                    predicate,
                    Some((command, input)),
                ) == Truth::True
            })
        };
        inputs.sort_by_key(|input| !inside(input));
    }
    let mut through_row = None;
    let mut lost_on_row = false;
    'candidates: for input in &inputs {
        let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
        if !decides(&facts, &own, true)? {
            continue;
        }
        let mut relied = Vec::new();
        for branch in &row_only {
            let Some(predicate) = falsified(branch, input) else {
                lost_on_row = true;
                continue 'candidates;
            };
            relied.push(predicate);
        }
        if decides(&facts, &siblings, false)? {
            if lost_at_selection(selection(input, &facts)?) {
                continue;
            }
            return Ok((input.clone(), relied));
        }
        if through_row.is_some() {
            continue;
        }
        for branch in &branches {
            let Some(guard) = input_guard(&branch.condition) else {
                continue;
            };
            if decides(&facts, &[guard], false)? {
                continue;
            }
            if stored(&branch.condition).is_some() && answered_by_state(branch) {
                continue;
            }
            let Some(predicate) = falsified(branch, input) else {
                lost_on_row |= stored(&branch.condition).is_some();
                continue 'candidates;
            };
            relied.push(predicate);
        }
        if lost_at_selection(selection(input, &facts)?) {
            continue;
        }
        through_row = Some((input.clone(), relied));
    }
    if let Some(found) = through_row {
        return Ok(found);
    }
    // Only where no candidate served above: `outcome` selected on this row answers before every
    // accepting sibling declared after it (beyond10x/ess#278), so such a sibling whose input guard
    // the candidate cannot refute — `promoted: result == Healthy` after `held-for-promotion:
    // result == Healthy` beside `when_subject:` — need not be refuted at all.
    //
    // A guarded `outcome` is selected where its input guard holds, which every candidate here
    // satisfies, and its stored guard, where it declares one, holds on the row; it then answers
    // with the wrong-state answer only where its own move does not start from the row's state. Every
    // input-guarded refusal is still refuted, since it is taken before any accepting branch
    // whatever the order (beyond10x/ess#178), and so is every sibling declared before `outcome`.
    let answered_after =
        |other: &ResolvedOutcome| other.error.is_none() && position(other) > position(outcome);
    // Only a branch with a stored guard: Entity Runtime lowers no held-state guard onto a
    // stored-field branch, so such a branch selected on a row in a state its move does not start
    // from is the wrong-state answer, as a sibling's is above (`answered_by_state`). A branch with a
    // stored guard is never the default, and [`refusal_witness`] is asked only for a state no move
    // of the command starts from, so `outcome` is guarded and its move does not start from the
    // row's state wherever this runs.
    let first_declared =
        on_row && own_stored.is_some() && branches.iter().any(|b| answered_after(b));
    if first_declared {
        debug_assert!(guarded(command).any(|branch| branch.name == outcome.name));
        debug_assert!(answered_by_state(outcome));
        'first_declared: for input in &inputs {
            let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
            if !decides(&facts, &own, true)? {
                continue;
            }
            let mut relied = Vec::new();
            if let Some(predicate) = &own_stored {
                if guard_truth_with(
                    ir,
                    entity,
                    &arrangement.settled,
                    &arrangement.unwritten,
                    Some(&arrangement.state),
                    predicate,
                    Some((command, input)),
                ) != Truth::True
                {
                    continue;
                }
                relied.push(predicate.clone());
            }
            for branch in &row_only {
                let Some(predicate) = falsified(branch, input) else {
                    continue 'first_declared;
                };
                relied.push(predicate);
            }
            for branch in &branches {
                let Some(guard) = input_guard(&branch.condition) else {
                    continue;
                };
                if decides(&facts, &[guard], false)? || answered_after(branch) {
                    continue;
                }
                if stored(&branch.condition).is_some() && answered_by_state(branch) {
                    continue;
                }
                let Some(predicate) = falsified(branch, input) else {
                    continue 'first_declared;
                };
                relied.push(predicate);
            }
            if lost_at_selection(selection(input, &facts)?) {
                continue;
            }
            return Ok((input.clone(), relied));
        }
    }
    // A sibling whose input guard admits exactly what one of `own` admits is selected by every
    // candidate satisfying `own`, so it is no guard the input could refute. Declared after
    // `outcome` and accepting, the search above passed it over where `outcome` was selected on the
    // row; otherwise — declared before, or a refusal — it is what blocked every candidate.
    let twin = |branch: &ResolvedOutcome| {
        input_guard(&branch.condition)
            .is_some_and(|guard| own.iter().any(|mine| admit_alike(ir, command, mine, guard)))
    };
    // A twin whose stored guard the row refutes for every candidate was passed over by the search,
    // so it took nothing. Of the rest, one cause is named: an input-guarded refusal answers before
    // any accepting branch whatever the order, so the first refusal twin, and only where there is
    // none the first accepting twin declared before `outcome`.
    let passed_over = |branch: &ResolvedOutcome| {
        !inputs.is_empty()
            && inputs
                .iter()
                .all(|input| falsified(branch, input).is_some())
    };
    let earlier: Vec<&ResolvedOutcome> = branches
        .iter()
        .copied()
        .filter(|branch| twin(branch) && !answered_after(branch) && !passed_over(branch))
        .collect();
    let cause: Option<(&OutcomeName, &Predicate)> = earlier
        .iter()
        .find(|branch| branch.error.is_some())
        .or_else(|| earlier.first())
        .and_then(|branch| Some((&branch.name, input_guard(&branch.condition)?)));
    let later = branches
        .iter()
        .any(|branch| twin(branch) && answered_after(branch));
    let listed: Vec<&Predicate> = siblings
        .iter()
        .copied()
        .filter(|sibling| {
            !own.iter()
                .any(|mine| admit_alike(ir, command, mine, sibling))
        })
        .collect();
    let holding = own_stored
        .as_ref()
        .filter(|_| (first_declared && later && earlier.is_empty()) || own_lost);
    Err(refusal_unsatisfied(
        entity,
        (&own, &siblings, &listed),
        cause,
        holding,
        lost_on_row.then_some(halves.as_slice()),
        (!undecided.is_empty()).then_some(undecided.as_slice()),
        (inputs.len().min(super::MAX_CANDIDATES), cut),
    ))
}

/// Whether two input guards admit the same inputs — `result in [Healthy]` and `result == Healthy`
/// — answered `false` wherever that is not shown:
///
/// 1. equal once a one-value `in [x]` is written `== x` ([`one_value_equality`]);
/// 2. never, where either reads the bare truthiness of a leaf that is not a `Boolean`: a text is
///    falsy at values (`"false"`) no candidate is drawn at, so no candidate set shows it alike;
/// 3. decided alike at every value of the leaves they read, where every one is a top-level input
///    of a `Boolean` or enum type, or an `Optional` of one, absent included ([`finite_alike`]);
/// 4. decided alike by every candidate over both, where those candidates cover every region the
///    guards' literals divide the input into ([`crate::witness::exhausts`]).
fn admit_alike(ir: &EssIr, command: &ResolvedCommand, left: &Predicate, right: &Predicate) -> bool {
    let (left, right) = (&one_value_equality(left), &one_value_equality(right));
    if left == right {
        return true;
    }
    let mut truthy = Vec::new();
    truthy_paths(left, &mut truthy);
    truthy_paths(right, &mut truthy);
    if truthy.iter().any(|path| {
        !finite_leaf(ir, command, path).is_some_and(|values| {
            values
                .iter()
                .all(|value| matches!(value, Some(Node::Bool(_))))
        })
    }) {
        return false;
    }
    if let Some(alike) = finite_alike(ir, command, left, right) {
        return alike;
    }
    let guards = [left, right];
    if !crate::witness::exhausts(ir, command, &guards) {
        return false;
    }
    let Ok(mut inputs) = candidates(ir, command, &guards, Distinction::PLAIN) else {
        return false;
    };
    if let Ok(Some(between)) =
        crate::witness::candidates_between(ir, command, &guards, Distinction::PLAIN)
    {
        inputs.extend(between);
    }
    !inputs.is_empty()
        && inputs.iter().all(|input| {
            let Ok(facts) = flatten(ir, command, input) else {
                return false;
            };
            match (
                decides(&facts, &[left], true),
                decides(&facts, &[right], true),
            ) {
                (Ok(one), Ok(other)) => one == other,
                _ => false,
            }
        })
}

/// `guard` with every one-value `in [x]` written `== x`, so two spellings of one comparison compare
/// equal.
fn one_value_equality(guard: &Predicate) -> Predicate {
    match guard {
        Predicate::AnyOf { path, values } if values.len() == 1 => Predicate::Compare {
            kind: CompareKind::Value,
            left: Operand::Fact(path.clone()),
            op: CompareOp::Eq,
            right: Operand::Literal(values[0].clone()),
        },
        Predicate::All(children) => {
            Predicate::All(children.iter().map(one_value_equality).collect())
        }
        Predicate::Any(children) => {
            Predicate::Any(children.iter().map(one_value_equality).collect())
        }
        Predicate::Not(inner) => Predicate::Not(Box::new(one_value_equality(inner))),
        other => other.clone(),
    }
}

/// Every leaf `guard` reads the bare truthiness of.
fn truthy_paths<'p>(guard: &'p Predicate, out: &mut Vec<&'p FactPath>) {
    match guard {
        Predicate::Truthy(path) => out.push(path),
        Predicate::All(children) | Predicate::Any(children) => {
            for child in children {
                truthy_paths(child, out);
            }
        }
        Predicate::Not(inner) => truthy_paths(inner, out),
        _ => {}
    }
}

/// Every value a top-level input leaf can take — `None` for absent where it is `Optional` — where
/// its type is a `Boolean` or an enum, or an `Optional` of one; otherwise `None`.
fn finite_leaf(
    ir: &EssIr,
    command: &ResolvedCommand,
    path: &FactPath,
) -> Option<Vec<Option<Node>>> {
    use ess_compiler::ir::{ResolvedBody, ResolvedTypeRef};
    let [name] = path.segments() else {
        return None;
    };
    let field = command.input.iter().find(|field| &field.name == name)?;
    let (type_ref, optional) = match &field.type_ref {
        ResolvedTypeRef::Optional { of } => (of.as_ref(), true),
        other => (other, false),
    };
    let mut values: Vec<Option<Node>> = match type_ref {
        ResolvedTypeRef::Primitive {
            name: ess_domain::types::Primitive::Boolean,
        } => vec![Some(Node::Bool(true)), Some(Node::Bool(false))],
        ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
            ResolvedBody::Enum { variants } => variants
                .iter()
                .map(|variant| Some(Node::Text(variant.name.clone())))
                .collect(),
            _ => return None,
        },
        _ => return None,
    };
    if optional {
        values.push(None);
    }
    Some(values)
}

/// Whether two guards over finite top-level input leaves only ([`finite_leaf`]) decide alike at
/// every combination of those leaves' values, absence included, on one candidate's other fields.
/// `None` where they read another leaf, the combinations exceed the candidate bound, or a
/// combination cannot be decided.
fn finite_alike(
    ir: &EssIr,
    command: &ResolvedCommand,
    left: &Predicate,
    right: &Predicate,
) -> Option<bool> {
    let mut paths = left.fact_paths();
    for path in right.fact_paths() {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let leaves: Vec<(&FactPath, Vec<Option<Node>>)> = paths
        .into_iter()
        .map(|path| Some((path, finite_leaf(ir, command, path)?)))
        .collect::<Option<_>>()?;
    let combinations = leaves.iter().try_fold(1_usize, |product, (_, values)| {
        product.checked_mul(values.len())
    })?;
    if leaves.is_empty() || combinations > super::MAX_CANDIDATES {
        return None;
    }
    let base = candidates(ir, command, &[left, right], Distinction::PLAIN)
        .ok()?
        .into_iter()
        .next()?;
    for index in 0..combinations {
        let mut input = base.clone();
        let mut rest = index;
        for (path, values) in &leaves {
            let name = &path.segments()[0];
            match &values[rest % values.len()] {
                Some(value) => {
                    input.insert(name.clone(), value.clone());
                }
                None => {
                    input.remove(name);
                }
            }
            rest /= values.len();
        }
        let facts = flatten(ir, command, &input).ok()?;
        let one = decides(&facts, &[left], true).ok()?;
        let other = decides(&facts, &[right], true).ok()?;
        if one != other {
            return Some(false);
        }
    }
    Some(true)
}

/// The candidates [`refusal_input`] tries: over every branch's input guard, and over every stored
/// guard in `row_guards` that compares the row with the input, grounded on this row. Such a guard
/// — `fence != input.publication.expected_fence` — is refuted by an input naming the value the row
/// holds, which no plain witness does (beyond10x/ess#234); grounded, its literals are the values
/// that input is tried at, as [`inputs_for`] tries them. Beside them, how many goals the
/// guard-directed search behind them gave up at its bound ([`crate::witness::cut_short`]).
fn refusal_candidates(
    ir: &EssIr,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    command: &ResolvedCommand,
    row_guards: &[Predicate],
    distinction: Distinction,
) -> Result<(Vec<BTreeMap<String, Node>>, usize), RefusalCause> {
    let grounded = grounded(ir, entity, &arrangement.settled, row_guards);
    let guards: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .chain(&grounded)
        .collect();
    let inputs = candidates(ir, command, &guards, distinction).map_err(RefusalCause::NoWitness)?;
    let cut = crate::witness::cut_short(ir, command, &guards, distinction, false);
    Ok((inputs, cut))
}

/// ESS-SYNTH-003 for [`refusal_input`]: the input guards no candidate satisfied, and — where some
/// candidate was lost only to the row — the stored guards the row had to refute.
///
/// A sibling guard admitting what one of `own` admits is not among the input guards named after
/// `none of:` (`listed` leaves it out): it holds of every candidate that satisfies `own`, so
/// `c and none of: c, …` would state a contradiction rather than what was searched for
/// (beyond10x/ess#278). Instead:
///
/// * the one twin selected first — the first refusal twin, or else the first accepting twin
///   declared before the branch that the row did not refute — is named as what took every such
///   input (`cause`);
/// * where only twins declared after it were passed over, and only on a row selecting the branch
///   first, the diagnostic names that row (`holding`, the branch's stored guard); so it does where
///   a candidate was lost to the branch's own stored guard, which the row must hold for the move to
///   be selected (story:wrong-state-witness-unknown-and-own-stored-guards).
///
/// `undecided` names the guards of siblings answered by state that a candidate's row left `Unknown`
/// for an absent field, which stops selection before the wrong-state answer.
///
/// `tried` is how many candidates were tried, and `cut` how many goals the guard-directed search
/// drawing them gave up at its bound: where that is any, the refusal says so, as a refusal of the
/// plain input search does, since an input the search never reached may still satisfy the guards.
fn refusal_unsatisfied(
    entity: &EntityHandle,
    (own, siblings, listed): (&[&Predicate], &[&Predicate], &[&Predicate]),
    cause: Option<(&OutcomeName, &Predicate)>,
    holding: Option<&Predicate>,
    halves: Option<&[Predicate]>,
    undecided: Option<&[Predicate]>,
    (tried, cut): (usize, usize),
) -> RefusalCause {
    let mut named = own.to_vec();
    named.extend(siblings.iter().copied());
    let mut rendered = match (own.is_empty(), listed.is_empty()) {
        (true, true) => String::new(),
        (false, true) => super::rendered(own, true),
        (true, false) => super::rendered(listed, false),
        (false, false) => format!(
            "{} and {}",
            super::rendered(own, true),
            super::rendered(listed, false)
        ),
    };
    if let Some((name, guard)) = cause {
        rendered = format!("{rendered}, every such input taken first by `{name}` ({guard})");
    }
    if let Some(predicate) = holding {
        named.push(predicate);
        let row = format!("a `{entity}` row in this state holding {predicate}");
        rendered = if rendered.is_empty() {
            row
        } else {
            format!("{rendered}, on {row}")
        };
    }
    if let Some(halves) = halves {
        named.extend(halves.iter());
        let row = format!(
            "a `{entity}` row in this state refuting every one of: {}",
            halves
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        );
        rendered = if rendered.is_empty() {
            row
        } else {
            format!("{rendered}, on {row}")
        };
    }
    if let Some(undecided) = undecided {
        named.extend(undecided.iter());
        let row = format!(
            "a `{entity}` row in this state holding a value in every field read by: {}",
            undecided
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        );
        rendered = if rendered.is_empty() {
            row
        } else {
            format!("{rendered}, on {row}")
        };
    }
    super::unsatisfied(&named, rendered, tried, cut)
}

/// The stored fields `outcome`'s `sets:` fills from an input field, and the input field each reads.
///
/// A conversion says two types may meet and not what it computes, so a field crossing one is not a
/// field an input can be chosen for; a literal is a fixed point the search takes as it is.
fn mapped(outcome: &ResolvedOutcome) -> BTreeMap<&str, &str> {
    outcome
        .sets
        .iter()
        .filter(|set| set.conversion.is_none())
        .filter_map(|set| match &set.value {
            ResolvedPayloadValue::InputField { field, .. } => {
                Some((set.target.as_str(), field.as_str()))
            }
            _ => None,
        })
        .collect()
}

/// The inputs `creator` creates a row of `entity` with, chosen toward the stored-field guards of
/// every command moving it: a row created with one of them is one such a move can be taken on
/// without searching for another row (beyond10x/ess#279). Empty where no move reads stored fields,
/// or the creating branch maps none of the fields they read.
pub(super) fn toward_moves(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
) -> Vec<BTreeMap<String, Node>> {
    let read = move_guards(ir, entity);
    if read.is_empty() {
        return Vec::new();
    }
    hinted(ir, entity, creator, &read, Distinction::PLAIN)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// The stored-field guards of every command moving a row of `entity`, each once, in driver order.
fn move_guards(ir: &EssIr, entity: &EntityHandle) -> Vec<Predicate> {
    let all = super::drivers_of(ir, entity);
    let mut read: Vec<Predicate> = Vec::new();
    for driver in &all {
        if driver.effect.transition().is_none() || !uses(driver.command) {
            continue;
        }
        for hint in hints(driver.command) {
            if !read.contains(&hint) {
                read.push(hint);
            }
        }
    }
    read
}

/// The stored-field guards of every command moving a row of `entity`, each once, in driver order,
/// with the states a move it guards may start in.
fn guarded_moves(
    ir: &EssIr,
    entity: &EntityHandle,
) -> Vec<(Predicate, BTreeSet<super::StateName>)> {
    let all = super::drivers_of(ir, entity);
    let mut read: Vec<(Predicate, BTreeSet<super::StateName>)> = Vec::new();
    for driver in &all {
        let Some(transition) = driver.effect.transition() else {
            continue;
        };
        if !uses(driver.command) {
            continue;
        }
        for hint in hints(driver.command) {
            match read.iter_mut().find(|(held, _)| *held == hint) {
                Some((_, from)) => from.extend(transition.from.iter().cloned()),
                None => read.push((hint, transition.from.clone())),
            }
        }
    }
    read
}

/// The inputs [`hinted`] offered for one set of hints, one distinction and the input paths the
/// branch under test copies ([`RowMemory`]).
type KeptInputs = (Vec<Predicate>, Distinction, BTreeSet<FactPath>, Hinted);

/// The inputs [`hinted`] offers.
type Hinted = Result<Option<Vec<BTreeMap<String, Node>>>, RefusalCause>;

/// The candidate inputs for one arranging branch, varied toward the stored-field goal
/// ([`hinted_anew`]), kept for the model `made` remembers innermost by entity, branch, hints,
/// distinction and the input paths the branch under test copies
/// ([`crate::witness::copied_under_test`], which the witness search behind them reads), which is
/// all they read: the search asks for them at every row it advances by the branch, and they are
/// the same at every row. A branch the model does not declare as such (one projected for a related
/// guard) is answered anew.
fn hinted(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    hints: &[Predicate],
    at: Distinction,
) -> Hinted {
    INPUTS_MADE.with(|count| {
        let (asked, made) = count.get();
        count.set((asked + 1, made));
    });
    let declared = ir
        .commands()
        .get(&driver.command.name)
        .is_some_and(|declared| std::ptr::eq(declared, driver.command))
        && driver
            .command
            .outcomes
            .iter()
            .any(|outcome| std::ptr::eq(outcome, driver.outcome));
    let memory = if declared { row_memory(ir) } else { None };
    let Some(memory) = memory else {
        return hinted_anew(ir, entity, driver, hints, at);
    };
    let key = format!("{entity}|{}|{}", driver.command.name, driver.outcome.name);
    let copied = crate::witness::copied_under_test(driver.command);
    let known = memory.borrow().hinted.get(&key).and_then(|kept| {
        kept.iter()
            .find(|(held, distinction, scope, _)| {
                held.as_slice() == hints && *distinction == at && *scope == copied
            })
            .map(|(_, _, _, inputs)| inputs.clone())
    });
    if let Some(known) = known {
        return known;
    }
    // No borrow is held while the inputs are made: the witness search below may decide guards.
    let inputs = hinted_anew(ir, entity, driver, hints, at);
    memory.borrow_mut().hinted.entry(key).or_default().push((
        hints.to_vec(),
        at,
        copied,
        inputs.clone(),
    ));
    inputs
}

/// The candidate inputs for one arranging branch, varied toward the stored-field goal.
///
/// Every hint is translated through the branch's `sets:` mappings onto its own input, and the
/// translations are handed to the witness search beside the command's own guards: the literals the
/// guard writes become the values the mapped input fields are tried at. `None` when the branch
/// maps none of the fields the hints read, because then no choice of its input moves the row.
fn hinted_anew(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    hints: &[Predicate],
    at: Distinction,
) -> Hinted {
    INPUTS_MADE.with(|count| {
        let (asked, made) = count.get();
        count.set((asked, made + 1));
    });
    let mut mapping = mapped(driver.outcome);
    // A hint over the row's identity steers the input the creating branch publishes it from: a
    // related guard read off an input naming the row is decided on the identity the row is created
    // under (beyond10x/ess#693).
    if let Some(input) = super::existence::identity_input(driver.outcome)
        .filter(|_| identity_read(ir, entity, hints))
    {
        mapping
            .entry(ir.entity(entity).identity.name.as_str())
            .or_insert(input);
    }
    // A comparison with the command's input (ess/15) is decided by the input the branch under
    // test sends, not by the row an arranging branch leaves, so it steers nothing here. A leaf
    // over fields the branch sets to a literal is decided by that literal, not by any input, so
    // it steers nothing either (`on_literals`).
    let fixed = literal_sets(ir, driver.outcome);
    let hints: Vec<Predicate> = hints
        .iter()
        .map(|hint| {
            on_literals(
                ir,
                entity,
                &fixed,
                &without_input(ir, entity, hint),
                &Predicate::Always,
            )
        })
        .collect();
    let translated: Vec<Predicate> = hints
        .iter()
        .filter(|hint| {
            hint.fact_paths()
                .iter()
                .any(|path| mapping.contains_key(path.namespace()))
        })
        .map(|hint| {
            map_paths(
                hint,
                &|path: &FactPath| match mapping.get(path.namespace()) {
                    Some(input) => {
                        // A path (ess/22, A4) is its segments.
                        let mut segments: Vec<String> =
                            input.split('.').map(str::to_owned).collect();
                        segments.extend(path.segments()[1..].iter().cloned());
                        FactPath::from_segments(segments)
                    }
                    None => path.clone(),
                },
            )
        })
        .collect();
    if translated.is_empty() {
        return Ok(None);
    }
    let mut guards: Vec<&Predicate> = driver
        .command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    guards.extend(translated.iter());
    let mut inputs =
        candidates(ir, driver.command, &guards, at).map_err(RefusalCause::NoWitness)?;
    steer(ir, driver, &translated, at, &mut inputs);
    Ok(Some(inputs))
}

/// The inputs `inputs` lacks for a hint none of them reaches on a row `driver` creates: an input of
/// `inputs` that selects the branch, with the paths the hint reads set as a candidate for that hint
/// alone sets them. The bounded walk over every guard varies the leaves from the base, so a
/// creating branch whose own guard needs several of them moved — behind earlier refusals over
/// Booleans — never meets the hint's literal on the same candidate. The selecting inputs are tried
/// in order and the first that still selects with the hint's values written in is kept: the first
/// may hold a value an earlier refusal reads beside them (`cred: Header` where `route: D` with it
/// is refused).
fn steer(
    ir: &EssIr,
    driver: &Driver<'_>,
    translated: &[Predicate],
    at: Distinction,
    inputs: &mut Vec<BTreeMap<String, Node>>,
) {
    let selects = |input: &BTreeMap<String, Node>| {
        input_selects(ir, driver.command, driver.outcome, input).unwrap_or(false)
    };
    let holds = |input: &BTreeMap<String, Node>, hint: &Predicate| {
        flatten(ir, driver.command, input)
            .is_ok_and(|facts| decides(&facts, &[hint], true).unwrap_or(false))
    };
    let bases: Vec<BTreeMap<String, Node>> = inputs
        .iter()
        .filter(|input| selects(input))
        .cloned()
        .collect();
    for hint in translated {
        if inputs
            .iter()
            .any(|input| holds(input, hint) && selects(input))
        {
            continue;
        }
        let Ok(steered) = candidates(ir, driver.command, &[hint], at) else {
            continue;
        };
        let read = hint.fact_paths();
        for base in &bases {
            let before = inputs.len();
            for candidate in &steered {
                let mut input = base.clone();
                for path in &read {
                    copy_path(candidate, &mut input, path);
                }
                if !inputs.contains(&input) && holds(&input, hint) && selects(&input) {
                    inputs.push(input);
                }
            }
            if inputs.len() > before {
                break;
            }
        }
    }
}

/// `to` with the value `from` holds at `path`, and nothing else of `from`: a field inside a struct
/// input is written into the struct `to` already sends, so the struct's other fields keep the
/// values the base chose (an earlier refusal over them stays refuted). Where `to` has no mapping
/// on the way, or `from` no value at the path, the whole top-level field is copied instead.
fn copy_path(from: &BTreeMap<String, Node>, to: &mut BTreeMap<String, Node>, path: &FactPath) {
    let segments = path.segments();
    let Some((first, rest)) = segments.split_first() else {
        return;
    };
    let mut value = from.get(first);
    for segment in rest {
        value = match value {
            Some(Node::Map(fields)) => fields.get(segment),
            _ => None,
        };
    }
    let whole = |to: &mut BTreeMap<String, Node>| {
        if let Some(value) = from.get(first) {
            to.insert(first.clone(), value.clone());
        }
    };
    let Some(value) = value else {
        whole(to);
        return;
    };
    let Some((last, between)) = rest.split_last() else {
        to.insert(first.clone(), value.clone());
        return;
    };
    let mut slot = to.get_mut(first);
    for segment in between {
        slot = match slot {
            Some(Node::Map(fields)) => fields.get_mut(segment),
            _ => None,
        };
    }
    match slot {
        Some(Node::Map(fields)) => {
            fields.insert(last.clone(), value.clone());
        }
        _ => whole(to),
    }
}

/// The stored fields `outcome`'s `sets:` fills with a literal, and the value each holds, where the
/// literal reads as the field's type. A conversion is left out, as [`mapped`] leaves it out.
fn literal_sets(ir: &EssIr, outcome: &ResolvedOutcome) -> BTreeMap<String, Node> {
    outcome
        .sets
        .iter()
        .filter(|set| set.conversion.is_none())
        .filter_map(|set| match &set.value {
            ResolvedPayloadValue::Literal { value } => {
                super::literal_value(ir, &set.target_type, value, 0)
                    .map(|node| (set.target.clone(), node))
            }
            _ => None,
        })
        .collect()
}

/// `predicate` with what the creator's literals decide taken out of the steering, as the hint
/// handed to `steer` and the witness walk: a leaf, or a `not` of one, that reads only stored
/// fields `fixed` holds becomes `Always` where those values satisfy it, since every row the
/// creator leaves holds it. Where they refute it, it becomes `neutral`, its connective's identity
/// (`Always` in an `all:` and at the top, where hints are conjoined; `Never` in an `any:`), so it
/// drops out and the rest of the hint still steers the input: a later update may store another
/// value in that field (a move writing the literal the branch reads), and a row that update starts
/// from is still reached. Whether the arranged row selects the branch is decided by the
/// arrangement search, which reads the row each step leaves, so a literal nothing writes still
/// refuses the branch. A `not` over a connective is kept as written.
fn on_literals(
    ir: &EssIr,
    entity: &EntityHandle,
    fixed: &BTreeMap<String, Node>,
    predicate: &Predicate,
    neutral: &Predicate,
) -> Predicate {
    match predicate {
        Predicate::All(children) => Predicate::All(
            children
                .iter()
                .map(|child| on_literals(ir, entity, fixed, child, &Predicate::Always))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .iter()
                .map(|child| on_literals(ir, entity, fixed, child, &Predicate::Never))
                .collect(),
        ),
        Predicate::Always | Predicate::Never => predicate.clone(),
        other => match literal_truth(ir, entity, fixed, other) {
            Truth::True => Predicate::Always,
            Truth::False => neutral.clone(),
            Truth::Unknown => other.clone(),
        },
    }
}

/// The truth of a leaf, or of a `not` of one, on the stored values `fixed` holds, where it reads
/// only those fields; `Unknown` otherwise.
fn literal_truth(
    ir: &EssIr,
    entity: &EntityHandle,
    fixed: &BTreeMap<String, Node>,
    predicate: &Predicate,
) -> Truth {
    match predicate {
        Predicate::Not(inner) => match literal_truth(ir, entity, fixed, inner) {
            Truth::True => Truth::False,
            Truth::False => Truth::True,
            Truth::Unknown => Truth::Unknown,
        },
        Predicate::All(_) | Predicate::Any(_) | Predicate::Always | Predicate::Never => {
            Truth::Unknown
        }
        leaf => {
            let paths = leaf.fact_paths();
            if paths.is_empty()
                || !paths
                    .iter()
                    .all(|path| input_path(path).is_none() && fixed.contains_key(path.namespace()))
            {
                return Truth::Unknown;
            }
            let fields: Vec<_> = ir
                .entity(entity)
                .fields
                .iter()
                .filter(|field| fixed.contains_key(&field.name))
                .cloned()
                .collect();
            let Ok(store) =
                crate::input::bind(ir, &fields, fixed, crate::input::Completeness::Partial)
            else {
                return Truth::Unknown;
            };
            leaf.evaluate(&crate::input::TypedFacts::new(ir, &fields, store))
        }
    }
}

/// Every leaf of a predicate: the comparisons, tests and quantifiers its connectives join.
fn leaves(predicate: &Predicate, out: &mut Vec<Predicate>) {
    match predicate {
        Predicate::All(children) | Predicate::Any(children) => {
            for child in children {
                leaves(child, out);
            }
        }
        Predicate::Not(inner) => leaves(inner, out),
        Predicate::Always | Predicate::Never => {}
        other => out.push(other.clone()),
    }
}

/// A comparison leaf rewritten as equality with its own literal: true where the row sits on the
/// boundary the guard writes.
fn on_literal(leaf: &Predicate) -> Option<Predicate> {
    let Predicate::Compare { left, right, .. } = leaf else {
        return None;
    };
    match (left, right) {
        (Operand::Fact(_), Operand::Literal(_)) | (Operand::Literal(_), Operand::Fact(_)) => {
            Some(Predicate::Compare {
                kind: CompareKind::Value,
                left: left.clone(),
                op: CompareOp::Eq,
                right: right.clone(),
            })
        }
        _ => None,
    }
}

/// How far from a literal its guard compares a stored counter with the search follows the
/// counter's value, in the counter's own units (beyond10x/ess#226).
const COUNTER_REACH: i64 = 16;

/// What a refusal says where a counter the guards read lay beyond [`COUNTER_REACH`] of every
/// literal they compare it with on some row the search left.
fn beyond_reach(fields: &[String]) -> String {
    format!(
        "a stored counter ({}) is followed only within {COUNTER_REACH} of each literal its guard \
         compares it with",
        fields
            .iter()
            .map(|field| format!("`{field}`"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Whether a refusal is the search's own past [`COUNTER_REACH`].
pub(super) fn is_beyond_reach(cause: &RefusalCause) -> bool {
    matches!(cause, RefusalCause::GuardUnsatisfiable { predicate, .. }
        if predicate.contains("is followed only within"))
}

/// One stored counter of an entity (beyond10x/ess#226): the amounts an arranging branch moves it by
/// with `{increment: n}` (none zero), and the number literals a branch sets it to outright — `None`
/// where some branch sets it to anything else (an input, a generated value), so where a run of it
/// starts is not known.
#[derive(Debug, Clone, Default)]
pub(super) struct Counter {
    amounts: Vec<Number>,
    starts: Option<Vec<Number>>,
}

/// The stored counters of one entity: every field an arranging branch moves with `{increment: n}`.
pub(super) fn counters(ir: &EssIr, entity: &EntityHandle) -> BTreeMap<String, Counter> {
    let all = super::drivers_of(ir, entity);
    let mut out: BTreeMap<String, Counter> = BTreeMap::new();
    for driver in &all {
        for set in &driver.outcome.sets {
            let counter = out.entry(set.target.clone()).or_insert_with(|| Counter {
                amounts: Vec::new(),
                starts: Some(Vec::new()),
            });
            match &set.value {
                ResolvedPayloadValue::Increment { by } => {
                    if let Some(by) = Number::decimal_literal(by).filter(|by| by.get() != 0.0) {
                        if !counter.amounts.contains(&by) {
                            counter.amounts.push(by);
                        }
                    }
                }
                ResolvedPayloadValue::Literal { value } => {
                    match (Number::decimal_literal(value), counter.starts.as_mut()) {
                        (Some(start), Some(starts)) if !starts.contains(&start) => {
                            starts.push(start);
                        }
                        (Some(_), _) => {}
                        (None, _) => counter.starts = None,
                    }
                }
                _ => counter.starts = None,
            }
        }
    }
    out.retain(|_, counter| !counter.amounts.is_empty());
    out
}

/// The most values [`reachable`] enumerates before it gives up and the limit's sides are taken one
/// smallest step either side of it.
const MAX_REACHABLE: usize = 4096;

/// Every value `counter` holds on some run that lies within [`COUNTER_REACH`] of `literal`, or
/// between a start and that window, one widest step either side: the starts, and each start moved
/// by any sequence of its amounts, never leaving that span. `None` where the starts are not known
/// or any required span arithmetic is unrepresentable, or the span holds more than
/// [`MAX_REACHABLE`] values.
fn reachable(counter: &Counter, literal: Number) -> Option<BTreeSet<Number>> {
    let starts = counter.starts.as_ref()?;
    if starts.is_empty() {
        return Some(BTreeSet::new());
    }
    let reach = Number::from(COUNTER_REACH);
    let widest = counter
        .amounts
        .iter()
        .map(|by| Some((*by).max(negated(*by)?)))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()?;
    let lower_window = literal.checked_add(negated(reach)?)?;
    let upper_window = literal.checked_add(reach)?;
    let low = starts
        .iter()
        .copied()
        .chain([lower_window])
        .min()?
        .checked_add(negated(widest)?)?;
    let high = starts
        .iter()
        .copied()
        .chain([upper_window])
        .max()?
        .checked_add(widest)?;
    let mut seen = BTreeSet::new();
    let mut frontier = starts.clone();
    while let Some(value) = frontier.pop() {
        if value < low || value > high || !seen.insert(value) {
            continue;
        }
        if seen.len() > MAX_REACHABLE {
            return None;
        }
        frontier.extend(
            counter
                .amounts
                .iter()
                .filter_map(|by| value.checked_add(*by)),
        );
    }
    Some(seen)
}

/// How far `value` lies from `literal`, or `None` where the difference overflows.
fn distance(value: Number, literal: Number) -> Option<Number> {
    let apart = value.checked_add(negated(literal)?)?;
    Some(apart.max(negated(apart)?))
}

/// The side of a counter limit a row is pinned at: the value, how the comparison decides there,
/// and — where the value lies past [`COUNTER_REACH`] — why no row the search follows holds it.
type Edge = (Number, bool, Option<String>);

/// One side of a limit: the value pinned there and why it lies past the reach, or `None` where no
/// run holds a value on that side.
type Pinned = Option<(Number, Option<String>)>;

/// The counter values on either side of a limit (beyond10x/ess#226), with how the comparison
/// decides there: on each side the value nearest the limit that a run of the counter holds
/// ([`reachable`]). `retries >= 3` moved by one from 0: `2` false and `3` true; moved by two: `2`
/// false and `4` true; `retries == 3` moved by one: `2` and `4` false, `3` true. A side no run holds
/// a value on (`retries >= 0` from 0, below it) has no edge; a side whose nearest value lies past
/// [`COUNTER_REACH`] carries a cause naming the step and the limit. Where the starts are unknown the
/// edges are one smallest step either side of the literal, as any value may be held.
fn limit_edges(field: &str, op: CompareOp, literal: Number, counter: &Counter) -> Vec<Edge> {
    let Some(values) = reachable(counter, literal) else {
        let Some(step) = counter
            .amounts
            .iter()
            .filter_map(|by| Some((*by).max(negated(*by)?)))
            .min()
        else {
            return Vec::new();
        };
        return stepped_edges(op, literal, step)
            .into_iter()
            .map(|(value, decided)| (value, decided, None))
            .collect();
    };
    let reach = Number::from(COUNTER_REACH);
    let pin = |found: Option<&Number>, side: &str| -> Pinned {
        let value = *found?;
        if distance(value, literal).is_some_and(|apart| apart <= reach) {
            return Some((value, None));
        }
        Some((
            value,
            Some(format!(
                "`{field}` moves by {} from {}, so the nearest value it holds {side} the limit \
             {literal} is {value}; {}",
                list(&counter.amounts),
                list(counter.starts.as_deref().unwrap_or_default()),
                beyond_reach(&[field.to_owned()]),
            )),
        ))
    };
    let below = |strict: bool| {
        pin(
            values
                .iter()
                .rev()
                .find(|value| **value < literal || (!strict && **value == literal)),
            if strict { "below" } else { "at or below" },
        )
    };
    let above = |strict: bool| {
        pin(
            values
                .iter()
                .find(|value| **value > literal || (!strict && **value == literal)),
            if strict { "above" } else { "at or above" },
        )
    };
    let sides: Vec<(Pinned, bool)> = match op {
        CompareOp::Ge => vec![(below(true), false), (above(false), true)],
        CompareOp::Gt => vec![(below(false), false), (above(true), true)],
        CompareOp::Le => vec![(below(false), true), (above(true), false)],
        CompareOp::Lt => vec![(below(true), true), (above(false), false)],
        CompareOp::Eq | CompareOp::Ne if values.contains(&literal) => {
            let at = op == CompareOp::Eq;
            vec![
                (below(true), !at),
                (Some((literal, None)), at),
                (above(true), !at),
            ]
        }
        CompareOp::Eq | CompareOp::Ne => Vec::new(),
    };
    sides
        .into_iter()
        .filter_map(|(pinned, decided)| pinned.map(|(value, past)| (value, decided, past)))
        .collect()
}

/// Numbers as a list for a refusal.
fn list(values: &[Number]) -> String {
    values
        .iter()
        .map(|value| value.exact_text())
        .collect::<Vec<_>>()
        .join(" or ")
}

/// A comparison leaf between a stored counter and a number literal, as `field op literal`.
fn counter_leaf(
    leaf: &Predicate,
    counters: &BTreeMap<String, Counter>,
) -> Option<(String, CompareOp, Number)> {
    let Predicate::Compare {
        left, op, right, ..
    } = leaf
    else {
        return None;
    };
    let (path, op, value) = match (left, right) {
        (Operand::Fact(path), Operand::Literal(value)) => (path, *op, value),
        (Operand::Literal(value), Operand::Fact(path)) => (
            path,
            match op {
                CompareOp::Lt => CompareOp::Gt,
                CompareOp::Le => CompareOp::Ge,
                CompareOp::Gt => CompareOp::Lt,
                CompareOp::Ge => CompareOp::Le,
                other => *other,
            },
            value,
        ),
        _ => return None,
    };
    (path.segments().len() == 1 && counters.contains_key(path.namespace()))
        .then_some(())
        .and(value.as_number())
        .map(|number| (path.namespace().to_owned(), op, number))
}

/// `value` with its sign turned.
fn negated(value: Number) -> Option<Number> {
    let text = value.exact_text();
    Number::decimal_literal(
        text.strip_prefix('-')
            .map_or_else(|| format!("-{text}"), str::to_owned)
            .as_str(),
    )
}

/// Whether `value op literal` holds.
fn compares(value: Number, op: CompareOp, literal: Number) -> bool {
    match op {
        CompareOp::Eq => value == literal,
        CompareOp::Ne => value != literal,
        CompareOp::Lt => value < literal,
        CompareOp::Le => value <= literal,
        CompareOp::Gt => value > literal,
        CompareOp::Ge => value >= literal,
    }
}

/// [`limit_edges`] where any value may be held: of the literal and one step either side of it,
/// every value whose neighbour decides the comparison the other way, with how it decides there.
fn stepped_edges(op: CompareOp, literal: Number, step: Number) -> Vec<(Number, bool)> {
    let values: Vec<Number> = [
        negated(step).and_then(|down| literal.checked_add(down)),
        Some(literal),
        literal.checked_add(step),
    ]
    .into_iter()
    .flatten()
    .collect();
    let truths: Vec<bool> = values
        .iter()
        .map(|value| compares(*value, op, literal))
        .collect();
    (0..values.len())
        .filter(|at| {
            (*at > 0 && truths[at - 1] != truths[*at])
                || truths.get(at + 1).is_some_and(|next| *next != truths[*at])
        })
        .map(|at| (values[at], truths[at]))
        .collect()
}

/// The stored counters the hints compare with number literals, and the literals: the values the
/// search follows a counter at, where the rows every raise leaves would otherwise decide the guards
/// alike and be one node (beyond10x/ess#226). Each field carries its literals and the amounts it is
/// moved by.
#[derive(Debug, Default)]
struct Follow {
    fields: Vec<(String, Vec<Number>, Vec<Number>)>,
}

impl Follow {
    fn new(ir: &EssIr, entity: &EntityHandle, hints: &[Predicate]) -> Self {
        let counters = counters(ir, entity);
        if counters.is_empty() {
            return Self::default();
        }
        let mut literals: BTreeMap<String, Vec<Number>> = BTreeMap::new();
        for hint in hints {
            let mut all = Vec::new();
            leaves(hint, &mut all);
            for leaf in &all {
                if let Some((field, _, literal)) = counter_leaf(leaf, &counters) {
                    let held = literals.entry(field).or_default();
                    if !held.contains(&literal) {
                        held.push(literal);
                    }
                }
            }
        }
        Self {
            fields: literals
                .into_iter()
                .map(|(field, literals)| {
                    let amounts = counters
                        .get(&field)
                        .map(|counter| counter.amounts.clone())
                        .unwrap_or_default();
                    (field, literals, amounts)
                })
                .collect(),
        }
    }

    /// Whether no counter is followed.
    fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The followed counters, in name order.
    fn names(&self) -> Vec<String> {
        self.fields
            .iter()
            .map(|(field, ..)| field.clone())
            .collect()
    }

    /// Each followed counter's value on the row, where it lies within [`COUNTER_REACH`] of a
    /// literal — and whether some counter did not while a raise could still move it toward one.
    ///
    /// Only such a row stands for values the search needed and did not follow: a counter past every
    /// literal in the direction every amount moves it only moves farther off, so the rows the
    /// search collapses there hold no value any limit is decided at (beyond10x/ess#226).
    fn key(&self, settled: &BTreeMap<String, super::Determined>) -> (Vec<Option<String>>, bool) {
        let reach = Number::from(COUNTER_REACH);
        let zero = Number::from(0_i64);
        let mut beyond = false;
        let key = self
            .fields
            .iter()
            .map(|(field, literals, amounts)| {
                let ScenarioValue::Literal {
                    value: Node::Number(value),
                } = &settled.get(field)?.value
                else {
                    return None;
                };
                let near = literals
                    .iter()
                    .any(|literal| distance(*value, *literal).is_some_and(|apart| apart <= reach));
                let toward = literals.iter().any(|literal| {
                    amounts.iter().any(|by| {
                        (*value < *literal && *by > zero) || (*value > *literal && *by < zero)
                    })
                });
                beyond |= !near && toward;
                near.then(|| value.exact_text())
            })
            .collect();
        (key, beyond)
    }

    /// Carries the value every `{increment: n}` of `driver` leaves in a followed counter, read
    /// against the row before the act: an arranging act otherwise determines nothing there.
    fn raise(
        &self,
        ir: &EssIr,
        driver: &Driver<'_>,
        before: &BTreeMap<String, super::Determined>,
        after: &mut BTreeMap<String, super::Determined>,
    ) {
        if self.fields.is_empty() {
            return;
        }
        let raised = super::settled(ir, driver.outcome, &BTreeMap::new(), before);
        for set in &driver.outcome.sets {
            if matches!(set.value, ResolvedPayloadValue::Increment { .. })
                && self.fields.iter().any(|(field, ..)| field == &set.target)
            {
                if let Some(value) = raised.get(&set.target) {
                    after.insert(set.target.clone(), value.clone());
                }
            }
        }
    }
}

/// How the row decides every hint and every leaf: the search node, and the ranking of goals.
///
/// `counters` is each followed counter's value ([`Follow`]), so the rows a repeated raise leaves on
/// the way to a limit are nodes of their own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Profile {
    state: String,
    hints: Vec<Decided>,
    leaves: Vec<Decided>,
    on_literal: Vec<bool>,
    counters: Vec<Option<String>>,
    /// For each [`elementwise`] quantifier, which of the collection's values repeat an earlier one:
    /// rows [`spread`] writes decide every hint alike and differ only here (beyond10x/ess#240).
    shapes: Vec<Vec<usize>>,
    /// For each `distinct` over a stored list ([`stored_distincts`]), whether the row holds two or
    /// more elements there: a decisive row and a vacuous one decide every hint alike and differ
    /// only here (`docs/design/expression-family-source22.md`, `distinct`).
    decisive: Vec<bool>,
    /// How the row decides each stored-field guard of a move it can take from its own state
    /// ([`guarded_moves`]): rows the creating branch leaves toward those guards decide every hint
    /// alike and differ only here, and one of them may be the only row the next move is taken on
    /// (story seeded-state-reaches-related-rows). Only the next moves: keyed on every move's
    /// guard, rows the search merged before count apart and a chain of guarded moves exhausts
    /// the budget.
    moves: Vec<Decided>,
    /// The identity the row was created under, where a hint reads the entity's identity
    /// ([`identity_read`]): rows created under different identities decide every stored-field hint
    /// alike and differ only here, and a guard on the input naming the row is decided on it
    /// (beyond10x/ess#693). `None` wherever no hint reads the identity, as before.
    identity: Option<String>,
}

/// Whether one of `hints` reads the identity of `entity`, which no stored field of it is named
/// after: only a related guard's hint carried onto the row's identity does (beyond10x/ess#693).
fn identity_read(ir: &EssIr, entity: &EntityHandle, hints: &[Predicate]) -> bool {
    let declared = ir.entity(entity);
    let name = declared.identity.name.as_str();
    !declared.fields.iter().any(|field| field.name == name)
        && hints.iter().any(|hint| {
            hint.fact_paths()
                .iter()
                .any(|path| path.namespace() == name)
        })
}

/// One three-valued answer, ordered so a search node can be keyed on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Decided {
    Unknown,
    False,
    True,
}

fn code(truth: Truth) -> Decided {
    match truth {
        Truth::True => Decided::True,
        Truth::False => Decided::False,
        Truth::Unknown => Decided::Unknown,
    }
}

fn profile(
    ir: &EssIr,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    hints: &[Predicate],
    (follow, moves): (&Follow, &[(Predicate, BTreeSet<super::StateName>)]),
) -> Profile {
    let mut all = Vec::new();
    for hint in hints {
        leaves(hint, &mut all);
    }
    let truth = |predicate: &Predicate| {
        row_truth(
            ir,
            entity,
            &arrangement.settled,
            &arrangement.unwritten,
            Some(&arrangement.state),
            predicate,
        )
    };
    Profile {
        state: arrangement.state.to_string(),
        hints: hints.iter().map(|hint| code(truth(hint))).collect(),
        leaves: all.iter().map(|leaf| code(truth(leaf))).collect(),
        on_literal: all
            .iter()
            .map(|leaf| on_literal(leaf).is_some_and(|eq| truth(&eq) == Truth::True))
            .collect(),
        counters: follow.key(&arrangement.settled).0,
        shapes: elementwise(ir, entity, hints)
            .iter()
            .filter_map(|leaf| match leaf {
                Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                    held_node(&arrangement.settled, &[], quantified.over.fact()?)
                }
                _ => None,
            })
            .map(|collection| {
                let values: Vec<Node> = match collection {
                    Node::Map(entries) => entries.into_values().collect(),
                    Node::Seq(items) => items,
                    _ => Vec::new(),
                };
                values
                    .iter()
                    .map(|value| values.iter().position(|other| other == value).unwrap_or(0))
                    .collect()
            })
            .collect(),
        decisive: stored_distincts(ir, entity, hints)
            .iter()
            .map(|over| {
                matches!(
                    held_node(&arrangement.settled, &[], over),
                    Some(Node::Seq(items)) if items.len() >= 2
                )
            })
            .collect(),
        moves: moves
            .iter()
            .filter(|(_, from)| from.contains(&arrangement.state))
            .map(|(guard, _)| code(truth(guard)))
            .collect(),
        identity: if identity_read(ir, entity, hints) {
            super::related_guard::created_identity(ir, &arrangement.steps, &arrangement.instance)
                .map(|identity| format!("{identity:?}"))
        } else {
            None
        },
    }
}

/// The stored lists a `distinct` among `hints` reads outside any quantifier, in leaf order.
fn stored_distincts(ir: &EssIr, entity: &EntityHandle, hints: &[Predicate]) -> Vec<FactPath> {
    let declared = ir.entity(entity);
    let mut found = Vec::new();
    for hint in hints {
        for (distinct, scope) in hint.distincts() {
            if scope.is_empty()
                && input_path(&distinct.over).is_none()
                && declared
                    .fields
                    .iter()
                    .any(|field| field.name == distinct.over.namespace())
            {
                found.push(distinct.over.clone());
            }
        }
    }
    found
}

/// Refuses a row that reaches its branch with a stored list a `distinct` among `hints` reads
/// holding fewer than two elements, where no row of the same depth held more: a `distinct` over
/// none or one element holds vacuously, and a target that compares nothing passes it
/// (`docs/design/expression-family-source22.md`, `distinct`). The named no-witness refusal, so the
/// branch is reported rather than witnessed by a list that decides nothing.
fn vacuous(
    ir: &EssIr,
    entity: &EntityHandle,
    row: &Arrangement,
    hints: &[Predicate],
) -> Result<(), RefusalCause> {
    for over in stored_distincts(ir, entity, hints) {
        if !matches!(
            held_node(&row.settled, &[], &over),
            Some(Node::Seq(items)) if items.len() >= 2
        ) {
            return Err(RefusalCause::NoWitness(WitnessGap {
                path: over.to_string(),
                type_ref: entity.to_string(),
                reason: "holds fewer than two elements in every row the arrangement leaves for \
                         this branch, so a `distinct` over it would be decided only vacuously",
            }));
        }
    }
    Ok(())
}

/// How close a row sits to the guards: satisfied leaves first, then leaves on their own literal,
/// then stored lists a `distinct` reads that hold two or more elements, so the branch a `distinct`
/// lets through is arranged decisively rather than over a list of none or one.
fn score(profile: &Profile) -> (usize, usize, usize) {
    (
        profile
            .leaves
            .iter()
            .filter(|truth| **truth == Decided::True)
            .count(),
        profile.on_literal.iter().filter(|on| **on).count(),
        profile.decisive.iter().filter(|held| **held).count(),
    )
}

/// The rows the creating branch can leave ([`make_creations`]), made once per model and context
/// ([`super::made`]) where the branch is one the model declares. Of the rows held for the runs
/// advancing them, the context holds only those of an entity the creating command can reach
/// (`created_memo::reach`), as the key of a created row does.
fn creations(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    distinction: Distinction,
    (arranging, under): (&[&EntityHandle], Under<'_>),
) -> Result<Vec<Arrangement>, RefusalCause> {
    let make = || {
        make_creations(
            ir,
            entity,
            creator,
            actors,
            hints,
            distinction,
            (arranging, under),
        )
    };
    // A branch of a command the model does not declare as such (one projected for a related guard)
    // has no stable name to be remembered by.
    let declared = ir
        .commands()
        .get(&creator.command.name)
        .is_some_and(|command| std::ptr::eq(command, creator.command));
    let Some(outcome) = creator
        .command
        .outcomes
        .iter()
        .position(|outcome| std::ptr::eq(outcome, creator.outcome))
        .filter(|_| declared)
    else {
        return make();
    };
    let key = || {
        let within = super::created_memo::reach(ir, creator.command);
        super::memo_key::of(format_args!(
            "{entity:?}|{}|{outcome}|{:?}|{actors}|{hints:?}|{distinction:?}|{}|{under:?}|{}|{:?}|{}|{}|{}",
            creator.command.name,
            creator.effect,
            super::created_memo::Arranging(arranging, &within),
            held_key_within(ir, &within),
            super::earlier_runs::captured(),
            crate::witness::under_test_read_key_within(&super::created_memo::senders(ir, creator.command)),
            super::related_guard::open_key_within(&super::created_memo::senders(ir, creator.command)),
            super::dropped_key(),
            actors = super::memo_key::Actors(actors),
        ))
    };
    super::made::made(ir, key, make)
}

/// The inputs [`make_creations`] tries beside the plain witness, in order.
fn creation_inputs(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    hints: &[Predicate],
    distinction: Distinction,
) -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
    // The rows whose stored collections hold several entries, where a quantifier over one
    // compares its elements with the input (beyond10x/ess#240).
    let mut inputs = hinted(ir, entity, creator, hints, distinction)?.unwrap_or_default();
    inputs.extend(spread(ir, entity, creator, hints, distinction));
    // And the rows taken toward the stored-field guards of the moves on the way, so a route
    // through a move its own guards would refuse on the plain row finds a row to take it on.
    let moves = move_guards(ir, entity);
    let toward = if moves.is_empty() {
        Vec::new()
    } else {
        hinted(ir, entity, creator, &moves, distinction)
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    for input in toward {
        if !inputs.contains(&input) {
            inputs.push(input);
        }
    }
    // A stored collection a quantifier compares with the input, written from the branch's input,
    // which no candidate above writes: the branch's own first witness holding entries there,
    // grounded against its guards by the caller (beyond10x/ess#734).
    if inputs.is_empty() {
        inputs.extend(writing_collection(ir, creator, hints, distinction));
    }
    Ok(inputs)
}

/// The rows the creating branch can leave: its plain witness first, then one per input chosen
/// toward the hints, then one per input chosen toward the stored-field guards of the moves. Where
/// none of those writes a stored collection a quantifier of the hints ranges over, the branch's
/// first witness writing entries there is offered ([`writing_collection`]), and a candidate the
/// branch's own input guards refuse is grounded against them before it is dropped
/// ([`grounded_creation`], beyond10x/ess#734).
#[allow(clippy::too_many_lines)] // Each candidate: the owner-aware `created`, then steered.
fn make_creations(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    distinction: Distinction,
    (arranging, under): (&[&EntityHandle], Under<'_>),
) -> Result<Vec<Arrangement>, RefusalCause> {
    let required = |reason| RefusalCause::InstanceRequired {
        entity: EntityRef::from(entity),
        need: InstanceNeed::Updates,
        reason,
    };
    // Under an owner the scenario already holds ([`search_under`]); a creator that cannot file the
    // row there leaves none. An owner known to hold no row yet takes one whatever the relation's
    // cardinality; any other only under `cardinality: many`.
    let owner = match under {
        Some((owner, empty)) => {
            let filed = if empty {
                super::filed_under(ir, entity, creator, owner)
            } else {
                super::under_owner(ir, entity, creator, owner)
            };
            match filed {
                Some(owner) => Some(owner),
                None => return Ok(Vec::new()),
            }
        }
        None => None,
    };
    let created = |ir: &EssIr,
                   entity: &EntityHandle,
                   creator: &Driver<'_>,
                   actors: &BTreeMap<QualifiedName, ActorRef>,
                   distinction: Distinction,
                   arranging: &[&EntityHandle],
                   input: Option<&BTreeMap<String, Node>>| match &owner {
        Some(owner) => super::created_owned(
            ir,
            entity,
            creator,
            actors,
            distinction,
            arranging,
            Some(owner),
            input,
        ),
        None => created(ir, entity, creator, actors, distinction, arranging, input),
    };
    let mut out =
        vec![created(ir, entity, creator, actors, distinction, arranging, None).map_err(required)?];
    if has_subject_guards(creator.command)
        || creator.outcome.test_strategy == ess_domain::command::TestStrategy::InjectFault
    {
        return Ok(out);
    }
    let inputs = creation_inputs(ir, entity, creator, hints, distinction)?;
    // A candidate a guard is `Unknown` on only for an `Optional` input it left out is passed over
    // like a refuted one (beyond10x/ess#728): another candidate, one that supplies the input or
    // decides the guard `false`, may create the row. The first such cause is the refusal where no
    // candidate serves; every other `Unknown` still ends the search.
    let mut left_out: Option<RefusalCause> = None;
    for input in inputs {
        let selected = match input_selects(ir, creator.command, creator.outcome, &input) {
            Ok(selected) => selected,
            Err(RefusalCause::GuardUnevaluable(cause)) if cause.fixable_by_another_candidate() => {
                left_out.get_or_insert(RefusalCause::GuardUnevaluable(cause));
                continue;
            }
            Err(cause) => return Err(cause),
        };
        // A candidate the branch's own input guards refuse is grounded against them before it is
        // dropped (beyond10x/ess#734).
        let input = if selected {
            Some(input)
        } else {
            grounded_creation(ir, creator, &input, distinction)
        };
        if let Some(input) = input {
            let made = created(
                ir,
                entity,
                creator,
                actors,
                distinction,
                arranging,
                Some(&input),
            );
            let made = made.ok().or_else(|| {
                under
                    .is_none()
                    .then(|| {
                        steered_creation(
                            ir,
                            entity,
                            creator,
                            actors,
                            distinction,
                            arranging,
                            &input,
                        )
                    })
                    .flatten()
            });
            if let Some(arrangement) = made {
                out.push(arrangement);
            }
        }
    }
    if let (1, Some(cause)) = (out.len(), left_out) {
        return Err(cause);
    }
    // A creator guarded by a related row copies from it too: the row is arranged first and the
    // related-row search decides the guards on it ([`copied_creations`]).
    if under.is_none() {
        out.extend(copied_creations(
            ir,
            entity,
            creator,
            actors,
            hints,
            distinction,
            arranging,
        ));
    }
    Ok(out)
}

/// The row a creating branch guarded by a related row leaves for `input`, chosen toward the hints,
/// where [`created`] could not send it: the related row searched toward the values `input` holds
/// ([`super::related_guard::drive_toward`]), as the existence family's creation is steered.
///
/// [`created`] arranges a related row of its own and sends `input` against it, so a guard comparing
/// that row with two or more input fields (`any: [kind != input.kind, scope != input.scope]`) takes
/// the send wherever the row's creator cannot be steered to every compared value at once, and every
/// row chosen toward the hints was dropped: only the plain row stayed, and a stored-field branch it
/// does not select was refused (ESS-SYNTH-003). `None` where the entity has an owner, the branch
/// reads no related row through its input, or the steered search fails too.
fn steered_creation(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    arranging: &[&EntityHandle],
    input: &BTreeMap<String, Node>,
) -> Option<Arrangement> {
    if ir.owner_of(entity).is_some()
        || !super::related_guard::routes(creator.command, creator.outcome)
    {
        return None;
    }
    let chain: Vec<&EntityHandle> = arranging.iter().copied().chain([entity]).collect();
    super::created_by(ir, entity, creator, distinction, None, |bound, steps| {
        super::related_guard::drive_toward(
            ir,
            creator,
            actors,
            distinction,
            (bound, steps),
            input,
            &chain,
        )
    })
    .ok()
}

/// The first witness of `creator`'s own input guards that writes entries into a stored collection
/// a quantifier of `hints` ranges over, where the branch's `sets:` fills that collection from an
/// input field (beyond10x/ess#734). A guard comparing the collection's elements with the input
/// steers nothing through [`hinted`], since its input side is the later command's; this is the
/// row it needs entries on. `None` where no quantifier ranges over such a collection.
fn writing_collection(
    ir: &EssIr,
    creator: &Driver<'_>,
    hints: &[Predicate],
    distinction: Distinction,
) -> Option<BTreeMap<String, Node>> {
    let mapping = mapped(creator.outcome);
    let mut found = Vec::new();
    for hint in hints {
        leaves(hint, &mut found);
    }
    let written: BTreeSet<&str> = found
        .iter()
        .filter_map(|leaf| match leaf {
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                let over = quantified.over.fact()?;
                mapping.get(over.namespace()).copied()
            }
            _ => None,
        })
        .collect();
    if written.is_empty() {
        return None;
    }
    let guards: Vec<&Predicate> = creator
        .command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    candidates(ir, creator.command, &guards, distinction)
        .ok()?
        .into_iter()
        .find(|input| {
            written.iter().any(|field| match input.get(*field) {
                Some(Node::Seq(items)) => !items.is_empty(),
                Some(Node::Map(entries)) => !entries.is_empty(),
                _ => false,
            })
        })
}

/// A candidate `input` of the creating branch that its own input guards refuse, grounded against
/// those guards (beyond10x/ess#734): the inputs the branch's `sets:` writes into the row keep the
/// values the candidate holds, and the others are searched for with every comparison those guards
/// make with a kept value grounded on it, as a stored-field guard is grounded on the row
/// ([`ground_leaf`]). A creation checking a stored `parties` against the roles of its `semantics`
/// input keeps `parties: [x]` and is sent a `semantics` whose roles hold `x`. The first such input
/// the branch selects, or `None`.
fn grounded_creation(
    ir: &EssIr,
    creator: &Driver<'_>,
    input: &BTreeMap<String, Node>,
    distinction: Distinction,
) -> Option<BTreeMap<String, Node>> {
    let written: BTreeSet<&str> = mapped(creator.outcome)
        .into_values()
        .map(|field| field.split('.').next().unwrap_or(field))
        .collect();
    let settled: BTreeMap<String, super::Determined> = creator
        .command
        .input
        .iter()
        .filter(|field| written.contains(field.name.as_str()))
        .filter_map(|field| {
            let value = input.get(&field.name)?.clone();
            Some((
                field.name.clone(),
                super::Determined {
                    value: ScenarioValue::literal(value),
                    type_ref: field.type_ref.clone(),
                },
            ))
        })
        .collect();
    if settled.is_empty() {
        return None;
    }
    // Every input the candidate does not keep is read as `input.<path>`, as a stored-field guard
    // reads it, and every kept one as the value held.
    let free = |path: &FactPath| {
        let root = path.namespace();
        if settled.contains_key(root)
            || !creator.command.input.iter().any(|field| field.name == root)
        {
            return path.clone();
        }
        let mut segments = vec![ess_domain::command::subject_fact::INPUT_NAMESPACE.to_owned()];
        segments.extend(path.segments().iter().cloned());
        FactPath::from_segments(segments)
    };
    let guards: Vec<&Predicate> = creator
        .command
        .outcomes
        .iter()
        .filter_map(|branch| input_guard(&branch.condition))
        .collect();
    let mut grounded = Vec::new();
    for guard in &guards {
        let mut found = Vec::new();
        leaves(&map_paths(guard, &free), &mut found);
        for leaf in &found {
            ground_leaf(&settled, &[], Some(&[]), leaf, &mut grounded);
        }
    }
    if grounded.is_empty() {
        return None;
    }
    let mut all = guards.clone();
    all.extend(grounded.iter());
    candidates(ir, creator.command, &all, distinction)
        .ok()?
        .into_iter()
        .map(|mut candidate| {
            for name in settled.keys() {
                if let Some(value) = input.get(name) {
                    candidate.insert(name.clone(), value.clone());
                }
            }
            candidate
        })
        .find(|candidate| {
            input_selects(ir, creator.command, creator.outcome, candidate).unwrap_or(false)
        })
}

/// The copies one creating branch's `sets:` makes through one input naming a related row: the
/// entity that row is of, and each target field with the related field it copies.
type Copies<'a> = (&'a EntityHandle, Vec<(&'a str, &'a str)>);

/// Every `{related: {via: input.f, field: g}}` of `outcome`'s `sets:`, by the input `f`. A chained
/// read (ess/22, beyond10x/ess#285) names a row of another entity than the one it copies from, and
/// is not one of them.
fn copies_by_input(outcome: &ResolvedOutcome) -> BTreeMap<&str, Copies<'_>> {
    let mut out: BTreeMap<&str, Copies<'_>> = BTreeMap::new();
    for set in outcome.sets.iter().filter(|set| set.conversion.is_none()) {
        if let ResolvedPayloadValue::RelatedField {
            via: ess_compiler::ir::ResolvedRelatedVia::Input { field: via, .. },
            through,
            entity: related,
            field,
            ..
        } = &set.value
        {
            if !through.is_empty() {
                continue;
            }
            out.entry(via.as_str())
                .or_insert_with(|| (related, Vec::new()))
                .1
                .push((set.target.as_str(), field.as_str()));
        }
    }
    out
}

/// The hints that read a copied field, rewritten over the related row's field the copy reads, with
/// every comparison with the command's input dropped ([`without_input`]).
fn through_copies(
    ir: &EssIr,
    entity: &EntityHandle,
    hints: &[Predicate],
    copies: &[(&str, &str)],
) -> Vec<Predicate> {
    let onto: BTreeMap<&str, &str> = copies.iter().copied().collect();
    hints
        .iter()
        .map(|hint| without_input(ir, entity, hint))
        .filter(|hint| {
            hint.fact_paths()
                .iter()
                .any(|path| onto.contains_key(path.namespace()))
        })
        .map(|hint| {
            map_paths(&hint, &|path: &FactPath| match onto.get(path.namespace()) {
                Some(field) => {
                    let mut segments: Vec<String> = field.split('.').map(str::to_owned).collect();
                    segments.extend(path.segments()[1..].iter().cloned());
                    FactPath::from_segments(segments)
                }
                None => path.clone(),
            })
        })
        .collect()
}

/// The block the related rows a creation copies a field from are arranged at ([`copied_creations`]):
/// past every block [`super::related_guard`] and [`super::related`] number, so its rows name no row
/// either arranges.
pub(super) const COPIED: usize = 27_720 * 13;

/// The rows a creating branch leaves where its `sets:` copies a field the hints read from a related
/// row its input names (`{related: {via: input.f, field: g}}`, beyond10x/ess#307): that row is
/// arranged first, at each value the related entity's own creation can be steered to toward the
/// hints read through the copy, and the creation is sent naming it, so the copied field holds the
/// value the row was given. Empty where the branch copies no field the hints read, where the
/// related entity is already being arranged, or where the related row is the creation's owner.
fn copied_creations(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    distinction: Distinction,
    arranging: &[&EntityHandle],
) -> Vec<Arrangement> {
    let read: BTreeSet<String> = hints
        .iter()
        .flat_map(Predicate::fact_paths)
        .map(|path| path.namespace().to_owned())
        .collect();
    let guarded = super::related_guard::routes(creator.command, creator.outcome);
    let mut out = Vec::new();
    for (via, (related, copies)) in copies_by_input(creator.outcome) {
        if !copies.iter().any(|(target, _)| read.contains(*target))
            || related == entity
            || arranging.contains(&related)
            || ir
                .owner_of(entity)
                .is_some_and(|owned| owned.owner == *related)
        {
            continue;
        }
        let translated = through_copies(ir, entity, hints, &copies);
        let chain: Vec<&EntityHandle> = arranging.iter().copied().chain([entity]).collect();
        let at = Distinction::further(COPIED + distinction.get());
        let all = ir.drivers();
        let rows: Vec<Arrangement> = all
            .get(related)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter(|driver| matches!(driver.effect, ResolvedEffect::Creates))
            .filter_map(|row_creator| {
                creations(
                    ir,
                    related,
                    row_creator,
                    actors,
                    &translated,
                    at,
                    (&chain, None),
                )
                .ok()
            })
            .flatten()
            .collect();
        let owner =
            super::arrange_owner(ir, creator.outcome, entity, actors, distinction, arranging);
        for row in rows {
            let Ok(mut arrangement) = super::created_by(
                ir,
                entity,
                creator,
                distinction,
                owner.as_ref(),
                |bound, _| {
                    let mut bound = bound.clone();
                    bound.insert(via.to_owned(), row.instance.clone());
                    // A creator guarded by the row it copies from is sent only with an input on
                    // which that row, as arranged, selects the creating branch.
                    let mut invocation = if guarded {
                        let _held = holding(ir, related, &row);
                        super::related_guard::drive(
                            ir,
                            creator,
                            None,
                            actors,
                            distinction,
                            (&bound, &[]),
                            None,
                            &chain,
                        )?
                    } else {
                        let input =
                            super::reach(ir, creator.command, creator.outcome, distinction)?;
                        invoke_with(ir, creator, None, actors, &bound, &input)
                    };
                    let mut steps = row.steps.clone();
                    steps.append(&mut invocation.steps);
                    invocation.steps = steps.into();
                    invocation.source.extend(row.source.iter().cloned());
                    Ok::<_, RefusalCause>(invocation)
                },
            ) else {
                continue;
            };
            settle_copies(
                ir,
                creator.outcome,
                (related, &copies),
                &row,
                &mut arrangement,
            );
            out.push(arrangement);
        }
    }
    out
}

/// Settles on `arrangement` each field the creation copied from `row`: the row's identity as its
/// instance, an `Optional` field no step of the row wrote as `null`, and any other as the row
/// settled it. A field the row did not determine stays undetermined.
fn settle_copies(
    ir: &EssIr,
    outcome: &ResolvedOutcome,
    (related, copies): (&EntityHandle, &[(&str, &str)]),
    row: &Arrangement,
    arrangement: &mut Arrangement,
) {
    let identity = &ir.entity(related).identity;
    for (target, field) in copies {
        let held = if identity.name == *field {
            Some(ScenarioValue::instance(row.instance.clone()))
        } else if row.unwritten.contains(*field) && !row.settled.contains_key(*field) {
            Some(ScenarioValue::Literal { value: Node::Null })
        } else {
            row.settled.get(*field).map(|held| held.value.clone())
        };
        let (Some(value), Some(set)) =
            (held, outcome.sets.iter().find(|set| set.target == *target))
        else {
            continue;
        };
        arrangement.settled.insert(
            (*target).to_owned(),
            super::Determined {
                value,
                type_ref: set.target_type.clone(),
            },
        );
    }
}

/// The row after `driver` runs on `arrangement` with this input, carrying the counters `follow`
/// names past the raise.
#[allow(clippy::too_many_arguments)]
fn advanced(
    ir: &EssIr,
    driver: &Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    input: &BTreeMap<String, Node>,
    before: Vec<ScenarioStep>,
    no_error: bool,
    follow: &Follow,
) -> Arrangement {
    let mut next = arrangement.clone();
    next.steps.extend(before);
    let invoked = invoke_with(
        ir,
        driver,
        Some(&arrangement.instance),
        actors,
        &BTreeMap::new(),
        input,
    );
    next.steps.extend(invoked.steps);
    if no_error {
        next.steps.push(ScenarioStep::ExpectNoError);
    }
    next.source.extend(invoked.source);
    next.absorb(driver.outcome, invoked.settled);
    follow.raise(ir, driver, &arrangement.settled, &mut next.settled);
    if let Some(transition) = driver.effect.transition() {
        next.state = transition.to.clone();
    }
    next
}

/// [`advanced`] for a branch that also reads a related row: the row is arranged and the input
/// pointed at it by [`super::related_guard::drive`]; `None` where no related row serves.
fn related_advanced(
    ir: &EssIr,
    (entity, driver): (&EntityHandle, &Driver<'_>),
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    input: &BTreeMap<String, Node>,
    before: Vec<ScenarioStep>,
    follow: &Follow,
) -> Option<Arrangement> {
    let invoked = super::related_guard::drive(
        ir,
        driver,
        Some(&arrangement.instance),
        actors,
        Distinction::PLAIN,
        (&BTreeMap::new(), &[]),
        Some(input),
        &[entity],
    )
    .ok()?;
    let mut next = arrangement.clone();
    next.steps.extend(before);
    next.steps.extend(invoked.steps);
    next.steps.push(ScenarioStep::ExpectNoError);
    next.source.extend(invoked.source);
    next.absorb(driver.outcome, invoked.settled);
    follow.raise(ir, driver, &arrangement.settled, &mut next.settled);
    if let Some(transition) = driver.effect.transition() {
        next.state = transition.to.clone();
    }
    Some(next)
}

/// The rows a branch of a command that itself reads stored fields can leave from `arrangement`:
/// one per input the row selects it for, the facts it reads observed first as far as a view
/// publishes them, and the rest carried on the row as unobserved, for the scenario's note to name
/// (beyond10x/ess#496).
fn selected_successors(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    follow: &Follow,
) -> Vec<Arrangement> {
    let mut out = Vec::new();
    let fields = read_fields(ir, entity, &self::hints(driver.command));
    let Ok(observation) = observe_published(ir, entity, &fields, arrangement) else {
        return out;
    };
    let mut inputs = inputs_for(ir, driver.command, entity, arrangement).unwrap_or_default();
    if let Ok(Some(more)) = hinted(ir, entity, driver, hints, Distinction::PLAIN) {
        inputs.extend(more);
    }
    let picks = row_picks(ir, driver.command, entity, arrangement);
    for input in inputs {
        if picked(
            ir,
            driver.command,
            entity,
            arrangement,
            &input,
            picks.as_deref(),
        )
        .ok()
        .flatten()
        .is_some_and(|name| name == driver.outcome.name)
        {
            // A branch that also reads a related row is sent with that row arranged first and the
            // input pointed at it (beyond10x/ess#554): `sealed` beside `not-approved: when_related:
            // approved == false` needs an approved review, which a bare send names none of.
            let next = if super::related_guard::uses(driver.command) {
                related_advanced(
                    ir,
                    (entity, driver),
                    arrangement,
                    actors,
                    &input,
                    observation.steps.clone(),
                    follow,
                )
            } else {
                Some(advanced(
                    ir,
                    driver,
                    arrangement,
                    actors,
                    &input,
                    observation.steps.clone(),
                    true,
                    follow,
                ))
            };
            let Some(mut next) = next else {
                continue;
            };
            next.unobserved
                .extend(observation.unobserved.iter().cloned());
            out.push(next);
        }
    }
    out
}

/// The branch [`selects`] picks under [`Order::Unique`] for each input of one command on one row,
/// as far as a search asked ([`super::made::row_picks`]).
///
/// [`selects`] reads only the model, the command, the row's state, stored fields and unwritten
/// fields, and the input: never the steps that led to the row nor a thread's arrangement context.
/// Every search that advances a row by a move of a command reading stored fields asks it for
/// every input it offers — once for each of the command's moving branches, and again in each
/// search whose goal differs — so it is kept for the length of a synthesis, by command and row.
#[derive(Default)]
pub(super) struct RowPicks {
    /// The branch picked for each input asked so far, by name, under a hash of the input
    /// ([`input_key`]): an input is compared whole only with the inputs of its hash, where ordering
    /// whole inputs compared each with several.
    picked: std::cell::RefCell<std::collections::HashMap<u64, Picks>>,
}

/// The inputs of one hash a [`RowPicks`] keeps, each with the branch picked for it.
type Picks = Vec<(BTreeMap<String, Node>, Pick)>;

/// A hash of an input a command is sent. Inputs of one hash are told apart by comparing them, so
/// two equal inputs hashing apart cost a second decision, never a wrong one.
pub(super) fn input_key(input: &BTreeMap<String, Node>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    for (name, value) in input {
        name.hash(&mut hasher);
        hash_node(value, &mut hasher);
    }
    hasher.finish()
}

/// The name of the branch [`selects`] picked for one input ([`RowPicks`]).
pub(super) type Pick = Result<Option<OutcomeName>, RefusalCause>;

impl RowPicks {
    /// The pick kept for `input`, else `decide`'s, kept for the next ask.
    pub(super) fn answer(
        &self,
        input: &BTreeMap<String, Node>,
        decide: impl FnOnce() -> Pick,
    ) -> Pick {
        let key = input_key(input);
        let known = self.picked.borrow().get(&key).and_then(|kept| {
            kept.iter()
                .find(|(asked, _)| asked == input)
                .map(|(_, pick)| pick.clone())
        });
        if let Some(known) = known {
            return known;
        }
        let fresh = decide();
        self.picked
            .borrow_mut()
            .entry(key)
            .or_default()
            .push((input.clone(), fresh.clone()));
        fresh
    }
}

/// The [`RowPicks`] of `command` on `arrangement`'s row, kept for the model remembered innermost;
/// `None` for a command the model does not declare as such (one projected for a related guard),
/// or a model not remembered.
fn row_picks(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Option<std::rc::Rc<RowPicks>> {
    let declared = ir
        .commands()
        .get(&command.name)
        .is_some_and(|declared| std::ptr::eq(declared, command));
    if !declared || !super::made::remembers(ir) {
        return None;
    }
    let key = super::memo_key::of(format_args!(
        "{}|{entity:?}|{:?}|{:?}|{:?}",
        command.name, arrangement.state, arrangement.settled, arrangement.unwritten
    ));
    super::made::row_picks(ir, key)
}

/// The name of the branch [`selects`] picks under [`Order::Unique`] for `input` on `arrangement`'s
/// row: from `picks` where that input was asked before, else decided and kept there.
fn picked(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    input: &BTreeMap<String, Node>,
    picks: Option<&RowPicks>,
) -> Pick {
    let decide = || {
        selects(ir, command, entity, arrangement, input, Order::Unique)
            .map(|branch| branch.map(|branch| branch.name.clone()))
    };
    match picks {
        Some(picks) => picks.answer(input, decide),
        None => decide(),
    }
}

/// Every row one arranging branch can leave from `arrangement`, toward the hints.
///
/// A branch of a command that itself reads stored fields is taken only with an input the row
/// selects it for, and the facts it reads are observed first, as far as a view publishes them: the
/// rest the row carries as unobserved, for the scenario's note to name (beyond10x/ess#496). Any
/// other branch is run with its plain witness, and — where its `sets:` maps a field the hints
/// read — with each input chosen toward them that its own guards still select it for.
#[allow(clippy::too_many_arguments)]
fn successors(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    arranging: &[&EntityHandle],
    follow: &Follow,
) -> Vec<Arrangement> {
    let mut out = Vec::new();
    // A move reading a related row through a stored field of this row (ess/22,
    // beyond10x/ess#304) is sent with that reference left out, or naming a row arranged for it.
    if super::related_guard::stored::field(driver.command).is_some() {
        if let Ok(mut next) = super::related_guard::stored::step(
            ir,
            driver,
            arrangement,
            actors,
            Distinction::PLAIN,
            arranging,
        ) {
            follow.raise(ir, driver, &arrangement.settled, &mut next.settled);
            out.push(next);
        }
        return out;
    }
    if uses(driver.command) {
        return selected_successors(ir, entity, driver, arrangement, actors, hints, follow);
    }
    // A narrowed external branch (ess/29) is sent with an input its subject guard holds for on this
    // row, which a plain witness is not: it is run by `external_step`, where nothing else reaches.
    if narrowing(&driver.outcome.condition).is_some() {
        return out;
    }
    let chain: Vec<&EntityHandle> = arranging.iter().copied().chain([entity]).collect();
    if let Ok(invoked) = invoke(
        ir,
        driver,
        Some(&arrangement.instance),
        Some(&arrangement.state),
        actors,
        Distinction::PLAIN,
        &BTreeMap::new(),
        &chain,
    ) {
        let mut next = arrangement.clone();
        next.steps.extend(invoked.steps);
        next.source.extend(invoked.source);
        next.absorb(driver.outcome, invoked.settled);
        follow.raise(ir, driver, &arrangement.settled, &mut next.settled);
        if let Some(transition) = driver.effect.transition() {
            next.state = transition.to.clone();
        }
        out.push(next);
    }
    if has_subject_guards(driver.command)
        || driver.outcome.test_strategy == ess_domain::command::TestStrategy::InjectFault
        // A related-row command (ess/18) is run only with the row it reads arranged, above.
        || super::related_guard::uses(driver.command)
    {
        return out;
    }
    // A move writing a stored collection a quantifier compares with the input is also offered
    // with several entries (beyond10x/ess#240), as a creation is.
    let mut inputs = hinted(ir, entity, driver, hints, Distinction::PLAIN)
        .ok()
        .flatten()
        .unwrap_or_default();
    inputs.extend(spread(ir, entity, driver, hints, Distinction::PLAIN));
    for input in inputs {
        if input_selects(ir, driver.command, driver.outcome, &input).unwrap_or(false) {
            out.push(advanced(
                ir,
                driver,
                arrangement,
                actors,
                &input,
                Vec::new(),
                false,
                follow,
            ));
        }
    }
    out
}

/// Search the rows the declared drivers can leave for one the goal accepts.
///
/// Every creating branch is a place to start (beyond10x/ess#198): each is searched in the order
/// [`EssIr::drivers`] yields them — command name, then the command's branches as declared, the
/// IR keeping commands by name — within its own budget of [`MAX_NODES`], and the first whose rows
/// reach the goal wins. So a branch only a later creation's row selects is witnessed through that
/// creation, and a model whose first creation already reaches the goal is arranged exactly as
/// before. A creation that leaves no row, or none the goal accepts, gives way to the next, and the
/// refusal is the first creation's cause where every one fails.
fn search<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    distinction: Distinction,
    field: &str,
    goal: impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<(Arrangement, T), RefusalCause> {
    search_within(ir, entity, actors, hints, distinction, field, &[], goal)
}

/// [`search`] for a further row of a scenario, under the first further distinction from `first`
/// whose arrangement binds no instance name in `taken` — the names the scenario's earlier steps
/// already bind (beyond10x/ess#193). The row the scenario's own subject was arranged on may already
/// sit on a further distinction ([`prepare`] asks `1..=FRESH_WITNESSES` for a row leaving fewer
/// writes unchanged), and a further row captured under that name again would rebind it, so the
/// closing observation of the scenario's own row would read another one.
///
/// The ordinal is searched rather than counted from a known offset, as `arrange_unbound` in the
/// parent module does, because the numbers taken are chosen by code that does not know about this
/// search. The inner result is [`search`]'s own, which the caller answers as it answers any search;
/// the outer error is a row for which every name up to [`MAX_CANDIDATES`](super::MAX_CANDIDATES)
/// is taken, which is refused whatever the goal, never skipped.
#[allow(clippy::too_many_arguments)]
fn search_unbound<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    first: usize,
    field: &str,
    taken: &BTreeSet<super::InstanceName>,
    mut goal: impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<Result<(Arrangement, T), RefusalCause>, RefusalCause> {
    let name = &ir.entity(entity).name;
    for nth in first..=super::MAX_CANDIDATES {
        let distinction = Distinction::further(nth);
        if taken.contains(&super::instance_name(name, distinction)) {
            continue;
        }
        match search(ir, entity, actors, hints, distinction, field, &mut goal) {
            Ok(found) if !super::bound_instances(&found.0.steps).is_disjoint(taken) => {}
            found => return Ok(found),
        }
    }
    Err(RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "`{entity}` {field} row under an instance name no earlier step of the scenario binds"
        ),
        tried: 0,
        cut: 0,
    })
}

/// [`search`], inside an arrangement of the entities `arranging` names: a creator or a driver that
/// would need one of them again (a related row of its own entity, ess/18) stops at the cycle, and
/// the next creator is tried.
#[allow(clippy::too_many_arguments)]
pub(super) fn search_within<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    distinction: Distinction,
    field: &str,
    arranging: &[&EntityHandle],
    goal: impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<(Arrangement, T), RefusalCause> {
    search_under(
        ir,
        entity,
        actors,
        hints,
        (distinction, field),
        arranging,
        None,
        goal,
    )
}

/// Where a search files its rows ([`search_under`]): under an owner the scenario already arranged,
/// and whether that owner is known to hold no row of the entity yet ([`super::holds_none`]).
pub(super) type Under<'a> = Option<(&'a super::InstanceName, bool)>;

/// [`search_within`], every row created under `under` where it names an owner the scenario
/// already arranged ([`super::under_owner`]), and not under an owner of its own: a creator that
/// cannot file the row there — the relation holds one row per owner and the owner is not known to
/// hold none, or the creator does not name the owner from its input — leaves no row, and the
/// search refuses as it would for none (beyond10x/ess#271).
#[allow(clippy::too_many_arguments)]
pub(super) fn search_under<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    (distinction, field): (Distinction, &str),
    arranging: &[&EntityHandle],
    under: Under<'_>,
    mut goal: impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<(Arrangement, T), RefusalCause> {
    let all = super::drivers_of(ir, entity);
    let drivers = all.as_slice();
    let mut first: Option<RefusalCause> = None;
    let mut tried: Vec<(OutcomeRef, RefusalCause)> = Vec::new();
    for creator in drivers
        .iter()
        .filter(|driver| matches!(driver.effect, ResolvedEffect::Creates))
    {
        match search_from(
            ir,
            entity,
            drivers,
            creator,
            actors,
            hints,
            distinction,
            field,
            (arranging, under),
            &mut goal,
        ) {
            Ok(found) => return Ok(found),
            // The first creator's cause is kept, except that a later search stopped by the counter
            // bound replaces one that was not: a side of a limit one creation could have reached
            // past the bound is refused naming it, not read as a value no run holds (#226).
            Err(cause) => {
                tried.push((
                    OutcomeRef::new(
                        CommandRef::new(creator.command.name.clone()),
                        creator.outcome.name.clone(),
                    ),
                    cause.clone(),
                ));
                match &first {
                    Some(kept) if !is_beyond_reach(kept) && is_beyond_reach(&cause) => {
                        first = Some(cause);
                    }
                    Some(_) => {}
                    None => first = Some(cause),
                }
            }
        }
    }
    // Creators that each failed to arrange the row, for different causes, are all named, in the
    // order tried (beyond10x/ess#728).
    if let Some(RefusalCause::InstanceRequired { entity, need, .. }) = &first {
        let reasons: Option<Vec<(OutcomeRef, super::Unreachable)>> = tried
            .iter()
            .map(|(creator, cause)| match cause {
                RefusalCause::InstanceRequired {
                    entity: held,
                    need: wanted,
                    reason,
                } if held == entity && wanted == need && !is_beyond_reach(cause) => {
                    Some((creator.clone(), reason.clone()))
                }
                _ => None,
            })
            .collect();
        if let Some(reason) = reasons.and_then(super::Unreachable::of_creators) {
            return Err(RefusalCause::InstanceRequired {
                entity: entity.clone(),
                need: need.clone(),
                reason,
            });
        }
    }
    Err(first.unwrap_or_else(|| RefusalCause::InstanceRequired {
        entity: EntityRef::from(entity),
        need: InstanceNeed::Updates,
        reason: super::provided::nothing_creates(ir, entity),
    }))
}

/// [`search`] from the rows one creating branch can leave.
///
/// Breadth-first. At each depth every new node is offered to the goal, and of those it accepts the
/// one closest to the guards wins — ties to the earlier, so the choice is a function of the model
/// (§37).
#[allow(clippy::too_many_arguments)]
fn search_from<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    drivers: &[Driver<'_>],
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    distinction: Distinction,
    field: &str,
    (arranging, under): (&[&EntityHandle], Under<'_>),
    goal: &mut impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<(Arrangement, T), RefusalCause> {
    let level = creations(
        ir,
        entity,
        creator,
        actors,
        hints,
        distinction,
        (arranging, under),
    )?;
    search_rows(
        ir, entity, drivers, actors, hints, field, arranging, level, goal,
    )
}

thread_local! {
    /// The rows a search on this thread is advancing, innermost last ([`holding`]).
    static HELD: std::cell::RefCell<Vec<Held>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// One row held for the runs advancing it ([`holding`]), and the digest of its rendering in a
/// memory's key, written the first time a key names it ([`held_key`]).
struct Held {
    model: *const EssIr,
    entity: EntityHandle,
    row: Arrangement,
    digest: std::cell::OnceCell<super::memo_key::Key>,
}

impl Held {
    /// `entity=row` as a key wrote it whole before, digested once ([`super::memo_key`]).
    fn digest(&self) -> super::memo_key::Key {
        *self.digest.get_or_init(|| {
            let Self { entity, row, .. } = self;
            super::memo_key::of(format_args!("{entity:?}={row:?}"))
        })
    }
}

/// One row held for the arranging runs advancing it, until dropped ([`holding`]).
pub(super) struct Holding;

impl Drop for Holding {
    fn drop(&mut self) {
        HELD.with(|held| {
            held.borrow_mut().pop();
        });
    }
}

/// Holds `row`, of `entity`, for the runs that advance it (beyond10x/ess#553).
///
/// A run arranging a row can need a related row the scenario does not hold yet — the review a
/// seal stores, moved to `Approved` first — whose own commands read the row being advanced: the
/// review is filed under the incident, and its approval refuses a locked one. That row is no
/// further row to arrange but this one, as the steps so far leave it, so those commands are decided
/// on it ([`held`], [`held_owner`]) instead of stopping at the cycle.
pub(super) fn holding(ir: &EssIr, entity: &EntityHandle, row: &Arrangement) -> Holding {
    HELD.with(|held| {
        held.borrow_mut().push(Held {
            model: std::ptr::from_ref(ir),
            entity: entity.clone(),
            row: row.clone(),
            digest: std::cell::OnceCell::new(),
        });
    });
    Holding
}

/// Whether a row is held on this thread ([`holding`]).
pub(super) fn holding_any() -> bool {
    HELD.with(|held| !held.borrow().is_empty())
}

/// The rows of `ir` held on this thread ([`holding`]), as the key of what a search under them
/// made ([`super::made`]): the digest of each ([`Held::digest`]), in order.
pub(super) fn held_key(ir: &EssIr) -> String {
    HELD.with(|held| {
        held.borrow()
            .iter()
            .filter(|held| std::ptr::eq(held.model, ir))
            .map(|held| held.digest().to_string())
            .collect::<Vec<_>>()
            .join(";")
    })
}

/// The rows of `ir` held on this thread ([`holding`]) of an entity in `within`, as [`held_key`]
/// writes them: the key of what a search reaching no other entity made.
pub(super) fn held_key_within(ir: &EssIr, within: &BTreeSet<QualifiedName>) -> String {
    HELD.with(|held| {
        held.borrow()
            .iter()
            .filter(|held| std::ptr::eq(held.model, ir) && within.contains(held.entity.name()))
            .map(|held| held.digest().to_string())
            .collect::<Vec<_>>()
            .join(";")
    })
}

/// The rows of `ir` held on this thread ([`holding`]) of an entity that owns another (`owns`), as
/// [`held_key`] writes them: the held rows a search reads through the owner of a row it arranges.
/// [`held_owner`] answers only such a row, and [`held`] is asked through the link a row is filed
/// under its owner by (beyond10x/ess#553); [`held_unowning`] counts the times it was asked for any
/// other.
pub(super) fn held_owners_key(ir: &EssIr) -> String {
    let owning = owning(ir);
    HELD.with(|held| {
        held.borrow()
            .iter()
            .filter(|held| std::ptr::eq(held.model, ir) && owning.contains(held.entity.name()))
            .map(|held| held.digest().to_string())
            .collect::<Vec<_>>()
            .join(";")
    })
}

/// The entities of `ir` that own another (`owns`). Kept per model.
fn owning(ir: &EssIr) -> std::rc::Rc<BTreeSet<QualifiedName>> {
    let make = || {
        ir.entities()
            .keys()
            .flat_map(|name| ir.relations_carried_by(name).into_values())
            .filter(|carried| carried.relation.kind == ess_domain::entity::RelationKind::Owns)
            .map(|carried| carried.source.clone())
            .collect::<BTreeSet<QualifiedName>>()
    };
    super::made::kept(ir, "owning entities", make).unwrap_or_else(|| std::rc::Rc::new(make()))
}

thread_local! {
    /// How many times [`held`] was asked on this thread for a row of an entity that owns none.
    static HELD_UNOWNING: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times [`held`] was asked on this thread for a row of an entity that owns none, held
/// or not: a read [`held_owners_key`] does not name.
pub(super) fn held_unowning() -> u64 {
    HELD_UNOWNING.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`HELD_UNOWNING`] on this thread.
pub(super) fn add_held_unowning(more: u64) {
    HELD_UNOWNING.with(|count| count.set(count.get() + more));
}

/// The held row of `entity` named `instance` ([`holding`]), as the steps so far leave it.
pub(super) fn held(
    ir: &EssIr,
    entity: &EntityHandle,
    instance: &super::InstanceName,
) -> Option<Arrangement> {
    if !owning(ir).contains(entity.name()) {
        HELD_UNOWNING.with(|count| count.set(count.get() + 1));
    }
    HELD.with(|held| {
        held.borrow()
            .iter()
            .rev()
            .find(|held| {
                std::ptr::eq(held.model, ir)
                    && held.entity == *entity
                    && held.row.instance == *instance
            })
            .map(|held| held.row.clone())
    })
}

/// The innermost held row ([`holding`]) of `entity` created under the literal identity `value`
/// ([`super::related_guard::created_identity`]); `None` where none is, or the identity was minted.
pub(super) fn held_identified(
    ir: &EssIr,
    entity: &EntityHandle,
    value: &Node,
) -> Option<Arrangement> {
    HELD.with(|held| {
        held.borrow()
            .iter()
            .rev()
            .find(|held| {
                std::ptr::eq(held.model, ir)
                    && held.entity == *entity
                    && super::related_guard::created_identity(
                        ir,
                        &held.row.steps,
                        &held.row.instance,
                    )
                    .is_some_and(|identity| identity == *value)
            })
            .map(|held| held.row.clone())
    })
}

/// The innermost held row ([`holding`]) of the entity that owns `entity`, where `entity` is owned.
pub(super) fn held_owner(ir: &EssIr, entity: &EntityHandle) -> Option<Arrangement> {
    let owner = ir.owner_of(entity)?.owner;
    HELD.with(|held| {
        held.borrow()
            .iter()
            .rev()
            .find(|held| std::ptr::eq(held.model, ir) && held.entity == owner)
            .map(|held| held.row.clone())
    })
}

/// The bounded search shared by fresh creations and an already observed row.
#[allow(clippy::too_many_arguments)]
fn search_rows<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    drivers: &[Driver<'_>],
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    field: &str,
    arranging: &[&EntityHandle],
    level: Vec<Arrangement>,
    goal: &mut impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<(Arrangement, T), RefusalCause> {
    let follow = Follow::new(ir, entity, hints);
    let guards = guarded_moves(ir, entity);
    // The rows each depth holds do not depend on the goal: a search asked before with the same
    // arguments in the same context is read back as far as it went, and advanced further only
    // where this goal asks for more (`Reached`).
    let key = super::made::remembers(ir)
        .then(|| reached_key(ir, entity, drivers, actors, hints, field, arranging, &level))
        .flatten();
    let mut reached = key
        .and_then(|key| super::made::reached(ir, key))
        .unwrap_or_default();
    let mut start = Some(level);
    let mut first: Option<RefusalCause> = None;
    for depth in 0.. {
        if let Some(kept) = reached.depths.get(depth) {
            super::related_guard::add_cuts(kept.1);
        } else {
            let before = super::related_guard::cuts();
            let Reached { depths, nested, .. } = &mut reached;
            let level = match depth.checked_sub(1).map(|last| &depths[last].0) {
                Some(Depth::Fresh(fresh, _)) => advance(
                    ir,
                    (entity, drivers),
                    actors,
                    hints,
                    arranging,
                    &follow,
                    fresh,
                    nested,
                ),
                _ => start.take().unwrap_or_default(),
            };
            let met = meet(
                ir,
                entity,
                hints,
                field,
                (&follow, &guards),
                level,
                &mut reached,
            );
            let cuts = super::related_guard::cuts().saturating_sub(before);
            reached.depths.push(std::rc::Rc::new((met, cuts)));
            if let Some(key) = &key {
                super::made::reach(ir, *key, reached.clone());
            }
        }
        let (fresh, scores) = match &reached.depths[depth].0 {
            Depth::Fresh(fresh, scores) => (fresh, scores),
            Depth::Exceeded(cause) => return Err(cause.clone()),
            Depth::Ended => break,
        };
        let mut best: Option<((usize, usize, usize), usize, T)> = None;
        for (index, node) in fresh.iter().enumerate() {
            match goal(node) {
                Ok(Some(found)) => {
                    let rank = scores[index];
                    if best.as_ref().is_none_or(|(held, ..)| rank > *held) {
                        best = Some((rank, index, found));
                    }
                }
                Ok(None) => {}
                Err(cause) => {
                    first.get_or_insert(cause);
                }
            }
        }
        if let Some((_, index, found)) = best {
            vacuous(ir, entity, &fresh[index], hints)?;
            return Ok((fresh[index].clone(), found));
        }
    }
    // Every field the guards read can be set (`unarrangeable` checked that first), so what failed
    // is the search for values that decide the guard: a guard the candidate values cannot
    // satisfy, not a type without a value — `ESS-SYNTH-003`, with its repair, or `ESS-SYNTH-018`
    // where the guard's `.count` boundary lies past what a witness is built with.
    Err(first.unwrap_or_else(|| {
        super::unsatisfied(
            &hints.iter().collect::<Vec<_>>(),
            format!(
                "`{entity}` stored {field} selecting this branch, over the rows {} bounded \
                 arrangements left{}{}",
                reached.seen.len(),
                if reached.beyond {
                    format!("; {}", beyond_reach(&follow.names()))
                } else {
                    String::new()
                },
                nested_bound(entity, reached.nested && super::related_guard::nests(ir)),
            ),
            reached.seen.len(),
            0,
        )
    }))
}

/// What one stored-row search reached, depth by depth, as far as any goal asked it to go
/// ([`search_rows`]).
///
/// Every branch of a command reading stored fields searches for its row with the same arguments —
/// the entity, the command's guards as hints, the rows the creating branches leave — and only what
/// the branch accepts differs. Which rows each depth holds depends on the arguments and the
/// thread's arrangement context, never on the goal, so it is kept for the length of a synthesis
/// ([`super::made::reached`]), and a later search asking the same question reads the depths back
/// instead of advancing every row by every move again: with each command that moves the row, a
/// search costs more and is asked more often.
#[derive(Clone, Default)]
pub(super) struct Reached {
    /// Each depth, and how many searches for a row beside were cut while it was made
    /// ([`super::related_guard::cuts`]), counted as cut again when it is read back. Shared, so the
    /// copy kept after each depth ([`super::made::reach`]) copies no row.
    depths: Vec<std::rc::Rc<(Depth, usize)>>,
    /// The profiles of every row met so far: a row met again is no new node.
    seen: BTreeSet<Profile>,
    /// Whether a row met so far lies past the followed counter bound.
    beyond: bool,
    /// Whether a move reading a related row of this entity left no row.
    nested: bool,
}

/// One depth of a search ([`Reached`]).
#[derive(Clone)]
enum Depth {
    /// The rows first met at this depth, in the order met, and the [`score`] of each one's
    /// [`profile`], made once when the row is met rather than again by every goal it serves.
    Fresh(Vec<Arrangement>, Vec<(usize, usize, usize)>),
    /// The rows met exceeded the search budget, [`MAX_NODES`]: the search refuses.
    Exceeded(RefusalCause),
    /// No row met at this depth was new: the search ends.
    Ended,
}

/// The rows of `level` not met before, in order, recorded as met ([`Reached`]); or the refusal
/// once the rows met exceed [`MAX_NODES`].
fn meet(
    ir: &EssIr,
    entity: &EntityHandle,
    hints: &[Predicate],
    field: &str,
    (follow, guards): (&Follow, &[(Predicate, BTreeSet<super::StateName>)]),
    level: Vec<Arrangement>,
    reached: &mut Reached,
) -> Depth {
    let mut fresh = Vec::new();
    let mut scores = Vec::new();
    for node in level {
        // Rows beyond the followed counter bound share a node, as on the creation search.
        reached.beyond |= follow.key(&node.settled).1;
        let met = profile(ir, entity, &node, hints, (follow, guards));
        let rank = score(&met);
        if reached.seen.insert(met) {
            fresh.push(node);
            scores.push(rank);
        }
        if reached.seen.len() > MAX_NODES {
            // Rows a followed counter tells apart fill the budget: no field lacks a value, so
            // this is the counter's bound, `ESS-SYNTH-003`, not a type without a finite value
            // (beyond10x/ess#226).
            if !follow.is_empty() {
                return Depth::Exceeded(RefusalCause::GuardUnsatisfiable {
                    predicate: format!(
                        "`{entity}` stored {field} selecting this branch: the rows the \
                         followed counters leave exceed the search budget of {MAX_NODES} \
                         rows; {}",
                        beyond_reach(&follow.names())
                    ),
                    tried: reached.seen.len(),
                    cut: 0,
                });
            }
            return Depth::Exceeded(missing(
                entity,
                field,
                "subject fact arrangement exceeds 64 lifecycle/fact combinations",
            ));
        }
    }
    if fresh.is_empty() {
        Depth::Ended
    } else {
        Depth::Fresh(fresh, scores)
    }
}

/// Every row the declared moves of `drivers` leave from the rows `fresh`, in order
/// ([`search_rows`]); `nested` is set where a move reading a related row of this entity left none.
#[allow(clippy::too_many_arguments)]
fn advance(
    ir: &EssIr,
    (entity, drivers): (&EntityHandle, &[Driver<'_>]),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    arranging: &[&EntityHandle],
    follow: &Follow,
    fresh: &[Arrangement],
    nested: &mut bool,
) -> Vec<Arrangement> {
    let mut next = Vec::new();
    for node in fresh {
        let _held = holding(ir, entity, node);
        for driver in drivers {
            if matches!(
                driver.effect,
                ResolvedEffect::Creates | ResolvedEffect::Preserves
            ) || driver
                .effect
                .transition()
                .is_some_and(|transition| !transition.from.contains(&node.state))
            {
                continue;
            }
            let moved = successors(ir, entity, driver, node, actors, hints, arranging, follow);
            // A move reading a related row of this entity, which left no row: the one-level
            // bound on such a row ([`super::related_guard`]) is what stopped it (#229).
            *nested |=
                moved.is_empty() && super::related_guard::reads_entity(driver.command, entity);
            next.extend(moved);
        }
    }
    next
}

/// The key a search is remembered by ([`Reached`]): its arguments and every thread-local the
/// rows it reaches read, as [`creations`] keys the rows a creating branch leaves. `None` where a
/// driver is a branch the model does not declare as such (one projected for a related guard),
/// which has no stable name to be remembered by.
#[allow(clippy::too_many_arguments)]
fn reached_key(
    ir: &EssIr,
    entity: &EntityHandle,
    drivers: &[Driver<'_>],
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    field: &str,
    arranging: &[&EntityHandle],
    level: &[Arrangement],
) -> Option<super::memo_key::Key> {
    let mut named = Vec::with_capacity(drivers.len());
    for driver in drivers {
        let declared = ir
            .commands()
            .get(&driver.command.name)
            .is_some_and(|command| std::ptr::eq(command, driver.command));
        let outcome = driver
            .command
            .outcomes
            .iter()
            .position(|outcome| std::ptr::eq(outcome, driver.outcome))
            .filter(|_| declared)?;
        named.push(format!(
            "{}|{outcome}|{:?}",
            driver.command.name, driver.effect
        ));
    }
    Some(super::memo_key::of(format_args!(
        "{entity:?}|{named:?}|{actors}|{hints:?}|{field}|{arranging:?}|{level:?}|{}|{:?}|{}|{}|{}",
        held_key(ir),
        super::earlier_runs::captured(),
        crate::witness::under_test_read_key(),
        super::related_guard::open_key(),
        super::dropped_key(),
        actors = super::memo_key::Actors(actors),
    )))
}

/// Delete the actual row a create-or-refuse segment already stored. No creation or deletion is
/// traversed: the former would replace the row being tested, and the latter leaves no row to
/// advance. The goal invokes a declared deletion through the ordinary guarded successor builder.
pub(super) fn delete_existing(
    ir: &EssIr,
    entity: &EntityHandle,
    mut arrangement: Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Result<Option<Arrangement>, RefusalCause> {
    let all = super::drivers_of(ir, entity);
    let drivers = all.as_slice();
    let deleting: Vec<_> = drivers
        .iter()
        .filter(|driver| *driver.effect == ResolvedEffect::Deletes)
        .copied()
        .collect();
    if deleting.is_empty() {
        return Ok(None);
    }
    let moving: Vec<_> = drivers
        .iter()
        .filter(|driver| {
            !matches!(
                driver.effect,
                ResolvedEffect::Creates | ResolvedEffect::Deletes
            )
        })
        .copied()
        .collect();
    let hints: Vec<_> = drivers
        .iter()
        .flat_map(|driver| hints(driver.command))
        .collect();
    let follow = Follow::new(ir, entity, &hints);
    // The creation and the duplicate refusal have already run in the enclosing segment.
    arrangement.steps.clear();
    search_rows(
        ir,
        entity,
        &moving,
        actors,
        &hints,
        "deletion after duplicate creation",
        &[],
        vec![arrangement],
        &mut |row| {
            Ok(deleting.iter().find_map(|driver| {
                successors(ir, entity, driver, row, actors, &hints, &[], &follow)
                    .into_iter()
                    .next()
            }))
        },
    )
    .map(|(_, deleted)| Some(deleted))
}

/// What a search says where a move toward the goal read a related row of the searched entity
/// itself and left no row: the one-level bound on such a row stopped it (beyond10x/ess#229).
fn nested_bound(entity: &EntityHandle, nested: bool) -> String {
    if nested {
        format!(
            "; a move toward it reads a related row of `{entity}` itself, which is arranged one \
             level deep and only where its lifecycle starts"
        )
    } else {
        String::new()
    }
}

/// The first input that selects `outcome` for the row `arrangement` holds.
fn reach_at(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Result<Option<BTreeMap<String, Node>>, RefusalCause> {
    for input in inputs_for(ir, command, entity, arrangement)? {
        if selects(ir, command, entity, arrangement, &input, Order::Unique)?
            .is_some_and(|branch| branch.name == outcome.name)
        {
            return Ok(Some(input));
        }
    }
    Ok(None)
}

/// An input the input-guarded refusal `outcome` is taken for on `arrangement`'s row, decided by the
/// input alone: the refusal answers before the held state is read, so the row's stored guards —
/// decided or not — select nothing beside it (beyond10x/ess#234). `None` on a row in a state the
/// command refuses, which is the wrong-state family's, and where no candidate selects `outcome`
/// and no other input-guarded refusal.
fn refusal_first(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Result<Option<BTreeMap<String, Node>>, RefusalCause> {
    if ir
        .wrong_states(command)
        .get(entity)
        .is_some_and(|states| states.contains(&arrangement.state))
    {
        return Ok(None);
    }
    for input in inputs_for(ir, command, entity, arrangement)? {
        let facts = flatten(ir, command, &input).map_err(RefusalCause::WitnessRejected)?;
        let mut taken = Vec::new();
        for branch in command
            .outcomes
            .iter()
            .filter(|branch| super::is_input_guarded_refusal(branch))
        {
            if let Some(guard) = input_guard(&branch.condition) {
                if decides(&facts, &[guard], true)? {
                    taken.push(&branch.name);
                }
            }
        }
        if taken == [&outcome.name] {
            return Ok(Some(input));
        }
    }
    Ok(None)
}

/// The stored fields the goal reads that the arrangement cannot set, and why — or `None`.
///
/// Refused rather than searched for: a guarded field that no arranging branch writes from an input,
/// no literal fixes and no creator leaves absent is a field the search has no way to move.
fn unarrangeable(
    ir: &EssIr,
    entity: &EntityHandle,
    fields: &BTreeSet<String>,
) -> Option<RefusalCause> {
    let all = super::drivers_of(ir, entity);
    let drivers = all.as_slice();
    for field in fields {
        let written = drivers.iter().any(|driver| {
            driver.outcome.sets.iter().any(|set| {
                &set.target == field
                    && set.conversion.is_none()
                    && !matches!(set.value, ResolvedPayloadValue::Generated { .. })
            })
        });
        // A creator that leaves an `Optional` field unwritten arranges it too: absent
        // (beyond10x/ess#239, #234).
        let left_absent = drivers.iter().any(|driver| {
            matches!(driver.effect, ResolvedEffect::Creates)
                && super::unwritten_by(ir, entity, driver.outcome).contains(field)
        });
        if !written && !left_absent {
            return Some(missing(
                entity,
                field,
                "no arranging branch sets this stored field from an input or a literal without a \
                 conversion, so no row can be arranged to the guard",
            ));
        }
    }
    None
}

/// The refusal for a stored instant one of `predicates` orders against the current time that no
/// arranging branch can carry (ess/22, `docs/design/expression-family-source22.md`, A3), naming the
/// stored path; `None` where every such instant can be carried.
///
/// Synthesis decides a row's guards at the fixed reference instant, and only a value sent to the
/// creator as a `now_offset` keeps that decision at a run: it travels through the creator's
/// `sets:` into the row, resolved from the moment the run sends it. So such an instant is arranged
/// only as a whole field some arranging branch writes from a whole input field without a
/// conversion. One the implementation generates, a literal, a converted value, a member inside a
/// structure and an element a quantifier binds cannot be, and are refused rather than decided at
/// the reference: no clock value is fabricated.
///
/// `creating` counts only the branches that create the row: a stored instant every creator leaves
/// to the implementation or to a literal may still be carried by a later branch writing it from its
/// input, and where no arrangement reaches the branch that way the search's refusal is restated as
/// this one.
pub(super) fn now_uncarried(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
    creating: bool,
) -> Option<RefusalCause> {
    let declared = ir.entity(entity);
    let all = super::drivers_of(ir, entity);
    let drivers: Vec<&Driver<'_>> = all
        .iter()
        .filter(|driver| !creating || matches!(driver.effect, ResolvedEffect::Creates))
        .collect();
    for predicate in predicates {
        for (path, whole) in crate::now_offset::now_compared(predicate) {
            let root = path.namespace();
            if !declared.fields.iter().any(|field| field.name == root) {
                continue;
            }
            let carried = whole
                && drivers.iter().any(|driver| {
                    driver.outcome.sets.iter().any(|set| {
                        set.target == root
                            && set.conversion.is_none()
                            && matches!(set.value, ResolvedPayloadValue::InputField { .. })
                    })
                });
            if !carried {
                return Some(RefusalCause::NoWitness(WitnessGap {
                    path: format!("{}.{path}", declared.name),
                    type_ref: "Timestamp".into(),
                    reason: "a stored instant ordered against the current time is arranged only \
                             as a whole field an arranging branch writes from a whole input \
                             field, sent as a now_offset; this one is generated, a literal, \
                             converted or inside a value, and no clock value is fabricated",
                }));
            }
        }
    }
    None
}

/// [`now_uncarried`] over every arranging branch, as the refusal; otherwise over the creators only,
/// as the refusal a failed search is restated as.
fn now_refusal(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
) -> Result<Option<RefusalCause>, RefusalCause> {
    match now_uncarried(ir, entity, predicates, false) {
        Some(refusal) => Err(refusal),
        None => Ok(now_uncarried(ir, entity, predicates, true)),
    }
}

/// Records, for a row no input selects `outcome` on, every input whose own stored and input guards
/// hold of that row, and which sibling input-guarded refusal claimed it (beyond10x/ess#178). A row
/// whose state no move of the command starts from is the wrong-state family's and is skipped.
fn shadowed_at(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    shadow: &mut super::Shadow,
) -> Result<(), RefusalCause> {
    if outcome.error.is_some()
        || ir
            .wrong_states(command)
            .get(&entity)
            .is_some_and(|states| states.contains(&arrangement.state))
    {
        return Ok(());
    }
    let row_guard = stored(&outcome.condition);
    let own_input: Vec<&Predicate> = input_guard(&outcome.condition).into_iter().collect();
    for input in inputs_for(ir, command, entity, arrangement)? {
        if let Some(predicate) = &row_guard {
            if row_truth_with(
                ir,
                entity,
                &arrangement.settled,
                &arrangement.unwritten,
                Some(&arrangement.state),
                predicate,
                Some((command, &input)),
            ) != Truth::True
            {
                continue;
            }
        }
        let facts = flatten(ir, command, &input).map_err(RefusalCause::WitnessRejected)?;
        if decides(&facts, &own_input, true)? {
            shadow.record(ir.format(), command, outcome, &facts)?;
        }
    }
    Ok(())
}

/// The stored-row search's refusal, restated as the shadow it is where every input the branch's
/// own guards admit on the rows searched was claimed by a sibling input-guarded refusal.
fn shadowed(
    outcome: &ResolvedOutcome,
    shadow: &super::Shadow,
    cause: RefusalCause,
) -> RefusalCause {
    let RefusalCause::GuardUnsatisfiable { tried, .. } = &cause else {
        return cause;
    };
    let row_guard = stored(&outcome.condition);
    let mut guards: Vec<&Predicate> = row_guard.iter().collect();
    guards.extend(input_guard(&outcome.condition));
    match shadow.rendered(&guards) {
        Some(predicate) => RefusalCause::GuardUnsatisfiable {
            predicate,
            tried: *tried,
            cut: cause.directed_cut(),
        },
        None => cause,
    }
}

/// A row and the input a scenario sends it.
type Arranged = (Arrangement, BTreeMap<String, Node>);

/// The row [`prepare`] starts from, the input that selects the branch on it, and how it was found.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    /// The row and input witness every [`elementwise`] quantifier of the guards element by element
    /// ([`witnesses_elements`], beyond10x/ess#240); every later refinement keeps that.
    Elementwise,
    /// The plain search: the row decides the branch's stored guards and the input selects it.
    Plain,
    /// An input-guarded refusal taken before the row is read (beyond10x/ess#234).
    BeforeRow,
    /// The plain search under [`Order::FirstDeclared`], where no row and input selects the branch
    /// alone (beyond10x/ess#278); every later refinement keeps that order.
    FirstDeclared,
}

impl Found {
    /// The order every refinement of a witness found this way selects under.
    fn order(self) -> Order {
        if self == Self::FirstDeclared {
            Order::FirstDeclared
        } else {
            Order::Unique
        }
    }
}

/// The row [`prepare`] arranges for `outcome` and the input that selects it there.
///
/// Where the command has an [`elementwise`] quantifier, the search first offers only inputs that
/// witness it element by element, and the plain search runs only where no bounded arrangement holds
/// one — a quantifier whose collection no input writes, or whose values the witnesses cannot spread.
///
/// An input-guarded refusal answers before the held state is read, so a row whose stored fields no
/// arranging step determined — an optional struct left absent — still takes it
/// (beyond10x/ess#234). That row is searched for only where no row decided every stored guard, so a
/// witness found there is the one it always was.
fn arranged_row(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    hints: &[Predicate],
    label: &str,
) -> Result<(Arranged, Found), RefusalCause> {
    if has_elementwise(ir, entity, hints) {
        let strict = |node: &Arrangement, input: &BTreeMap<String, Node>| {
            witnesses_elements(ir, command, entity, hints, node, input)
        };
        if let Ok(found) = search(
            ir,
            entity,
            actors,
            hints,
            Distinction::PLAIN,
            label,
            |node| reach_linked(ir, command, outcome, entity, node, &strict, Order::Unique),
        ) {
            return Ok((found, Found::Elementwise));
        }
    }
    let mut shadow = super::Shadow::default();
    let searched = search(
        ir,
        entity,
        actors,
        hints,
        Distinction::PLAIN,
        label,
        |node| {
            let found = reach_linked(
                ir,
                command,
                outcome,
                entity,
                node,
                &|_, _| true,
                Order::Unique,
            )?;
            if found.is_none() {
                shadowed_at(ir, command, outcome, entity, node, &mut shadow)?;
            }
            Ok(found)
        },
    )
    .map_err(|cause| shadowed(outcome, &shadow, cause));
    match searched {
        Err(cause) if super::is_input_guarded_refusal(outcome) => search(
            ir,
            entity,
            actors,
            hints,
            Distinction::PLAIN,
            label,
            |node| refusal_first(ir, command, outcome, entity, node),
        )
        .map(|found| (found, Found::BeforeRow))
        .map_err(|_| cause),
        // Only where no row and input selects the branch alone: the first declared of several
        // answers (beyond10x/ess#278), so a branch declared before a sibling it cannot be told
        // apart from by its input is witnessed on a row its stored guard admits. A branch the
        // search found before is found as it was.
        Err(cause) => search(
            ir,
            entity,
            actors,
            hints,
            Distinction::PLAIN,
            label,
            |node| {
                reach_linked(
                    ir,
                    command,
                    outcome,
                    entity,
                    node,
                    &|_, _| true,
                    Order::FirstDeclared,
                )
            },
        )
        .map(|found| (found, Found::FirstDeclared))
        .map_err(|_| cause),
        searched => searched.map(|found| (found, Found::Plain)),
    }
}

/// The quantifiers over a stored collection, written as the author wrote them, that the row
/// [`prepare`] arranges for `outcome` does not witness element by element: the search for a row and
/// input that do ([`arranged_row`]) found none, because no input writes the collection or the
/// collection is keyed by a `Boolean` and holds two entries at most, and the plain row it fell back
/// to holds the one entry the witness gives it. Empty where the row witnesses them, where the
/// branch reads no such quantifier, and where the branch is not arranged ([`prepare`] refuses it).
pub(super) fn unspread(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Vec<String> {
    let Some(subject) = reading(command, outcome) else {
        return Vec::new();
    };
    let entity = &subject.entity;
    let mut hints = with_calls(ir, command, self::hints(command));
    if !has_elementwise(ir, entity, &hints) {
        return Vec::new();
    }
    let fields = read_fields(ir, entity, &hints);
    let label = fields.iter().cloned().collect::<Vec<_>>().join(",");
    if unarrangeable(ir, entity, &fields).is_some() {
        return Vec::new();
    }
    for held in plain_presence(ir, entity, &self::hints(command)) {
        if !hints.contains(&held) {
            hints.push(held);
        }
    }
    let Ok(((arrangement, input), found)) =
        arranged_row(ir, command, outcome, entity, actors, &hints, &label)
    else {
        return Vec::new();
    };
    if found == Found::Elementwise
        || witnesses_elements(ir, command, entity, &hints, &arrangement, &input)
    {
        return Vec::new();
    }
    elementwise_guards(ir, entity, &hints)
}

/// The [`elementwise`] quantifiers of `predicates`, as the author wrote them.
pub(super) fn elementwise_guards(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
) -> Vec<String> {
    elementwise(ir, entity, predicates)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Require the arranged row before the command runs ([`prepare`]): every guarded field, or — for a
/// branch taken before the row is read — only what the arrangement determined of it, and nothing
/// where it determined none of them.
fn observe_prepared(
    ir: &EssIr,
    entity: &EntityHandle,
    fields: BTreeSet<String>,
    before_row: bool,
    arrangement: &mut Arrangement,
) -> Result<(), RefusalCause> {
    let observed: BTreeSet<String> = if before_row {
        fields
            .into_iter()
            .filter(|field| arrangement.settled.contains_key(field))
            .collect()
    } else {
        fields
    };
    if !before_row || !observed.is_empty() {
        observe_published(ir, entity, &observed, arrangement)?.onto(arrangement);
    }
    Ok(())
}

/// A complete refusal's input with every field an accepting sibling's `sets:` writes moved off
/// the value the arranged row already holds there (ess/23, beyond10x/ess#461).
///
/// The refusal's scenario compares the complete row after the command, and that comparison sees a
/// write only where the written value differs from the stored one: a record created with the
/// description the refusal is then sent still reads the same after a target that refuses and
/// writes it. So each such input takes the value a further witness gives it, as `super::freshened`
/// moves an update's own writes, and is kept where the input is still
/// admitted and still selects the refusal on the row. Every other branch, and a refusal below
/// ess/23, keeps its input.
fn refused_writes_apart(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    arrangement: &Arrangement,
    mut input: BTreeMap<String, Node>,
    order: Order,
) -> BTreeMap<String, Node> {
    if !outcome.complete_refusal {
        return input;
    }
    let writes = command
        .outcomes
        .iter()
        .filter(|branch| {
            branch.subject.as_ref().is_some_and(|subject| {
                &subject.entity == entity
                    && matches!(
                        subject.effect,
                        ResolvedEffect::Updates | ResolvedEffect::Moves { .. }
                    )
            })
        })
        .flat_map(|branch| branch.sets.iter());
    for set in writes {
        let ResolvedPayloadValue::InputField { field, .. } = &set.value else {
            continue;
        };
        let held = super::held_value(ir, &arrangement.settled, &set.target, &set.target_type);
        if held.is_none() || ess_compiler::ir::read_input(&input, field) != held.as_ref() {
            continue;
        }
        // The fewest leaves of an exampled input move (`fewest_moved`).
        'witnesses: for nth in 1..=super::FRESH_WITNESSES {
            let Some(further) = candidates(ir, command, &[], Distinction::further(nth))
                .ok()
                .and_then(|inputs| inputs.into_iter().next())
                .and_then(|further| ess_compiler::ir::read_input(&further, field).cloned())
            else {
                continue;
            };
            for moved in super::fewest_moved(ir, command, &input, field, &further) {
                if Some(&moved) == held.as_ref() {
                    continue;
                }
                let mut next = input.clone();
                if !super::set_at(&mut next, field, Some(moved)) {
                    continue;
                }
                let still = selects(ir, command, entity, arrangement, &next, order)
                    .ok()
                    .flatten()
                    .is_some_and(|branch| branch.name == outcome.name);
                if super::admitted(ir, command, &next) && still {
                    input = next;
                    break 'witnesses;
                }
            }
        }
    }
    input
}

/// Arrange the row the branch under test is selected for, and the input that selects it.
#[allow(clippy::too_many_lines)]
pub(super) fn prepare(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    let subject = reading(command, outcome).ok_or(RefusalCause::StrategyWithoutGuard {
        strategy: outcome.test_strategy,
    })?;
    let entity = &subject.entity;
    let mut hints = with_calls(ir, command, hints(command));
    let fields = read_fields(ir, entity, &hints);
    let label = fields.iter().cloned().collect::<Vec<_>>().join(",");
    if let Some(refusal) = unarrangeable(ir, entity, &fields) {
        return Err(refusal);
    }
    for held in plain_presence(ir, entity, &self::hints(command)) {
        if !hints.contains(&held) {
            hints.push(held);
        }
    }
    // A stored instant ordered against `now` no arranging branch carries is refused by name; one
    // no creator carries names the search's refusal where no later branch reached it (A3).
    let named = now_refusal(ir, entity, &hints)?;
    // Where a quantifier over a stored collection compares its elements with the input, the row
    // and input witness it element by element wherever some arrangement does ([`arranged_row`]),
    // and every refinement below keeps that.
    let ((arrangement, input), found) =
        arranged_row(ir, command, outcome, entity, actors, &hints, &label)
            .map_err(|cause| named.unwrap_or(cause))?;
    let order = found.order();
    let strict = |node: &Arrangement, input: &BTreeMap<String, Node>| {
        witnesses_elements(ir, command, entity, &hints, node, input)
    };
    let any = |_: &Arrangement, _: &BTreeMap<String, Node>| true;
    let accept: &dyn Fn(&Arrangement, &BTreeMap<String, Node>) -> bool =
        if found == Found::Elementwise {
            &strict
        } else {
            &any
        };
    // A row the branch's writes would leave unchanged proves nothing about them (beyond10x/ess#161).
    // So where the plain row leaves some write unchanged, the search is asked again — under the
    // plain witness and then further ones — for a row that leaves fewer unchanged, and keeps the
    // fewest: the criterion [`arranged`](super::arranged) applies on the plain path. A write no row
    // can change (a literal every arrangement already holds) does not stop the others being changed.
    let mut unchanged = super::unchanged_writes(ir, outcome, &input, &arrangement.settled);
    let (mut arrangement, input) = {
        let mut best = (arrangement, input);
        for distinction in std::iter::once(Distinction::PLAIN)
            .chain((1..=super::FRESH_WITNESSES).map(Distinction::further))
        {
            if unchanged == 0 {
                break;
            }
            let bound = unchanged;
            let Ok((row, input)) =
                search(ir, entity, actors, &hints, distinction, &label, |node| {
                    Ok(
                        reach_linked(ir, command, outcome, entity, node, accept, order)?.filter(
                            |input| {
                                super::unchanged_writes(ir, outcome, input, &node.settled) < bound
                            },
                        ),
                    )
                })
            else {
                continue;
            };
            unchanged = super::unchanged_writes(ir, outcome, &input, &row.settled);
            best = (row, input);
        }
        best
    };
    // The pair a `sets-retarget` mutant joins is sent apart on the chosen row too, where the row
    // still selects the branch and no more of its writes are left unchanged (beyond10x/ess#202).
    let keeps = |next: &BTreeMap<String, Node>| {
        selects(ir, command, entity, &arrangement, next, order)
            .ok()
            .flatten()
            .is_some_and(|branch| branch.name == outcome.name)
            && super::unchanged_writes(ir, outcome, next, &arrangement.settled) <= unchanged
            && accept(&arrangement, next)
    };
    let (input, _) = super::sources_apart(ir, command, outcome, input, &keeps);
    let input = refused_writes_apart(ir, command, outcome, entity, &arrangement, input, order);
    let bound = bind_links(
        ir,
        command,
        outcome,
        entity,
        actors,
        &mut arrangement,
        &input,
        &mut false,
    )?;
    observe_prepared(
        ir,
        entity,
        fields,
        found == Found::BeforeRow,
        &mut arrangement,
    )?;
    // A stored-field guard changes how the row is arranged, not whether deletion leaves one.
    let after = match outcome.subject.as_ref().map(|own| &own.effect) {
        Some(ResolvedEffect::Deletes) => None,
        effect => Some(effect.and_then(ResolvedEffect::transition).map_or_else(
            || arrangement.state.clone(),
            |transition| transition.to.clone(),
        )),
    };
    Ok((
        Setup {
            steps: arrangement.steps.into(),
            instance: Some(arrangement.instance),
            bound,
            source: arrangement.source,
            after,
            before: Some(arrangement.state),
            settled: arrangement.settled,
            unobserved: arrangement.unobserved,
            ..Setup::none()
        },
        input,
    ))
}

/// The row after one route step through a branch of a command reading stored fields, where the
/// row the route built selects that branch.
///
/// Used by the ordinary lifecycle arrangement, which takes the plain witness at every step: this
/// checks the claim that witness makes rather than assuming it, and adds nothing to the steps a
/// route that was already right produced.
pub(super) fn step(
    ir: &EssIr,
    entity: &EntityHandle,
    driver: &Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Option<Arrangement> {
    let inputs = inputs_for(ir, driver.command, entity, arrangement).ok()?;
    // A command that refuses a missing related row its input names (`when_related: {via:
    // input.by, exists: false}`) answers that refusal, at step 4, for the plain witness, which
    // names no row: the row is arranged first and the input pointed at it, as the search does
    // ([`selected_successors`]). `Claim` driving an item to `Claimed` for `Withdraw`'s held-state
    // refusal was sent a claimer nobody registered.
    let related = refuses_missing_related(driver.command);
    inputs.into_iter().find_map(|input| {
        selects(
            ir,
            driver.command,
            entity,
            arrangement,
            &input,
            Order::Unique,
        )
        .ok()
        .flatten()
        .filter(|branch| branch.name == driver.outcome.name)?;
        if related {
            return related_advanced(
                ir,
                (entity, driver),
                arrangement,
                actors,
                &input,
                Vec::new(),
                &Follow::default(),
            );
        }
        Some(advanced(
            ir,
            driver,
            arrangement,
            actors,
            &input,
            Vec::new(),
            false,
            &Follow::default(),
        ))
    })
}

/// Whether `command` refuses a missing row an input names (`when_related: {via: input.<field>,
/// exists: false}`).
fn refuses_missing_related(command: &ResolvedCommand) -> bool {
    super::related_guard::uses(command)
        && command.outcomes.iter().any(|outcome| {
            matches!(
                &outcome.condition,
                ResolvedCondition::Related {
                    via: ess_compiler::ir::ResolvedRelatedVia::Input { .. },
                    test: ess_compiler::ir::ResolvedRelatedTest::Absent,
                    ..
                }
            )
        })
}

/// A row resting in `target`, reached through branches every row on the way selects.
///
/// Arranged under `distinction`, so a further instance searched for here keeps the name its caller
/// chose it apart by (beyond10x/ess#199).
pub(super) fn reach_state(
    ir: &EssIr,
    entity: &EntityHandle,
    target: &super::StateName,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Result<Arrangement, RefusalCause> {
    let all = super::drivers_of(ir, entity);
    let drivers = all.as_slice();
    let mut hints = Vec::new();
    for driver in drivers.iter().filter(|driver| uses(driver.command)) {
        for hint in self::hints(driver.command) {
            if !hints.contains(&hint) {
                hints.push(hint);
            }
        }
    }
    search(ir, entity, actors, &hints, distinction, "state", |node| {
        Ok((&node.state == target).then_some(()))
    })
    .map(|(arrangement, ())| arrangement)
}

/// Which assertion styles a stored-field observation may be made through.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// Only an `expect` view: the observation must see the row at the moment it is made.
    Immediate,
    /// An `expect` view where one qualifies, and an `eventually` view where none does.
    Settling,
}

/// The unfiltered, parameterless view a stored-field arrangement is observed through: it projects
/// the identity, `state` and every field named, each at the entity's declared type.
///
/// An immediate view is preferred. Where `reading` allows it and no immediate view qualifies, an
/// `eventual` one does (beyond10x/ess#172). [`require`] puts that requirement in an `eventually`
/// block, which waits until the projection shows the identity, the state and every fact named at
/// the values the arrangement's last step left, instead of racing it. What that proves is that the
/// implementation applied those values; no step of the scenario writes the row between that
/// observation and the command, so they are what the command reads. It proves nothing about a
/// row that did not move: a projection that is behind shows the old row too, which is why a
/// refusal's unchanged row is read with [`Reading::Immediate`] only ([`observe_unchanged`]).
fn observer<'ir>(
    ir: &'ir EssIr,
    entity: &EntityHandle,
    fields: &BTreeSet<String>,
    reading: Reading,
) -> Option<&'ir ess_compiler::ir::ResolvedView> {
    let declared = ir.entity(entity);
    let projects = |view: &&ess_compiler::ir::ResolvedView| {
        !view.is_aggregate()
            && view.source == *entity
            && super::paging::read_whole(view)
            && view.filter.is_none()
            && view
                .field(&declared.identity.name)
                .is_some_and(|f| f.type_ref == declared.identity.type_ref)
            && view
                .field(EntitySpec::STATE)
                .is_some_and(|f| f.type_ref == declared.state_field().type_ref)
            && fields.iter().all(|name| {
                declared
                    .fields
                    .iter()
                    .find(|field| &field.name == name)
                    .is_some_and(|field| {
                        view.field(name)
                            .is_some_and(|shown| shown.type_ref == field.type_ref)
                    })
            })
    };
    let styled = |style: AssertionStyle| {
        ir.views()
            .values()
            .filter(projects)
            .find(|view| view.assertion_style == style)
    };
    styled(AssertionStyle::Expect).or_else(|| {
        (reading == Reading::Settling)
            .then(|| styled(AssertionStyle::Eventually))
            .flatten()
    })
}

/// Observe one stored fact on the arranged row. Kept for the replay family, which observes the
/// facts one at a time, and keeps its immediate witness: the eventual fallback of
/// [`observe_fields`] belongs to subject-fact selection (beyond10x/ess#172), and a replay's
/// observation has its own profile.
pub(super) fn observe(
    ir: &EssIr,
    entity: &EntityHandle,
    field: &str,
    arrangement: &Arrangement,
) -> Result<(Vec<ScenarioStep>, ViewRef), RefusalCause> {
    let fields = BTreeSet::from([field.to_owned()]);
    let row = expected_row(ir, entity, &fields, arrangement)?;
    let view = observer(ir, entity, &fields, Reading::Immediate).ok_or_else(|| {
        missing(
            entity,
            field,
            "subject fact selection requires an immediate unfiltered identity/state/fact view",
        )
    })?;
    Ok(required(view, row))
}

/// Require the arranged row, with every guarded field at the value the arrangement determined,
/// before the command runs: the facts the scenario is about are observed, not assumed.
///
/// Also the row a moving or updating branch leaves: it arrives at a state or values it did not
/// hold, so an `eventually` block waiting for them does not pass on a projection that has not
/// caught up.
///
/// Refuses where no view observes the whole row. Subject-fact selection uses
/// [`observe_published`], which does not (beyond10x/ess#496); this strict form is kept for the
/// related-row guards, which take the observation only where there is one.
pub(super) fn observe_fields(
    ir: &EssIr,
    entity: &EntityHandle,
    fields: &BTreeSet<String>,
    arrangement: &Arrangement,
) -> Result<(Vec<ScenarioStep>, ViewRef), RefusalCause> {
    let label = fields.iter().cloned().collect::<Vec<_>>().join(",");
    let row = expected_row(ir, entity, fields, arrangement)?;
    let view = observer(ir, entity, fields, Reading::Settling).ok_or_else(|| {
        missing(
            entity,
            &label,
            "subject fact selection requires an immediate unfiltered identity/state/fact view, \
             or an `eventual` one it waits for, and no view projects them",
        )
    })?;
    Ok(required(view, row))
}

/// What [`observe_published`] observed of an arranged row.
pub(super) struct Observed {
    /// The steps requiring the row, or none where no view publishes it.
    steps: Vec<ScenarioStep>,
    /// The view they read, where they read one.
    view: Option<ViewRef>,
    /// The fields named that the view read does not publish, or every one where none is read.
    unobserved: BTreeSet<String>,
}

impl Observed {
    /// The steps, with the view they read added to `source` and the fields they leave out to
    /// `unobserved`.
    pub(super) fn into_steps(
        self,
        source: &mut BTreeSet<EssSemanticRef>,
        unobserved: &mut BTreeSet<String>,
    ) -> Vec<ScenarioStep> {
        source.extend(self.view.map(Into::into));
        unobserved.extend(self.unobserved);
        self.steps
    }

    /// [`Self::into_steps`] onto an arrangement: its steps, its source and its unobserved fields.
    fn onto(self, arrangement: &mut Arrangement) {
        let steps = self.into_steps(&mut arrangement.source, &mut arrangement.unobserved);
        arrangement.steps.extend(steps);
    }
}

/// [`observe_fields`] for subject-fact selection, which does not need a view to run
/// (beyond10x/ess#496).
///
/// The row is arranged through its creating command and the `sets:` mappings the search chose,
/// and the command's outcome, error and events are the scenario's evidence whether or not anything
/// reads the row back. So where a view observes the whole row it is required exactly as
/// [`observe_fields`] requires it, and the scenario keeps its bytes. Where none does, the
/// unfiltered, parameterless view of the entity projecting its identity and publishing the most
/// of the fields named — an immediate one before an `eventual` one, then the first by name — is
/// required to hold what it publishes, and the rest are returned unobserved, for the scenario's
/// [`Note::PartialObservation`](super::Note) to name. With no such view nothing is read and every
/// field named is unobserved: the system the specification models may offer no read of the record
/// at all, and declaring one to satisfy synthesis would make the specification false.
pub(super) fn observe_published(
    ir: &EssIr,
    entity: &EntityHandle,
    fields: &BTreeSet<String>,
    arrangement: &Arrangement,
) -> Result<Observed, RefusalCause> {
    let mut row = expected_row(ir, entity, fields, arrangement)?;
    if let Some(view) = observer(ir, entity, fields, Reading::Settling) {
        let (steps, name) = required(view, row);
        return Ok(Observed {
            steps,
            view: Some(name),
            unobserved: BTreeSet::new(),
        });
    }
    let declared = ir.entity(entity);
    let identity = &declared.identity.name;
    let state_field = declared.state_field();
    let published = |view: &ess_compiler::ir::ResolvedView| -> BTreeSet<String> {
        row.keys()
            .filter(|name| *name != identity)
            .filter(|name| {
                let declared_type = if name.as_str() == EntitySpec::STATE {
                    Some(&state_field.type_ref)
                } else {
                    declared
                        .fields
                        .iter()
                        .find(|field| &field.name == *name)
                        .map(|field| &field.type_ref)
                };
                declared_type.is_some_and(|type_ref| {
                    view.field(name)
                        .is_some_and(|shown| &shown.type_ref == type_ref)
                })
            })
            .cloned()
            .collect()
    };
    let mut best: Option<(&ess_compiler::ir::ResolvedView, BTreeSet<String>)> = None;
    for view in ir.views().values().filter(|view| {
        !view.is_aggregate()
            && view.source == *entity
            && super::paging::read_whole(view)
            && view.filter.is_none()
            && view
                .field(identity)
                .is_some_and(|field| field.type_ref == declared.identity.type_ref)
    }) {
        let shown = published(view);
        let rank = |view: &ess_compiler::ir::ResolvedView, shown: &BTreeSet<String>| {
            (
                shown.iter().filter(|name| fields.contains(*name)).count(),
                view.assertion_style == AssertionStyle::Expect,
            )
        };
        if best
            .as_ref()
            .is_none_or(|(held, kept)| rank(view, &shown) > rank(held, kept))
        {
            best = Some((view, shown));
        }
    }
    let named = |row: &BTreeMap<String, ScenarioValue>| -> BTreeSet<String> {
        row.keys()
            .filter(|name| fields.contains(*name))
            .cloned()
            .collect()
    };
    let Some((view, shown)) = best else {
        return Ok(Observed {
            steps: Vec::new(),
            view: None,
            unobserved: named(&row),
        });
    };
    let unobserved = named(&row)
        .into_iter()
        .filter(|name| !shown.contains(name))
        .collect();
    row.retain(|name, _| name == identity || shown.contains(name));
    let (steps, name) = required(view, row);
    Ok(Observed {
        steps,
        view: Some(name),
        unobserved,
    })
}

/// Require the row a refusal left where it was, through an immediate view only — or `None`.
///
/// Nothing moved, so there is nothing for an `eventually` block to wait for: a projection that
/// has not caught up with a wrong change still shows the arranged row, and the check would pass on
/// exactly the implementation it exists to catch. Where no immediate view projects the identity,
/// the state and the fields named, the unchanged-row check is omitted rather than asserted
/// through an `eventual` one; the scenario still asserts the refusal's outcome, its error and
/// that no event was published. The same reason keeps [`absent`] on immediate views.
fn observe_unchanged(
    ir: &EssIr,
    entity: &EntityHandle,
    fields: &BTreeSet<String>,
    arrangement: &Arrangement,
) -> Result<Option<(Vec<ScenarioStep>, ViewRef)>, RefusalCause> {
    let row = expected_row(ir, entity, fields, arrangement)?;
    Ok(observer(ir, entity, fields, Reading::Immediate).map(|view| required(view, row)))
}

/// The row an observation of the arrangement requires: its identity, its state and every field
/// named at the value the arrangement determined.
fn expected_row(
    ir: &EssIr,
    entity: &EntityHandle,
    fields: &BTreeSet<String>,
    arrangement: &Arrangement,
) -> Result<BTreeMap<String, ScenarioValue>, RefusalCause> {
    let declared = ir.entity(entity);
    let mut row = BTreeMap::from([
        (
            declared.identity.name.clone(),
            ScenarioValue::instance(arrangement.instance.clone()),
        ),
        (
            EntitySpec::STATE.to_owned(),
            ScenarioValue::literal(Node::Text(arrangement.state.to_string())),
        ),
    ]);
    for field in fields {
        // An `Optional` field no writer can have reached holds nothing (beyond10x/ess#239). A row
        // may leave an absent field out or carry it as `null`, and the runner compares a top-level
        // field exactly, so neither form can be required here: the command's answer witnesses it.
        if !arrangement.settled.contains_key(field) && arrangement.unwritten.contains(field) {
            continue;
        }
        let Some(value) = arrangement.settled.get(field) else {
            return Err(missing(
                entity,
                field,
                "subject fact has no determined arrangement value",
            ));
        };
        row.insert(field.clone(), value.value.clone());
    }
    Ok(row)
}

/// The steps requiring `row` of `view`, in the block its consistency decides.
fn required(
    view: &ess_compiler::ir::ResolvedView,
    row: BTreeMap<String, ScenarioValue>,
) -> (Vec<ScenarioStep>, ViewRef) {
    let name = ViewRef::new(view.name.clone());
    let mut steps = Vec::new();
    require(
        view,
        &name,
        BTreeMap::new(),
        ViewExpectation::Contains { fields: row },
        &mut steps,
    );
    (steps, name)
}

/// The absent-subject witness: the command sent once for an identity no row carries.
///
/// The specification declares no outcome for it, so nothing is asserted about the error. What it
/// does say is that a subject-fact branch reads a row that exists: so no declared event is
/// published and no row appears under that identity.
///
/// That no row appears is asserted only through an immediate view: an `eventual` read showing no
/// row proves nothing about one its projection has not caught up with. Where no immediate view
/// projects the identity, the send keeps the assertions that need no view, and no absence is
/// claimed (beyond10x/ess#496).
///
/// On a create-or-update command (ess/25, beyond10x/ess#530) the specification does declare an
/// outcome for that identity: its `unknown_instance:` branch creates the row at step 3 of the
/// precedence order. There is no absence to witness, so the witness is empty; the creation is the
/// existence family's scenario.
pub(super) fn absent(
    ir: &EssIr,
    command: &ResolvedCommand,
    subject: &ResolvedSubject,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Result<(Vec<ScenarioStep>, BTreeSet<EssSemanticRef>), RefusalCause> {
    if super::existence::creates_on_unknown(command) {
        return Ok((Vec::new(), BTreeSet::new()));
    }
    let ResolvedInstance::Supplied { field } = &subject.instance else {
        return Err(RefusalCause::StrategyWithoutGuard {
            strategy: ess_domain::command::TestStrategy::ObserveSubjectFact,
        });
    };
    let input = candidates(ir, command, &[], Distinction::PLAIN)
        .map_err(RefusalCause::NoWitness)?
        .into_iter()
        .next()
        .ok_or_else(|| {
            missing(
                &subject.entity,
                &field.name,
                "the command has no witness input",
            )
        })?;
    let identity = ess_compiler::ir::read_input(&input, &field.name)
        .cloned()
        .ok_or_else(|| {
            missing(
                &subject.entity,
                &field.name,
                "the witness names no identity",
            )
        })?;
    let view = observer(ir, &subject.entity, &BTreeSet::new(), Reading::Immediate);
    let command_ref = CommandRef::new(command.name.clone());
    let mut steps = vec![ScenarioStep::ExecuteCommand {
        caller: std::collections::BTreeMap::new(),
        command: command_ref.clone(),
        actor: actors.get(&command.name).cloned(),
        input: supply(ir, command, &input, None, None, &BTreeMap::new()),
    }];
    let forbidden = not_emitted(ir, &[]);
    for event in &forbidden {
        steps.push(ScenarioStep::ExpectNoEvent {
            event: event.clone(),
        });
    }
    let mut source: BTreeSet<EssSemanticRef> = forbidden.into_iter().map(Into::into).collect();
    source.insert(command_ref.into());
    if let Some(view) = view {
        let name = ViewRef::new(view.name.clone());
        require(
            view,
            &name,
            BTreeMap::new(),
            ViewExpectation::Excludes {
                fields: BTreeMap::from([(
                    ir.entity(&subject.entity).identity.name.clone(),
                    ScenarioValue::literal(identity),
                )]),
            },
            &mut steps,
        );
        source.insert(name.into());
    }
    Ok((steps, source))
}

/// The sends that witness step 2 of the precedence order on a command reading stored fields
/// (beyond10x/ess#454, #455). A plain input refusal — `when:` with an `error:`, naming no subject —
/// answers before the row is looked up, so it is sent for an identity no row carries: with its own
/// witness, and with an input at its overlap with each input refusal declared after it, which it
/// answers first. Each send requires the refusal, its error and no event.
///
/// Nothing for any other branch, nor where the refusal has no plain witness or the identity type
/// has no value no other scenario sends; an input whose guards the fresh identity changes is not
/// sent.
fn unknown_identity_refusal(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    subject: &ResolvedSubject,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> (Vec<ScenarioStep>, BTreeSet<EssSemanticRef>) {
    let mut steps = Vec::new();
    let mut source = BTreeSet::new();
    let plain = super::is_input_guarded_refusal(outcome) && outcome.subject.is_none();
    let (Some(error), Some(own), ResolvedInstance::Supplied { field }) = (
        outcome.error.as_ref().filter(|_| plain),
        when(outcome),
        &subject.instance,
    ) else {
        return (steps, source);
    };
    let Ok(primary) = super::reach(ir, command, outcome, Distinction::PLAIN) else {
        return (steps, source);
    };
    let Ok(identity) = super::fresh_identity(ir, command, &field.name, Some(&primary)) else {
        return (steps, source);
    };
    let mut inputs = vec![primary];
    for input in super::refusal_pair_inputs(ir, command, outcome) {
        if !inputs.contains(&input) {
            inputs.push(input);
        }
    }
    let earlier: Vec<&Predicate> = super::sibling_refusals(ir.format(), command, outcome)
        .filter_map(when)
        .collect();
    let command_ref = CommandRef::new(command.name.clone());
    let branch = OutcomeRef::new(command_ref.clone(), outcome.name.clone());
    let forbidden = not_emitted(ir, &[]);
    for mut input in inputs {
        super::set_at(&mut input, &field.name, Some(identity.clone()));
        let answers = flatten(ir, command, &input).is_ok_and(|facts| {
            decides(&facts, &[own], true).unwrap_or(false)
                && decides(&facts, &earlier, false).unwrap_or(false)
        });
        if !answers {
            continue;
        }
        let supplied = supply(ir, command, &input, None, None, &BTreeMap::new());
        steps.push(ScenarioStep::ExecuteCommand {
            caller: BTreeMap::new(),
            command: command_ref.clone(),
            actor: actors.get(&command.name).cloned(),
            input: supplied.clone(),
        });
        steps.push(ScenarioStep::ExpectOutcome {
            outcome: branch.clone(),
        });
        steps.push(super::expect_error(
            ir,
            outcome,
            error,
            &supplied,
            &BTreeMap::new(),
        ));
        for event in &forbidden {
            steps.push(ScenarioStep::ExpectNoEvent {
                event: event.clone(),
            });
        }
    }
    if !steps.is_empty() {
        source.insert(command_ref.into());
        source.insert(branch.into());
        source.insert(super::ErrorRef::from(error).into());
        source.extend(forbidden.into_iter().map(EssSemanticRef::from));
    }
    (steps, source)
}

/// What a routed branch's scenario observes around the command, beyond the arrangement.
///
/// A branch naming no subject of its own is opened by the [`absent`] witness, and after it the
/// arranged row is required again exactly as it was observed: a refusal changes nothing. A branch
/// that moves or updates the row it read is observed afterwards in the state it arrives at, with
/// the stored fields as the branch left them. Returns the steps that belong after the branch's own
/// assertions; the absent-subject steps are spliced into the arrangement. The [`boundaries`] a
/// default is further witnessed against come last, with the further rows refused on their own under
/// the scenario while it stands (a side of a counter limit, beyond10x/ess#226). A complete refusal
/// reading `state` is then witnessed in each further state it claims ([`claimed_states`]).
pub(super) fn around(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    setup: &mut Setup,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Result<Around, RefusalCause> {
    let ir = models.arrangement;
    // Whether the scenario already arranged the second owner a link comparison names (#193).
    let mut present = reading(command, outcome)
        .and_then(|subject| other_owner(ir, &subject.entity))
        .is_some_and(|(_, other)| setup.bound.values().any(|named| named == &other));
    // Every instance name the arrangement already binds, which no further row may bind again.
    let mut taken = super::bound_instances(&setup.steps);
    taken.extend(setup.instance.iter().cloned());
    let mut refused = Vec::new();
    let (further, source) = boundaries(
        models,
        command,
        outcome,
        actors,
        (&setup.settled, setup.before.as_ref()),
        (&mut present, &mut taken),
        (&setup.steps, &mut refused),
    )?;
    let (overlapping, overlap_source) =
        overlaps(models, command, outcome, actors, (&mut present, &mut taken))?;
    let declared = declared_overlaps(models, command, outcome, actors, (&mut present, &mut taken))?;
    let (mut steps, mut unobserved) =
        around_row(models, command, outcome, actors, setup, supplied)?;
    models.mark(super::caller::InvocationPhase::Act, &mut steps);
    steps.extend(further);
    steps.extend(overlapping);
    steps.extend(declared.steps);
    setup.source.extend(source);
    setup.source.extend(overlap_source);
    setup.source.extend(declared.source);
    unobserved.extend(declared.unobserved);
    let claimed = claimed_states(models, command, outcome, actors, setup, &mut taken);
    steps.extend(claimed.steps);
    setup.source.extend(claimed.source);
    unobserved.extend(claimed.unobserved);
    Ok(Around {
        steps,
        refused,
        unclaimed: claimed.refused,
        unobserved,
        unreached: declared.unreached,
    })
}

/// What [`around`] adds to a branch's run.
pub(super) struct Around {
    /// The later refusals whose guard no bounded row holds together with this refusal's
    /// ([`Declared::unreached`]).
    pub(super) unreached: Vec<OutcomeName>,
    /// The steps that belong after the branch's own assertions.
    pub(super) steps: Vec<ScenarioStep>,
    /// The further rows refused on their own while the scenario stands.
    pub(super) refused: Vec<RefusalCause>,
    /// Why a state a complete refusal claims has no row in its scenario ([`claimed_states`]), one
    /// cause per such state; the scenario stands without it.
    pub(super) unclaimed: Vec<RefusalCause>,
    /// The subject fields a complete refusal's observation could not cover (beyond10x/ess#132),
    /// empty for every other branch.
    pub(super) unobserved: BTreeSet<String>,
}

/// The further rows of [`claimed_states`], or of one of them.
#[derive(Default)]
struct Claimed {
    steps: Vec<ScenarioStep>,
    source: BTreeSet<EssSemanticRef>,
    refused: Vec<RefusalCause>,
    unobserved: BTreeSet<String>,
}

/// The further rows a complete refusal whose predicate reads `state` is witnessed on (ess/23,
/// beyond10x/ess#461): one per declared state, other than the one the scenario's own row rests in,
/// where the predicate with `state` bound alone is not false.
///
/// `state != Active` claims every state but `Active`, and a row in only the first state the search
/// reaches would pass a target that answers the refusal there and accepts the command in every
/// other one. So each such state gets a row of its own, under a name no earlier step binds, arranged
/// there and observed, its complete subject snapshot, and sent an input that selects the refusal on
/// it; the refusal, its error and no event are required, and the subject unchanged. This is the rule
/// the wrong-state family applies to the guarded branches answering a wrong state
/// ([`state_answered_rows`]). A state no bounded arrangement reaches the refusal in is refused under
/// the scenario while it stands, never dropped.
fn claimed_states(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    setup: &Setup,
    taken: &mut BTreeSet<super::InstanceName>,
) -> Claimed {
    let ir = models.arrangement;
    let mut claimed = Claimed::default();
    if !outcome.complete_refusal {
        return claimed;
    }
    let (Some(subject), Some(predicate), Ok(path)) = (
        reading(command, outcome),
        stored(&outcome.condition),
        FactPath::new(EntitySpec::STATE),
    ) else {
        return claimed;
    };
    let entity = &subject.entity;
    if !reads_held_state(ir, entity, &predicate) {
        return claimed;
    }
    let hints = hints(command);
    let command_ref = CommandRef::new(command.name.clone());
    let outcome_ref = OutcomeRef::new(command_ref.clone(), outcome.name.clone());
    // The guarded branches declared before this one: in a state where one of them is selected by
    // the state alone, declaration order answers with it, and this refusal is never taken there.
    let earlier: Vec<Predicate> = guarded(command)
        .take_while(|branch| branch.name != outcome.name)
        .filter_map(|branch| stored(&branch.condition))
        .collect();
    for held in &ir.entity(entity).lifecycle.states {
        if setup.before.as_ref() == Some(held) {
            continue;
        }
        let mut facts = ess_primitives::facts::FactStore::new();
        facts.set_if_absent(
            path.clone(),
            ess_primitives::facts::FactValue::text(held.to_string()),
        );
        if predicate.evaluate(&facts) == Truth::False
            || earlier
                .iter()
                .any(|first| first.evaluate(&facts) == Truth::True)
        {
            continue;
        }
        match claimed_row(models, command, outcome, actors, held, taken, &hints) {
            Ok(row) => {
                claimed.steps.extend(row.steps);
                claimed.source.extend(row.source);
                claimed.source.insert(outcome_ref.clone().into());
                claimed.unobserved.extend(row.unobserved);
            }
            Err(cause) => claimed.refused.push(in_state(cause, entity, held)),
        }
    }
    claimed
}

/// The cause a claimed state's row was not arranged for, naming that state.
fn in_state(cause: RefusalCause, entity: &EntityHandle, held: &super::StateName) -> RefusalCause {
    match cause {
        RefusalCause::GuardUnsatisfiable {
            predicate,
            tried,
            cut,
        } => RefusalCause::GuardUnsatisfiable {
            predicate: format!("{predicate}, on a `{entity}` row held in `{held}`"),
            tried,
            cut,
        },
        other => other,
    }
}

/// One row of [`claimed_states`], resting in `held`.
fn claimed_row(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    held: &super::StateName,
    taken: &mut BTreeSet<super::InstanceName>,
    hints: &[Predicate],
) -> Result<Claimed, RefusalCause> {
    let ir = models.arrangement;
    let subject = reading(command, outcome).ok_or(RefusalCause::StrategyWithoutGuard {
        strategy: outcome.test_strategy,
    })?;
    let entity = &subject.entity;
    let predicate = stored(&outcome.condition).ok_or(RefusalCause::StrategyWithoutGuard {
        strategy: outcome.test_strategy,
    })?;
    let (mut arrangement, input) =
        search_unbound(ir, entity, actors, hints, 1, "state", taken, |node| {
            if &node.state != held {
                return Ok(None);
            }
            reach_at(ir, command, outcome, entity, node)
        })??;
    let input = refused_writes_apart(
        ir,
        command,
        outcome,
        entity,
        &arrangement,
        input,
        Order::Unique,
    );
    taken.extend(super::bound_instances(&arrangement.steps));
    taken.insert(arrangement.instance.clone());
    let mut source = BTreeSet::new();
    let mut unobserved = BTreeSet::new();
    let observed = observe_published(ir, entity, &read_by(ir, entity, &predicate), &arrangement)?
        .into_steps(&mut source, &mut unobserved);
    let preservation = preserve_selected_subject(
        ir,
        subject,
        &Setup {
            instance: Some(arrangement.instance.clone()),
            after: Some(held.clone()),
            settled: arrangement.settled.clone(),
            ..Setup::none()
        },
    )?;
    models.mark(
        super::caller::InvocationPhase::Arrange,
        &mut arrangement.steps,
    );
    source.extend(arrangement.source);
    source.extend(preservation.source);
    unobserved.extend(arrangement.unobserved);
    unobserved.extend(preservation.unobserved);
    let mut steps = arrangement.steps;
    steps.extend(observed);
    steps.extend(preservation.before);
    let command_ref = CommandRef::new(command.name.clone());
    let supplied = supply(
        ir,
        command,
        &input,
        Some(subject),
        Some(&arrangement.instance),
        &BTreeMap::new(),
    );
    let mut act = vec![
        ScenarioStep::ExecuteCommand {
            caller: BTreeMap::new(),
            command: command_ref.clone(),
            actor: actors.get(&command.name).cloned(),
            input: supplied.clone(),
        },
        ScenarioStep::ExpectOutcome {
            outcome: OutcomeRef::new(command_ref, outcome.name.clone()),
        },
    ];
    if let Some(error) = &outcome.error {
        // The row rests in `held`, which `{subject: state}` reads (ess/23).
        let before = super::with_held_state(ir, &arrangement.settled, entity, Some(held));
        act.push(super::expect_error(ir, outcome, error, &supplied, &before));
    }
    for event in not_emitted(ir, &[]) {
        source.insert(event.clone().into());
        act.push(ScenarioStep::ExpectNoEvent { event });
    }
    act.push(ScenarioStep::ExpectNoEvents);
    act.extend(preservation.after);
    models.mark(super::caller::InvocationPhase::Act, &mut act);
    steps.extend(act);
    Ok(Claimed {
        steps: steps.into(),
        source,
        refused: Vec::new(),
        unobserved,
    })
}

/// Whether `outcome` moves or updates the row it names.
fn moves_row(outcome: &ResolvedOutcome) -> bool {
    outcome.subject.as_ref().is_some_and(|own| {
        matches!(
            own.effect,
            ResolvedEffect::Moves { .. } | ResolvedEffect::Updates
        )
    })
}

/// Whether the row after the command differs from the arranged one in its state or in a field
/// named: only then does an `eventually` block after the command wait for something a projection
/// that is behind does not show. A move back to the state it left, or an update writing the values
/// the row already held, is read as a refusal's row is, through [`observe_unchanged`]; the generic
/// view assertion (`view_expectations`) drops its `eventually` block for the same row.
fn leaves_changed(
    before_state: Option<&super::StateName>,
    before: &BTreeMap<String, super::Determined>,
    after: &Arrangement,
    fields: &BTreeSet<String>,
) -> bool {
    before_state.is_some_and(|state| state != &after.state)
        || fields.iter().any(|field| {
            before.get(field).map(|held| &held.value)
                != after.settled.get(field).map(|held| &held.value)
        })
}

fn around_row(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    setup: &mut Setup,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Result<(Vec<ScenarioStep>, BTreeSet<String>), RefusalCause> {
    let ir = models.arrangement;
    let Some(subject) = reading(command, outcome) else {
        return Ok((Vec::new(), BTreeSet::new()));
    };
    // Only for the ess/9 predicate form: an ess/6 `{field, equals}` command keeps the suite it
    // generated before this construct, and its moving branch is observed as it always was.
    let changes = uses_predicate(command) && moves_row(outcome);
    if outcome.subject.is_none() {
        let (mut steps, mut source) = absent(ir, command, subject, actors)?;
        let (refused, refused_source) =
            unknown_identity_refusal(ir, command, outcome, subject, actors);
        steps.extend(refused);
        source.extend(refused_source);
        models.mark(super::caller::InvocationPhase::Act, &mut steps);
        setup.steps.splice(0..0, steps);
        setup.source.extend(source);
    } else if !changes {
        return Ok((Vec::new(), BTreeSet::new()));
    }
    let (Some(instance), Some(state)) = (&setup.instance, &setup.after) else {
        return Ok((Vec::new(), BTreeSet::new()));
    };
    // From ess/23 a refusal selected by the stored row changes nothing on it, in any field
    // (beyond10x/ess#461): the complete subject is snapshot before the command and compared after
    // it, or what the views publish where they cover only part of it (#132), as a wrong-state
    // refusal's is. Below ess/23 the guarded fields alone are required again, as they always were.
    if outcome.complete_refusal && !changes {
        let preservation = preserve_selected_subject(
            ir,
            subject,
            &Setup {
                instance: Some(instance.clone()),
                after: Some(state.clone()),
                settled: setup.settled.clone(),
                ..Setup::none()
            },
        )?;
        setup.steps.extend(preservation.before);
        setup.source.extend(preservation.source);
        let mut steps = vec![ScenarioStep::ExpectNoEvents];
        steps.extend(preservation.after);
        return Ok((steps, preservation.unobserved.into_iter().collect()));
    }
    let mut left = setup.settled.clone();
    if changes {
        absorb(
            &mut left,
            outcome,
            super::settled(ir, outcome, supplied, &setup.settled),
        );
    }
    let fields = guarded_fields(ir, command, &subject.entity)
        .into_iter()
        .filter(|field| left.contains_key(field))
        .collect();
    let arrangement = Arrangement {
        instance: instance.clone(),
        state: state.clone(),
        steps: super::Steps::default(),
        source: BTreeSet::new(),
        settled: left,
        unwritten: BTreeSet::new(),
        unobserved: BTreeSet::new(),
    };
    // A refusal left the row where it was, and only an immediate read can say so.
    if changes && leaves_changed(setup.before.as_ref(), &setup.settled, &arrangement, &fields) {
        let mut unobserved = BTreeSet::new();
        let observed = observe_published(ir, &subject.entity, &fields, &arrangement)?
            .into_steps(&mut setup.source, &mut unobserved);
        return Ok((observed, unobserved));
    }
    let Some((observed, view)) = observe_unchanged(ir, &subject.entity, &fields, &arrangement)?
    else {
        return Ok((Vec::new(), BTreeSet::new()));
    };
    setup.source.insert(view.into());
    Ok((observed, BTreeSet::new()))
}

/// What one further row of [`boundaries`] is (beyond10x/ess#226).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Further {
    /// A row isolating one child of a guard ([`goals_for`]): witnessed as this branch, or adding
    /// none where no bounded row meets it.
    Plain,
    /// One side of a counter limit: witnessed as whichever branch the command answers there.
    Limit,
    /// One side of a counter limit whose nearest value a run holds lies past [`COUNTER_REACH`]:
    /// refused under the scenario with this cause, never searched.
    Past(String),
    /// A row isolating one child of a related guard that no row and input meets under
    /// three-valued comparison, because a predicate it holds reads a path it leaves absent:
    /// neither searched nor refused, and kept so every later row keeps its distinction.
    Unknowable,
}

/// The comparison that holds exactly where `op` does not.
fn negated_op(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Eq => CompareOp::Ne,
        CompareOp::Ne => CompareOp::Eq,
        CompareOp::Lt => CompareOp::Ge,
        CompareOp::Ge => CompareOp::Lt,
        CompareOp::Le => CompareOp::Gt,
        CompareOp::Gt => CompareOp::Le,
    }
}

/// `predicate` with every `not:` pushed down through `all:` and `any:` onto its comparisons of a
/// stored counter with a number literal, each turned into its opposite comparison: `{not: retries <
/// 3}` is `retries >= 3`, so its limit has the rows its positive form has. Any other leaf under a
/// `not:` keeps it. A predicate with no `not:` is returned as it is.
fn positive(
    predicate: &Predicate,
    counters: &BTreeMap<String, Counter>,
    negate: bool,
) -> Predicate {
    match predicate {
        Predicate::Not(inner) => positive(inner, counters, !negate),
        Predicate::All(children) => {
            let children = children
                .iter()
                .map(|child| positive(child, counters, negate))
                .collect();
            if negate {
                Predicate::Any(children)
            } else {
                Predicate::All(children)
            }
        }
        Predicate::Any(children) => {
            let children = children
                .iter()
                .map(|child| positive(child, counters, negate))
                .collect();
            if negate {
                Predicate::All(children)
            } else {
                Predicate::Any(children)
            }
        }
        Predicate::Compare {
            left,
            op,
            right,
            kind,
        } if negate && counter_leaf(predicate, counters).is_some() => Predicate::Compare {
            kind: *kind,
            left: left.clone(),
            op: negated_op(*op),
            right: right.clone(),
        },
        other if negate => Predicate::Not(Box::new(other.clone())),
        other => other.clone(),
    }
}

/// The rows either side of every counter limit in `predicate` (beyond10x/ess#226): for each
/// comparison of a stored counter with a number literal — a top-level conjunct, or a disjunct of a
/// top-level `any:`, once every `not:` is pushed onto its comparisons ([`positive`]) — one row per
/// value at the limit's edge ([`limit_edges`]), the counter pinned at the nearest value a run holds
/// on that side. A side whose nearest value lies past [`COUNTER_REACH`] is [`Further::Past`].
///
/// `holds` picks the side. `true` asks for the rows the comparison decides the predicate on: the
/// comparison held, every other disjunct beside it refuted and every other conjunct held (the
/// guarded branch's own). `false` asks for the rows it is refuted on: the conjunct it sits in
/// refuted — the comparison, or its whole `any:` — and every other conjunct held (the branch
/// answering beside it). `retries >= 3` gives `retries == 3` with it held, or `retries == 2` with
/// it refuted.
pub(super) fn limit_goals(
    counters: &BTreeMap<String, Counter>,
    predicate: &Predicate,
    holds: bool,
) -> Vec<(Goal, Further)> {
    let predicate = positive(predicate, counters, false);
    let mut conjuncts: Vec<&Predicate> = Vec::new();
    let mut pending = vec![&predicate];
    while let Some(next) = pending.pop() {
        match next {
            Predicate::All(children) => pending.extend(children.iter().rev()),
            other => conjuncts.push(other),
        }
    }
    let mut goals: Vec<(Goal, Further)> = Vec::new();
    for (at, conjunct) in conjuncts.iter().enumerate() {
        let rest: Vec<Predicate> = conjuncts
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != at)
            .map(|(_, other)| (*other).clone())
            .collect();
        // Each comparison this conjunct holds, with the disjuncts beside it.
        let disjuncts: Vec<&Predicate> = match conjunct {
            Predicate::Any(children) => children.iter().collect(),
            other => vec![other],
        };
        for (nth, leaf) in disjuncts.iter().enumerate() {
            let Some((field, op, literal)) = counter_leaf(leaf, counters) else {
                continue;
            };
            let Some(counter) = counters.get(&field) else {
                continue;
            };
            let Ok(path) = FactPath::new(&field) else {
                continue;
            };
            for (value, decided, past) in limit_edges(&field, op, literal, counter) {
                if decided != holds {
                    continue;
                }
                let pin = Predicate::Compare {
                    kind: CompareKind::Value,
                    left: Operand::Fact(path.clone()),
                    op: CompareOp::Eq,
                    right: Operand::Literal(ess_primitives::facts::FactValue::Number(value)),
                };
                let mut held = rest.clone();
                let goal = if holds {
                    held.push((*leaf).clone());
                    held.push(pin);
                    let others = disjuncts
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != nth)
                        .map(|(_, other)| (*other).clone())
                        .collect();
                    (others, held)
                } else {
                    held.push(pin);
                    (vec![(*conjunct).clone()], held)
                };
                if !goals.iter().any(|(known, _)| known == &goal) {
                    goals.push((goal, past.map_or(Further::Limit, Further::Past)));
                }
            }
        }
    }
    goals
}

/// The rows either side of each counter limit this branch is witnessed on (beyond10x/ess#226): its
/// own predicate's rows at the limit, and — for the default — each guarded sibling's rows short of
/// it, skipping a row the ordinary witness already is. Each is witnessed as whichever branch the
/// command answers there ([`boundaries`]), so a sibling's side row another guarded sibling answers
/// (`blocked: 3..4` below `over: >= 5`, at `4`) asserts that sibling and never refuses the default.
fn counter_goals(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    witnessed: &BTreeMap<String, super::Determined>,
    witnessed_state: Option<&super::StateName>,
) -> Vec<(Goal, Further)> {
    let counters = counters(ir, entity);
    if counters.is_empty() {
        return Vec::new();
    }
    let default = state_default(outcome);
    let mut goals: Vec<(Goal, Further)> = Vec::new();
    for branch in guarded(command) {
        let Some(predicate) = stored(&branch.condition) else {
            continue;
        };
        let own = branch.name == outcome.name;
        if !own && !default {
            continue;
        }
        for (goal, kind) in limit_goals(&counters, &predicate, own) {
            let truth = |child: &Predicate| {
                row_truth(
                    ir,
                    entity,
                    witnessed,
                    &BTreeSet::new(),
                    witnessed_state,
                    child,
                )
            };
            let met = goal.0.iter().all(|child| truth(child) == Truth::False)
                && goal.1.iter().all(|child| truth(child) == Truth::True);
            if !met && !goals.iter().any(|(known, _)| known == &goal) {
                goals.push((goal, kind));
            }
        }
    }
    goals
}

/// Every further row [`boundaries`] witnesses a branch on — [`goals_for`]'s, then each side of a
/// counter limit ([`counter_goals`]) not already among them — each paired with what it is.
fn further_goals(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    entity: &EntityHandle,
    hints: &[Predicate],
    (witnessed, witnessed_state): (
        &BTreeMap<String, super::Determined>,
        Option<&super::StateName>,
    ),
) -> Vec<(Goal, Further)> {
    let mut goals: Vec<(Goal, Further)> =
        goals_for(ir, outcome, entity, hints, witnessed, witnessed_state)
            .into_iter()
            .map(|goal| (goal, Further::Plain))
            .collect();
    for (goal, kind) in counter_goals(ir, command, outcome, entity, witnessed, witnessed_state) {
        if !goals.iter().any(|(known, _)| known == &goal) {
            goals.push((goal, kind));
        }
    }
    for goal in window_goals(ir, entity, hints) {
        if !goals.iter().any(|(known, _)| known == &goal) {
            goals.push((goal, Further::Plain));
        }
    }
    goals
}

/// One further row per deciding instant of each calendar window a stored-field predicate holds a
/// stored field, or the command's `input.<path>`, to (`docs/design/calendar-window-guards.md`):
/// that field at that instant. A row is kept for the branch it selects, so the inside instants
/// witness the guarded branch and the outside ones its default — an inclusive `to`, an extra or a
/// dropped day, a moved `from` and an ignored offset each decide one of them otherwise.
fn window_goals(ir: &EssIr, entity: &EntityHandle, hints: &[Predicate]) -> Vec<Goal> {
    let declared = ir.entity(entity);
    let mut goals: Vec<Goal> = Vec::new();
    for hint in hints {
        for window in hint.windows() {
            let Some(path) = window.at.fact_path() else {
                continue;
            };
            let stored = path.segments().len() == 1
                && declared
                    .fields
                    .iter()
                    .any(|field| field.name == path.namespace());
            if !stored && input_path(path).is_none() {
                continue;
            }
            for instant in window.deciding_instants() {
                let goal = (
                    Vec::new(),
                    vec![Predicate::compare(
                        Operand::Fact(path.clone()),
                        CompareOp::Eq,
                        Operand::Literal(ess_primitives::facts::FactValue::Text(
                            instant.to_rfc3339(),
                        )),
                    )],
                );
                if !goals.contains(&goal) {
                    goals.push(goal);
                }
            }
        }
    }
    goals
}

/// The refusal for a further row [`boundaries`] did not witness, or `None` where it adds no row.
///
/// `cause` is `None` for a goal past [`MAX_BOUNDARIES`], which was not searched, and otherwise the
/// search's refusal with whether an input naming an arranged owner left the goal undecided. A goal
/// isolating a link comparison is refused where it was not searched or was left undecided
/// (beyond10x/ess#193). A side of a counter limit is refused where it was not searched, where the
/// search went past [`COUNTER_REACH`], or where it stopped for any cause but having left every row
/// it could; one no row the model leaves holds — `retries == 4` beside a refusal at 3 — adds none,
/// as a goal every candidate decided does for every other guard.
fn left_unwitnessed(
    (entity, command, outcome): (&EntityHandle, &ResolvedCommand, &ResolvedOutcome),
    goal: (&[Predicate], &[Predicate]),
    (linked, limit): (bool, bool),
    cause: Option<(&RefusalCause, bool)>,
) -> Option<RefusalCause> {
    match cause {
        None if linked => Some(unreached(entity, command, outcome, goal, None)),
        None if limit => Some(limit_unreached(entity, command, outcome, goal, None)),
        Some((cause, true)) if linked => {
            Some(unreached(entity, command, outcome, goal, Some(cause)))
        }
        Some((cause, _))
            if limit
                && (is_beyond_reach(cause)
                    || !matches!(cause, RefusalCause::GuardUnsatisfiable { .. })) =>
        {
            Some(limit_unreached(entity, command, outcome, goal, Some(cause)))
        }
        _ => None,
    }
}

/// `ESS-SYNTH-003` for a row either side of a counter limit the bounded search did not reach
/// (beyond10x/ess#226): the goal, the branch it is for, and why.
fn limit_unreached(
    entity: &EntityHandle,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    (refuted, held): (&[Predicate], &[Predicate]),
    cause: Option<&RefusalCause>,
) -> RefusalCause {
    let render = |predicates: &[Predicate]| {
        predicates
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (why, tried, cut) = match cause {
        None => (
            "past the most further rows one branch is witnessed on".to_owned(),
            0,
            0,
        ),
        Some(RefusalCause::GuardUnsatisfiable {
            predicate,
            tried,
            cut,
        }) => (predicate.clone(), *tried, *cut),
        Some(other) => (other.to_string(), 0, 0),
    };
    RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "`{entity}` row for `{}/{}` with [{}] false and [{}] true, one side of a stored \
             counter's limit: {why}",
            command.name,
            outcome.name,
            render(refuted),
            render(held),
        ),
        tried,
        cut,
    }
}

/// For every conjunctive stored-field guard, one goal per conjunct: that conjunct refuted and every
/// other one satisfied — skipping a goal the ordinary witness row already meets.
fn conjunct_goals(
    ir: &EssIr,
    entity: &EntityHandle,
    hints: &[Predicate],
    witnessed: &BTreeMap<String, super::Determined>,
    witnessed_state: Option<&super::StateName>,
) -> Vec<Goal> {
    let mut goals = Vec::new();
    for hint in hints {
        if let Predicate::All(conjuncts) = hint {
            goals.extend(isolating(
                ir,
                entity,
                conjuncts,
                false,
                witnessed,
                witnessed_state,
            ));
            // `defined(flag) && flag == true` cannot isolate absence while also holding the
            // comparison true. Keep the independent conjuncts (including command input), omit
            // only comparisons reading this Optional field, and let full branch selection check
            // the resulting row. Present false and absent remain distinct witnesses (#307).
            for child in conjuncts {
                let Predicate::Defined(path) = child else {
                    continue;
                };
                if path.segments().len() != 1
                    || !ir
                        .entity(entity)
                        .fields
                        .iter()
                        .any(|field| field.name == path.namespace() && field.type_ref.is_optional())
                    || row_truth(
                        ir,
                        entity,
                        witnessed,
                        &BTreeSet::new(),
                        witnessed_state,
                        child,
                    ) == Truth::False
                {
                    continue;
                }
                let dependent = |predicate: &&Predicate| {
                    matches!(predicate, Predicate::Compare { .. })
                        && predicate
                            .fact_paths()
                            .iter()
                            .any(|read| read.segments().starts_with(path.segments()))
                };
                if conjuncts.iter().any(|predicate| dependent(&predicate)) {
                    let held = conjuncts
                        .iter()
                        .filter(|predicate| *predicate != child && !dependent(predicate))
                        .cloned()
                        .collect();
                    goals.push((vec![child.clone()], held));
                }
            }
        }
    }
    goals
}

/// The further rows one branch is witnessed on: the default's, one per conjunct of a guarded
/// sibling; a guarded branch's own, one per disjunct of its predicate (beyond10x/ess#155).
fn goals_for(
    ir: &EssIr,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    hints: &[Predicate],
    witnessed: &BTreeMap<String, super::Determined>,
    witnessed_state: Option<&super::StateName>,
) -> Vec<Goal> {
    if state_default(outcome) {
        if outcome.subject.is_none() {
            return Vec::new();
        }
        return conjunct_goals(ir, entity, hints, witnessed, witnessed_state);
    }
    stored(&outcome.condition)
        .map(|own| disjunct_goals(ir, entity, &own, witnessed, witnessed_state))
        .unwrap_or_default()
}

/// One row a further witness is arranged on: every predicate of the first list false on it, every
/// one of the second true.
pub(super) type Goal = (Vec<Predicate>, Vec<Predicate>);

/// For a disjunctive stored-field guard of the branch itself — its predicate an `any`, or an `any`
/// among its top-level conjuncts — one goal per disjunct: that disjunct satisfied and every other one
/// refuted, with the guard's remaining conjuncts satisfied (beyond10x/ess#155). A row satisfying
/// every disjunct at once is also a row of the `all` a connective mutant writes.
fn disjunct_goals(
    ir: &EssIr,
    entity: &EntityHandle,
    own: &Predicate,
    witnessed: &BTreeMap<String, super::Determined>,
    witnessed_state: Option<&super::StateName>,
) -> Vec<Goal> {
    let conjuncts: Vec<&Predicate> = match own {
        Predicate::All(children) => children.iter().collect(),
        other => vec![other],
    };
    let mut goals = Vec::new();
    for (at, conjunct) in conjuncts.iter().enumerate() {
        let Predicate::Any(disjuncts) = conjunct else {
            continue;
        };
        let rest: Vec<Predicate> = conjuncts
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != at)
            .map(|(_, other)| (*other).clone())
            .collect();
        for (refuted, mut held) in
            isolating(ir, entity, disjuncts, true, witnessed, witnessed_state)
        {
            held.extend(rest.iter().cloned());
            goals.push((refuted, held));
        }
    }
    goals
}

/// One goal per child of a connective with two or more children: that child `alone` (true for a
/// disjunct, false for a conjunct) and every other the opposite — skipping a goal the ordinary
/// witness row already meets, because a second copy proves nothing more.
fn isolating(
    ir: &EssIr,
    entity: &EntityHandle,
    children: &[Predicate],
    alone: bool,
    witnessed: &BTreeMap<String, super::Determined>,
    witnessed_state: Option<&super::StateName>,
) -> Vec<Goal> {
    if children.len() < 2 {
        return Vec::new();
    }
    let wanted = |value: bool| if value { Truth::True } else { Truth::False };
    let mut goals = Vec::new();
    for index in 0..children.len() {
        if children.iter().enumerate().all(|(other, child)| {
            row_truth(
                ir,
                entity,
                witnessed,
                &BTreeSet::new(),
                witnessed_state,
                child,
            ) == wanted((other == index) == alone)
        }) {
            continue;
        }
        let (mut falses, mut trues) = (Vec::new(), Vec::new());
        for (other, child) in children.iter().enumerate() {
            if (other == index) == alone {
                trues.push(child.clone());
            } else {
                falses.push(child.clone());
            }
        }
        goals.push((falses, trues));
    }
    goals
}

/// The most further rows the default of one command is witnessed against.
const MAX_BOUNDARIES: usize = 8;

/// `input` as a further row of [`boundaries`] sends it, where `command` also reads a related row
/// through its input: with every such reference left out, so no row is read and no `when_related`
/// branch is selected, as the interpreter reads an absent Optional reference. A further row arranges
/// no related row, and a reference it sent would name none, so the branch over a missing row
/// answered instead of the one the boundary expects. `None` where a reference is required; `input`
/// unchanged for a command reading no related row, or one through a stored field.
fn no_related_row(
    ir: &EssIr,
    command: &ResolvedCommand,
    mut input: BTreeMap<String, Node>,
) -> Option<BTreeMap<String, Node>> {
    let rows = super::related_guard::rows(command);
    if !super::related_guard::uses(command)
        || rows
            .iter()
            .any(|(via, _)| !matches!(via, ess_compiler::ir::ResolvedRelatedVia::Input { .. }))
    {
        return Some(input);
    }
    if !super::related_guard::optional(command) {
        return None;
    }
    for (via, _) in rows {
        let field = via.field();
        let left_out = super::optional_prefixes(ir, command, field)
            .into_iter()
            .next()
            .unwrap_or_else(|| field.to_owned());
        super::set_at(&mut input, &left_out, None);
    }
    Some(input)
}

/// Further rows the default branch is witnessed against, one per conjunct of a guarded sibling.
///
/// One row refuting a conjunctive guard shows only that *some* conjunct is read: `Express` at
/// `20` refutes `service == Express and weight_kg > 20` through the weight, and an implementation
/// refusing every parcel over 20 kg, whatever its service, passes it. So for each sibling whose
/// stored-field predicate is a conjunction of two or more conjuncts, the default is witnessed once
/// more per conjunct on a row that refutes **exactly that one** and satisfies the rest — `Standard`
/// at `21`, `Express` at `20` — each on its own instance. Bounded by [`MAX_BOUNDARIES`]; a conjunct
/// no bounded arrangement refutes alone adds no row, because the ordinary witness still stands.
///
/// The ess/9 predicate form only: an ess/6 `{field, equals}` guard is one leaf, and its suites keep
/// their bytes.
///
/// A goal holding a link comparison ([`compares_link`]) is decided with the input bound, over
/// [`linked_inputs`], and sent the owners that input names ([`bind_links`]) (beyond10x/ess#193).
/// The branch is refused with `ESS-SYNTH-003` naming the goal where the goal lies past
/// [`MAX_BOUNDARIES`], or where the bounded search did not reach it and an input naming an arranged
/// owner left it undecided: the search could not say whether a row meets it. A goal every
/// candidate decided and no bounded row meets adds no row, as for every other guard.
///
/// A side of a counter limit ([`Further::Limit`], beyond10x/ess#226) is sent as whichever branch
/// the command answers on its row, and one [`left_unwitnessed`] refuses — or whose nearest value
/// lies past the search's reach ([`Further::Past`]) — is pushed onto `refused`: that row alone is
/// refused, under the scenario, and the branch's own witness stands.
#[allow(clippy::too_many_lines)]
pub(super) fn boundaries(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (witnessed, witnessed_state): (
        &BTreeMap<String, super::Determined>,
        Option<&super::StateName>,
    ),
    (present, taken): (&mut bool, &mut BTreeSet<super::InstanceName>),
    (known, refused): (&[ScenarioStep], &mut Vec<RefusalCause>),
) -> Result<(Vec<ScenarioStep>, BTreeSet<EssSemanticRef>), RefusalCause> {
    let ir = models.arrangement;
    let mut steps = Vec::new();
    let mut source = BTreeSet::new();
    // A branch naming no subject of its own — a refusal — reads the row its siblings name.
    let Some(read) = reading(command, outcome) else {
        return Ok((steps, source));
    };
    if !uses_predicate(command) {
        return Ok((steps, source));
    }
    let entity = &read.entity;
    let hints = with_calls(ir, command, hints(command));
    let fields = read_fields(ir, entity, &hints);
    let goals = further_goals(
        ir,
        (command, outcome),
        entity,
        &hints,
        (witnessed, witnessed_state),
    );
    let command_ref = CommandRef::new(command.name.clone());
    let outcome_ref = OutcomeRef::new(command_ref.clone(), outcome.name.clone());
    // A boundary may isolate a stored flag while holding an input conjunct true. Decide the
    // complete goal with that input bound, including ordinary scalar inputs, not only links.
    // `selects` reads every branch, so a goal can also read input through a sibling.
    let decided_with_input = !links(ir, command, entity).is_empty()
        || hints.iter().any(|hint| reads_input(ir, entity, hint));
    let mut rows = 0;
    // The absent-row witness a branch naming no subject of its own is opened with: a literal
    // identity the scenario sends, which no seeded row may carry (beyond10x/ess#413).
    let opened = if models.seeds.is_empty() || outcome.subject.is_some() {
        Vec::new()
    } else {
        absent(ir, command, read, actors).map_or_else(|_| Vec::new(), |(opened, _)| opened)
    };
    // A calendar window's further row is a stored field at one instant: the search is steered to it
    // by that instant, which the guard's own candidates need not reach.
    let windowed = window_goals(ir, entity, &hints);
    for ((refuted, held), kind) in goals {
        let steered: Vec<Predicate>;
        let hints: &[Predicate] = if windowed.contains(&(refuted.clone(), held.clone())) {
            steered = hints.iter().chain(&held).cloned().collect();
            &steered
        } else {
            &hints
        };
        let limit = kind != Further::Plain;
        let linked = compares_link(
            ir,
            command,
            entity,
            &refuted.iter().chain(&held).cloned().collect::<Vec<_>>(),
        );
        let undecided = std::cell::Cell::new(false);
        let mut decide = |node: &Arrangement| {
            if !decided_with_input {
                let truth = |predicate: &Predicate| {
                    row_truth(
                        ir,
                        entity,
                        &node.settled,
                        &node.unwritten,
                        Some(&node.state),
                        predicate,
                    )
                };
                if refuted.iter().any(|child| truth(child) != Truth::False)
                    || held.iter().any(|child| truth(child) != Truth::True)
                {
                    return Ok(None);
                }
                let found = if limit {
                    answer_at(ir, command, entity, node)?
                } else {
                    reach_at(ir, command, outcome, entity, node)?.map(|input| (input, outcome))
                };
                let Some((input, answering)) = found else {
                    return Ok(None);
                };
                let Some(sent) = no_related_row(ir, command, input) else {
                    return Ok(None);
                };
                let still = selects(ir, command, entity, node, &sent, Order::Unique)?;
                return Ok(still
                    .is_some_and(|branch| branch.name == answering.name)
                    .then_some((sent, answering)));
            }
            let mut unsure = undecided.get();
            let inputs = linked_inputs(ir, command, entity, node)?
                .into_iter()
                .filter_map(|input| no_related_row(ir, command, input))
                .collect();
            let found = goal_input(
                ir,
                (command, outcome),
                (entity, node),
                (inputs, &|_| Ok(true)),
                (&refuted, &held),
                &mut unsure,
            );
            // Kept whatever the goal answered, as the flag it replaces was.
            undecided.set(unsure);
            Ok(found?.map(|input| (input, outcome)))
        };
        // A side of a counter limit whose nearest value lies past the search's reach is not
        // searched; an explicitly admitted seed row is offered before it is refused (#413).
        if let Further::Past(why) = &kind {
            let refusal = limit_unreached(
                entity,
                command,
                outcome,
                (&refuted, &held),
                Some(&RefusalCause::GuardUnsatisfiable {
                    predicate: why.clone(),
                    tried: 0,
                    cut: 0,
                }),
            );
            // Past the bound a goal adds no row, seeded or not.
            if rows >= MAX_BOUNDARIES {
                refused.push(refusal);
                continue;
            }
            let known = [known, &opened, &steps].concat();
            match seeded(
                models,
                command,
                (entity, read),
                (&known, &free_instance(ir, entity, rows + 1, taken), 0),
                &mut decide,
            ) {
                Ok((arrangement, (input, answering))) => {
                    rows += 1;
                    if answering.name != outcome.name {
                        source.insert(
                            OutcomeRef::new(command_ref.clone(), answering.name.clone()).into(),
                        );
                    }
                    send_for_row(
                        models,
                        command,
                        answering,
                        actors,
                        (read, &fields),
                        arrangement,
                        (&input, (&mut *present, &mut *taken)),
                        (&mut steps, &mut source),
                    )?;
                }
                Err(notes) => refused.push(annotated(refusal, &notes)),
            }
            continue;
        }
        if rows >= MAX_BOUNDARIES {
            // Past the bound a goal adds no row; one isolating a link comparison was not searched,
            // so whether a row meets it is unknown, and it is refused rather than left unwitnessed.
            match left_unwitnessed(
                (entity, command, outcome),
                (&refuted, &held),
                (linked, limit),
                None,
            ) {
                Some(refusal) if limit => refused.push(refusal),
                Some(refusal) => return Err(refusal),
                None => {}
            }
            continue;
        }
        let found = search_unbound(
            ir,
            entity,
            actors,
            hints,
            rows + 1,
            "boundary",
            taken,
            &mut decide,
        )?;
        let (arrangement, (input, answering)) = match found {
            Ok(found) => found,
            Err(cause) => {
                // A side of a counter limit is refused on its own; any other goal refuses the
                // branch. Only a side actually refused is offered an explicitly admitted seed row.
                match left_unwitnessed(
                    (entity, command, outcome),
                    (&refuted, &held),
                    (linked, limit),
                    Some((&cause, undecided.get())),
                ) {
                    Some(refusal) if limit => {
                        let known = [known, &opened, &steps].concat();
                        match seeded(
                            models,
                            command,
                            (entity, read),
                            (
                                &known,
                                &free_instance(ir, entity, rows + 1, taken),
                                spent(&cause),
                            ),
                            &mut decide,
                        ) {
                            Ok(found) => found,
                            Err(notes) => {
                                refused.push(annotated(refusal, &notes));
                                continue;
                            }
                        }
                    }
                    Some(refusal) => return Err(refusal),
                    None => continue,
                }
            }
        };
        rows += 1;
        if answering.name != outcome.name {
            source.insert(OutcomeRef::new(command_ref.clone(), answering.name.clone()).into());
        }
        send_for_row(
            models,
            command,
            answering,
            actors,
            (read, &fields),
            arrangement,
            (&input, (&mut *present, &mut *taken)),
            (&mut steps, &mut source),
        )?;
    }
    if rows > 0 {
        source.insert(command_ref.into());
        source.insert(outcome_ref.into());
    }
    Ok((steps, source))
}

/// An input and the branch it is answered with.
type Answer<'a> = (BTreeMap<String, Node>, &'a ResolvedOutcome);

/// The first input and the branch it selects for the row `arrangement` holds, of every branch this
/// strategy arranges: the branch a further row asserts where it is one side of a counter limit,
/// whichever answers there (beyond10x/ess#226).
fn answer_at<'a>(
    ir: &EssIr,
    command: &'a ResolvedCommand,
    entity: &EntityHandle,
    arrangement: &Arrangement,
) -> Result<Option<Answer<'a>>, RefusalCause> {
    for input in inputs_for(ir, command, entity, arrangement)? {
        if let Some(branch) = selects(ir, command, entity, arrangement, &input, Order::Unique)?
            .filter(|branch| routes(command, branch))
        {
            return Ok(Some((input, branch)));
        }
    }
    Ok(None)
}

/// Which candidate inputs a further row's search may send at all, before its row is decided.
type Admits<'a> = &'a dyn Fn(&BTreeMap<String, Node>) -> Result<bool, RefusalCause>;

/// The first of `inputs` that `admits` and that sends `outcome` on `node`'s row with every predicate
/// of `refuted` false and every one of `held` true, each decided with that input bound
/// (beyond10x/ess#193). `undecided` is set where an input naming an arranged owner
/// ([`naming_owner`]) left a goal predicate `Unknown` and none decided wrong: the row may be the
/// goal's, and the search could not say.
fn goal_input(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (entity, node): (&EntityHandle, &Arrangement),
    (inputs, admits): (Vec<BTreeMap<String, Node>>, Admits<'_>),
    (refuted, held): (&[Predicate], &[Predicate]),
    undecided: &mut bool,
) -> Result<Option<BTreeMap<String, Node>>, RefusalCause> {
    let naming = naming_owner(ir, command, entity, node, &inputs);
    for (input, names) in inputs.into_iter().zip(naming) {
        if !admits(&input)? {
            continue;
        }
        let truth = |predicate: &Predicate| {
            row_truth_with(
                ir,
                entity,
                &node.settled,
                &node.unwritten,
                Some(&node.state),
                predicate,
                Some((command, &input)),
            )
        };
        let falses: Vec<Truth> = refuted.iter().map(truth).collect();
        let trues: Vec<Truth> = held.iter().map(truth).collect();
        if falses.contains(&Truth::True) || trues.contains(&Truth::False) {
            continue;
        }
        if falses.contains(&Truth::Unknown) || trues.contains(&Truth::Unknown) {
            *undecided |= names;
            continue;
        }
        if selects(ir, command, entity, node, &input, Order::Unique)?
            .is_some_and(|branch| branch.name == outcome.name)
        {
            return Ok(Some(input));
        }
    }
    Ok(None)
}

/// `ESS-SYNTH-003` for a further row a guard comparing a link with an input needs and no bounded
/// arrangement gives (beyond10x/ess#193): the goal, as the predicates that must be false and true
/// on it, and the branch it is for. `cause` is the search's own refusal; `None` where the goal lies
/// past [`MAX_BOUNDARIES`] and was not searched.
fn unreached(
    entity: &EntityHandle,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    (refuted, held): (&[Predicate], &[Predicate]),
    cause: Option<&RefusalCause>,
) -> RefusalCause {
    let (why, tried) = match cause {
        None => ("past the most further rows one branch is witnessed on", 0),
        Some(RefusalCause::GuardUnsatisfiable { tried, .. }) => {
            ("over the rows bounded arrangements left", *tried)
        }
        Some(_) => ("over the rows bounded arrangements left", 0),
    };
    let render = |predicates: &[Predicate]| {
        predicates
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "`{entity}` row for `{}/{}` with [{}] false and [{}] true, a guard comparing the \
             owner link with an input, {why}",
            command.name,
            outcome.name,
            render(refuted),
            render(held),
        ),
        tried,
        cut: cause.map_or(0, RefusalCause::directed_cut),
    }
}

/// The branch sent once more for a further arranged row, with what it requires, and the row
/// observed again afterwards: as the branch left it, or unchanged. The owners a link comparison's
/// input names are arranged and sent first ([`bind_links`], with `present`), and every instance
/// name the row binds is added to `taken`, so no later further row of the scenario binds it again.
#[allow(clippy::too_many_arguments)]
fn send_for_row(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (read, fields): (&ResolvedSubject, &BTreeSet<String>),
    mut arrangement: Arrangement,
    (input, (present, taken)): (
        &BTreeMap<String, Node>,
        (&mut bool, &mut BTreeSet<super::InstanceName>),
    ),
    (steps, source): (&mut Vec<ScenarioStep>, &mut BTreeSet<EssSemanticRef>),
) -> Result<(), RefusalCause> {
    let ir = models.arrangement;
    let entity = &read.entity;
    let bound = &bind_links(
        ir,
        command,
        outcome,
        entity,
        actors,
        &mut arrangement,
        input,
        present,
    )?;
    taken.extend(super::bound_instances(&arrangement.steps));
    let command_ref = CommandRef::new(command.name.clone());
    let outcome_ref = OutcomeRef::new(command_ref.clone(), outcome.name.clone());
    // A further row is observed through the views the branch's own row is (beyond10x/ess#496),
    // over the guarded fields that row's observation already reads, so what no view publishes here
    // the branch's note names already.
    observe_published(ir, entity, fields, &arrangement)?.onto(&mut arrangement);
    models.mark(
        super::caller::InvocationPhase::Arrange,
        &mut arrangement.steps,
    );
    steps.append(&mut arrangement.steps);
    source.append(&mut arrangement.source);
    let supplied = supply(
        ir,
        command,
        input,
        Some(read),
        Some(&arrangement.instance),
        bound,
    );
    steps.push(ScenarioStep::ExecuteCommand {
        caller: std::collections::BTreeMap::new(),
        command: command_ref,
        actor: actors.get(&command.name).cloned(),
        input: supplied.clone(),
    });
    let sent = steps.len() - 1;
    models.mark(super::caller::InvocationPhase::Act, &mut steps[sent..]);
    steps.push(ScenarioStep::ExpectOutcome {
        outcome: outcome_ref,
    });
    match &outcome.error {
        Some(error) => steps.push(super::expect_error(
            ir,
            outcome,
            error,
            &supplied,
            // The row as arranged, its held state included (ess/23).
            &super::with_held_state(ir, &arrangement.settled, entity, Some(&arrangement.state)),
        )),
        None => steps.push(ScenarioStep::ExpectNoError),
    }
    // A deleting branch leaves no row to observe: the further row is read back absent, as the
    // branch's own row is (`story:every-witness-reads-back-its-outcome-effect`, beyond10x/ess#581).
    if let Some(deleted) = outcome
        .subject
        .as_ref()
        .filter(|own| own.effect == ResolvedEffect::Deletes)
    {
        steps.extend(super::absence_reads(
            ir,
            deleted,
            Some(&arrangement.instance),
            source,
        ));
        return Ok(());
    }
    let held = (arrangement.state.clone(), arrangement.settled.clone());
    let mut left = arrangement.settled.clone();
    absorb(
        &mut left,
        outcome,
        super::settled(
            ir,
            outcome,
            &supplied,
            &super::with_held_state(ir, &arrangement.settled, entity, Some(&arrangement.state)),
        ),
    );
    if let Some(transition) = outcome
        .subject
        .as_ref()
        .and_then(|own| own.effect.transition())
    {
        arrangement.state = transition.to.clone();
    }
    arrangement.settled = left;
    arrangement.unwritten = super::still_unwritten(&arrangement.unwritten, outcome);
    let kept = fields
        .iter()
        .filter(|field| arrangement.settled.contains_key(*field))
        .cloned()
        .collect();
    if leaves_changed(Some(&held.0), &held.1, &arrangement, &kept) {
        steps.extend(observe_published(ir, entity, &kept, &arrangement)?.steps);
    } else if let Some((after, _)) = observe_unchanged(ir, entity, &kept, &arrangement)? {
        steps.extend(after);
    }
    Ok(())
}

/// Further rows an input-guarded refusal sent for an arranged row is witnessed on where it
/// overlaps an accepting branch (beyond10x/ess#178): one per accepting sibling with an input half,
/// on a row that sibling's stored guard admits, with an input both input guards admit and every
/// other input-guarded refusal refutes. The refusal is required there, and the row is observed
/// unchanged, so a target that reads the accepting branch's guards first fails.
///
/// The row-free half of the rule — a refusal over the identity, and every command reading no
/// stored field — is `overlap_inputs` in the parent module.
fn overlaps(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (present, taken): (&mut bool, &mut BTreeSet<super::InstanceName>),
) -> Result<(Vec<ScenarioStep>, BTreeSet<EssSemanticRef>), RefusalCause> {
    let ir = models.arrangement;
    let mut steps = Vec::new();
    let mut source = BTreeSet::new();
    let Some(own) = super::is_input_guarded_refusal(outcome)
        .then(|| when(outcome))
        .flatten()
    else {
        return Ok((steps, source));
    };
    let Some(read) = reading(command, outcome) else {
        return Ok((steps, source));
    };
    let entity = &read.entity;
    let hints = with_calls(ir, command, hints(command));
    let fields = read_fields(ir, entity, &hints);
    let refusals: Vec<&Predicate> = super::sibling_refusals(ir.format(), command, outcome)
        .filter_map(when)
        .collect();
    // As in `boundaries`: a command comparing a link with an input is decided with the input bound
    // (beyond10x/ess#193). A row of an accepting guard holding that comparison is refused past the
    // bound, or where the bounded search missed it with an input naming an arranged owner leaving
    // it undecided; one every candidate decided and no bounded row meets adds no row.
    let decided_with_input = !links(ir, command, entity).is_empty();
    let mut rows = 0;
    for accepting in &command.outcomes {
        let Some(guard) = super::accepting_input_half(accepting) else {
            continue;
        };
        let row_guard = stored(&accepting.condition);
        let linked = row_guard.as_ref().is_some_and(|predicate| {
            compares_link(ir, command, entity, std::slice::from_ref(predicate))
        });
        if rows >= MAX_BOUNDARIES {
            if linked {
                return Err(unreached(
                    entity,
                    command,
                    outcome,
                    (&[], row_guard.as_slice()),
                    None,
                ));
            }
            continue;
        }
        // Numbered from past every row `boundaries` can arrange, and past every name the scenario
        // already binds, so no instance name is bound twice.
        let mut undecided = false;
        let admits = |input: &BTreeMap<String, Node>| {
            let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
            Ok(decides(&facts, &[own, guard], true)? && decides(&facts, &refusals, false)?)
        };
        let found = search_unbound(
            ir,
            entity,
            actors,
            &hints,
            MAX_BOUNDARIES + rows + 1,
            "overlap",
            taken,
            |node| {
                let inputs = if decided_with_input {
                    linked_inputs(ir, command, entity, node)?
                } else {
                    inputs_for(ir, command, entity, node)?
                };
                goal_input(
                    ir,
                    (command, outcome),
                    (entity, node),
                    (inputs, &admits),
                    (&[], row_guard.as_slice()),
                    &mut undecided,
                )
            },
        )?;
        let (arrangement, input) = match found {
            Ok(found) => found,
            Err(cause) if linked && undecided => {
                return Err(unreached(
                    entity,
                    command,
                    outcome,
                    (&[], row_guard.as_slice()),
                    Some(&cause),
                ));
            }
            Err(_) => continue,
        };
        rows += 1;
        send_for_row(
            models,
            command,
            outcome,
            actors,
            (read, &fields),
            arrangement,
            (&input, (&mut *present, &mut *taken)),
            (&mut steps, &mut source),
        )?;
    }
    if rows > 0 {
        let command_ref = CommandRef::new(command.name.clone());
        source.insert(OutcomeRef::new(command_ref.clone(), outcome.name.clone()).into());
        source.insert(command_ref.into());
    }
    Ok((steps, source))
}

/// Whether no row holds both `first` and `second`, decided only over predicates built from `all`,
/// `any` and `not`, the equality or inequality of a stored field with a literal, and the ordering
/// of a stored field against a number literal.
///
/// Each field is tried at every literal either predicate compares it with and at one value none of
/// them names (a Boolean at both of its values), whatever its declared type admits, so the answer
/// is a statement about a superset of the rows and can only err towards `false`, which a caller
/// reads as "not shown". A number field is tried at each of its literals, between each two of them
/// and beyond the outermost, which reaches every region its comparisons tell apart. Two stored
/// predicates that name different values of one field, as `route == D` and `route == B`, or bound
/// one number field apart, as `quantity < 0` and `quantity > 10`, never hold together, and a pair
/// noted as unreached is then not an overlap to witness.
pub(crate) fn disjoint_on_rows(first: &Predicate, second: &Predicate) -> bool {
    use ess_primitives::facts::{FactStore, FactValue};
    /// The most combinations of values tried.
    const LIMIT: usize = 1 << 12;
    fn plain(predicate: &Predicate, leaves: &mut BTreeMap<FactPath, Vec<FactValue>>) -> bool {
        match predicate {
            Predicate::Always | Predicate::Never => true,
            Predicate::All(children) | Predicate::Any(children) => {
                children.iter().all(|child| plain(child, leaves))
            }
            Predicate::Not(inner) => plain(inner, leaves),
            Predicate::Compare {
                left,
                op,
                right,
                kind: CompareKind::Value,
            } => match (left, right) {
                (Operand::Fact(path), Operand::Literal(value))
                | (Operand::Literal(value), Operand::Fact(path))
                    if matches!(op, CompareOp::Eq | CompareOp::Ne)
                        || matches!(value, FactValue::Number(_)) =>
                {
                    leaves.entry(path.clone()).or_default().push(value.clone());
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }
    let mut leaves = BTreeMap::new();
    if !plain(first, &mut leaves) || !plain(second, &mut leaves) {
        return false;
    }
    let mut domains: Vec<(FactPath, Vec<FactValue>)> = Vec::new();
    for (path, named) in leaves {
        let mut domain: Vec<FactValue> = Vec::new();
        for value in named {
            if !domain.contains(&value) {
                domain.push(value);
            }
        }
        let other = match domain.first() {
            Some(FactValue::Bool(_)) => {
                for value in [true, false] {
                    if !domain.contains(&FactValue::Bool(value)) {
                        domain.push(FactValue::Bool(value));
                    }
                }
                None
            }
            Some(FactValue::Text(_)) => (0..=domain.len())
                .map(|at| FactValue::text(format!("other-{at}")))
                .find(|value| !domain.contains(value)),
            Some(FactValue::Number(_)) => {
                if !number_regions(&mut domain) {
                    return false;
                }
                None
            }
            None => None,
        };
        if domain
            .iter()
            .any(|value| std::mem::discriminant(value) != std::mem::discriminant(&domain[0]))
        {
            return false;
        }
        domain.extend(other);
        domains.push((path, domain));
    }
    let mut combinations: usize = 1;
    for (_, domain) in &domains {
        combinations = match combinations.checked_mul(domain.len()) {
            Some(product) if product <= LIMIT => product,
            _ => return false,
        };
    }
    (0..combinations).all(|mut at| {
        let mut facts = FactStore::new();
        for (path, domain) in &domains {
            facts.set_if_absent(path.clone(), domain[at % domain.len()].clone());
            at /= domain.len();
        }
        !(first.evaluate(&facts) == Truth::True && second.evaluate(&facts) == Truth::True)
    })
}

/// `domain`, numbers, with a value between each two of them and one beyond the outermost on each
/// side: one value of every region the comparisons with its numbers tell apart. False when a region
/// has no value an `f64` can name (a literal at or above 2^53, or two literals one `f64` holds):
/// the regions are then not all tried, so the pair is not called disjoint.
fn number_regions(domain: &mut Vec<ess_primitives::facts::FactValue>) -> bool {
    use ess_primitives::facts::{FactValue, Number};
    let mut points: Vec<Number> = domain.iter().filter_map(FactValue::as_number).collect();
    points.sort();
    points.dedup();
    let (Some(low), Some(high)) = (points.first().copied(), points.last().copied()) else {
        return true;
    };
    let mut candidates: Vec<(f64, Option<Number>, Option<Number>)> = points
        .windows(2)
        .map(|pair| {
            (
                f64::midpoint(pair[0].get(), pair[1].get()),
                Some(pair[0]),
                Some(pair[1]),
            )
        })
        .collect();
    candidates.push((low.get() - 1.0, None, Some(low)));
    candidates.push((high.get() + 1.0, Some(high), None));
    let mut complete = true;
    for (point, above, below) in candidates {
        let Some(value) = FactValue::number(point).ok() else {
            complete = false;
            continue;
        };
        let inside = value.as_number().is_some_and(|number| {
            above.is_none_or(|edge| number > edge) && below.is_none_or(|edge| number < edge)
        });
        if !inside {
            complete = false;
        } else if !domain.contains(&value) {
            domain.push(value);
        }
    }
    complete
}

/// What [`declared_overlaps`] adds to a refusal's run.
#[derive(Default)]
pub(super) struct Declared {
    /// The further sends, one per later refusal whose guard one row holds together with this one's.
    steps: Vec<ScenarioStep>,
    /// What those sends depend on.
    source: BTreeSet<EssSemanticRef>,
    /// The later refusals no bounded row and input holds together with this one, in declaration
    /// order: the pair has no send, and the scenario's note says so.
    pub(super) unreached: Vec<OutcomeName>,
    /// The subject fields a complete refusal's observation of those sends could not cover.
    unobserved: BTreeSet<String>,
}

/// Further rows a refusal its stored guard selects is witnessed on where a refusal declared after
/// it, selected by its own stored guard, holds too (within one precedence step the first declared
/// answers, `docs/design/input-guard-overlap-precedence.md`; `ess/27`, beyond10x/ess#584, and every
/// format below it, beyond10x/ess#472): one per such sibling, on a row and an input both guards
/// hold on. The refusal is required there, so a target that checks the later refusal first fails.
/// A pair no bounded row and input meets adds no row and is returned in [`Declared::unreached`].
fn declared_overlaps(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (present, taken): (&mut bool, &mut BTreeSet<super::InstanceName>),
) -> Result<Declared, RefusalCause> {
    let ir = models.arrangement;
    let mut declared = Declared::default();
    let held_refusal = |branch: &ResolvedOutcome| {
        branch.error.is_some()
            && branch.subject.is_none()
            && matches!(branch.condition, ResolvedCondition::SubjectPredicate { .. })
    };
    if !held_refusal(outcome) {
        return Ok(declared);
    }
    let (Some(own), Some(read)) = (stored(&outcome.condition), reading(command, outcome)) else {
        return Ok(declared);
    };
    let entity = &read.entity;
    let hints = with_calls(ir, command, hints(command));
    let fields = read_fields(ir, entity, &hints);
    let later = command
        .outcomes
        .iter()
        .skip_while(|branch| branch.name != outcome.name)
        .skip(1)
        .filter(|branch| held_refusal(branch));
    let mut rows = 0;
    for sibling in later {
        let Some(theirs) = stored(&sibling.condition) else {
            continue;
        };
        // Two predicates no row holds together overlap nowhere, so there is nothing to witness or
        // to note.
        if disjoint_on_rows(&own, &theirs) {
            continue;
        }
        if rows >= MAX_BOUNDARIES {
            declared.unreached.push(sibling.name.clone());
            continue;
        }
        let both = [own.clone(), theirs];
        let found = search_unbound(
            ir,
            entity,
            actors,
            &hints,
            2 * MAX_BOUNDARIES + rows + 1,
            "declared-overlap",
            taken,
            |node| {
                for input in inputs_for(ir, command, entity, node)? {
                    let holds = both.iter().all(|predicate| {
                        row_truth_with(
                            ir,
                            entity,
                            &node.settled,
                            &node.unwritten,
                            Some(&node.state),
                            predicate,
                            Some((command, &input)),
                        ) == Truth::True
                    });
                    if holds
                        && selects(ir, command, entity, node, &input, Order::Overlap)?
                            .is_some_and(|branch| branch.name == outcome.name)
                    {
                        return Ok(Some(input));
                    }
                }
                Ok(None)
            },
        )?;
        let Ok((arrangement, input)) = found else {
            declared.unreached.push(sibling.name.clone());
            continue;
        };
        rows += 1;
        let held = Setup {
            instance: Some(arrangement.instance.clone()),
            after: Some(arrangement.state.clone()),
            settled: arrangement.settled.clone(),
            ..Setup::none()
        };
        send_for_row(
            models,
            command,
            outcome,
            actors,
            (read, &fields),
            arrangement,
            (&input, (&mut *present, &mut *taken)),
            (&mut declared.steps, &mut declared.source),
        )?;
        // From ess/23 a refusal the stored row selects changes nothing on it in any field
        // (beyond10x/ess#461), on this row as on the branch's own: the complete subject is
        // snapshot before the send and compared after it.
        if outcome.complete_refusal {
            observe_overlap_send(ir, read, &held, &mut declared)?;
        }
    }
    if rows > 0 {
        let command_ref = CommandRef::new(command.name.clone());
        declared
            .source
            .insert(OutcomeRef::new(command_ref.clone(), outcome.name.clone()).into());
        declared.source.insert(command_ref.into());
    }
    Ok(declared)
}

/// The complete subject of the row [`declared_overlaps`] just sent, snapshot before that send and
/// compared after it, as the branch's own row is.
fn observe_overlap_send(
    ir: &EssIr,
    read: &ResolvedSubject,
    held: &Setup,
    declared: &mut Declared,
) -> Result<(), RefusalCause> {
    let preservation = preserve_selected_subject(ir, read, held)?;
    let sent = declared
        .steps
        .iter()
        .rposition(|step| matches!(step, ScenarioStep::ExecuteCommand { .. }))
        .expect("the overlap send is the last command sent");
    declared.steps.splice(sent..sent, preservation.before);
    declared.steps.push(ScenarioStep::ExpectNoEvents);
    declared.steps.extend(preservation.after);
    declared.source.extend(preservation.source);
    declared.unobserved.extend(preservation.unobserved);
    Ok(())
}

pub(super) struct Preservation {
    pub before: Vec<ScenarioStep>,
    pub after: Vec<ScenarioStep>,
    pub source: BTreeSet<EssSemanticRef>,
    /// The subject fields no view let the observation cover, in name order; empty for a complete
    /// one (beyond10x/ess#132).
    pub unobserved: Vec<String>,
}

/// Every declared field must be observed. Unknown generated values are captured from
/// the implementation before the command, never filled from the expected outcome.
pub(super) fn preservation(
    ir: &EssIr,
    outcome: &ResolvedOutcome,
    setup: &Setup,
) -> Result<Preservation, RefusalCause> {
    let subject = outcome
        .subject
        .as_ref()
        .expect("preservation has a subject");
    preserve_subject(ir, subject, setup)
}

pub(super) fn preserve_subject(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
) -> Result<Preservation, RefusalCause> {
    preserve(ir, subject, setup, Observation::Legacy)
}

pub(super) fn preserve_complete_subject(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
) -> Result<Preservation, RefusalCause> {
    preserve(ir, subject, setup, Observation::Complete)
}

/// [`preserve_complete_subject`] for a wrong-state refusal, which falls back to what the declared
/// views publish where no immediate views cover every subject field (beyond10x/ess#132), and
/// names the rest in [`Preservation::unobserved`].
pub(super) fn preserve_refused_subject(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
) -> Result<Preservation, RefusalCause> {
    preserve(ir, subject, setup, Observation::CompleteOrPublished)
}

/// [`preserve_refused_subject`] for a refusal of a command whose branches the stored row selects
/// (beyond10x/ess#496): where no view observes the row at all, nothing is read and every subject
/// field is unobserved, instead of the refusal. The row was arranged through its creating command,
/// so the scenario's outcome, error and events stand as its evidence without a view.
pub(super) fn preserve_selected_subject(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
) -> Result<Preservation, RefusalCause> {
    preserve(ir, subject, setup, Observation::Published)
}

/// How much of the subject a preservation has to observe.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Observation {
    /// Snapshot and comparison over immediate views covering every field (before `ess/7`).
    Legacy,
    /// The complete typed snapshot over immediate views covering every field.
    Complete,
    /// [`Self::Complete`], or else whatever the declared views publish.
    CompleteOrPublished,
    /// [`Self::CompleteOrPublished`], or nothing where no view publishes the row.
    Published,
}

fn preserve(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
    observation: Observation,
) -> Result<Preservation, RefusalCause> {
    let complete = observation != Observation::Legacy;
    let entity = ir.entity(&subject.entity);
    let instance = setup
        .instance
        .as_ref()
        .expect("preservation arranged an existing subject");
    let mut required: BTreeSet<String> = entity
        .fields
        .iter()
        .map(|field| field.name.clone())
        .collect();
    required.insert(entity.identity.name.clone());
    required.insert(EntitySpec::STATE.into());
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut source = BTreeSet::new();
    for view in ir.views().values().filter(|view| {
        !view.is_aggregate()
            && view.source == subject.entity
            && super::paging::read_whole(view)
            && setup.after.as_ref().is_some_and(|state| {
                shows(ir, view, state, &setup.settled, &BTreeMap::new()) == Ok(true)
            })
            && view.assertion_style == AssertionStyle::Expect
            && view
                .field(&entity.identity.name)
                .is_some_and(|field| field.type_ref == entity.identity.type_ref)
    }) {
        let name = ViewRef::new(view.name.clone());
        for field in &view.fields {
            let exact = if field.name == entity.identity.name {
                field.type_ref == entity.identity.type_ref
            } else if field.name == EntitySpec::STATE {
                field.type_ref == entity.state_field().type_ref
            } else {
                entity.fields.iter().any(|declared| {
                    declared.name == field.name && declared.type_ref == field.type_ref
                })
            };
            if exact {
                required.remove(&field.name);
            }
        }
        before.push(ScenarioStep::QueryView {
            view: name.clone(),
            params: BTreeMap::new(),
        });
        let selected = [(
            entity.identity.name.clone(),
            ScenarioValue::instance(instance.clone()),
        )]
        .into_iter()
        .collect();
        before.push(if complete {
            let shape = crate::subject::SubjectShape::of(ir, view, &entity.identity.name).map_err(
                |reason| {
                    RefusalCause::NoWitness(WitnessGap {
                        path: format!("{name}: {reason}"),
                        type_ref: super::SUBJECT_GAP.into(),
                        reason: "complete subject requires a finite exact typed observer",
                    })
                },
            )?;
            ScenarioStep::SnapshotCompleteSubject {
                view: name.clone(),
                subject: selected,
                shape,
            }
        } else {
            ScenarioStep::SnapshotSubject {
                view: name.clone(),
                subject: selected,
            }
        });
        after.push(ScenarioStep::QueryView {
            view: name.clone(),
            params: BTreeMap::new(),
        });
        after.push(if complete {
            ScenarioStep::ExpectCompleteSubjectUnchanged { view: name.clone() }
        } else {
            ScenarioStep::ExpectSubjectUnchanged { view: name.clone() }
        });
        source.insert(name.into());
    }
    let observed = Preservation {
        before,
        after,
        source,
        unobserved: Vec::new(),
    };
    covered(ir, subject, setup, observation, observed, required)
}

/// The observation, where the immediate views covered every subject field. Where they fall short,
/// a refusal's observation keeps what they and the `eventual` views observe, with the rest named as
/// unobserved (beyond10x/ess#132); anything else — or nothing observing the row at all — refuses,
/// except a refusal the stored row selects, whose observation may be empty, with every subject
/// field named as unobserved (beyond10x/ess#496).
fn covered(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
    observation: Observation,
    mut observed: Preservation,
    mut required: BTreeSet<String>,
) -> Result<Preservation, RefusalCause> {
    if required.is_empty() {
        return Ok(observed);
    }
    if !matches!(
        observation,
        Observation::CompleteOrPublished | Observation::Published
    ) {
        return Err(missing(
            &subject.entity,
            &required.into_iter().collect::<Vec<_>>().join(","),
            "preservation requires immediate identity views covering every subject field",
        ));
    }
    let instance = setup
        .instance
        .as_ref()
        .expect("preservation arranged an existing subject");
    let partial = eventual_observation(ir, subject, setup, instance, &mut required);
    if observed.before.is_empty() && partial.after.is_empty() {
        if observation == Observation::Published {
            // No view reads the row: its identity and state are not fields the note names.
            let entity = ir.entity(&subject.entity);
            required.remove(&entity.identity.name);
            required.remove(EntitySpec::STATE);
            observed.unobserved = required.into_iter().collect();
            return Ok(observed);
        }
        return Err(missing(
            &subject.entity,
            &required.into_iter().collect::<Vec<_>>().join(","),
            "a refused subject is observed through a view of the entity projecting its \
             identity, and none shows this row",
        ));
    }
    observed.after.extend(partial.after);
    observed.source.extend(partial.source);
    observed.unobserved = required.into_iter().collect();
    Ok(observed)
}

/// A complete refusal's observation where no set of immediate views covers every subject field
/// (beyond10x/ess#132): the fields the declared views do publish, each required after the refusal
/// to hold what the arrangement left there.
///
/// An `eventual` identity/state view is the honest declaration for an entity whose other fields the
/// implementation cannot read back, and requiring a view that claims a consistent store of every
/// field would make the specification false. So each `eventual` view that shows the arranged row is
/// required, in its own block, to hold that row with its identity, its state and every field the
/// arrangement settled and the view projects at the entity's type — and nothing more, so the
/// scenario's own steps record exactly which part of the subject was observed. The immediate views
/// that did qualify keep their complete snapshot and comparison beside it. Empty where no eventual
/// view shows the row; with no immediate view either there is nothing to observe, and the caller's
/// refusal stands.
///
/// What an `eventual` read proves is weaker, and [`Note::PartialObservation`](super::Note) says so:
/// a refusal leaves the row where it was, so there is no later state to poll for, and a projection
/// that has not yet caught up with a wrong change still shows the arranged row on its first read.
/// The check catches a wrong change the projection has already applied, and nothing sooner.
fn eventual_observation(
    ir: &EssIr,
    subject: &ResolvedSubject,
    setup: &Setup,
    instance: &super::InstanceName,
    unobserved: &mut BTreeSet<String>,
) -> Preservation {
    let entity = ir.entity(&subject.entity);
    let mut after = Vec::new();
    let mut source = BTreeSet::new();
    let Some(state) = setup.after.as_ref() else {
        return Preservation {
            before: Vec::new(),
            after,
            source,
            unobserved: Vec::new(),
        };
    };
    for view in ir.views().values().filter(|view| {
        !view.is_aggregate()
            && view.source == subject.entity
            && super::paging::read_whole(view)
            && view.assertion_style == AssertionStyle::Eventually
            && shows(ir, view, state, &setup.settled, &BTreeMap::new()) == Ok(true)
            && view
                .field(&entity.identity.name)
                .is_some_and(|field| field.type_ref == entity.identity.type_ref)
    }) {
        let mut row = BTreeMap::from([(
            entity.identity.name.clone(),
            ScenarioValue::instance(instance.clone()),
        )]);
        if view
            .field(EntitySpec::STATE)
            .is_some_and(|field| field.type_ref == entity.state_field().type_ref)
        {
            row.insert(
                EntitySpec::STATE.to_owned(),
                ScenarioValue::literal(Node::Text(state.to_string())),
            );
        }
        for field in &view.fields {
            let Some(determined) = setup.settled.get(&field.name) else {
                continue;
            };
            if determined.type_ref == field.type_ref
                && entity
                    .fields
                    .iter()
                    .any(|declared| declared.name == field.name)
            {
                row.insert(field.name.clone(), determined.value.clone());
            }
        }
        for observed in row.keys() {
            unobserved.remove(observed);
        }
        let name = ViewRef::new(view.name.clone());
        require(
            view,
            &name,
            BTreeMap::new(),
            ViewExpectation::Contains { fields: row },
            &mut after,
        );
        source.insert(name.into());
    }
    Preservation {
        before: Vec::new(),
        after,
        source,
        unobserved: Vec::new(),
    }
}

// ---- explicit synthesis seeds (beyond10x/ess#413, `docs/design/synthesis-seeds.md`) -----------

/// A seeded arrangement and the input that selects the branch on it, or why each admitted row of
/// the entity could not be offered.
pub(super) type Seeded = Result<(Setup, BTreeMap<String, Node>), Vec<String>>;

/// [`prepare`] from an explicitly admitted seed row, where no bounded arrangement selects the
/// branch: the first eligible row, in admitted order, on which an input grounded from the row
/// itself selects it. The row is established, observed, and then sent the command, exactly as an
/// arranged row is. `Err` carries why rows of the entity could not be offered.
pub(super) fn prepare_seeded(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    ordinary: &RefusalCause,
) -> Result<Seeded, RefusalCause> {
    let ir = models.arrangement;
    let Some(subject) = reading(command, outcome) else {
        return Ok(Err(Vec::new()));
    };
    let entity = &subject.entity;
    let hints = hints(command);
    let fields = read_fields(ir, entity, &hints);
    // The absent-row witness this branch is opened with, where it names no subject of its own.
    let opened = if outcome.subject.is_none() {
        absent(ir, command, subject, actors).map_or_else(|_| Vec::new(), |(opened, _)| opened)
    } else {
        Vec::new()
    };
    let instance = super::instance_name(&ir.entity(entity).name, Distinction::PLAIN);
    let found = seeded(
        models,
        command,
        (entity, subject),
        (&opened, &instance, spent(ordinary)),
        &mut |node: &Arrangement| {
            if let Some(input) = reach_linked(
                ir,
                command,
                outcome,
                entity,
                node,
                &|_, _| true,
                Order::Unique,
            )? {
                return Ok(Some((input, false)));
            }
            if super::is_input_guarded_refusal(outcome) {
                return Ok(
                    refusal_first(ir, command, outcome, entity, node)?.map(|input| (input, true))
                );
            }
            Ok(None)
        },
    );
    let (mut arrangement, (input, before_row)) = match found {
        Ok(found) => found,
        Err(notes) => return Ok(Err(notes)),
    };
    let bound = bind_links(
        ir,
        command,
        outcome,
        entity,
        actors,
        &mut arrangement,
        &input,
        &mut false,
    )?;
    observe_prepared(ir, entity, fields, before_row, &mut arrangement)?;
    let after = match outcome.subject.as_ref().map(|own| &own.effect) {
        Some(ResolvedEffect::Deletes) => None,
        effect => Some(effect.and_then(ResolvedEffect::transition).map_or_else(
            || arrangement.state.clone(),
            |transition| transition.to.clone(),
        )),
    };
    Ok(Ok((
        Setup {
            related_row: BTreeMap::new(),
            steps: arrangement.steps.into(),
            instance: Some(arrangement.instance),
            bound,
            source: arrangement.source,
            after,
            before: Some(arrangement.state),
            settled: arrangement.settled,
            unobserved: arrangement.unobserved,
        },
        input,
    )))
}

/// The rows the bounded search of an obligation visited before it was refused: what its seed
/// attempts leave of the arrangement budget ([`MAX_NODES`]) they share with that search.
pub(super) fn spent(cause: &RefusalCause) -> usize {
    match cause {
        RefusalCause::GuardUnsatisfiable { tried, .. } => *tried,
        _ => 0,
    }
}

/// The first admitted seed row of `entity`, in admitted order, that `goal` accepts, established as
/// `instance` — or why each row of the entity that could not be offered was not. A row the goal
/// merely does not hold adds no note: it answers another obligation. Each row offered to `goal` is
/// one node of the arrangement budget the obligation's own search already `spent` some of; no seed
/// is offered once the budget is gone.
fn seeded<T>(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    (entity, subject): (&EntityHandle, &ResolvedSubject),
    (known, instance, spent): (&[ScenarioStep], &super::InstanceName, usize),
    goal: &mut impl FnMut(&Arrangement) -> Result<Option<T>, RefusalCause>,
) -> Result<(Arrangement, T), Vec<String>> {
    let ir = models.arrangement;
    let declared = EntityRef::from(entity);
    let mut notes = Vec::new();
    let mut budget = MAX_NODES.saturating_sub(spent);
    for seed in models
        .seeds
        .rows()
        .iter()
        .filter(|seed| seed.entity == declared)
    {
        let name = format!("`{}#{}`", seed.source.as_str(), seed.instance);
        let why = seed_unsupported(ir, command, entity, subject)
            .map(str::to_owned)
            .or_else(|| {
                collides(known, &declared, &seed.identity).then(|| {
                    "its identity collides with an identity the scenario already establishes, \
                     sends or observes"
                        .to_owned()
                })
            });
        if let Some(why) = why {
            notes.push(format!("synthesis seed {name} not applied: {why}"));
            continue;
        }
        if budget == 0 {
            notes.push(format!(
                "synthesis seed {name} not applied: the arrangement budget of {MAX_NODES} rows \
                 this obligation shares with its bounded search is spent"
            ));
            break;
        }
        budget -= 1;
        let node = seed_arrangement(ir, entity, seed, instance.clone());
        match goal(&node) {
            Ok(Some(found)) => return Ok((node, found)),
            Ok(None) => {}
            Err(cause) => notes.push(format!("synthesis seed {name} not applied: {cause}")),
        }
    }
    Err(notes)
}

/// Why no seed row can be offered for `command` reading `subject`: a row that belongs to an owner,
/// a command comparing a link to one, or a row the command does not name by an input. Seeds
/// establish one independent row; related and owned arrangements stay ordinary or refused.
fn seed_unsupported(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    subject: &ResolvedSubject,
) -> Option<&'static str> {
    if ir.owner_of(entity).is_some() {
        return Some("the row belongs to an owner, which a seed does not establish");
    }
    if !links(ir, command, entity).is_empty() {
        return Some("the command compares a link to an owner, which a seed does not establish");
    }
    if !matches!(subject.instance, ResolvedInstance::Supplied { .. }) {
        return Some("the command does not name the row it reads by an input");
    }
    None
}

/// Whether `identity` of `entity` is already established by a step the scenario holds, or is sent
/// or observed anywhere in one as a value: a seeded row never shares an identity with another row
/// or an absence witness of the same scenario, and is never renamed to avoid one.
fn collides(known: &[ScenarioStep], entity: &EntityRef, identity: &Node) -> bool {
    fn holds(value: &serde_json::Value, wanted: &serde_json::Value) -> bool {
        value == wanted
            || match value {
                serde_json::Value::Array(items) => items.iter().any(|item| holds(item, wanted)),
                serde_json::Value::Object(members) => {
                    members.values().any(|member| holds(member, wanted))
                }
                _ => false,
            }
    }
    let Ok(wanted) = serde_json::to_value(identity) else {
        return true;
    };
    known.iter().any(|step| match step {
        ScenarioStep::EstablishEntity {
            entity: other,
            identity: held,
            ..
        } => other == entity && held == identity,
        other => serde_json::to_value(other).is_ok_and(|value| holds(&value, &wanted)),
    })
}

/// The row an admitted seed is, as an arrangement: established by one `establish_entity` step,
/// every literal field settled at its declared type, and every Optional field it leaves out absent.
fn seed_arrangement(
    ir: &EssIr,
    entity: &EntityHandle,
    seed: &SeedRecord,
    instance: super::InstanceName,
) -> Arrangement {
    let declared = ir.entity(entity);
    let mut types = BTreeSet::new();
    for field in declared
        .fields
        .iter()
        .chain(std::iter::once(&declared.identity))
    {
        super::reachable_types(ir, &field.type_ref, &mut types);
    }
    let mut source = BTreeSet::from([EssSemanticRef::from(EntityRef::from(entity))]);
    source.extend(types.into_iter().map(EssSemanticRef::from));
    Arrangement {
        instance: instance.clone(),
        state: seed.state.clone(),
        steps: vec![ScenarioStep::EstablishEntity {
            instance,
            entity: seed.entity.clone(),
            identity: seed.identity.clone(),
            fields: seed.fields.clone(),
            state: seed.state.clone(),
        }]
        .into(),
        source,
        settled: declared
            .fields
            .iter()
            .filter_map(|field| {
                seed.fields.get(&field.name).map(|value| {
                    (
                        field.name.clone(),
                        super::Determined {
                            value: ScenarioValue::literal(value.clone()),
                            type_ref: field.type_ref.clone(),
                        },
                    )
                })
            })
            .collect(),
        unwritten: declared
            .fields
            .iter()
            .filter(|field| field.type_ref.is_optional() && !seed.fields.contains_key(&field.name))
            .map(|field| field.name.clone())
            .collect(),
        unobserved: BTreeSet::new(),
    }
}

/// The first further instance name from `first` no step of the scenario binds yet: where a seeded
/// further row is established, numbered as [`search_unbound`] numbers its rows.
fn free_instance(
    ir: &EssIr,
    entity: &EntityHandle,
    first: usize,
    taken: &BTreeSet<super::InstanceName>,
) -> super::InstanceName {
    let name = &ir.entity(entity).name;
    // Of `taken.len() + 1` distinct names, at least one is not taken.
    (first..=first + taken.len())
        .map(|nth| super::instance_name(name, Distinction::further(nth)))
        .find(|instance| !taken.contains(instance))
        .expect("one of more names than are taken is free")
}

/// `refusal`, saying why each admitted seed row of its entity was not applied.
pub(super) fn annotated(refusal: RefusalCause, notes: &[String]) -> RefusalCause {
    match refusal {
        RefusalCause::GuardUnsatisfiable {
            predicate,
            tried,
            cut,
        } if !notes.is_empty() => RefusalCause::GuardUnsatisfiable {
            predicate: format!("{predicate}; {}", notes.join("; ")),
            tried,
            cut,
        },
        other => other,
    }
}

#[cfg(test)]
mod counter413a_arithmetic_completeness {
    use super::{reachable, BTreeSet, Counter, Number};

    fn counter(amounts: &[i64]) -> Counter {
        Counter {
            starts: Some(vec![Number::from(0_i64)]),
            amounts: amounts.iter().copied().map(Number::from).collect(),
        }
    }

    #[test]
    fn max_literal_cannot_drop_the_required_upper_window() {
        let result = reachable(&counter(&[1]), Number::from(i64::MAX));
        assert!(
            result.is_none(),
            "overflowing upper window must be incomplete, not a complete tiny set: {result:?}"
        );
    }

    #[test]
    fn min_literal_cannot_drop_the_required_lower_window() {
        let result = reachable(&counter(&[-1]), Number::from(i64::MIN));
        assert!(
            result.is_none(),
            "overflowing lower window must be incomplete, not a complete tiny set: {result:?}"
        );
    }

    #[test]
    fn representable_windows_with_unrepresentable_padding_remain_incomplete() {
        for (literal, step) in [(i64::MAX - 16, 1), (i64::MIN + 16, -1)] {
            let result = reachable(&counter(&[step]), Number::from(literal));
            assert!(
                result.is_none(),
                "widest-step padding at {literal} must remain checked: {result:?}"
            );
        }
    }

    #[test]
    fn an_unrepresentable_negative_magnitude_cannot_be_omitted_from_the_widest_step() {
        // The positive sibling makes filter_map's silent omission observable: it cannot stand in
        // for the larger negative step whose magnitude does not fit the signed arithmetic.
        let result = reachable(&counter(&[i64::MIN, 1]), Number::from(0_i64));
        assert!(
            result.is_none(),
            "every step's required magnitude must be representable: {result:?}"
        );
    }

    #[test]
    fn finite_two_and_empty_start_completeness_are_unchanged() {
        let result = reachable(&counter(&[1]), Number::from(2_i64));
        let expected: BTreeSet<_> = (0_i64..=19).map(Number::from).collect();
        assert_eq!(result, Some(expected));
        let mut empty = counter(&[i64::MIN, 1]);
        empty.starts = Some(Vec::new());
        assert_eq!(
            reachable(&empty, Number::from(i64::MAX)),
            Some(BTreeSet::new())
        );
    }
}

#[cfg(test)]
mod seed_budget {
    use super::{reading, seeded, spent, Arrangement, RefusalCause, MAX_NODES};
    use crate::authored::Source;
    use crate::synthesize::caller::InvocationModels;
    use crate::synthesize::{AdmittedSeeds, SeedSelection};

    pub(super) const MODEL: &str = "format: ess/20
system: counter
version: v1
domain: counter.model
entities:
  - name: counter.model.Counter
    identity: {name: id, type: Uuid}
    fields:
      - {name: revision, type: Integer}
    lifecycle: {initial: Active, states: [Active], terminal: [Active]}
commands:
  - name: counter.model.Create
    outcomes:
      - name: created
        creates: counter.model.Counter
        instance: id
        sets: {revision: 0}
        emits: [counter.model.Created]
        payload:
          counter.model.Created: {id: {generated: true}}
  - name: counter.model.Authorize
    input:
      - {name: id, type: Uuid}
    outcomes:
      - name: exhausted
        when_subject: {predicate: revision >= 100}
        error: counter.model.Exhausted
      - name: authorized
        updates: counter.model.Counter
        instance: id
        sets: {revision: {increment: 1}}
        emits: [counter.model.Authorized]
        payload:
          counter.model.Authorized: {id: input.id}
errors:
  - {name: counter.model.Exhausted, fields: []}
events:
  - name: counter.model.Created
    fields: [{name: id, type: Uuid}]
  - name: counter.model.Authorized
    fields: [{name: id, type: Uuid}]
views:
  - name: counter.model.Counters
    source: counter.model.Counter
    consistency: read_your_writes
    fields:
      - {name: id, type: Uuid}
      - {name: revision, type: Integer}
";

    const SEED: &str = "type: ess-scenario/2
domain: counter.model
scenario: counter-row
summary: One counter row.
arrange:
  - instance: row
    entity: counter.model.Counter
    setup:
      identity: 00000000-0000-4000-8000-00000000e001
      fields: {revision: 7}
      state: Active
assert:
  - view: counter.model.Counters
    contains: {id: {$instance: row}, revision: 7}
";

    /// Seed attempts share the arrangement budget their obligation's bounded search spent part of
    /// (beyond10x/ess#413, `docs/design/synthesis-seeds.md`): with the budget left, a row is
    /// offered; with it gone, none is, and the refusal says why.
    #[test]
    fn a_seed_attempt_is_one_node_of_the_budget_its_search_spent() {
        use ess_compiler::{resolve::compile, source::SourceMap};
        use ess_domain::{spec::RawSpecFile, system::Source as File, Specification};
        let spec = Specification::assemble([(
            File::new("counter.yaml"),
            RawSpecFile::parse(MODEL).unwrap(),
        )])
        .unwrap_or_else(|errors| panic!("{errors}"));
        let ir = compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"));
        let seeds = AdmittedSeeds::compile(
            &ir,
            &[SeedSelection {
                source: Source::new("row.yaml", SEED),
                instance: crate::InstanceName::new("row").unwrap(),
            }],
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let models = InvocationModels::seeded(&ir, &seeds);
        let command = ir
            .commands()
            .values()
            .find(|command| command.name.to_string() == "counter.model.Authorize")
            .unwrap();
        let outcome = command
            .outcomes
            .iter()
            .find(|outcome| outcome.name.to_string() == "authorized")
            .unwrap();
        let subject = reading(command, outcome).unwrap();
        let instance = crate::InstanceName::new("counter").unwrap();
        let mut offered = 0;
        let mut accept = |_: &Arrangement| -> Result<Option<()>, RefusalCause> {
            offered += 1;
            Ok(Some(()))
        };
        let left = seeded(
            &models,
            command,
            (&subject.entity, subject),
            (&[], &instance, MAX_NODES - 1),
            &mut accept,
        );
        assert!(left.is_ok());
        let spent_all = seeded(
            &models,
            command,
            (&subject.entity, subject),
            (&[], &instance, MAX_NODES),
            &mut accept,
        );
        let Err(notes) = spent_all else {
            panic!("a seed was offered past the budget")
        };
        assert_eq!(offered, 1, "no row is offered once the budget is spent");
        assert!(notes[0].contains("budget"), "{notes:?}");
        assert_eq!(
            spent(&RefusalCause::GuardUnsatisfiable {
                predicate: String::new(),
                tried: 9,
                cut: 0
            }),
            9
        );
    }
}

#[cfg(test)]
mod refusal_cut {
    use super::{reading, refusal_unsatisfied, Predicate};

    /// A subject-row refusal drawn from candidates the guard-directed search cut short at its
    /// bound names the bound, as the plain input search's refusal does; one it did not cut short
    /// does not.
    #[test]
    fn a_subject_row_refusal_the_search_cut_short_names_the_bound() {
        use ess_compiler::{resolve::compile, source::SourceMap};
        use ess_domain::{spec::RawSpecFile, system::Source as File, Specification};
        let spec = Specification::assemble([(
            File::new("counter.yaml"),
            RawSpecFile::parse(super::seed_budget::MODEL).unwrap(),
        )])
        .unwrap_or_else(|errors| panic!("{errors}"));
        let ir = compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"));
        let command = ir
            .commands()
            .values()
            .find(|command| command.name.to_string() == "counter.model.Authorize")
            .unwrap();
        let outcome = command
            .outcomes
            .iter()
            .find(|outcome| outcome.name.to_string() == "authorized")
            .unwrap();
        let entity = &reading(command, outcome).unwrap().entity;
        let guard = Predicate::parse_expression("revision >= 100").expect("a predicate");
        let own = [&guard];
        let refused = |cut| {
            refusal_unsatisfied(entity, (&own, &[], &[]), None, None, None, None, (4, cut))
                .to_string()
        };
        let cut_short = refused(2);
        assert!(
            cut_short.contains("gave up 2 goal(s) at its bound of 1024 steps"),
            "{cut_short}"
        );
        let searched = refused(0);
        assert!(!searched.contains("bound of"), "{searched}");
    }
}
