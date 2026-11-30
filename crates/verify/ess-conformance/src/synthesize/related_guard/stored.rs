//! A `when_related:` guard reading a stored field of the addressed subject (`via: <field>`, source
//! format `ess/22`, beyond10x/ess#304): "a task is completed only once the task its stored
//! `blocked_by` names is done".
//!
//! The command's input names only the subject, so the related row is reached by arranging the row
//! and then pointing the subject's stored field at it. The field is written by the act that
//! created the subject, from that act's input unchanged — the link [`super::super::related`]
//! already reads for a `{related: …}` source — so pointing it is rewriting that act's input:
//!
//! * a present row: the row is searched for as for an input reference, sits between decoys on
//!   which the same request answers otherwise, and the subject's creation names it;
//! * a missing row: the creation names an identity no row carries, beside rows of the entity that
//!   carry others — where the act that writes the field stores an identity unchecked. Where every
//!   writer refuses such an identity before storing it but a branch removes a row of the entity,
//!   the creation names a row that is removed once the subject is arranged (beyond10x/ess#509).
//!   Where neither holds — the proof validation reads from `ess/30` — no run holds such a
//!   reference and the branch is refused as unreachable;
//! * an absent Optional reference: the creation leaves the field out, between rows that would each
//!   refuse the request were the subject to name them.
//!
//! An arranging run of such a command — the move that brings a row along its lifecycle — is sent
//! with the reference left out where that selects its branch ([`step`]), so a row of an entity
//! whose own rows block each other is driven without arranging a second row first.

use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{
    EntityHandle, EssIr, ResolvedCommand, ResolvedEffect, ResolvedOutcome, ResolvedPayloadValue,
};
use ess_domain::name::QualifiedName;
use ess_primitives::node::Node;
use ess_primitives::predicate::Truth;

use super::{
    absent_input, acting, block_start, candidates, decides, entity_ref, flatten, input_guard,
    is_absent, observe_read, own_arrangement, predicates, read, row_at, search_rows, selects,
    surround, unarranged, with_row, with_row_where, ActorRef, Arrangement, Distinction, Goal,
    RefusalCause, Setup, OWN,
};
use crate::scenario::{EssSemanticRef, InstanceName, ScenarioStep, ScenarioValue};
use ess_compiler::ir::{ResolvedCondition, ResolvedRelatedTest, ResolvedRelatedVia};

/// The stored field of the addressed subject the command's related guards read, and the entity
/// whose row it names; `None` for a command reading its related row through its input.
pub(in crate::synthesize) fn field(command: &ResolvedCommand) -> Option<(&str, &EntityHandle)> {
    match read(command)? {
        (ResolvedRelatedVia::Subject { field, .. }, entity) => Some((field.as_str(), entity)),
        (ResolvedRelatedVia::Input { .. }, _) => None,
    }
}

/// What the subject's stored reference is pointed at.
enum Link<'a> {
    /// Left out: an Optional reference the subject does not hold.
    Absent,
    /// The row the scenario arranged.
    Row(&'a Arrangement),
    /// An identity no row of the entity carries.
    Fresh(&'a EntityHandle),
}

/// The addressed subject the scenario arranged: the branch's own, or the one the branch acting on
/// an existing row is sent for.
fn subject_of(command: &ResolvedCommand, setup: &Setup) -> Option<InstanceName> {
    setup
        .instance
        .clone()
        .or_else(|| acting(command).and_then(|(_, named)| setup.bound.get(named).cloned()))
}

/// The refusal of a stored reference the arrangement cannot point.
fn unpointed(field: &str, why: &str) -> RefusalCause {
    RefusalCause::GuardUnsatisfiable {
        predicate: format!("the stored `{field}` of the addressed subject: {why}"),
        tried: 0,
        cut: 0,
    }
}

/// Whether `command` refuses, before `writer` stores it, an identity no row carries in `input`: it
/// reads the row that input names through `when_related:` in an `exists: false` branch the
/// precedence plan answers before `writer` (a create-or-update creator answers first and stores it).
fn checks(ir: &EssIr, command: &ResolvedCommand, writer: &ResolvedOutcome, input: &str) -> bool {
    crate::synthesize::precedence::answers_before(ir.format(), command, writer)
        .into_iter()
        .any(|outcome| {
            matches!(
                &outcome.condition,
                ResolvedCondition::Related {
                    via: ResolvedRelatedVia::Input { field, .. },
                    test: ResolvedRelatedTest::Absent,
                    ..
                } if field == input
            )
        })
}

/// Whether `command` reads, before `writer` stores it, the row `input` names together with another
/// input, or another row together with `input`: a `when_related:` predicate over a row named by
/// another input that reads `input.<input>`, or one over the row `input` names that reads any input.
/// A creating act sent with `input` rewritten to name another row is then answered by that guard
/// against rows its own arrangement related to the old value (the clerk filed under one desk, the
/// grant sent for another), and may be refused where the scenario expects it to store the row.
fn relates(ir: &EssIr, command: &ResolvedCommand, writer: &ResolvedOutcome, input: &str) -> bool {
    let reads_input = |predicate: &ess_primitives::predicate::Predicate, any: bool| {
        predicate.fact_paths().into_iter().any(|path| {
            path.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
                && (any || path.segments().get(1).is_some_and(|named| named == input))
        })
    };
    let relating = |via: &ResolvedRelatedVia, predicate: &ess_primitives::predicate::Predicate| {
        let names_input = matches!(via, ResolvedRelatedVia::Input { field, .. } if field == input);
        reads_input(predicate, names_input)
    };
    crate::synthesize::precedence::answers_before(ir.format(), command, writer)
        .into_iter()
        .any(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                via, test, also, ..
            } => {
                matches!(test, ResolvedRelatedTest::Holds { predicate } if relating(via, predicate))
                    || also.iter().any(|row| relating(&row.via, &row.predicate))
            }
            _ => false,
        })
}

/// Whether the act `sent`, creating the subject through `writer`, may be sent with `input` naming
/// `row`: it relates no row to `input` before storing it ([`relates`]), or [`still_taken`] decides
/// every such branch.
fn relinkable(
    ir: &EssIr,
    (command, writer): (&ResolvedCommand, &ResolvedOutcome),
    input: &str,
    row: &Arrangement,
    sent: &ScenarioStep,
) -> bool {
    !relates(ir, command, writer, input) || still_taken(ir, (command, writer), input, row, sent)
}

/// Whether the act `sent` (of `command`, taking `writer`) still takes `writer` once `input` names
/// `row` ([`relates`]): every branch answered before it over the row `input` names is decided not to
/// hold over what `row` holds and the literals the act is sent, and no branch over another row reads
/// `input.<input>`. A party guard (`all: [party_a != input.from, party_b != input.from]`) over a row
/// the caller created with `party_a: {caller: party}`, sent `from` that same party, is decided so.
/// Anything undecided keeps the refusal.
fn still_taken(
    ir: &EssIr,
    (command, writer): (&ResolvedCommand, &ResolvedOutcome),
    input: &str,
    row: &Arrangement,
    sent: &ScenarioStep,
) -> bool {
    let ScenarioStep::ExecuteCommand { input: sent, .. } = sent else {
        return false;
    };
    let literals: BTreeMap<String, Node> = sent
        .iter()
        .filter(|(name, _)| name.as_str() != input)
        .filter_map(|(name, value)| match value {
            ScenarioValue::Literal { value } => Some((name.clone(), value.clone())),
            _ => None,
        })
        .collect();
    let held = held_by(ir, row);
    let reads_input = |predicate: &ess_primitives::predicate::Predicate| {
        predicate.fact_paths().into_iter().any(|path| {
            path.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
                && path.segments().get(1).is_some_and(|named| named == input)
        })
    };
    crate::synthesize::precedence::answers_before(ir.format(), command, writer)
        .into_iter()
        .all(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                via: ResolvedRelatedVia::Input { field, .. },
                entity,
                test,
                also,
                ..
            } if field == input => {
                also.is_empty()
                    && match test {
                        ResolvedRelatedTest::Absent => true,
                        ResolvedRelatedTest::Holds { predicate } => {
                            super::super::subject_fact::row_truth_with(
                                ir,
                                entity,
                                &held,
                                &row.unwritten,
                                Some(&row.state),
                                predicate,
                                Some((command, &literals)),
                            ) == Truth::False
                        }
                    }
            }
            ResolvedCondition::Related { test, also, .. } => {
                !matches!(test, ResolvedRelatedTest::Holds { predicate } if reads_input(predicate))
                    && !also.iter().any(|row| reads_input(&row.predicate))
            }
            _ => true,
        })
}

/// What `row` holds: what its steps settled, and each field its creation wrote from an attribute of
/// the caller it was sent as, where no later act of its arrangement ran.
fn held_by(ir: &EssIr, row: &Arrangement) -> BTreeMap<String, super::super::Determined> {
    let mut held = row.settled.clone();
    let Ok((created, _, creating)) = creation(ir, &row.steps, &row.instance, "") else {
        return held;
    };
    let later = row.steps[created + 1..]
        .iter()
        .any(|step| matches!(step, ScenarioStep::ExecuteCommand { .. }));
    let ScenarioStep::ExecuteCommand { caller, .. } = &row.steps[created] else {
        return held;
    };
    if later {
        return held;
    }
    for set in &creating.sets {
        let ResolvedPayloadValue::CallerAttribute { attribute, .. } = &set.value else {
            continue;
        };
        if set.conversion.is_some() || held.contains_key(&set.target) {
            continue;
        }
        if let Some(value) = caller.get(attribute) {
            held.insert(
                set.target.clone(),
                super::super::Determined {
                    value: ScenarioValue::Literal {
                        value: value.clone(),
                    },
                    type_ref: set.target_type.clone(),
                },
            );
        }
    }
    held
}

/// Why no run holds, in `field` of a `subject` row, an identity no `far` row carries — the proof
/// validation reads from `ess/30` (`ess-domain`'s `command::reference_integrity`,
/// beyond10x/ess#509): every act writing the field stores nothing, the row's own value or an input
/// its command refuses first where no row carries it, and no branch removes a `far` row. `None`
/// where some act stores an identity unchecked or some branch removes a `far` row: a run then
/// holds one.
fn unreachable(
    ir: &EssIr,
    subject: &EntityHandle,
    field: &str,
    far: &EntityHandle,
) -> Option<String> {
    let mut writers = Vec::new();
    for command in ir.commands().values() {
        for outcome in &command.outcomes {
            if removes(outcome, far) {
                return None;
            }
            let own = outcome
                .subject
                .as_ref()
                .is_some_and(|named| named.entity == *subject)
                || outcome
                    .instances
                    .as_ref()
                    .is_some_and(|named| named.entity == *subject);
            let written = outcome
                .sets
                .iter()
                .filter(|_| own)
                .chain(
                    outcome
                        .affects
                        .iter()
                        .filter(|affect| affect.entity == *subject)
                        .flat_map(|affect| &affect.sets),
                )
                .filter(|set| set.target == field);
            let mut checked = false;
            for set in written {
                match &set.value {
                    ResolvedPayloadValue::Cleared | ResolvedPayloadValue::EmptyList => {}
                    ResolvedPayloadValue::SubjectField { field: read, .. }
                        if own && read == field => {}
                    ResolvedPayloadValue::InputField { field: input, .. }
                        if set.conversion.is_none() && checks(ir, command, outcome, input) =>
                    {
                        checked = true;
                    }
                    _ => return None,
                }
            }
            if checked {
                writers.push(format!("`{}/{}`", command.name, outcome.name));
            }
        }
    }
    Some(format!(
        "unreachable: every act writing `{field}` ({}) refuses an identity no row carries before \
         storing it, and no branch removes a `{far}` row, so no run holds one",
        if writers.is_empty() {
            "none".to_owned()
        } else {
            writers.join(", ")
        }
    ))
}

/// Whether `outcome` removes a row of `entity`: its subject, the rows its `instances:` selection
/// names, or an `affects:` entry deleting them.
fn removes(outcome: &ResolvedOutcome, entity: &EntityHandle) -> bool {
    outcome
        .subject
        .as_ref()
        .is_some_and(|named| named.entity == *entity && named.effect == ResolvedEffect::Deletes)
        || outcome
            .instances
            .as_ref()
            .is_some_and(|named| named.entity == *entity && named.effect == ResolvedEffect::Deletes)
        || outcome
            .affects
            .iter()
            .any(|affect| affect.entity == *entity && affect.deletes)
}

/// The step in `steps` that created `instance`, and the command and branch it took.
fn creation<'ir>(
    ir: &'ir EssIr,
    steps: &[ScenarioStep],
    instance: &InstanceName,
    field: &str,
) -> Result<(usize, &'ir ResolvedCommand, &'ir ResolvedOutcome), RefusalCause> {
    let gap = |why: &str| unpointed(field, why);
    let captured = steps
        .iter()
        .position(|step| {
            matches!(step, ScenarioStep::CaptureInstance { instance: named, .. } if named == instance)
        })
        .ok_or_else(|| gap("no step of the arrangement captures the subject"))?;
    let created = steps[..captured]
        .iter()
        .rposition(|step| matches!(step, ScenarioStep::ExecuteCommand { .. }))
        .ok_or_else(|| gap("no act of the arrangement creates the subject"))?;
    let Some(ScenarioStep::ExpectOutcome { outcome: taken }) = steps.get(created + 1) else {
        return Err(gap("the act creating the subject asserts no outcome"));
    };
    let command = ir
        .commands()
        .values()
        .find(|command| super::super::CommandRef::new(command.name.clone()) == taken.command)
        .ok_or_else(|| gap("the act creating the subject names no declared command"))?;
    let creating = command
        .outcomes
        .iter()
        .find(|outcome| outcome.name == taken.outcome)
        .ok_or_else(|| gap("the act creating the subject names no declared outcome"))?;
    Ok((created, command, creating))
}

/// Points the stored `field` of `instance` as `link` says, by rewriting the input of the act in
/// `steps` that created it, and what `settled` says the subject holds there with it; the value
/// that act is now sent, `None` where it leaves the field out.
fn relink(
    ir: &EssIr,
    steps: &mut [ScenarioStep],
    settled: Option<&mut BTreeMap<String, super::super::Determined>>,
    instance: &InstanceName,
    field: &str,
    link: &Link<'_>,
) -> Result<Option<ScenarioValue>, RefusalCause> {
    let gap = |why: &str| unpointed(field, why);
    let (created, command, creating) = creation(ir, steps, instance, field)?;
    let subject = creating
        .subject
        .as_ref()
        .map(|subject| &subject.entity)
        .ok_or_else(|| gap("the act creating the subject names no subject"))?;
    let Some(input) = super::super::related::set_from_input(creating, field) else {
        return relink_copied(
            ir,
            steps,
            settled,
            (created, command, creating),
            field,
            link,
        );
    };
    let input = input.to_owned();
    let declared = command
        .input
        .iter()
        .find(|held| held.name == input)
        .map(|held| held.type_ref.clone())
        .ok_or_else(|| gap("the creating act's input declares no such field"))?;
    let stored = ir
        .entity(subject)
        .fields
        .iter()
        .find(|held| held.name == field)
        .map(|held| held.type_ref.clone())
        .ok_or_else(|| gap("the subject declares no such field"))?;
    let value = match link {
        Link::Absent => {
            if !declared.is_optional() {
                return Err(gap("the act creating the subject requires it"));
            }
            None
        }
        // The creating act may have been arranged against the old value (as its own scenario,
        // where its guards relate rows to it): pointed elsewhere, its own guards would refuse it.
        Link::Row(row) if !relinkable(ir, (command, creating), &input, row, &steps[created]) => {
            return Err(gap(&format!(
                "`{}` relates the row `input.{input}` names to another of its inputs before \
                 storing it, and the arrangement created the subject naming another row",
                command.name
            )));
        }
        Link::Row(row) => Some(ScenarioValue::instance(row.instance.clone())),
        Link::Fresh(far) => {
            if checks(ir, command, creating, &input) {
                return Err(gap(&unreachable(ir, subject, field, far).unwrap_or_else(
                    || {
                        format!(
                            "`{}` refuses an identity no row carries before storing it, and the \
                         arrangement creates the subject through it",
                            command.name
                        )
                    },
                )));
            }
            let fresh = super::super::fresh_identity(ir, command, &input, None)?;
            Some(crate::now_offset::sent(ir, command, &input, &fresh))
        }
    };
    let ScenarioStep::ExecuteCommand { input: sent, .. } = &mut steps[created] else {
        return Err(gap("the act creating the subject is not a command"));
    };
    // Only where the subject still holds what that act sent: no later act of the arrangement
    // wrote the field, so the row the branch reads is the one pointed at here. An optional input
    // the act left out (beyond10x/ess#546) is held as a null copy.
    if let Some(settled) = settled.as_deref() {
        let held = settled.get(field).map(|held| &held.value);
        let kept = match (held, sent.get(&input)) {
            (Some(ScenarioValue::Literal { value: Node::Null }), None) => true,
            (held, sent) => held == sent,
        };
        if !kept {
            return Err(gap("a later act of the arrangement rewrote it"));
        }
    }
    match &value {
        Some(value) => sent.insert(input.clone(), value.clone()),
        None => sent.remove(&input),
    };
    if let Some(settled) = settled {
        match value.clone() {
            Some(value) => {
                settled.insert(
                    field.to_owned(),
                    super::super::Determined {
                        value,
                        type_ref: stored,
                    },
                );
            }
            None => {
                settled.remove(field);
            }
        }
        recopy(ir, creating, &input, link, settled);
    }
    Ok(value)
}

/// Each field the act creating the subject copies through the input it is relinked by
/// (`{related: {via: input.<input>, field: <far>}}`) and `settled` holds, settled as the row `link`
/// points at holds it: the act copies from the row it is now sent naming, so the value it copied
/// from the row it named before no longer holds. A row's identity is its instance, a field no step
/// of the row wrote is `null`, and a field the row did not determine, or no row, leaves it
/// undetermined. A lease copying its workspace's `sharing` kept the old workspace's value after
/// its creation was pointed at a workspace a move's guard selects.
fn recopy(
    ir: &EssIr,
    creating: &ResolvedOutcome,
    input: &str,
    link: &Link<'_>,
    settled: &mut BTreeMap<String, super::super::Determined>,
) {
    for set in creating.sets.iter().filter(|set| set.conversion.is_none()) {
        let ResolvedPayloadValue::RelatedField {
            via: ResolvedRelatedVia::Input { field: via, .. },
            through,
            entity: related,
            field: far,
            ..
        } = &set.value
        else {
            continue;
        };
        if via != input || !through.is_empty() || !settled.contains_key(&set.target) {
            continue;
        }
        let copied = match link {
            Link::Row(row) if ir.entity(related).identity.name == *far => {
                Some(ScenarioValue::instance(row.instance.clone()))
            }
            Link::Row(row) if row.unwritten.contains(far) && !row.settled.contains_key(far) => {
                Some(ScenarioValue::Literal { value: Node::Null })
            }
            Link::Row(row) => row.settled.get(far).map(|held| held.value.clone()),
            Link::Absent | Link::Fresh(_) => None,
        };
        match copied {
            Some(value) => {
                settled.insert(
                    set.target.clone(),
                    super::super::Determined {
                        value,
                        type_ref: set.target_type.clone(),
                    },
                );
            }
            None => {
                settled.remove(&set.target);
            }
        }
    }
}

/// The subject `setup` arranged for `command`, its stored `link` pointed at `row`, a row arranged
/// ahead of it ([`relink`]).
pub(super) fn point(
    ir: &EssIr,
    command: &ResolvedCommand,
    setup: &mut Setup,
    link: &str,
    row: &Arrangement,
) -> Result<(), RefusalCause> {
    let subject = subject_of(command, setup).ok_or_else(unarranged)?;
    if runs(&setup.steps, command) {
        return Err(unpointed(
            link,
            "the subject's arrangement already runs the command that reads it",
        ));
    }
    relink(
        ir,
        &mut setup.steps,
        setup.instance.is_some().then_some(&mut setup.settled),
        &subject,
        link,
        &Link::Row(row),
    )
    .map(|_| ())
}

/// [`relink`] where the act creating the subject copies `field` from a stored field of another row
/// its input names (`{related: {via: input.<x>, field: <far>}}`): that row's own link is pointed
/// as `link` says, through the act in `steps` that created it, which runs earlier, and the subject
/// holds what it copies.
fn relink_copied(
    ir: &EssIr,
    steps: &mut [ScenarioStep],
    settled: Option<&mut BTreeMap<String, super::super::Determined>>,
    (created, command, creating): (usize, &ResolvedCommand, &ResolvedOutcome),
    field: &str,
    link: &Link<'_>,
) -> Result<Option<ScenarioValue>, RefusalCause> {
    let gap = |why: &str| unpointed(field, why);
    let unwritten =
        || gap("the act creating the subject does not write it from its input unchanged");
    let (via, far, stored) = creating
        .sets
        .iter()
        .find_map(|set| match &set.value {
            ResolvedPayloadValue::RelatedField {
                via: ResolvedRelatedVia::Input { field: via, .. },
                through,
                field: far,
                type_ref,
                ..
            } if set.target == field && set.conversion.is_none() && through.is_empty() => {
                Some((via.clone(), far.clone(), type_ref.clone()))
            }
            _ => None,
        })
        .ok_or_else(unwritten)?;
    if matches!(link, Link::Row(_)) && relates(ir, command, creating, &via) {
        return Err(gap(&format!(
            "`{}` relates the row `input.{via}` names to another of its inputs before storing \
             what it copies from it",
            command.name
        )));
    }
    let ScenarioStep::ExecuteCommand { input: sent, .. } = &steps[created] else {
        return Err(gap("the act creating the subject is not a command"));
    };
    let Some(ScenarioValue::Instance { instance: named }) = sent.get(&via) else {
        return Err(gap(&format!(
            "the act creating the subject names the row it copies `{field}` from by no arranged \
             instance"
        )));
    };
    let named = named.clone();
    let (earlier, ..) = creation(ir, steps, &named, &far)?;
    if earlier >= created {
        return Err(unwritten());
    }
    let value = relink(ir, &mut steps[..created], None, &named, &far, link)?;
    if let Some(settled) = settled {
        match value.clone() {
            Some(value) => {
                settled.insert(
                    field.to_owned(),
                    super::super::Determined {
                        value,
                        type_ref: stored,
                    },
                );
            }
            None => {
                settled.remove(field);
            }
        }
    }
    Ok(value)
}

/// An input the command is sent with where the addressed row's existence and held state have
/// answered nothing: one no input-guarded refusal takes, so the stored reference decides.
fn unrefused(
    ir: &EssIr,
    command: &ResolvedCommand,
    distinction: Distinction,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let refusals: Vec<&ess_primitives::predicate::Predicate> = command
        .outcomes
        .iter()
        .filter(|outcome| super::super::is_input_guarded_refusal(outcome))
        .filter_map(input_guard)
        .collect();
    let guards: Vec<_> = command.outcomes.iter().filter_map(input_guard).collect();
    for input in candidates(ir, command, &guards, distinction).map_err(RefusalCause::NoWitness)? {
        let facts = flatten(ir, command, &input).map_err(RefusalCause::WitnessRejected)?;
        let mut refused = false;
        for guard in &refusals {
            refused |= decides(&facts, &[*guard], true)?;
        }
        if !refused {
            return Ok(input);
        }
    }
    Err(unarranged())
}

/// [`super::prepare_at_in`] for a stored reference: the setup, the input, and whether the scenario
/// is unaccompanied (never: a stored reference copies nothing here).
pub(super) fn arranged_at(
    models: &super::super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    goal: Option<&Goal>,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    let link = field(command).ok_or_else(unarranged)?;
    arranged_through(models, command, outcome, actors, (distinction, goal), link)
}

/// [`arranged_at`] through the subject's stored `field` naming an `entity` row: the field the
/// command's guards read, or the link a refusal answered first compares with the input they read
/// the row through, so that row is the one the link names ([`super::compared_with_link`]).
pub(super) fn arranged_through(
    models: &super::super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, goal): (Distinction, Option<&Goal>),
    (field, entity): (&str, &EntityHandle),
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    arranged_through_on(
        models,
        command,
        outcome,
        actors,
        (distinction, goal),
        (field, entity),
        None,
    )
    .map(|(found, _)| found)
}

/// [`arranged_through`], the addressed row arranged as `steer` arranged it where one is given
/// ([`super::steered_subject`]), and what the arrangement left in that row.
#[allow(
    clippy::too_many_lines,
    reason = "one arrangement, read in the order the precedence plan answers its branches"
)]
pub(super) fn arranged_through_on(
    models: &super::super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, goal): (Distinction, Option<&Goal>),
    (field, entity): (&str, &EntityHandle),
    steer: Option<&super::Steer<'_>>,
) -> Result<super::Arranged, RefusalCause> {
    let ir = models.arrangement;
    if goal.is_some() && is_absent(outcome) {
        return Err(unarranged());
    }
    let (mut setup, addressed) = super::own_arrangement_on(
        ir,
        command,
        outcome,
        actors,
        distinction,
        (field, entity),
        &[],
        steer,
    )?;
    let subject = subject_of(command, &setup).ok_or_else(unarranged)?;
    // The subject's own arrangement must not have run this command on it: those runs read the
    // stored reference as it was, and repointing it afterwards would contradict them.
    if runs(&setup.steps, command) {
        return Err(unpointed(
            field,
            "the subject's arrangement already runs the command that reads it",
        ));
    }
    let mut steps = Vec::new();
    // Steps run once the subject is arranged, before the command is sent.
    let mut after = Vec::new();
    let input = if is_absent(outcome) {
        let first = block_start(OWN, distinction);
        let fresh = relink(
            ir,
            &mut setup.steps,
            (setup.instance.is_some() || setup.settled.contains_key(field))
                .then_some(&mut setup.settled),
            &subject,
            field,
            &Link::Fresh(entity),
        );
        let linked = match fresh {
            Ok(linked) => linked,
            Err(fresh) => {
                // Every writer refuses an identity no row carries before storing it: the subject
                // is pointed at a row a branch removes once the subject is arranged
                // (beyond10x/ess#509).
                let (row, removal) = removed(ir, entity, actors, first).ok_or(fresh)?;
                let linked = relink(
                    ir,
                    &mut setup.steps,
                    (setup.instance.is_some() || setup.settled.contains_key(field))
                        .then_some(&mut setup.settled),
                    &subject,
                    field,
                    &Link::Row(&row),
                )?;
                steps.extend(row.steps);
                setup.source.extend(row.source);
                after.extend(removal.steps);
                setup.source.extend(removal.source);
                linked
            }
        };
        decoys(ir, (entity, actors, first), (&mut steps, &mut setup.source));
        let mut input = unrefused(ir, command, distinction)?;
        let link = (ir, command, outcome, field);
        compared_named(link, linked.as_ref(), (&mut input, &mut setup))?;
        super::steered_past(
            ir,
            (command, outcome, entity),
            (steer, addressed.as_ref()),
            None,
            (input, distinction),
        )?
    } else {
        let (row, first, input) = reachable_row(
            ir,
            (command, outcome, actors),
            (entity, &subject, field),
            &setup,
            (distinction, goal),
        )?;
        let input = super::steered_past(
            ir,
            (command, outcome, entity),
            (steer, addressed.as_ref()),
            None,
            (input, distinction),
        )?;
        relink(
            ir,
            &mut setup.steps,
            setup.instance.is_some().then_some(&mut setup.settled),
            &subject,
            field,
            &Link::Row(&row),
        )?;
        // A refusal answered first wherever the link differs from an input: the send names, in
        // that input, the row the subject is now linked to.
        for named in super::compared_with_link(ir, command, outcome, field) {
            setup.bound.insert(named, row.instance.clone());
        }
        let named = ordered(ir, &setup, (entity, &subject, field), &row, &mut after)?;
        surround(
            ir,
            (command, outcome, entity),
            actors,
            (first, &input),
            (&named, &[]),
            (&mut steps, &mut setup.source),
        );
        let observing = if after.is_empty() {
            &mut steps
        } else {
            &mut after
        };
        observe_read(ir, command, entity, &row, observing, &mut setup.source);
        input
    };
    // The related rows go ahead of the subject's own arrangement, whose creation names one.
    std::mem::swap(&mut steps, &mut setup.steps);
    setup.steps.append(&mut steps);
    setup.steps.append(&mut after);
    setup.source.insert(entity_ref(entity));
    Ok(((setup, input, false), addressed))
}

/// Rows of the `entity` beside the block at `first`, each carrying an identity other than the one
/// the subject stores (none for a singleton).
fn decoys(
    ir: &EssIr,
    (entity, actors, first): (&EntityHandle, &BTreeMap<QualifiedName, ActorRef>, usize),
    (steps, source): (&mut Vec<ScenarioStep>, &mut BTreeSet<EssSemanticRef>),
) {
    if super::super::singleton::is_singleton(ir, entity) {
        return;
    }
    for at in [first - 1, first + 1] {
        if let Some(decoy) = row_at(ir, entity, actors, at, &[]) {
            steps.extend(decoy.steps);
            source.extend(decoy.source);
        }
    }
}

/// An input a refusal answered first compares with the subject's stored `field` names what the
/// subject holds there, `linked`: a literal in the input, a row in the send's bindings.
fn compared_named(
    (ir, command, outcome, field): (&EssIr, &ResolvedCommand, &ResolvedOutcome, &str),
    linked: Option<&ScenarioValue>,
    (input, setup): (&mut BTreeMap<String, Node>, &mut Setup),
) -> Result<(), RefusalCause> {
    for named in super::compared_with_link(ir, command, outcome, field) {
        match linked {
            Some(ScenarioValue::Literal { value }) => {
                input.insert(named, value.clone());
            }
            Some(ScenarioValue::Instance { instance }) => {
                setup.bound.insert(named, instance.clone());
            }
            _ => {
                return Err(unpointed(
                    field,
                    "the subject holds no row the send can name",
                ))
            }
        }
    }
    Ok(())
}

/// The related row [`arranged_at`] points the subject at, the distinction it was arranged at and
/// the input: the row [`with_row`] reaches first, unless no order of the subject's arrangement
/// `setup` reaches the branch on it ([`order`]) — a row created straight into the state the branch
/// reads, by a creator the arrangement refuses it from — and another creator's row reaches that
/// state by moves after the arrangement. That row is searched for, and the first row stands, to be
/// refused by [`ordered`], where none is found.
fn reachable_row(
    ir: &EssIr,
    (command, outcome, actors): (
        &ResolvedCommand,
        &ResolvedOutcome,
        &BTreeMap<QualifiedName, ActorRef>,
    ),
    (entity, subject, field): (&EntityHandle, &InstanceName, &str),
    setup: &Setup,
    (distinction, goal): (Distinction, Option<&Goal>),
) -> Result<(Arrangement, usize, BTreeMap<String, Node>), RefusalCause> {
    let search = |admits: &dyn Fn(&Arrangement) -> bool| {
        with_row_where(
            ir,
            command,
            outcome,
            entity,
            actors,
            (OWN, distinction, &[]),
            (None, goal, None),
            (&BTreeMap::new(), &setup.steps, &BTreeMap::new()),
            admits,
        )
    };
    // The subject's arrangement as it runs once its creation names `row`.
    let pointed = |row: &Arrangement| {
        let mut steps = setup.steps.clone();
        let mut settled = setup.settled.clone();
        relink(
            ir,
            &mut steps,
            setup.instance.is_some().then_some(&mut settled),
            subject,
            field,
            &Link::Row(row),
        )
        .map(|_| steps)
    };
    let reaches = |row: &Arrangement| {
        pointed(row).is_ok_and(|steps| order(ir, &steps, (entity, subject, field), row).is_ok())
    };
    let found = search(&|_| true)?;
    if reaches(&found.0) {
        return Ok(found);
    }
    Ok(search(&reaches).unwrap_or(found))
}

/// A row of `entity` where its lifecycle starts, under the further witness `at`, and the steps of
/// a declared deletion that remove it; `None` where no branch addressing such a row deletes it.
fn removed(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
) -> Option<(Arrangement, Arrangement)> {
    let row = row_at(ir, entity, actors, at, &[])?;
    let removal =
        super::super::subject_fact::delete_existing(ir, entity, row.clone(), actors).ok()??;
    Some((row, removal))
}

/// [`super::prepare_absent_in`] for a stored reference: the subject created with the reference left
/// out, after two rows of the entity each selecting a present-related refusal where one is found.
pub(super) fn absent_at(
    models: &super::super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    let ir = models.arrangement;
    let (field, entity) = field(command).ok_or_else(unarranged)?;
    let input = absent_input(ir, command, outcome, distinction)?;
    let mut setup = own_arrangement(
        ir,
        command,
        outcome,
        actors,
        distinction,
        (field, entity),
        &[],
    )?;
    let subject = subject_of(command, &setup).ok_or_else(unarranged)?;
    if runs(&setup.steps, command) {
        return Err(unpointed(
            field,
            "the subject's arrangement already runs the command that reads it",
        ));
    }
    relink(
        ir,
        &mut setup.steps,
        setup.instance.is_some().then_some(&mut setup.settled),
        &subject,
        field,
        &Link::Absent,
    )?;
    let mut steps = Vec::new();
    if !super::super::singleton::is_singleton(ir, entity) {
        let refusing = |node: &Arrangement| {
            selects(ir, command, entity, Some(node), &input).map(|branch| {
                branch.is_some_and(|branch| {
                    branch.error.is_some()
                        && matches!(
                            branch.condition,
                            ResolvedCondition::Related {
                                test: ResolvedRelatedTest::Holds { .. },
                                ..
                            }
                        )
                })
            })
        };
        let first = block_start(OWN, distinction);
        for at in [first - 1, first + 1] {
            let decoy = search_rows(
                ir,
                entity,
                actors,
                (at, None),
                &predicates(command),
                refusing,
            )
            .or_else(|| row_at(ir, entity, actors, at, &[]));
            if let Some(decoy) = decoy {
                steps.extend(decoy.steps);
                setup.source.extend(decoy.source);
            }
        }
    }
    std::mem::swap(&mut steps, &mut setup.steps);
    setup.steps.append(&mut steps);
    setup.source.insert(entity_ref(entity));
    Ok((setup, input))
}

/// The input of the wrong-state scenario for a command reading a stored reference: the held state
/// answers before the reference is read, so the subject is sent as its arrangement left it.
pub(super) fn wrong_state_input(
    ir: &EssIr,
    command: &ResolvedCommand,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    unrefused(ir, command, Distinction::PLAIN)
}

/// Whether `steps` run `command`.
fn runs(steps: &[ScenarioStep], command: &ResolvedCommand) -> bool {
    steps.iter().any(|step| {
        matches!(step, ScenarioStep::ExecuteCommand { command: sent, .. } if sent.name() == &command.name)
    })
}

/// The related row as it goes ahead of the subject's arrangement `setup`; the moves that
/// follow that arrangement are pushed onto `after`.
///
/// The subject's arrangement is sent with the related row as it is when it runs. Where an act of
/// it refuses the row in the state the branch reads — the creator of a machine refusing a frozen
/// site — the row is created first and moved there once the subject is arranged; where the act
/// refuses the row as created too, no order reaches the branch and it is refused by name.
fn ordered(
    ir: &EssIr,
    setup: &Setup,
    (entity, subject, field): (&EntityHandle, &InstanceName, &str),
    row: &Arrangement,
    after: &mut Vec<ScenarioStep>,
) -> Result<Arrangement, RefusalCause> {
    let Some((created, later)) = order(ir, &setup.steps, (entity, subject, field), row)? else {
        return Ok(row.clone());
    };
    let mut named = row.clone();
    named.steps = created.into();
    after.extend(later);
    Ok(named)
}

/// The steps that create a related row, and the moves that bring it on from there.
type Split = (Vec<ScenarioStep>, Vec<ScenarioStep>);

/// How [`ordered`] splits `row` around the subject's arrangement `steps`: `None` where no act of it
/// refuses the row as the branch reads it, else the steps that create the row and the moves that
/// follow the arrangement. Refused by name where the act refuses the row as created too, or the row
/// is created straight into the state the branch reads.
fn order(
    ir: &EssIr,
    steps: &[ScenarioStep],
    (entity, subject, field): (&EntityHandle, &InstanceName, &str),
    row: &Arrangement,
) -> Result<Option<Split>, RefusalCause> {
    let Some(refusing) = refuses(ir, steps, entity, subject, field, row) else {
        return Ok(None);
    };
    let (created, later) = split_moves(row);
    let born = created_state(ir, entity, &created);
    let as_created = born.as_ref().and_then(|state| {
        refuses_in(
            ir,
            steps,
            (entity, subject, field, &row.instance),
            state,
            None,
        )
    });
    if later.is_empty() || born.is_none() || as_created.is_some() {
        return Err(unpointed(
            field,
            &format!(
                "`{refusing}`, which arranges the subject, refuses the related row in the state \
                 the branch reads and where the row is created, so no order of the arrangement \
                 reaches the branch"
            ),
        ));
    }
    Ok(Some((created, later)))
}

/// The steps of `row` up to the one capturing it, and the moves that bring it on from there to the
/// state it was arranged in.
fn split_moves(row: &Arrangement) -> (Vec<ScenarioStep>, Vec<ScenarioStep>) {
    let captured = row.steps.iter().position(|step| {
        matches!(step, ScenarioStep::CaptureInstance { instance, .. } if *instance == row.instance)
    });
    match captured {
        Some(at) => {
            let mut created = row.steps.to_vec();
            let moves = created.split_off(at + 1);
            (created, moves)
        }
        None => (row.steps.to_vec(), Vec::new()),
    }
}

/// The state the act ending `created` leaves the row it creates in: the state its `into:` names,
/// or where the entity's lifecycle starts. `None` where that act is not a declared creation.
fn created_state(
    ir: &EssIr,
    entity: &EntityHandle,
    created: &[ScenarioStep],
) -> Option<super::super::StateName> {
    let taken = created.iter().rev().find_map(|step| match step {
        ScenarioStep::ExpectOutcome { outcome } => Some(outcome),
        _ => None,
    })?;
    let command = ir
        .commands()
        .values()
        .find(|command| super::super::CommandRef::new(command.name.clone()) == taken.command)?;
    let subject = command
        .outcomes
        .iter()
        .find(|outcome| outcome.name == taken.outcome)?
        .subject
        .as_ref()
        .filter(|subject| subject.entity == *entity && subject.effect == ResolvedEffect::Creates)?;
    Some(
        subject
            .into
            .clone()
            .unwrap_or_else(|| ir.entity(entity).lifecycle.initial.clone()),
    )
}

/// The command of an act in `steps` that a `when_related:` refusal it does not expect to take
/// answers once the related row is held as `row` holds it: an act naming the row through its
/// input, or reading the stored `field` of `subject` that names it.
fn refuses(
    ir: &EssIr,
    steps: &[ScenarioStep],
    entity: &EntityHandle,
    subject: &InstanceName,
    field: &str,
    row: &Arrangement,
) -> Option<QualifiedName> {
    refuses_in(
        ir,
        steps,
        (entity, subject, field, &row.instance),
        &row.state,
        Some((&row.settled, &row.unwritten)),
    )
}

/// [`refuses`] with the row in `state`, its fields as `fields` hold them where known.
fn refuses_in(
    ir: &EssIr,
    steps: &[ScenarioStep],
    (entity, subject, field, instance): (&EntityHandle, &InstanceName, &str, &InstanceName),
    state: &super::super::StateName,
    fields: Option<(
        &BTreeMap<String, super::super::Determined>,
        &std::collections::BTreeSet<String>,
    )>,
) -> Option<QualifiedName> {
    let (empty, none) = (BTreeMap::new(), std::collections::BTreeSet::new());
    let (settled, unwritten) = fields.unwrap_or((&empty, &none));
    let named = ScenarioValue::instance(instance.clone());
    let addressed = ScenarioValue::instance(subject.clone());
    steps.iter().enumerate().find_map(|(at, step)| {
        let ScenarioStep::ExecuteCommand {
            command: sent,
            input,
            ..
        } = step
        else {
            return None;
        };
        let taken = match steps.get(at + 1) {
            Some(ScenarioStep::ExpectOutcome { outcome }) => Some(&outcome.outcome),
            _ => None,
        };
        let command = ir
            .commands()
            .values()
            .find(|command| sent.name() == &command.name)?;
        let refused = command.outcomes.iter().any(|branch| {
            let ResolvedCondition::Related {
                via,
                entity: read,
                test: ResolvedRelatedTest::Holds { predicate },
                input: None,
                also,
            } = &branch.condition
            else {
                return false;
            };
            let reads_row = match via {
                ResolvedRelatedVia::Input { field: from, .. } => input.get(from) == Some(&named),
                ResolvedRelatedVia::Subject { field: from, .. } => {
                    from == field && input.values().any(|value| *value == addressed)
                }
            };
            branch.error.is_some()
                && taken != Some(&branch.name)
                && read == entity
                && also.is_empty()
                && reads_row
                && super::super::subject_fact::guard_truth_with(
                    ir,
                    entity,
                    settled,
                    unwritten,
                    Some(state),
                    predicate,
                    None,
                ) == ess_primitives::predicate::Truth::True
        });
        refused.then(|| command.name.clone())
    })
}

/// The block the related row an arranging run points a stored reference at is created in: past
/// every block [`super`] arranges rows in, so it names no row a scenario, a driver, a nested
/// arrangement, a companion, a row beside or an overlap does, and apart from the block the rows a
/// list names are created in ([`super::super::related_list`], `25`) and the one a copied field's
/// related row is ([`super::super::subject_fact`], `13`). It was `13`, the first block of the rows
/// beside, and a machine row's site was then opened under the name of the site beside it, which
/// rebound that name before the send (an adopter's report); then `25`, and the site it opened was
/// named as the first site a list in the same scenario names.
const STORED: usize = super::OVERLAP + 5;

// Every block another strategy creates rows in is checked here, so a block that moves onto this
// one fails the build instead of naming one row twice in a scenario.
const _: () = {
    let others = [
        super::OWN,
        super::DRIVEN,
        super::NESTED,
        super::COMPANION,
        super::super::related_list::ROWS / super::BLOCK,
        super::super::subject_fact::COPIED / super::BLOCK,
    ];
    let mut at = 0;
    while at < others.len() {
        assert!(STORED != others[at]);
        at += 1;
    }
    // The rows beside, a driver's rows beside and the overlaps, each four blocks wide.
    assert!(STORED >= super::OVERLAP + 4 || STORED < super::OWN);
};

/// One arranging run of a branch of a command reading a stored reference, on the row `arrangement`
/// brought into being, and the row as the run leaves it.
///
/// The run is sent with the reference left out — the row's creation rewritten to leave it out
/// where it wrote one — where that selects the branch. Where it does not, or the reference is
/// required (correction round 1, F2), a row of the related entity that selects the branch is
/// arranged first, in a block of its own, and the creation rewritten to name it — one level deep:
/// a related row of an entity `arranging` already names (the driven row's own included) is not
/// arranged again. Refused naming both reasons where neither run can be built.
pub(in crate::synthesize) fn step(
    ir: &EssIr,
    driver: &super::super::Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    arranging: &[&EntityHandle],
) -> Result<Arrangement, RefusalCause> {
    let (field, related) = field(driver.command).ok_or_else(unarranged)?;
    // A reference naming the row a search is advancing — the incident a review is filed under,
    // while the incident is arranged — is decided on that row, and left as it is
    // (beyond10x/ess#553).
    if let Some(ScenarioValue::Instance { instance }) =
        arrangement.settled.get(field).map(|held| &held.value)
    {
        if let Some(row) = super::super::subject_fact::held(ir, related, instance) {
            return on_held(ir, driver, arrangement, actors, distinction, related, &row);
        }
    }
    let absent = without(ir, driver, arrangement, actors, distinction, field);
    let Err(absent) = absent else {
        return absent;
    };
    let pointed = pointed(
        ir,
        driver,
        arrangement,
        actors,
        distinction,
        (field, related),
        arranging,
    );
    pointed.map_err(|pointed| {
        unpointed(
            field,
            &format!(
                "an arranging run of `{}/{}` needs it left out ({}) or naming a row of `{}` that \
                 selects the branch ({})",
                driver.command.name,
                driver.outcome.name,
                reason(&absent),
                related.name(),
                reason(&pointed)
            ),
        )
    })
}

/// [`step`] on the row a search is advancing, which the stored reference already names: sent with
/// an input on which that row selects the branch.
fn on_held(
    ir: &EssIr,
    driver: &super::super::Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    related: &EntityHandle,
    row: &Arrangement,
) -> Result<Arrangement, RefusalCause> {
    let inputs = super::held_inputs(ir, driver.command, related, row, None, distinction)?;
    let tried = inputs.len();
    let input = inputs
        .into_iter()
        .find(|input| {
            selects(ir, driver.command, related, Some(row), input)
                .ok()
                .flatten()
                .is_some_and(|branch| branch.name == driver.outcome.name)
        })
        .ok_or_else(|| RefusalCause::GuardUnsatisfiable {
            predicate: format!(
                "the row of `{}` the arrangement is advancing, which the stored reference of the \
                 addressed subject names, does not select `{}/{}` as the steps so far leave it",
                related.name(),
                driver.command.name,
                driver.outcome.name
            ),
            tried,
            cut: 0,
        })?;
    Ok(advanced(ir, driver, arrangement.clone(), actors, &input))
}

/// A refusal's reason, without its code.
fn reason(cause: &RefusalCause) -> String {
    match cause {
        RefusalCause::GuardUnsatisfiable { predicate, .. } => predicate.clone(),
        other => other.to_string(),
    }
}

/// [`step`] with the reference left out.
fn without(
    ir: &EssIr,
    driver: &super::super::Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    field: &str,
) -> Result<Arrangement, RefusalCause> {
    let input = absent_input(ir, driver.command, driver.outcome, distinction)?;
    let mut next = arrangement.clone();
    let instance = next.instance.clone();
    // A field no step of the arrangement wrote is already absent.
    if !next.unwritten.contains(field) {
        relink(
            ir,
            &mut next.steps,
            Some(&mut next.settled),
            &instance,
            field,
            &Link::Absent,
        )?;
        next.unwritten.insert(field.to_owned());
    }
    Ok(advanced(ir, driver, next, actors, &input))
}

/// [`step`] with the reference naming a row of `related` arranged for it.
fn pointed(
    ir: &EssIr,
    driver: &super::super::Driver<'_>,
    arrangement: &Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (field, related): (&str, &EntityHandle),
    arranging: &[&EntityHandle],
) -> Result<Arrangement, RefusalCause> {
    let moved_entity = driver
        .outcome
        .subject
        .as_ref()
        .map(|subject| &subject.entity)
        .ok_or_else(unarranged)?;
    let chain: Vec<&EntityHandle> = arranging.iter().copied().chain([moved_entity]).collect();
    if chain.contains(&related) {
        return Err(unpointed(
            field,
            &format!(
                "a row of `{}` is already being arranged, and a related row of it is arranged one \
                 level deep only",
                related.name()
            ),
        ));
    }
    let (row, _, input) = with_row(
        ir,
        driver.command,
        driver.outcome,
        related,
        actors,
        (STORED, distinction, &chain),
        None,
        None,
        None,
        (&BTreeMap::new(), &[], &BTreeMap::new()),
    )?;
    let mut next = arrangement.clone();
    let instance = next.instance.clone();
    relink(
        ir,
        &mut next.steps,
        Some(&mut next.settled),
        &instance,
        field,
        &Link::Row(&row),
    )?;
    // The row goes ahead of the creation that names it.
    let mut steps = row.steps;
    steps.append(&mut next.steps);
    next.steps = steps;
    next.source.extend(row.source);
    next.source.insert(entity_ref(related));
    Ok(advanced(ir, driver, next, actors, &input))
}

/// `next` with the run of `driver` on it, sent with `input`.
fn advanced(
    ir: &EssIr,
    driver: &super::super::Driver<'_>,
    mut next: Arrangement,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    input: &BTreeMap<String, Node>,
) -> Arrangement {
    let instance = next.instance.clone();
    let invoked =
        super::super::invoke_with(ir, driver, Some(&instance), actors, &BTreeMap::new(), input);
    next.steps.extend(invoked.steps);
    next.source.extend(invoked.source);
    next.absorb(driver.outcome, invoked.settled);
    if let Some(transition) = driver.effect.transition() {
        next.state = transition.to.clone();
    }
    next
}
