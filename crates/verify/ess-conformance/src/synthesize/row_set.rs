//! Row sets: branches guarded by the rows a selector selects, and values read from the one row a
//! selector selects (source format `ess/22`, `docs/design/filtered-related-reads.md`;
//! beyond10x/ess#228, beyond10x/ess#299).
//!
//! Every branch such a command decides is witnessed on rows its scenario arranges through the
//! declared creating commands, before the command under test:
//!
//! * one decoy per conjunct of the selector, each refuting that conjunct alone ([`misses`]), so a
//!   target that drops any one conjunct counts a row it must leave out;
//! * the rows the selector selects, as many as the branch needs and — for a `forall` — one of them
//!   refuting the tested predicate where the branch needs it false. The counts are tried in the
//!   order one, two, none, three, so a branch true of a nonempty set is witnessed on one;
//! * where a row is selected, the decoys again after the selected rows, so the selected rows are
//!   neither the oldest nor the newest record of any value they share with a decoy, and a target
//!   keeping one record per such value fails.
//!
//! A command may read several selectors — the two sides of one slot, differing by one conjunct
//! (`docs/design/ordered-related-head.md`, "Several selectors in one command", beyond10x/ess#543).
//! Each is arranged in the order it first appears in the command, its count drawn from
//! [`COUNTS`] for every selector in turn; a decoy of one is never a row another selects, and a
//! selected row's copied value differs from every row arranged for the selectors before it.
//!
//! The rows are arranged before the branch is decided, and the branch the specification takes on
//! them is decided again over the rows the steps actually leave ([`walk`], [`consistent`]): the
//! arrangement is a search, and what it found is checked, never assumed. A value read from the
//! selected row is asserted where exactly one row is selected, and its value differs from every
//! decoy's and from zero, so a target copying the wrong row or nothing fails.
//!
//! The same check runs over every scenario of the suite that sends a row-set command
//! ([`contradictions`]): a family that sends such a command with an arrangement of its own — an
//! existence or a lifecycle scenario, or an arrangement creating a row through it — keeps its
//! scenario only where the rows it leaves decide the branch it requires, and is refused by name
//! otherwise.
//!
//! The rows a selector reads must be the scenario's own: the selector needs a top-level equality
//! between a `String` or `Uuid` field and the input or the addressed subject, or the command is
//! refused as unscoped. A step whose effect on the selector's rows this module does not follow — a
//! set effect, a binding, a direct setup — leaves the decision unknown, and the scenario refused.

use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{
    EntityHandle, EssIr, ResolvedBody, ResolvedCommand, ResolvedCondition, ResolvedEffect,
    ResolvedInstance, ResolvedOutcome, ResolvedPayloadField, ResolvedPayloadValue,
    ResolvedPublishedRead, ResolvedRelatedVia, ResolvedRowSelection, ResolvedRowSetTest,
    ResolvedTypeRef, RowMember, Selected,
};
use ess_compiler::ir::{EventHandle, ResolvedBinding};
use ess_domain::binding::BindingName;
use ess_domain::command::ordered_head::Ties;
use ess_domain::command::published_operand;
use ess_domain::command::OutcomeName;
use ess_domain::entity::StateName;
use ess_domain::name::QualifiedName;
use ess_domain::types::Primitive;
use ess_domain::view::{Direction, Ranking};
use ess_primitives::facts::{FactPath, FactValue};
use ess_primitives::node::Node;
use ess_primitives::predicate::{CompareOp, Operand, Predicate, Truth};

use super::identity;
use super::ordered_head;
use super::precedence;
use super::set_effects::{input_value, misses, subject_value, written_in};

mod copied;
pub(super) use copied::steered_held;
mod related_rows;
use super::{
    absorb, arrange_toward_named_owner, arrange_toward_owned, candidates, flatten, instance_name,
    prepare_in, settled, still_unwritten, subject_fact, supply, unwritten_by, ActorRef,
    Arrangement, ConformanceSuite, Decision, Determined, Distinction, EntityRef, InstanceName,
    Refusal, RefusalCause, ScenarioStep, ScenarioValue, Setup, WitnessGap,
};

/// How many rows the selector selects, in the order they are tried.
const COUNTS: [usize; 4] = [1, 2, 0, 3];

/// How many rows a selector whose head the branch reads selects, in the order they are tried
/// (ess/27, beyond10x/ess#543): three, so the head is the middle one inserted, then two.
const HEAD_COUNTS: [usize; 2] = [3, 2];

/// How many arrangements one branch's search tries before the branch is refused
/// ([`ROWS_SEARCH_CUT`], beyond10x/ess#624). The combinations of counts grow fourfold with every
/// selector a command reads; no repository model's branch tries more than 33.
const ARRANGEMENTS: usize = 4096;

/// The key a selected row's value is settled under in the arrangement's fields: not a field name
/// — it holds spaces — so nothing reading fields by name finds it.
pub(super) fn key(selection: &ResolvedRowSelection, field: &str) -> String {
    format!(
        "row set {} where {} field {field}",
        selection.entity.name(),
        selection.filter
    )
}

/// Every filtered read of `outcome`, and every read of the head of an ordered selection (ess/27,
/// beyond10x/ess#543), in `sets:`, `payload:` and an error payload, at any depth.
fn reads(outcome: &ResolvedOutcome) -> Vec<&ResolvedPayloadField> {
    fn walk<'a>(field: &'a ResolvedPayloadField, out: &mut Vec<&'a ResolvedPayloadField>) {
        match &field.value {
            ResolvedPayloadValue::RelatedSelection { .. }
            | ResolvedPayloadValue::RelatedHead { .. } => out.push(field),
            ResolvedPayloadValue::Struct { fields } => {
                for leaf in fields {
                    walk(leaf, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for field in outcome
        .sets
        .iter()
        .chain(&outcome.error_payload)
        .chain(outcome.payload.iter().flat_map(|payload| &payload.fields))
    {
        walk(field, &mut out);
    }
    out
}

/// Whether any branch of the command is guarded by a row set, or reads a selected row.
pub(super) fn uses(command: &ResolvedCommand) -> bool {
    command.outcomes.iter().any(|outcome| {
        matches!(outcome.condition, ResolvedCondition::RelatedSet { .. })
            || !reads(outcome).is_empty()
    })
}

/// Whether this strategy arranges the scenario for `outcome`: every branch of a row-set command
/// the rows decide — all of them but an input-guarded refusal, which answers before any row is
/// read, and the branches their own families file.
pub(super) fn routes(
    format: ess_domain::system::FormatVersion,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> bool {
    uses(command)
        && rows_decide(format, command, outcome)
        && outcome.replays.is_none()
        && !(outcome.error.is_some() && matches!(outcome.condition, ResolvedCondition::When { .. }))
        && !matches!(
            outcome.condition,
            ResolvedCondition::External { .. }
                | ResolvedCondition::ExternalWhen { .. }
                | ResolvedCondition::ExternalSubject { .. }
                | ResolvedCondition::ExistingInstance
                | ResolvedCondition::UnknownInstance
                | ResolvedCondition::WrongState
                | ResolvedCondition::InputAbsent
        )
}

/// Whether the rows a selector selects bear on `outcome` at all: its own guard is a row set, it
/// reads a selected row or the head of an ordered selection, or a branch answered before it under
/// the precedence order is guarded by a row set, so that the rows must pass that branch over.
///
/// A branch none of this holds for is decided without reading a row, so it is witnessed as any
/// other command's branch is, and what the row-set arrangement cannot do for a sibling — a head
/// whose key the target mints, rows a binding changes — does not take it away
/// (<https://github.com/beyond10x/ess/issues/552>).
fn rows_decide(
    format: ess_domain::system::FormatVersion,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> bool {
    let guarded =
        |branch: &ResolvedOutcome| matches!(branch.condition, ResolvedCondition::RelatedSet { .. });
    guarded(outcome)
        || !reads(outcome).is_empty()
        || precedence::answers_before(format, command, outcome)
            .into_iter()
            .any(guarded)
        || beside_named(format, command, outcome)
}

/// Whether `outcome` is a refusal over a row the input names, in a command guarding on a row set
/// beside those rows (ess/32, beyond10x/ess#554): its own scenario is arranged with the rows the
/// row set selects wherever the precedence order lets them stand, so a target reading the row set
/// before a named row's refusal fails it. Its further witnesses stay the related row's.
pub(super) fn beside_named(
    format: ess_domain::system::FormatVersion,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> bool {
    super::related_guard::several_present(format)
        && super::related_guard::uses(command)
        && outcome.error.is_some()
        && command
            .outcomes
            .iter()
            .any(|branch| matches!(branch.condition, ResolvedCondition::RelatedSet { .. }))
        && super::related_guard::named_refusal(outcome)
}

/// The refusal that answers a second row of `entity` under one owner, where every creator filing a
/// row under its owner through `via` declares, before its creating branch, one that refuses when a
/// row of `entity` under the owner it names exists (`when_related: {entity, where: <via> ==
/// input.<field>, exists: true}`, beyond10x/ess#795); the first creator's, `None` where a creator
/// declares none. With `alone`, only where that link is the whole selector, so the rows the scenario
/// leaves decide the refusal for every second row ([`contradictions`]).
pub(super) fn answers_second(
    ir: &EssIr,
    entity: &EntityHandle,
    via: &str,
    alone: bool,
) -> Option<ess_compiler::refs::OutcomeRef> {
    let drivers = ir.drivers_of(entity);
    let mut answers = drivers
        .iter()
        .filter(|driver| matches!(driver.effect, ResolvedEffect::Creates))
        .filter_map(|driver| {
            let field = driver
                .outcome
                .sets
                .iter()
                .find_map(|set| match &set.value {
                    ResolvedPayloadValue::InputField { field, .. } if set.target == via => {
                        Some(field)
                    }
                    _ => None,
                })?;
            Some((driver, field))
        })
        .map(|(driver, field)| {
            driver
                .command
                .outcomes
                .iter()
                .take_while(|branch| branch.name != driver.outcome.name)
                .find(|branch| {
                    branch.error.is_some()
                        && matches!(&branch.condition, ResolvedCondition::RelatedSet {
                            selection,
                            test: ess_compiler::ir::ResolvedRowSetTest::Exists(true),
                            input: None,
                        } if selection.entity == *entity && links(&selection.filter, via, field, alone))
                })
                .map(|branch| {
                    ess_compiler::refs::OutcomeRef::new(
                        ess_compiler::refs::CommandRef::new(driver.command.name.clone()),
                        branch.name.clone(),
                    )
                })
        });
    let first = answers.next()??;
    answers.all(|answer| answer.is_some()).then_some(first)
}

/// Whether `filter` holds the conjunct `<via> == input.<field>`, either way round; with `alone`,
/// as its only conjunct.
fn links(filter: &Predicate, via: &str, field: &str, alone: bool) -> bool {
    let mut conjuncts: Vec<&Predicate> = Vec::new();
    conjoined(filter, &mut conjuncts);
    if alone && conjuncts.len() != 1 {
        return false;
    }
    conjuncts.into_iter().any(|conjunct| {
        let Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq,
            right: Operand::Fact(right),
            ..
        } = conjunct
        else {
            return false;
        };
        let pair = |row: &FactPath, sent: &FactPath| {
            matches!(row.segments(), [named] if named == via) && input_field(sent) == Some(field)
        };
        pair(left, right) || pair(right, left)
    })
}

/// The scenario [`prepare`] arranged for a [`beside_named`] refusal, with the overlaps the related
/// row's own scenario sends first ([`super::related_guard::overlaps`]): the same input with another
/// named row, or none, on which the precedence order still answers `outcome`. Kept only where the
/// rows the steps leave decide every one of those sends as `outcome` too; else the scenario stands
/// without them.
pub(super) fn with_overlaps(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    setup: &mut Setup,
    input: &BTreeMap<String, Node>,
) {
    let ResolvedCondition::Related { via, .. } = &outcome.condition else {
        return;
    };
    let kept = setup.steps.len();
    let source = setup.source.clone();
    let sent = super::related_guard::overlaps(
        models,
        command,
        outcome,
        actors,
        (Distinction::PLAIN, via.field()),
        setup,
        input,
    );
    if sent.is_err() || walk(models.arrangement, &setup.steps, true).is_err() {
        setup.steps.truncate(kept);
        setup.source = source;
    }
}

/// The refusal for a further witness of a row-set branch, which only its own scenario arranges.
pub(super) fn unarranged() -> RefusalCause {
    gap(
        "a further witness of a row-set branch".into(),
        "arranges no rows of its own: the branch's own scenario witnesses it on the rows its \
         selector selects",
    )
}

/// Why no rows were arranged that take a row-set branch.
pub(super) const ROWS_UNARRANGED: &str = "has no arrangement of rows the declared commands \
     produce on which the rows its selector selects take this branch";

/// Why a refusal over a row the input names beside a row set was not arranged there: the send
/// naming the rows arranged for it does not hold the `when:` beside the refusal
/// (story:row-set-beside-named-rows-suite-tells-every-order-apart).
pub(super) const WHEN_UNSENT: &str = "has no send naming the rows arranged beside the row set \
     that holds the `when:` beside its guard";

/// Why no rows were arranged that take a row-set branch, where the selector compares its rows'
/// field with an input and the command creating them refuses a missing related row named by the
/// input it sets that field from, and no such row could be arranged for the rows and the send to
/// name (beyond10x/ess#682).
pub(super) const ROWS_GUARDED_CREATOR: &str = "has no arrangement of rows its selector selects: \
     the command creating them refuses a missing related row through the input the selector \
     compares, and no arrangement left a related row for the rows and the send to name";

/// Why no rows were arranged that take a row-set branch, where the command creating them refuses
/// the related row the input it sets the compared field from names, on that row's stored fields,
/// and neither the related row arranged nor the creator's input steered by it passed that refusal
/// (beyond10x/ess#682).
pub(super) const ROWS_REFUSING_CREATOR: &str = "has no arrangement of rows its selector selects: \
     the command creating them refuses, on its stored fields, the related row the input the \
     selector compares names, and no arrangement left a related row and an input it accepts";

/// Why the rows a selector reads are not the scenario's steps' to decide.
const UNFOLLOWED: &str = "a step of the scenario changes rows of the selector's entity in a way \
     synthesis does not follow (a set effect, a binding or a direct setup)";

/// Why no rows were arranged that take a row-set branch, where every arrangement tried left rows
/// of the selector's entity to a step synthesis does not follow ([`UNFOLLOWED`]): no field the
/// creating commands write would change that, so the help says what would (a downstream adopter's
/// report of 2026-10-20).
pub(super) const ROWS_UNFOLLOWED: &str = "has no arrangement whose rows synthesis can follow: a \
     set effect, a binding or a direct setup changes rows of the selector's entity while the \
     scenario is arranged";

/// Why a row-set branch was refused after [`ARRANGEMENTS`] arrangements of its selectors' counts
/// none of which took it (beyond10x/ess#624).
pub(super) const ROWS_SEARCH_CUT: &str = "has more arrangements of its selectors' row counts than \
     synthesis tries for one branch, and none of those tried takes this branch";

fn gap(path: String, reason: &'static str) -> RefusalCause {
    RefusalCause::NoWitness(WitnessGap {
        path,
        type_ref: "row set".into(),
        reason,
    })
}

/// The selector a filtered read or the head of an ordered selection reads, where `value` is one.
fn read_selection(value: &ResolvedPayloadValue) -> Option<&ResolvedRowSelection> {
    match value {
        ResolvedPayloadValue::RelatedSelection { selection, .. }
        | ResolvedPayloadValue::RelatedHead { selection, .. } => Some(selection),
        _ => None,
    }
}

/// The source `outcome`'s payload gives `<event>.<field>`, where it fills that field.
fn source_of<'o>(
    outcome: &'o ResolvedOutcome,
    event: &QualifiedName,
    field: &str,
) -> Option<&'o ResolvedPayloadField> {
    outcome
        .payload
        .iter()
        .filter(|payload| payload.event.name() == event)
        .flat_map(|payload| &payload.fields)
        .find(|source| source.target == field)
}

/// The selectors whose head or one row supply the published values `selection` reads, in any
/// branch of `command` (ess/27, beyond10x/ess#549).
fn producers<'c>(
    command: &'c ResolvedCommand,
    selection: &ResolvedRowSelection,
) -> Vec<&'c ResolvedRowSelection> {
    selection
        .reads
        .iter()
        .flat_map(|read| {
            command.outcomes.iter().filter_map(move |outcome| {
                read_selection(&source_of(outcome, read.event.name(), &read.field)?.value)
            })
        })
        .collect()
}

/// Whether `outcome` publishes every value `selection` reads, so that it reads that selection.
fn publishes(outcome: &ResolvedOutcome, selection: &ResolvedRowSelection) -> bool {
    selection
        .reads
        .iter()
        .all(|read| source_of(outcome, read.event.name(), &read.field).is_some())
}

/// The listed read `path` names, `payload.<event>.<field>[.<member>…]`, by its index in `reads`,
/// and the member path below it; `None` for any other path (ess/27, beyond10x/ess#549).
fn published_route<'p>(
    reads: &[ResolvedPublishedRead],
    path: &'p FactPath,
) -> Option<(usize, &'p [String])> {
    let (root, rest) = path.segments().split_first()?;
    if root != published_operand::ROOT {
        return None;
    }
    reads.iter().enumerate().find_map(|(index, read)| {
        let after = rest.strip_prefix(read.event.name().segments())?;
        let (field, members) = after.split_first()?;
        (*field == read.field).then_some((index, members))
    })
}

/// `filter` with each listed published read `values` holds written in as a literal; a read with
/// no value is kept as written.
fn written_published(
    filter: &Predicate,
    reads: &[ResolvedPublishedRead],
    values: &[Option<Node>],
) -> Predicate {
    written_in(filter, &|path| {
        let (index, members) = published_route(reads, path)?;
        let mut node = values.get(index)?.as_ref()?;
        for member in members {
            let Node::Map(entries) = node else {
                return None;
            };
            node = entries.get(member)?;
        }
        super::fact_value(node)
    })
}

/// Whether `filter` still reads one of the listed published values.
fn reads_published(filter: &Predicate, reads: &[ResolvedPublishedRead]) -> bool {
    filter
        .fact_paths()
        .iter()
        .any(|path| published_route(reads, path).is_some())
}

/// Every selector the command reads, by its guards and its values, each once, in the order they
/// first appear in it (`docs/design/ordered-related-head.md`, "Several selectors in one command",
/// beyond10x/ess#543), a selector reading a published value after the selectors supplying it
/// (beyond10x/ess#549); or a refusal naming the command where it reads none.
fn selections_of(command: &ResolvedCommand) -> Result<Vec<&ResolvedRowSelection>, RefusalCause> {
    let mut found: Vec<&ResolvedRowSelection> = Vec::new();
    for outcome in &command.outcomes {
        if let ResolvedCondition::RelatedSet { selection, .. } = &outcome.condition {
            found.push(selection);
        }
        for read in reads(outcome) {
            if let Some(selection) = read_selection(&read.value) {
                found.push(selection);
            }
        }
    }
    let mut pending: Vec<&ResolvedRowSelection> = Vec::new();
    for selection in found {
        if !pending.contains(&selection) {
            pending.push(selection);
        }
    }
    if pending.is_empty() {
        return Err(gap(
            command.name.to_string(),
            "reads no row set, so no row-set arrangement applies",
        ));
    }
    // Topologically by what each reads, then by first appearance; validation refuses a cycle, and
    // one would be taken in first-appearance order rather than loop.
    let mut out = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .position(|selection| {
                producers(command, selection)
                    .iter()
                    .all(|producer| producer == selection || !pending.contains(producer))
            })
            .unwrap_or(0);
        out.push(pending.remove(ready));
    }
    Ok(out)
}

/// Whether `type_ref` is a `String` or a `Uuid`, through `Optional` and newtypes.
fn scopable(ir: &EssIr, type_ref: &ResolvedTypeRef) -> bool {
    match type_ref {
        ResolvedTypeRef::Primitive { name } => matches!(name, Primitive::String | Primitive::Uuid),
        ResolvedTypeRef::Optional { of } => scopable(ir, of),
        ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
            ResolvedBody::Newtype { of, .. } => scopable(ir, of),
            _ => false,
        },
        ResolvedTypeRef::List { .. } | ResolvedTypeRef::Map { .. } => false,
    }
}

/// Whether the selector selects only rows the scenario's own values name: a top-level equality
/// between a `String` or `Uuid` field of the row and the input or the addressed subject. From
/// `ess/23` a `String` or `Uuid` member of a struct identity counts as such a field
/// (beyond10x/ess#463). From `ess/27` a value the outcome publishes counts as the input does where
/// it is the head or the one row of a selector that is itself scoped, transitively: it then names a
/// row the scenario arranged (beyond10x/ess#549).
fn scoped(ir: &EssIr, command: &ResolvedCommand, selection: &ResolvedRowSelection) -> bool {
    scoped_at(ir, command, selection, 0)
}

/// How deep a chain of published scopes is followed: validation refuses a cycle, so this bounds
/// only a malformed model.
const SCOPE_DEPTH: usize = 16;

fn scoped_at(
    ir: &EssIr,
    command: &ResolvedCommand,
    selection: &ResolvedRowSelection,
    depth: usize,
) -> bool {
    let entity = ir.entity(&selection.entity);
    let conjuncts: Vec<&Predicate> = match &selection.filter {
        Predicate::All(children) => children.iter().collect(),
        other => vec![other],
    };
    let members = subject_fact::identity_selectors(ir);
    let field = |path: &FactPath| {
        let [name] = path.segments() else {
            return members
                && path.namespace() == entity.identity.name
                && identity::member_type(ir, &selection.entity, &path.segments().join("."))
                    .is_some_and(|member| scopable(ir, &member));
        };
        std::iter::once(&entity.identity)
            .chain(&entity.fields)
            .any(|held| held.name == *name && scopable(ir, &held.type_ref))
    };
    let named = |path: &FactPath| {
        path.segments().len() > 1
            && [
                ess_domain::command::subject_fact::INPUT_NAMESPACE,
                ess_domain::command::set_effects::SUBJECT_NAMESPACE,
            ]
            .contains(&path.namespace())
    };
    let published = |path: &FactPath| {
        depth < SCOPE_DEPTH
            && published_route(&selection.reads, path).is_some_and(|(index, _)| {
                let read = &selection.reads[index];
                command.outcomes.iter().any(|outcome| {
                    source_of(outcome, read.event.name(), &read.field)
                        .and_then(|source| read_selection(&source.value))
                        .is_some_and(|producer| scoped_at(ir, command, producer, depth + 1))
                })
            })
    };
    let reads_any = |path: &FactPath| named(path) || published(path);
    conjuncts.iter().any(|conjunct| match conjunct {
        Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq,
            right: Operand::Fact(right),
            ..
        } => (field(left) && reads_any(right)) || (field(right) && reads_any(left)),
        // Membership in an input list, `exists: {in: input.<list>, as: x, that: <field> == x}`,
        // is that equality with each element the scenario sends.
        Predicate::Exists(quantified) if members => {
            let element = |path: &FactPath| path.namespace() == quantified.bind;
            quantified.over.fact().is_some_and(|over| {
                over.segments().len() > 1
                    && over.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
            }) && matches!(
                &quantified.body,
                Predicate::Compare {
                    left: Operand::Fact(left),
                    op: CompareOp::Eq,
                    right: Operand::Fact(right),
                    ..
                } if (field(left) && element(right)) || (field(right) && element(left))
            )
        }
        _ => false,
    })
}

/// What [`listed`] asks of the send's input lists, as the command's own guards read the input.
#[derive(Default)]
struct Listing {
    /// Each list holds each literal: one guard per literal.
    holding: Vec<Predicate>,
    /// Each list holds an element none of its literals is: one guard per list.
    other: Vec<Predicate>,
    /// The input fields those lists are, where a list is a whole field.
    fields: Vec<String>,
}

/// What an input list a selector reads by membership, `exists: {in: input.<list>, as: x, that:
/// <field> == x}`, holds where the selector also pins that field to a literal, `<field> ==
/// "<value>"`: every such literal, and an element that is none of them. A row the literal names can
/// then be selected, and a row holding the other element is a decoy refuting the literal alone.
fn listed(ir: &EssIr, selections: &[&ResolvedRowSelection]) -> Listing {
    let mut listing = Listing::default();
    if !subject_fact::identity_selectors(ir) {
        return listing;
    }
    for selection in selections {
        let conjuncts: Vec<&Predicate> = match &selection.filter {
            Predicate::All(children) => children.iter().collect(),
            other => vec![other],
        };
        let pinned = |field: &FactPath| -> Vec<Operand> {
            conjuncts
                .iter()
                .filter_map(|conjunct| match conjunct {
                    Predicate::Compare {
                        left,
                        op: CompareOp::Eq,
                        right,
                        ..
                    } => [(left, right), (right, left)]
                        .into_iter()
                        .find_map(|(fact, value)| {
                            (matches!(fact, Operand::Fact(path) if path == field)
                                && matches!(value, Operand::Literal(_)))
                            .then(|| value.clone())
                        }),
                    _ => None,
                })
                .collect()
        };
        for conjunct in &conjuncts {
            let Predicate::Exists(quantified) = conjunct else {
                continue;
            };
            // The input as the command's own guards read it, the input namespace left off.
            let Some(over) = quantified.over.fact().and_then(|over| {
                let (root, rest) = over.segments().split_first()?;
                (root == ess_domain::command::subject_fact::INPUT_NAMESPACE && !rest.is_empty())
                    .then(|| FactPath::from_segments(rest))
            }) else {
                continue;
            };
            let element = FactPath::from_segments([quantified.bind.as_str()]);
            let Predicate::Compare {
                left: Operand::Fact(left),
                op: CompareOp::Eq,
                right: Operand::Fact(right),
                ..
            } = &quantified.body
            else {
                continue;
            };
            let field = if *right == element {
                left
            } else if *left == element {
                right
            } else {
                continue;
            };
            let values = pinned(field);
            if values.is_empty() {
                continue;
            }
            let compare = |op: CompareOp, value: &Operand| Predicate::Compare {
                left: Operand::Fact(element.clone()),
                op,
                right: value.clone(),
                kind: ess_primitives::predicate::CompareKind::Value,
            };
            let holding = |body: Predicate| {
                Predicate::Exists(Box::new(ess_primitives::predicate::Quantified {
                    over: ess_primitives::predicate::Collection::Fact(over.clone()),
                    bind: quantified.bind.clone(),
                    body,
                }))
            };
            for value in &values {
                listing.holding.push(holding(compare(CompareOp::Eq, value)));
            }
            if let [field] = over.segments() {
                listing.fields.push(field.clone());
            }
            listing.other.push(holding(Predicate::All(
                values
                    .iter()
                    .map(|value| compare(CompareOp::Ne, value))
                    .collect(),
            )));
        }
    }
    listing
}

/// `predicate` as the addressed subject `subject` decides it, past the comparisons [`written_in`]
/// writes its values into: each value it holds written into a quantifier's body too, and each
/// `defined(subject.<field>)` read as `always` where it holds a value there and as `never` where
/// the field is one of `absent`, which no step wrote. An `all` holding a `never`, an `any`
/// holding an `always` and a `not` of either are folded, as the interpreter decides them whatever
/// the rest reads: `defined(subject.f)` beside a comparison with `subject.f` selects no row while
/// the subject holds nothing there. Everything else is kept.
fn subject_decided(
    predicate: &Predicate,
    subject: &BTreeMap<String, Determined>,
    absent: &BTreeSet<String>,
) -> Predicate {
    let subject_ns = ess_domain::command::set_effects::SUBJECT_NAMESPACE;
    let each = |children: &[Predicate]| {
        children
            .iter()
            .map(|child| subject_decided(child, subject, absent))
            .collect::<Vec<_>>()
    };
    match predicate {
        Predicate::Defined(path) if path.namespace() == subject_ns => match path.segments() {
            [_, field] if absent.contains(field) => Predicate::Never,
            [_, field] => match subject.get(field).map(|held| held.value.as_literal()) {
                Some(Some(Node::Null)) => Predicate::Never,
                Some(_) => Predicate::Always,
                None => predicate.clone(),
            },
            _ => predicate.clone(),
        },
        Predicate::All(children) => {
            let children = each(children);
            if children.contains(&Predicate::Never) {
                Predicate::Never
            } else {
                Predicate::All(children)
            }
        }
        Predicate::Any(children) => {
            let children = each(children);
            if children.contains(&Predicate::Always) {
                Predicate::Always
            } else {
                Predicate::Any(children)
            }
        }
        Predicate::Not(inner) => match subject_decided(inner, subject, absent) {
            Predicate::Always => Predicate::Never,
            Predicate::Never => Predicate::Always,
            inner => Predicate::Not(Box::new(inner)),
        },
        Predicate::Exists(quantified) | Predicate::Forall(quantified)
            if quantified.bind != subject_ns =>
        {
            let body = written_in(&quantified.body, &|path| subject_value(path, subject));
            let quantified = Box::new(ess_primitives::predicate::Quantified {
                over: quantified.over.clone(),
                bind: quantified.bind.clone(),
                body: subject_decided(&body, subject, absent),
            });
            if matches!(predicate, Predicate::Exists(_)) {
                Predicate::Exists(quantified)
            } else {
                Predicate::Forall(quantified)
            }
        }
        other => other.clone(),
    }
}

/// Whether `predicate` tests `defined(subject.<field>)` anywhere, which [`subject_decided`] reads
/// on the subject's absent fields.
fn tests_subject_presence(predicate: &Predicate) -> bool {
    match predicate {
        Predicate::Defined(path) => {
            path.namespace() == ess_domain::command::set_effects::SUBJECT_NAMESPACE
        }
        Predicate::All(children) | Predicate::Any(children) => {
            children.iter().any(tests_subject_presence)
        }
        Predicate::Not(inner) => tests_subject_presence(inner),
        Predicate::Exists(quantified) | Predicate::Forall(quantified) => {
            tests_subject_presence(&quantified.body)
        }
        _ => false,
    }
}

/// `predicate` with every quantifier over an input list the send holds written out element by
/// element, each element's value in place of the name the body reads it under: `exists` as `any`,
/// `forall` as `all`. A row's truth then reads no input. A quantifier whose body reads an element
/// it cannot write in, or over a list the send does not hold, is kept.
fn elementwise_input(predicate: &Predicate, input: &BTreeMap<String, Node>) -> Predicate {
    let each = |children: &[Predicate]| {
        children
            .iter()
            .map(|child| elementwise_input(child, input))
            .collect::<Vec<_>>()
    };
    match predicate {
        Predicate::All(children) => Predicate::All(each(children)),
        Predicate::Any(children) => Predicate::Any(each(children)),
        Predicate::Not(inner) => Predicate::Not(Box::new(elementwise_input(inner, input))),
        Predicate::Exists(quantified) | Predicate::Forall(quantified) => {
            let items = quantified
                .over
                .fact()
                .filter(|path| {
                    path.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
                })
                .and_then(|path| {
                    let (_, rest) = path.segments().split_first()?;
                    let (first, rest) = rest.split_first()?;
                    let mut node = input.get(first)?;
                    for segment in rest {
                        let Node::Map(entries) = node else {
                            return None;
                        };
                        node = entries.get(segment)?;
                    }
                    match node {
                        Node::Seq(items) => Some(items),
                        _ => None,
                    }
                });
            let Some(items) = items else {
                return predicate.clone();
            };
            let bind = &quantified.bind;
            let written = items
                .iter()
                .map(|item| {
                    let body = written_in(&quantified.body, &|path| {
                        let (root, rest) = path.segments().split_first()?;
                        if root != bind {
                            return None;
                        }
                        let mut node = item;
                        for segment in rest {
                            let Node::Map(entries) = node else {
                                return None;
                            };
                            node = entries.get(segment)?;
                        }
                        super::fact_value(node)
                    });
                    (!body
                        .fact_paths()
                        .iter()
                        .any(|path| path.namespace() == bind))
                    .then_some(body)
                })
                .collect::<Option<Vec<_>>>();
            match written {
                Some(written) if matches!(predicate, Predicate::Exists(_)) => {
                    Predicate::Any(written)
                }
                Some(written) => Predicate::All(written),
                None => predicate.clone(),
            }
        }
        other => other.clone(),
    }
}

/// Whether the selector reads a member of a struct identity no declared creation publishes from
/// its input (ess/23, beyond10x/ess#463): every row then carries its identity only as an observed
/// value, and a struct held by reference has no member projection.
fn unprojected_identity(ir: &EssIr, selection: &ResolvedRowSelection) -> bool {
    let identity = &ir.entity(&selection.entity).identity.name;
    subject_fact::identity_selectors(ir)
        && selection.filter.fact_paths().iter().any(|path| {
            path.segments().len() > 1
                && path.namespace() == identity
                && identity::member_type(ir, &selection.entity, &path.segments().join("."))
                    .is_some()
        })
        && !ir.drivers_of(&selection.entity).iter().any(|driver| {
            matches!(driver.effect, ResolvedEffect::Creates)
                && super::published_identity_input(driver.outcome).is_some()
        })
}

/// Every member path below `at`, a value of type `type_ref`, down to the members that are not
/// structs: `at` itself where it is not one.
fn identity_members(
    ir: &EssIr,
    type_ref: &ResolvedTypeRef,
    at: Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    if let ResolvedTypeRef::Declared { name } = type_ref.required() {
        if let ResolvedBody::Struct { fields, .. } = &ir.named_type(name).body {
            for field in fields {
                let mut member = at.clone();
                member.push(field.name.clone());
                identity_members(ir, &field.type_ref, member, out);
            }
            return;
        }
    }
    out.push(at);
}

/// Whether `filter`, its input and subject written in, pins every member of `entity`'s identity to
/// a literal by a top-level equality: every row it selects is then the one record of that
/// identity (beyond10x/ess#463).
fn pins_identity(ir: &EssIr, entity: &EntityHandle, filter: &Predicate) -> bool {
    let identity = &ir.entity(entity).identity;
    let conjuncts: Vec<&Predicate> = match filter {
        Predicate::All(children) => children.iter().collect(),
        other => vec![other],
    };
    let pinned = |member: &[String]| {
        conjuncts.iter().any(|conjunct| match conjunct {
            Predicate::Compare {
                left,
                op: CompareOp::Eq,
                right,
                ..
            } => [(left, right), (right, left)].iter().any(|(fact, value)| {
                matches!(fact, Operand::Fact(path) if path.segments() == member)
                    && matches!(value, Operand::Literal(_))
            }),
            _ => false,
        })
    };
    let mut members = Vec::new();
    identity_members(
        ir,
        &identity.type_ref,
        vec![identity.name.clone()],
        &mut members,
    );
    !members.is_empty() && members.iter().all(|member| pinned(member))
}

/// Whether `other`, read before a branch, answers whatever the input and the rows hold, so that
/// no witness of that branch passes it over: the default. Neither search refutes it — the input
/// search refutes `when:` guards ([`input_for`]) and [`consistent`] row sets — and under the
/// precedence order it is read last, so this answers only for an order the plan's test seam
/// exchanged. Every other condition is refuted by a search, answered by the arrangement
/// (existence, held state, an absent input), or passes the request on (`external:`, whose
/// provider is configured not to take it).
fn unrefutable(other: &ResolvedOutcome) -> bool {
    match &other.condition {
        ResolvedCondition::Otherwise => true,
        ResolvedCondition::SubjectField { .. }
        | ResolvedCondition::SubjectPredicate { .. }
        | ResolvedCondition::ExternalSubject { .. }
        | ResolvedCondition::Related { .. }
        | ResolvedCondition::RelatedSet { .. }
        | ResolvedCondition::When { .. }
        | ResolvedCondition::SubjectState { .. }
        | ResolvedCondition::StateChange { .. }
        | ResolvedCondition::ExternalWhen { .. }
        | ResolvedCondition::External { .. }
        | ResolvedCondition::WrongState
        | ResolvedCondition::UnknownInstance
        | ResolvedCondition::InputAbsent
        | ResolvedCondition::ExistingInstance => false,
    }
}

/// The `when:` of `other`, where its condition is one.
fn when(other: &ResolvedOutcome) -> Option<&Predicate> {
    match &other.condition {
        ResolvedCondition::When { predicate } => Some(predicate),
        _ => None,
    }
}

/// An input reaching `outcome` as far as its input decides it: its own input guard, or the `when:`
/// beside its guard over a row set or a named row, true, and the
/// `when:` of every branch the precedence plan answers before it false
/// ([`precedence::answers_before`]). Under the precedence order those are every input-guarded
/// refusal and, for an accepting branch, every accepting `when:` branch declared before it; for
/// the default, every other `when:`.
pub(super) fn input_for(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    distinction: Distinction,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    input_toward(ir, command, outcome, distinction, &[])
}

/// [`input_for`], on which every one of `steer` holds too.
fn input_toward(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    distinction: Distinction,
    steer: &[Predicate],
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let (own, refute) = input_guards(ir, command, outcome);
    let mut guards: Vec<&Predicate> = own.into_iter().collect();
    guards.extend(refute.iter().copied());
    guards.extend(steer);
    let inputs = candidates(ir, command, &guards, distinction).map_err(RefusalCause::NoWitness)?;
    let tried = inputs.len();
    for input in inputs {
        if reaches(ir, command, outcome, &input, steer)? {
            return Ok(input);
        }
    }
    Err(RefusalCause::GuardUnsatisfiable {
        predicate: guards
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        tried,
        cut: 0,
    })
}

/// The input guard [`input_for`] holds for `outcome`, and those it refutes.
fn input_guards<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &'c ResolvedOutcome,
) -> (Option<&'c Predicate>, Vec<&'c Predicate>) {
    let own: Option<&Predicate> = match &outcome.condition {
        ResolvedCondition::When { predicate } => Some(predicate),
        // The `when:` beside a row set, or beside a refusal over a row the input names
        // ([`sends_when`]), is the send's to hold
        // (story:row-set-beside-named-rows-suite-tells-every-order-apart).
        ResolvedCondition::RelatedSet { input, .. } | ResolvedCondition::Related { input, .. } => {
            input.as_ref()
        }
        _ => None,
    };
    let refute: Vec<&Predicate> = precedence::answers_before(ir.format(), command, outcome)
        .into_iter()
        .filter_map(when)
        .collect();
    (own, refute)
}

/// Whether `input` reaches `outcome` as far as its input decides it ([`input_for`]), every one of
/// `steer` holding too.
fn reaches(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    input: &BTreeMap<String, Node>,
    steer: &[Predicate],
) -> Result<bool, RefusalCause> {
    let (own, refute) = input_guards(ir, command, outcome);
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    let holds = own
        .into_iter()
        .chain(steer)
        .all(|guard| facts.decide(guard) == Decision::Satisfied);
    let refuted = refute
        .iter()
        .all(|guard| matches!(facts.decide(guard), Decision::Refuted(_)));
    Ok(holds && refuted)
}

/// The input `outcome`'s scenario sends beside the rows `named` arranged
/// ([`super::related_guard::named_rows`]): `input` where every row it left to the input
/// ([`super::related_guard::NamedRows::steered`]) leaves `outcome` to answer for it
/// ([`super::related_guard::serves_input`]); else the first candidate, steered on the values the
/// rows hold ([`super::related_guard::grounded_on`]), that reaches `outcome` and on which every
/// named row does, the identity `kept` names carried over. Refused where no candidate does.
///
/// A candidate names every row `named` arranged, by the identity `input` gave it: the search is
/// steered to hold each such field, and the value is carried over. Chosen anew, a candidate could
/// leave an `Optional` reference out, where that refuted an earlier refusal most simply
/// (`all: [defined(grant_id), …]`); the row then stood arranged beside a send that names no row,
/// and a refusal over it was expected where the target answers a later branch.
fn input_beside(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    named: &super::related_guard::NamedRows<'_>,
    (input, kept): (BTreeMap<String, Node>, Option<&str>),
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let serves = |field: &str, candidate: &BTreeMap<String, Node>| {
        named.named.iter().any(|(via, row)| {
            *via == field
                && super::related_guard::serves_input(ir, (command, outcome), (via, row), candidate)
        })
    };
    if named.steered.iter().all(|field| serves(field, &input)) {
        return Ok(input);
    }
    let hints: Vec<Predicate> = named
        .named
        .iter()
        .flat_map(|(via, row)| super::related_guard::grounded_on(ir, command, (via, row)))
        .collect();
    let naming: Vec<&str> = named
        .named
        .iter()
        .map(|(via, _)| *via)
        .filter(|via| input.contains_key(*via))
        .collect();
    let held: Vec<Predicate> = naming
        .iter()
        .map(|via| Predicate::Defined(FactPath::from_segments([*via])))
        .collect();
    let (own, refute) = input_guards(ir, command, outcome);
    let mut guards: Vec<&Predicate> = own.into_iter().collect();
    guards.extend(refute.iter().copied());
    guards.extend(&hints);
    guards.extend(&held);
    let candidates =
        candidates(ir, command, &guards, Distinction::PLAIN).map_err(RefusalCause::NoWitness)?;
    let tried = candidates.len();
    for mut candidate in candidates {
        for field in kept.into_iter().chain(naming.iter().copied()) {
            if let Some(value) = input.get(field) {
                candidate.insert(field.to_owned(), value.clone());
            }
        }
        if reaches(ir, command, outcome, &candidate, &[])?
            && named.named.iter().all(|(via, _)| serves(via, &candidate))
        {
            return Ok(candidate);
        }
    }
    Err(RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "an input of `{}` that selects `{}` beside the rows {} name",
            command.name,
            outcome.name,
            named
                .steered
                .iter()
                .map(|field| format!("`input.{field}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        tried,
        cut: 0,
    })
}

/// The input of a [`Arranging::LISTED`] attempt: one whose lists hold the literals [`listed`]
/// names, each list then given the elements none of them is that an input holding such an element
/// carries, where the input still reaches the branch with them.
fn listed_input(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    listing: &Listing,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let input = input_toward(ir, command, outcome, Distinction::PLAIN, &listing.holding)?;
    let Ok(more) = input_toward(ir, command, outcome, Distinction::PLAIN, &listing.other) else {
        return Ok(input);
    };
    let mut merged = input.clone();
    for field in &listing.fields {
        if let (Some(Node::Seq(items)), Some(Node::Seq(extra))) =
            (merged.get_mut(field), more.get(field))
        {
            for item in extra {
                if !items.contains(item) {
                    items.push(item.clone());
                }
            }
        }
    }
    let both: Vec<Predicate> = listing
        .holding
        .iter()
        .chain(&listing.other)
        .cloned()
        .collect();
    Ok(if reaches(ir, command, outcome, &merged, &both)? {
        merged
    } else {
        input
    })
}

// ---- the rows a scenario's steps leave ----------------------------------------------------------

/// One row a scenario's steps created, as far as they determine it.
#[derive(Debug, Clone)]
pub(super) struct Row {
    entity: EntityHandle,
    instance: Option<InstanceName>,
    identity: Option<ScenarioValue>,
    state: StateName,
    settled: BTreeMap<String, Determined>,
    unwritten: BTreeSet<String>,
}

/// Every row a scenario's steps left, and the entities whose rows a step changed in a way not
/// followed here.
#[derive(Debug, Clone, Default)]
pub(super) struct Rows {
    held: Vec<Row>,
    opaque: BTreeSet<EntityHandle>,
    all_opaque: bool,
}

impl Rows {
    fn of(&self, entity: &EntityHandle) -> Result<Vec<&Row>, &'static str> {
        if self.all_opaque || self.opaque.contains(entity) {
            return Err(UNFOLLOWED);
        }
        Ok(self
            .held
            .iter()
            .filter(|row| row.entity == *entity)
            .collect())
    }

    /// The row a supplied identity names: the arranged instance, or the literal identity.
    fn named(&mut self, entity: &EntityHandle, named: &ScenarioValue) -> Option<&mut Row> {
        self.held.iter_mut().find(|row| {
            row.entity == *entity
                && match named {
                    ScenarioValue::Instance { instance } => row.instance.as_ref() == Some(instance),
                    other => row.identity.as_ref() == Some(other),
                }
        })
    }
}

/// The literal values of a sent input, and of an input naming an arranged instance whose identity
/// the steps named by a literal: the own-identity collision of a re-key (ess/23,
/// beyond10x/ess#429) sends the addressed row's own instance as the new identity.
fn resolved_literals(
    supplied: &BTreeMap<String, ScenarioValue>,
    rows: &Rows,
) -> BTreeMap<String, Node> {
    let mut out = literals(supplied);
    for (field, value) in supplied {
        let ScenarioValue::Instance { instance } = value else {
            continue;
        };
        let named = literal_identity(rows, instance);
        if let Some(identity) = named {
            out.insert(field.clone(), identity.clone());
        }
    }
    out
}

/// The literal identity of the row the steps left under `instance`, where the steps named its
/// identity by a literal (ess/23, beyond10x/ess#429).
fn literal_identity<'r>(rows: &'r Rows, instance: &InstanceName) -> Option<&'r Node> {
    rows.held
        .iter()
        .filter(|row| row.instance.as_ref() == Some(instance))
        .find_map(|row| row.identity.as_ref().and_then(ScenarioValue::as_literal))
}

/// The literal values of a sent input, as the predicates over it read them.
fn literals(supplied: &BTreeMap<String, ScenarioValue>) -> BTreeMap<String, Node> {
    supplied
        .iter()
        .filter_map(|(field, value)| {
            value
                .as_literal()
                .map(|value| (field.clone(), value.clone()))
        })
        .collect()
}

/// The supplied identity of the existing subject the command addresses, and its entity.
fn addressed<'a>(
    command: &'a ResolvedCommand,
    supplied: &'a BTreeMap<String, ScenarioValue>,
) -> Option<(&'a EntityHandle, &'a ScenarioValue)> {
    command.outcomes.iter().find_map(|outcome| {
        let subject = outcome.subject.as_ref()?;
        match (&subject.effect, &subject.instance) {
            (ResolvedEffect::Creates, _) | (_, ResolvedInstance::Observed { .. }) => None,
            (_, ResolvedInstance::Supplied { field }) => supplied
                .get(&field.name)
                .map(|value| (&subject.entity, value)),
        }
    })
}

/// What the rows decide for one send of `command`: the members of each of its selectors, read
/// with the input and subject the send names.
struct Reading<'a> {
    ir: &'a EssIr,
    command: &'a ResolvedCommand,
    supplied: BTreeMap<String, ScenarioValue>,
    input: BTreeMap<String, Node>,
    subject: Option<BTreeMap<String, Determined>>,
    /// The `Optional` fields the addressed subject holds nothing in: no step wrote them.
    subject_absent: BTreeSet<String>,
    rows: &'a Rows,
    /// The branch whose values a selector reading a published value reads (ess/27,
    /// beyond10x/ess#549); `None` where only guards are read.
    outcome: Option<&'a ResolvedOutcome>,
    /// How many published values are being resolved around the current one.
    depth: std::cell::Cell<usize>,
}

impl<'a> Reading<'a> {
    /// The same reading, a selector's published operands read from what `outcome` publishes.
    fn for_outcome(mut self, outcome: &'a ResolvedOutcome) -> Self {
        self.outcome = Some(outcome);
        self
    }

    /// The value the branch publishes in `read`, computed over the rows as the selector supplying
    /// it reads them: the identity or field of the head or the one row, or a literal input. A value
    /// the target mints, or one the steps leave undetermined, is no literal to scope by.
    fn published_value(&self, read: &ResolvedPublishedRead) -> Result<Node, String> {
        let named = || format!("`{}.{}`", read.event.name(), read.field);
        let outcome = self
            .outcome
            .ok_or_else(|| format!("{} is read where no branch publishes it", named()))?;
        let source = source_of(outcome, read.event.name(), &read.field)
            .ok_or_else(|| format!("{} is not published by `{}`", named(), outcome.name))?;
        if self.depth.get() >= SCOPE_DEPTH {
            return Err(format!(
                "{} reads published values that read each other",
                named()
            ));
        }
        self.depth.set(self.depth.get() + 1);
        let value = match &source.value {
            ResolvedPayloadValue::InputField { field, .. } => self
                .input
                .get(field)
                .cloned()
                .ok_or_else(|| format!("{} copies an input the send leaves out", named())),
            value => match self.read(value) {
                Some(Ok(row)) => read_value(self.ir, &row)
                    .and_then(|value| value.as_literal().cloned())
                    .ok_or_else(|| {
                        format!(
                            "{} is not a literal the steps name: a value the target mints",
                            named()
                        )
                    }),
                Some(Err(why)) => Err(format!("{}: {why}", named())),
                None => Err(format!(
                    "{} has a source synthesis does not follow",
                    named()
                )),
            },
        };
        self.depth.set(self.depth.get() - 1);
        value
    }

    /// `selection`'s filter with the published values it reads and the send's input and subject
    /// written in.
    fn closed_selection(&self, selection: &ResolvedRowSelection) -> Result<Predicate, String> {
        if selection.reads.is_empty() {
            return self.closed(&selection.filter);
        }
        let values = selection
            .reads
            .iter()
            .map(|read| self.published_value(read).map(Some))
            .collect::<Result<Vec<_>, _>>()?;
        self.closed(&written_published(
            &selection.filter,
            &selection.reads,
            &values,
        ))
    }

    fn new(
        ir: &'a EssIr,
        command: &'a ResolvedCommand,
        supplied: &BTreeMap<String, ScenarioValue>,
        rows: &'a Rows,
    ) -> Result<Self, String> {
        // Every selector's rows are followed, or the send is not decided: checked once, here.
        for selection in selections_of(command).map_err(|cause| cause.to_string())? {
            rows.of(&selection.entity)?;
        }
        let subject = addressed(command, supplied).and_then(|(entity, named)| {
            rows.held.iter().find(|row| {
                row.entity == *entity
                    && match named {
                        ScenarioValue::Instance { instance } => {
                            row.instance.as_ref() == Some(instance)
                        }
                        other => row.identity.as_ref() == Some(other),
                    }
            })
        });
        Ok(Self {
            ir,
            command,
            supplied: supplied.clone(),
            input: if subject_fact::identity_selectors(ir) {
                resolved_literals(supplied, rows)
            } else {
                literals(supplied)
            },
            subject: subject.map(|row| row.settled.clone()),
            subject_absent: subject.map(|row| row.unwritten.clone()).unwrap_or_default(),
            rows,
            outcome: None,
            depth: std::cell::Cell::new(0),
        })
    }

    /// The rows of `selection`'s entity the steps left, each a candidate member.
    fn candidates(&self, selection: &ResolvedRowSelection) -> Result<Vec<&'a Row>, String> {
        self.rows.of(&selection.entity).map_err(str::to_owned)
    }

    /// `predicate` with the subject's values written in, where it reads any: in a quantifier's body
    /// too, and each `defined(subject.<field>)` decided by whether the subject holds the field
    /// ([`subject_decided`]).
    fn closed(&self, predicate: &Predicate) -> Result<Predicate, String> {
        let empty = BTreeMap::new();
        let subject = self.subject.as_ref().unwrap_or(&empty);
        // The input the send names is written in where it is literal, as the arrangement reads it: an
        // input naming an arranged instance — the addressed row of an `updates:` (ess/23,
        // beyond10x/ess#429) — leaves the rest of the input unflattened, and the literal it compares
        // with would read nothing. From `ess/23` only: an older document keeps the suite it had.
        let literal_input = subject_fact::identity_selectors(self.ir);
        let predicate = &if literal_input {
            elementwise_input(predicate, &self.input)
        } else {
            predicate.clone()
        };
        let written = written_in(predicate, &|path| {
            subject_value(path, subject).or_else(|| {
                literal_input
                    .then(|| input_value(path, &self.input))
                    .flatten()
            })
        });
        let written = subject_decided(&written, subject, &self.subject_absent);
        if written.fact_paths().iter().any(|path| {
            path.segments().len() > 1
                && path.namespace() == ess_domain::command::set_effects::SUBJECT_NAMESPACE
        }) {
            return Err(format!(
                "`{predicate}` reads a subject field the steps leave undetermined"
            ));
        }
        Ok(written)
    }

    fn truth(&self, row: &Row, predicate: &Predicate) -> Truth {
        // Each test over another entity's rows, decided over the rows the steps left (ess/27,
        // beyond10x/ess#551).
        let decided = related_rows::decided(self, row, predicate);
        let predicate = &decided;
        // The row's own identity, where the steps named it by a literal: a selector over the
        // identity (ess/23, beyond10x/ess#429) reads the key the row is stored under.
        // Only where the predicate reads the identity: every other predicate binds what it bound.
        // A member of a struct identity (beyond10x/ess#463) reads the same literal, member by member.
        let identity = &self.ir.entity(&row.entity).identity;
        let reads_identity = subject_fact::identity_selectors(self.ir)
            && subject_fact::reads_key(predicate, &identity.name);
        let mut settled = std::borrow::Cow::Borrowed(&row.settled);
        if let Some(value) = row
            .identity
            .as_ref()
            .filter(|value| reads_identity && value.as_literal().is_some())
        {
            settled
                .to_mut()
                .entry(identity.name.clone())
                .or_insert_with(|| Determined {
                    value: value.clone(),
                    type_ref: identity.type_ref.clone(),
                });
        }
        let predicate = instances_decided(predicate, &settled, &self.supplied);
        // From `ess/23` a field naming an arranged row whose identity the steps named by a
        // literal holds that literal, as the send's input naming that row reads it
        // ([`resolved_literals`]): a row created naming a related row stores that row's identity,
        // so a selector comparing the field with the input decides it.
        if subject_fact::identity_selectors(self.ir) {
            for (field, held) in &row.settled {
                let ScenarioValue::Instance { instance } = &held.value else {
                    continue;
                };
                if let Some(identity) = literal_identity(self.rows, instance) {
                    settled.to_mut().insert(
                        field.clone(),
                        Determined {
                            value: ScenarioValue::Literal {
                                value: identity.clone(),
                            },
                            type_ref: held.type_ref.clone(),
                        },
                    );
                }
            }
        }
        subject_fact::row_truth_with(
            self.ir,
            &row.entity,
            &settled,
            &row.unwritten,
            Some(&row.state),
            &predicate,
            Some((self.command, &self.input)),
        )
    }

    fn members(
        &self,
        selection: &ResolvedRowSelection,
        satisfies: Option<&Predicate>,
    ) -> Result<Vec<RowMember>, String> {
        let filter = self.closed_selection(selection)?;
        let satisfies = satisfies
            .map(|predicate| self.closed(predicate))
            .transpose()?;
        Ok(self
            .candidates(selection)?
            .iter()
            .map(|row| {
                let selected = self.truth(row, &filter);
                RowMember {
                    selected,
                    satisfies: match (&satisfies, selected) {
                        (Some(predicate), Truth::True | Truth::Unknown) => {
                            self.truth(row, predicate)
                        }
                        _ => Truth::True,
                    },
                }
            })
            .collect())
    }

    /// Whether `outcome`'s row-set guard and input guard select it, where it has one.
    fn takes(&self, outcome: &ResolvedOutcome) -> Result<Option<Truth>, String> {
        let ResolvedCondition::RelatedSet {
            selection,
            test,
            input,
        } = &outcome.condition
        else {
            return Ok(None);
        };
        let tested = test.decide(&self.members(selection, test.predicate())?);
        let guarded = match input {
            None => Truth::True,
            Some(guard) => {
                let facts = crate::input::replay_facts(self.ir, self.command, &self.supplied)
                    .map_err(|error| error.to_string())?;
                match facts.decide(guard) {
                    Decision::Satisfied => Truth::True,
                    Decision::Refuted(_) => Truth::False,
                    Decision::Unevaluable(_) => Truth::Unknown,
                }
            }
        };
        Ok(Some(tested.and(guarded)))
    }

    /// The one row `selection` selects, or why there is none to read.
    fn one(&self, selection: &ResolvedRowSelection) -> Result<&'a Row, String> {
        let members = self.members(selection, None)?;
        match Selected::of(&members) {
            Selected::One(index) => Ok(self.candidates(selection)?[index]),
            Selected::None => Err("no row is selected, and a read needs one".into()),
            Selected::Several => Err("several rows are selected, and a read needs one".into()),
            Selected::Unknown => Err("which row is selected is not decided".into()),
        }
    }

    /// The first row `selection` selects by `order_by` (ess/27, beyond10x/ess#543), or why there is
    /// none to read: no row selected, a row whose membership is unknown, or a ranking the rows'
    /// known values leave undecided. Under `ties: unordered` no two selected rows may tie on every
    /// key, so a scenario never states an order the model leaves to the implementation.
    fn head(
        &self,
        selection: &ResolvedRowSelection,
        order_by: &[Ranking],
        ties: Ties,
    ) -> Result<&'a Row, String> {
        let members = self.members(selection, None)?;
        if members
            .iter()
            .any(|member| member.selected == Truth::Unknown)
        {
            return Err("which rows are selected is not decided".into());
        }
        let selected: Vec<&'a Row> = self
            .candidates(selection)?
            .into_iter()
            .zip(&members)
            .filter(|(_, member)| member.selected == Truth::True)
            .map(|(row, _)| row)
            .collect();
        if selected.is_empty() {
            return Err("no row is selected, and a head needs one".into());
        }
        let value = |row: &&'a Row, name: &str| row_key(self.ir, row, name);
        if ties == Ties::Unordered
            && ordered_head::tied(self.ir, &selection.entity, order_by, &value, &selected)
        {
            return Err(
                "two selected rows tie on every key, and the order leaves ties unordered".into(),
            );
        }
        ordered_head::first(self.ir, &selection.entity, order_by, &value, &selected)
            .map(|at| selected[at])
            .ok_or_else(|| "which selected row ranks first is not decided".into())
    }

    /// The row a filtered read or a head reads, the field it reads, that field's type, and the key
    /// its value is settled under; or why there is no row to read.
    fn read(&self, value: &'a ResolvedPayloadValue) -> Option<Result<ReadRow<'a>, String>> {
        match value {
            ResolvedPayloadValue::RelatedSelection {
                selection,
                field,
                type_ref,
            } => Some(self.one(selection).map(|row| ReadRow {
                row,
                field,
                type_ref,
                settled_as: key(selection, field),
            })),
            ResolvedPayloadValue::RelatedHead {
                selection,
                order_by,
                ties,
                field,
                type_ref,
            } => Some(self.head(selection, order_by, *ties).map(|row| ReadRow {
                row,
                field,
                type_ref,
                settled_as: ordered_head::key(selection, order_by, field),
            })),
            _ => None,
        }
    }
}

/// The row a filtered read or a head reads, the field it reads, that field's type, and the key its
/// value is settled under in the arrangement's fields.
struct ReadRow<'a> {
    row: &'a Row,
    field: &'a str,
    type_ref: &'a ResolvedTypeRef,
    settled_as: String,
}

/// The value the walked `row` holds for the ranking key `name`: its identity where the steps named
/// it by a literal, a stored field the steps settled, or its held state.
fn row_key(ir: &EssIr, row: &Row, name: &str) -> Option<Node> {
    if ordered_head::is_identity(ir, &row.entity, name) {
        return row.identity.as_ref()?.as_literal().cloned();
    }
    if name == ess_domain::entity::EntitySpec::STATE
        && !ir
            .entity(&row.entity)
            .fields
            .iter()
            .any(|field| field.name == name)
    {
        return Some(Node::Text(row.state.to_string()));
    }
    row.settled.get(name)?.value.as_literal().cloned()
}

/// Whether `expected` is the branch the rows decide for this send of `command`, as far as the rows
/// decide it: its row set holds, every row-set branch answered before it does not, and every value
/// it reads from a selected row has exactly one to read. What the input alone decides is the input
/// search's, and what existence and held state decide is the arrangement's.
fn consistent(
    ir: &EssIr,
    command: &ResolvedCommand,
    expected: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
    rows: &Rows,
) -> Result<(), String> {
    if matches!(
        expected.condition,
        ResolvedCondition::ExistingInstance
            | ResolvedCondition::UnknownInstance
            | ResolvedCondition::WrongState
            | ResolvedCondition::InputAbsent
    ) || (expected.error.is_some()
        && matches!(expected.condition, ResolvedCondition::When { .. }))
    {
        return Ok(());
    }
    // The command's own identity is read before any row set: a creation sent with the identity of
    // a row the steps left is `existing_instance:`'s, never this branch's. From `ess/23` whatever
    // the creator declares: a target refuses a second record under one identity, so no scenario
    // expects this branch to create one a row already carries (beyond10x/ess#463).
    if subject_fact::identity_selectors(ir)
        || command
            .outcomes
            .iter()
            .any(|outcome| outcome.condition == ResolvedCondition::ExistingInstance)
    {
        if let Some(subject) = expected
            .subject
            .as_ref()
            .filter(|subject| subject.effect == ResolvedEffect::Creates)
        {
            if let Some(identity) = created_identity(expected, supplied) {
                let by_instance = subject_fact::identity_selectors(ir);
                if rows.held.iter().any(|row| {
                    row.entity == subject.entity
                        && (row.identity.as_ref() == Some(&identity)
                            || matches!(&identity, ScenarioValue::Instance { instance }
                                if by_instance && row.instance.as_ref() == Some(instance)))
                }) {
                    return Err("the creation names an identity a row already carries".into());
                }
            }
        }
    }
    // A branch no row bears on is decided without reading one (beyond10x/ess#552).
    if !rows_decide(ir.format(), command, expected) {
        return Ok(());
    }
    let reading = Reading::new(ir, command, supplied, rows)?.for_outcome(expected);
    // Which row-set branches answer before `expected` is the precedence plan's: under the
    // precedence order the row-set refusals in declaration order, then the accepting branches in
    // declaration order, then the default. Every row set is still read, in declaration order, so
    // a row set the rows cannot decide is the error it always was.
    let before: BTreeSet<&OutcomeName> = precedence::answers_before(ir.format(), command, expected)
        .into_iter()
        .map(|other| &other.name)
        .collect();
    for other in &command.outcomes {
        if before.contains(&other.name) && unrefutable(other) {
            return Err(format!(
                "`{}` is not decidedly passed over: it answers every request it is read for",
                other.name
            ));
        }
        let Some(taken) = reading.takes(other)? else {
            continue;
        };
        if before.contains(&other.name) && taken != Truth::False {
            return Err(format!(
                "`{}` is not decidedly passed over: its row set is {taken:?}",
                other.name
            ));
        }
    }
    if let Some(taken) = reading.takes(expected)? {
        if taken != Truth::True {
            return Err(format!("its own row set is {taken:?}"));
        }
    }
    for read in reads(expected) {
        if let Some(read) = reading.read(&read.value) {
            read?;
        }
    }
    Ok(())
}

/// Whether the creation `outcome` names a literal identity a row the steps left already carries,
/// where a row-set selector reads that entity's identity (ess/23, beyond10x/ess#463): such a
/// selector counts records by their key, and a target refuses a second record under one key
/// whatever the creator declares. Every other creation, and every older document, is left as it
/// was.
fn recreates(
    ir: &EssIr,
    outcome: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
    rows: &Rows,
) -> Result<(), String> {
    if !subject_fact::identity_selectors(ir) || outcome.error.is_some() {
        return Ok(());
    }
    let Some(subject) = outcome
        .subject
        .as_ref()
        .filter(|subject| subject.effect == ResolvedEffect::Creates)
    else {
        return Ok(());
    };
    let identity = &ir.entity(&subject.entity).identity.name;
    let keyed = ir
        .commands()
        .values()
        .filter(|command| uses(command))
        .filter_map(|command| selections_of(command).ok())
        .flatten()
        .any(|selection| {
            selection.entity == subject.entity
                && subject_fact::reads_key(&selection.filter, identity)
        });
    let Some(created) =
        created_identity(outcome, supplied).filter(|created| created.as_literal().is_some())
    else {
        return Ok(());
    };
    if keyed
        && rows
            .held
            .iter()
            .any(|row| row.entity == subject.entity && row.identity.as_ref() == Some(&created))
    {
        return Err("creates an identity a row the steps left already carries".into());
    }
    Ok(())
}

/// The identity a creation names, where the input supplies it.
fn created_identity(
    outcome: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Option<ScenarioValue> {
    let subject = outcome.subject.as_ref()?;
    let ResolvedInstance::Observed { event, field } = &subject.instance else {
        return None;
    };
    let source = outcome
        .payload
        .iter()
        .filter(|payload| payload.event == *event)
        .flat_map(|payload| &payload.fields)
        .find(|source| source.target == field.name)?;
    match &source.value {
        ResolvedPayloadValue::InputField { field, .. } => supplied.get(field).cloned(),
        _ => None,
    }
}

/// The values `outcome`'s filtered reads take on `rows`, under their settled keys.
fn selected_values(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
    rows: &Rows,
) -> BTreeMap<String, Determined> {
    let mut out = BTreeMap::new();
    let Ok(reading) = Reading::new(ir, command, supplied, rows) else {
        return out;
    };
    let reading = reading.for_outcome(outcome);
    for read in reads(outcome) {
        let Some(Ok(row)) = reading.read(&read.value) else {
            continue;
        };
        if let Some(value) = read_value(ir, &row) {
            out.insert(
                row.settled_as,
                Determined {
                    value,
                    type_ref: row.type_ref.clone(),
                },
            );
        }
    }
    out
}

/// The value a filtered read or a head takes from the row it reads: the identity the steps named,
/// a field they settled, or null for a field the creation left unwritten.
fn read_value(ir: &EssIr, read: &ReadRow<'_>) -> Option<ScenarioValue> {
    let row = read.row;
    let identity = &ir.entity(&row.entity).identity.name;
    if read.field == identity.as_str() {
        row.identity.clone()
    } else if let Some(held) = row.settled.get(read.field) {
        Some(held.value.clone())
    } else if row.unwritten.contains(read.field) {
        Some(ScenarioValue::Literal { value: Node::Null })
    } else {
        None
    }
}

/// The rows `steps` leave, deciding again every send of a row-set command among them where `check`
/// is set: the first whose required branch the rows do not decide is the error.
pub(super) fn walk(ir: &EssIr, steps: &[ScenarioStep], check: bool) -> Result<Rows, String> {
    let mut rows = Rows::default();
    let mut so_far = SetOff::default();
    set_off(ir, [], &mut so_far, &mut rows);
    for (at, step) in steps.iter().enumerate() {
        match step {
            ScenarioStep::ExecuteCommand {
                command: invoked,
                input,
                ..
            } => {
                let Some(command) = ir.commands().get(invoked.name()) else {
                    rows.all_opaque = true;
                    continue;
                };
                let expected = match steps.get(at + 1) {
                    Some(ScenarioStep::ExpectOutcome { outcome }) => command
                        .outcomes
                        .iter()
                        .find(|candidate| candidate.name == outcome.outcome),
                    _ => None,
                };
                let Some(expected) = expected else {
                    // An answer the scenario does not require: what it changed is not followed.
                    if command
                        .outcomes
                        .iter()
                        .any(|outcome| outcome.error.is_none())
                    {
                        rows.all_opaque = true;
                    }
                    let emitted = command.outcomes.iter().flat_map(|outcome| &outcome.emits);
                    set_off(ir, emitted, &mut so_far, &mut rows);
                    continue;
                };
                if check {
                    recreates(ir, expected, input, &rows)
                        .map_err(|why| format!("`{}/{}` {why}", command.name, expected.name))?;
                }
                if check && uses(command) {
                    consistent(ir, command, expected, input, &rows)
                        .map_err(|why| format!("`{}/{}` {why}", command.name, expected.name))?;
                }
                let captured = steps[at + 2..]
                    .iter()
                    .take_while(|step| !matches!(step, ScenarioStep::ExecuteCommand { .. }))
                    .find_map(|step| match step {
                        ScenarioStep::CaptureInstance {
                            instance, entity, ..
                        } => Some((instance.clone(), entity.clone())),
                        _ => None,
                    });
                apply(ir, command, expected, input, captured, &mut rows);
                set_off(ir, &expected.emits, &mut so_far, &mut rows);
            }
            ScenarioStep::EstablishEntity { .. }
            | ScenarioStep::DeliverEvent { .. }
            | ScenarioStep::RedeliverEvent { .. } => rows.all_opaque = true,
            _ => {}
        }
    }
    Ok(rows)
}

/// Whether the rows `steps` leave take `command`, sent `supplied` right after them, to `expected`:
/// every send among the steps decided again ([`walk`]), then this one ([`consistent`]). A binding's
/// invocation is such a send, made once its trigger has run (a downstream adopter's report of
/// 2026-10-26).
pub(super) fn decided_after(
    ir: &EssIr,
    steps: &[ScenarioStep],
    command: &ResolvedCommand,
    expected: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Result<(), String> {
    let rows = walk(ir, steps, true)?;
    consistent(ir, command, expected, supplied, &rows)
}

/// The states of the rows `steps` leave that the set effect (`instances:`) of `outcome` changes
/// when `command` is sent `supplied` right after them: each row of its entity its filter decidedly
/// selects, resting where the effect acts on it. `None` where the steps leave that entity's rows
/// unfollowed, or the branch has no set effect. A follow-up appended after another run selects
/// only these rows (`caller::shared_selection`), so they are all it can witness.
pub(super) fn changed_states(
    ir: &EssIr,
    steps: &[ScenarioStep],
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Option<Vec<StateName>> {
    let set = outcome.instances.as_ref()?;
    let rows = walk(ir, steps, false).ok()?;
    let input = literals(supplied);
    let changed = rows
        .of(&set.entity)
        .ok()?
        .into_iter()
        .filter(|row| match &set.effect {
            ResolvedEffect::Moves { transition } => transition.from.contains(&row.state),
            _ => true,
        })
        .filter(|row| {
            let filter = instances_decided(&set.filter, &row.settled, supplied);
            subject_fact::row_truth_with(
                ir,
                &row.entity,
                &row.settled,
                &row.unwritten,
                Some(&row.state),
                &filter,
                Some((command, &input)),
            ) == Truth::True
        })
        .map(|row| row.state.clone())
        .collect();
    Some(changed)
}

/// The bindings the steps so far have set off, and the events they have published.
#[derive(Default)]
struct SetOff<'ir> {
    published: BTreeSet<&'ir EventHandle>,
    fired: BTreeSet<&'ir BindingName>,
}

/// What a step publishing `emitted` sets off: every binding whose trigger is among the events the
/// steps have published, every binding a host poll sets off whatever the steps do, and every
/// binding an event those may publish sets off in turn. From that step on, the rows each one's
/// invoked command writes ([`bound_writes`]) are not the steps' to decide; a binding no step sets
/// off leaves them so (a downstream adopter's report of 2026-10-26: any binding writing the
/// selector's entity made its guard opaque, whatever the scenario sent).
fn set_off<'ir>(
    ir: &'ir EssIr,
    emitted: impl IntoIterator<Item = &'ir EventHandle>,
    so_far: &mut SetOff<'ir>,
    rows: &mut Rows,
) {
    so_far.published.extend(emitted);
    loop {
        let mut more = false;
        for (name, binding) in ir.bindings() {
            if so_far.fired.contains(name)
                || binding
                    .cause
                    .event()
                    .is_some_and(|trigger| !so_far.published.contains(trigger))
            {
                continue;
            }
            so_far.fired.insert(name);
            rows.opaque.extend(bound_writes(ir, binding));
            let outcomes = &ir.command(&binding.command).outcomes;
            so_far
                .published
                .extend(outcomes.iter().flat_map(|outcome| &outcome.emits));
            so_far.published.extend(binding.escalation.as_ref());
            so_far.published.extend(
                binding
                    .refusal_policy
                    .as_ref()
                    .and_then(|policy| policy.escalation()),
            );
            more = true;
        }
        if !more {
            return;
        }
    }
}

/// The entities whose rows `binding` may change: every entity a branch of the command it invokes
/// creates, moves, updates or deletes, as its subject, its `instances:` or an `affects:` entry. A
/// binding runs when the transport delivers, which a scenario's steps do not follow, so those rows
/// are not the steps' to decide once it is set off ([`set_off`]); every other entity's are, whatever
/// bindings the model declares (a downstream adopter's report of 2026-10-20: any binding at all
/// made every row-set guard opaque).
fn bound_writes(ir: &EssIr, binding: &ResolvedBinding) -> BTreeSet<EntityHandle> {
    let mut written = BTreeSet::new();
    for outcome in &ir.command(&binding.command).outcomes {
        if outcome.error.is_some() {
            continue;
        }
        if let Some(subject) = &outcome.subject {
            if !matches!(subject.effect, ResolvedEffect::Preserves) || !outcome.sets.is_empty() {
                written.insert(subject.entity.clone());
            }
        }
        if let Some(set) = &outcome.instances {
            written.insert(set.entity.clone());
        }
        written.extend(outcome.affects.iter().map(|affect| affect.entity.clone()));
    }
    written
}

/// What one taken branch does to the rows.
fn apply(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
    captured: Option<(InstanceName, EntityRef)>,
    rows: &mut Rows,
) {
    if outcome.error.is_some() {
        return;
    }
    for affect in &outcome.affects {
        rows.opaque.insert(affect.entity.clone());
    }
    if let Some(set) = &outcome.instances {
        rows.opaque.insert(set.entity.clone());
    }
    let Some(subject) = &outcome.subject else {
        return;
    };
    let entity = &subject.entity;
    match &subject.effect {
        ResolvedEffect::Creates => {
            let mut before = if uses(command) {
                selected_values(ir, command, outcome, supplied, rows)
            } else {
                BTreeMap::new()
            };
            before.extend(copied::values(
                ir,
                outcome,
                supplied,
                &BTreeMap::new(),
                rows,
            ));
            let settled = settled(ir, outcome, supplied, &before);
            let instance = captured
                .filter(|(_, captured)| *captured == EntityRef::from(entity))
                .map(|(instance, _)| instance);
            rows.held.push(Row {
                entity: entity.clone(),
                instance,
                identity: created_identity(outcome, supplied),
                state: subject
                    .into
                    .clone()
                    .unwrap_or_else(|| ir.entity(entity).lifecycle.initial.clone()),
                settled,
                unwritten: unwritten_by(ir, entity, outcome),
            });
        }
        ResolvedEffect::Moves { .. } | ResolvedEffect::Updates | ResolvedEffect::Preserves => {
            let ResolvedInstance::Supplied { field } = &subject.instance else {
                rows.opaque.insert(entity.clone());
                return;
            };
            let Some(named) = supplied.get(&field.name).cloned() else {
                rows.opaque.insert(entity.clone());
                return;
            };
            let mut before = rows
                .named(entity, &named)
                .map(|row| row.settled.clone())
                .unwrap_or_default();
            let read = copied::values(ir, outcome, supplied, &before, rows);
            before.extend(read);
            let determined = settled(ir, outcome, supplied, &before);
            let Some(row) = rows.named(entity, &named) else {
                rows.opaque.insert(entity.clone());
                return;
            };
            absorb(&mut row.settled, outcome, determined);
            row.unwritten = still_unwritten(&row.unwritten, outcome);
            // A re-key (ess/23, beyond10x/ess#429): the row answers to the identity written, and
            // the instance name the arrangement captured names the identity it left.
            if let Some(write) = outcome.identity_write(ir) {
                row.identity = row
                    .settled
                    .get(&write.target)
                    .map(|held| held.value.clone());
                row.instance = None;
            }
            if let ResolvedEffect::Moves { transition } = &subject.effect {
                row.state = transition.to.clone();
            }
        }
        ResolvedEffect::Deletes => {
            let ResolvedInstance::Supplied { field } = &subject.instance else {
                rows.opaque.insert(entity.clone());
                return;
            };
            let Some(named) = supplied.get(&field.name).cloned() else {
                rows.opaque.insert(entity.clone());
                return;
            };
            let before = rows.held.len();
            rows.held.retain(|row| {
                !(row.entity == *entity
                    && match &named {
                        ScenarioValue::Instance { instance } => {
                            row.instance.as_ref() == Some(instance)
                        }
                        other => row.identity.as_ref() == Some(other),
                    })
            });
            if rows.held.len() == before {
                rows.opaque.insert(entity.clone());
            }
        }
    }
}

// ---- the scenario's own arrangement -------------------------------------------------------------

/// Every instance name `steps` capture.
fn captured(steps: &[ScenarioStep]) -> BTreeSet<InstanceName> {
    steps
        .iter()
        .filter_map(|step| match step {
            ScenarioStep::CaptureInstance { instance, .. } => Some(instance.clone()),
            _ => None,
        })
        .collect()
}

/// The lowest further distinction whose instance name nothing in the scenario holds yet, claimed.
fn next(ir: &EssIr, entity: &EntityHandle, taken: &mut BTreeSet<InstanceName>) -> Distinction {
    let name = &ir.entity(entity).name;
    (1..=taken.len() + 64)
        .map(Distinction::further)
        .find(|distinction| taken.insert(instance_name(name, *distinction)))
        .unwrap_or(Distinction::UNKNOWN)
}

/// The value `row` holds for `field`, where it is a literal.
fn held<'r>(row: &'r Arrangement, field: &str) -> Option<&'r Node> {
    row.settled
        .get(field)
        .and_then(|held| held.value.as_literal())
}

/// Whether `value` is the zero of its kind: the value a target copying nothing would write.
fn zero(value: &Node) -> bool {
    match value {
        Node::Number(number) => number
            .exact_text()
            .trim_start_matches('-')
            .chars()
            .all(|digit| matches!(digit, '0' | '.')),
        Node::Text(text) => text.is_empty(),
        Node::Bool(flag) => !flag,
        Node::Null => true,
        _ => false,
    }
}

/// The other selectors of the command, and the rows the scenario already arranged for them: a
/// decoy of this selector is a row none of `filters` selects, and a selected row's copied value
/// differs from every row of `arranged` (beyond10x/ess#543).
#[derive(Clone, Copy, Default)]
struct Siblings<'s> {
    filters: &'s [Predicate],
    arranged: &'s [Arrangement],
}

/// What the searches of [`arrange_row`] for a row-set branch's rows found — the decoys, the
/// selected rows and the related rows of each attempt ([`Plan::arrange`]) — each kept under the key
/// of everything that search reads: the entity, the goal, the distinction, the owner, what its
/// `accept` reads, and the model, actors and thread context the branch is prepared in
/// ([`super::prepare_memo::context_key`]).
///
/// Every attempt of a branch's search arranges each selector's rows again after what the
/// selectors before it left, and the attempts differ only in the counts of the earlier selectors.
/// A decoy, row or related row is searched by creating rows toward its goal, which reads nothing
/// those earlier rows hold but the names they took (its distinction) and the owner rows the steps
/// hold; and every branch of the command, and every way of arranging it, searches the same ones
/// again. A command of seven row-set refusals over two entities asked a creator about 30 times per
/// attempt over some hundreds of attempts per branch, nearly all of them a decoy no creator places
/// that an earlier attempt had asked already, and its synthesis ran for more than 15 minutes where
/// its earlier releases took 24 s.
///
/// Kept per model while the model is remembered ([`super::made::kept`]), else for the one search.
/// Answering from memory does not change what a search decides: the beside searches it cut count
/// as cut again ([`super::related_guard::cuts`]).
struct Searched {
    /// The model, actors and thread context of the branch's preparation.
    context: super::memo_key::Key,
    rows: std::rc::Rc<SearchedRows>,
}

/// The rows [`Searched`] keeps, by context and search.
type SearchedRows = std::cell::RefCell<
    BTreeMap<(super::memo_key::Key, super::memo_key::Key), (Option<Arrangement>, usize)>,
>;

impl Searched {
    /// The memory of the searches for `ir`'s row sets under the thread's current context.
    fn new(ir: &EssIr, actors: &BTreeMap<QualifiedName, ActorRef>) -> Self {
        let context = super::memo_key::of(format_args!(
            "{}",
            super::prepare_memo::context_key(ir, actors)
        ));
        let rows =
            super::made::kept(ir, "row-set searches", SearchedRows::default).unwrap_or_default();
        Self { context, rows }
    }

    /// The row `search` finds, answered from memory where a search under `key` ran before.
    fn row(
        &self,
        key: super::memo_key::Key,
        search: impl FnOnce() -> Option<Arrangement>,
    ) -> Option<Arrangement> {
        let known = self.rows.borrow().get(&(self.context, key)).cloned();
        if let Some((row, cuts)) = known {
            super::related_guard::add_cuts(cuts);
            return row;
        }
        // No borrow is held while searching: a search below may ask the memory too.
        let before = super::related_guard::cuts();
        let row = search();
        let cuts = super::related_guard::cuts().saturating_sub(before);
        self.rows
            .borrow_mut()
            .insert((self.context, key), (row.clone(), cuts));
        row
    }
}

/// The rows one attempt arranges: a decoy per conjunct of `filter`, then `count` rows it selects,
/// the first of them refuting `foralls[violate]` where `violate` names one, then — where `count`
/// is not zero — a decoy per conjunct again. Each selected row's value of every field in `copied`
/// differs from zero, from every decoy's and from every row `siblings` arranged; no decoy is a row
/// a sibling selector selects. A decoy or selected row searched before under the same key is
/// answered from `searched`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn arrange_rows(
    ir: &EssIr,
    entity: &EntityHandle,
    filter: &Predicate,
    foralls: &[Predicate],
    (count, violate): (usize, Option<usize>),
    copied: &[&str],
    siblings: Siblings<'_>,
    head: &mut Head<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    taken: &mut BTreeSet<InstanceName>,
    (before, under, linked, subject): (
        &[ScenarioStep],
        Option<&InstanceName>,
        Option<&Linked>,
        Option<&Arrangement>,
    ),
    searched: &Searched,
) -> Option<Vec<Arrangement>> {
    let owners_held = held_owners(ir, entity, before, under);
    let owner = Owner {
        under,
        held: &owners_held,
        linked,
        subject,
    };
    // Everything a search of this selector reads beside its goal, its distinction and what its
    // `accept` reads.
    let owner_key = super::memo_key::of(format_args!(
        "{entity:?}|{}|{under:?}|{owners_held:?}|{:?}|{subject:?}",
        super::memo_key::Actors(actors),
        linked.map(|linked| (&linked.conjunct, &linked.fields, &linked.held, &linked.rows)),
    ));
    let copied_values = |rows: &[Arrangement]| -> Vec<Vec<Option<Node>>> {
        rows.iter()
            .map(|row| {
                copied
                    .iter()
                    .map(|field| held(row, field).cloned())
                    .collect()
            })
            .collect()
    };
    // Whether the steps so far, and `row`'s after them, leave every row-set command they send
    // taking the branch it is required to: a row arranged through such a command is kept only
    // where the rows before it decide that command's branch.
    let follows = |arranged: &[Arrangement], row: &Arrangement| {
        let mut steps = before.to_vec();
        for earlier in arranged {
            steps.extend(earlier.steps.iter().cloned());
        }
        steps.extend(row.steps.iter().cloned());
        walk(ir, &steps, true).is_ok()
    };
    let truth = |row: &Arrangement, predicate: &Predicate| {
        subject_fact::row_truth_with(
            ir,
            entity,
            &row.settled,
            &row.unwritten,
            Some(&row.state),
            predicate,
            None,
        )
    };
    let conjuncts: Vec<Predicate> = match filter {
        Predicate::All(children) if children.len() > 1 => children.clone(),
        other => vec![other.clone()],
    };
    // Where the selector pins every member of the identity, a decoy refuting any other conjunct
    // carries the selected row's identity: it is that same record, so a branch needing a selected
    // row arranges none, and the empty branch arranges it (ess/23, beyond10x/ess#463).
    let identity = &ir.entity(entity).identity.name;
    let one_record =
        count > 0 && subject_fact::identity_selectors(ir) && pins_identity(ir, entity, filter);
    // One decoy per conjunct, refuting that conjunct alone, each holding a copied value no row of
    // `selected` holds.
    let place_decoys = |arranged: &mut Vec<Arrangement>,
                        taken: &mut BTreeSet<InstanceName>,
                        selected: &[Arrangement]| {
        for (missed, miss) in misses(filter).into_iter().enumerate() {
            if one_record && !subject_fact::reads_key(&conjuncts[missed], identity) {
                continue;
            }
            // Decidedly not selected, by this conjunct: it is false, and no other is. A conjunct
            // that reads what the missed one says is absent stays unknown, and is no other's
            // refutation.
            // Nor is it a row another selector of the command selects: there it would be that
            // selector's row, not a decoy (two sides of one slot differ by one conjunct).
            let accept = |row: &Arrangement| {
                truth(row, filter) == Truth::False
                    && conjuncts.iter().enumerate().all(|(at, conjunct)| {
                        (truth(row, conjunct) == Truth::False) == (at == missed)
                    })
                    && siblings
                        .filters
                        .iter()
                        .all(|other| truth(row, other) == Truth::False)
                    && copied.iter().all(|field| {
                        selected
                            .iter()
                            .all(|chosen| held(row, field) != held(chosen, field))
                    })
            };
            let distinction = next(ir, entity, taken);
            let key = super::memo_key::of(format_args!(
                "decoy|{owner_key}|{miss:?}|{distinction:?}|{missed}|{filter:?}|{:?}|{copied:?}|{:?}",
                siblings.filters,
                copied_values(selected),
            ));
            // A decoy no creating command arranges with the rows before it decided is left out:
            // it would catch a target ignoring that conjunct, and the scenario stands without it.
            if let Some(row) = searched.row(key, || {
                arrange_row(ir, entity, &miss, actors, (distinction, owner), &accept)
            }) {
                if follows(arranged, &row) {
                    arranged.push(row);
                }
            }
        }
    };
    let mut arranged: Vec<Arrangement> = Vec::new();
    place_decoys(&mut arranged, taken, &[]);
    let decoys = arranged.clone();
    let goal_for = |nth: usize| {
        let mut goal = vec![filter.clone()];
        for (index, forall) in foralls.iter().enumerate() {
            goal.push(if nth == 0 && violate == Some(index) {
                Predicate::Not(Box::new(forall.clone()))
            } else {
                forall.clone()
            });
        }
        Predicate::All(goal)
    };
    // Every copied value of `row` differs from zero, from every decoy's, from every row a sibling
    // selector arranged, and from every row of `chosen`.
    // A head read (ess/27) also reads the identity the arrangement sent, which no settled field
    // holds; a filtered read keeps reading what it read.
    let order_by = head.order_by;
    let copy = |row: &Arrangement, field: &str| {
        if order_by.is_some() {
            arranged_key(ir, entity, row, field)
        } else {
            held(row, field).cloned()
        }
    };
    let fresh = |row: &Arrangement, chosen: &[Arrangement]| {
        copied.iter().all(|field| {
            copy(row, field).is_some_and(|value| {
                !zero(&value)
                    && decoys
                        .iter()
                        .chain(siblings.arranged)
                        .chain(chosen)
                        .all(|decoy| copy(decoy, field).as_ref() != Some(&value))
            })
        })
    };
    if let Some(order_by) = order_by.filter(|_| count >= 2) {
        let placed = |rows: &[Arrangement]| {
            let mut steps = before.to_vec();
            for row in decoys.iter().chain(rows) {
                steps.extend(row.steps.iter().cloned());
            }
            walk(ir, &steps, true).is_ok()
        };
        let holds = |row: &Arrangement, goal: &Predicate| truth(row, goal) == Truth::True;
        // The rows the steps so far leave that the selector already selects, by their keys: the
        // related rows another selector's test placed in this one's scope (beyond10x/ess#618). A
        // row a key of which the steps leave undetermined is no row the head is ranked against.
        let already: Vec<Vec<Node>> = walk(ir, before, false)
            .map(|rows| {
                rows.held
                    .iter()
                    .filter(|row| {
                        row.entity == *entity
                            && subject_fact::row_truth_with(
                                ir,
                                entity,
                                &row.settled,
                                &row.unwritten,
                                Some(&row.state),
                                filter,
                                None,
                            ) == Truth::True
                    })
                    .filter_map(|row| {
                        order_by
                            .iter()
                            .map(|ranking| row_key(ir, row, &ranking.field))
                            .collect::<Option<Vec<Node>>>()
                    })
                    .collect()
            })
            .unwrap_or_default();
        arranged.extend(arrange_head(
            ir,
            entity,
            order_by,
            count,
            (&goal_for, &holds, &fresh, &placed),
            (actors, owner),
            taken,
            &mut *head.gaps,
            (&already, head.crowded),
        )?);
    } else {
        for nth in 0..count {
            let goal = goal_for(nth);
            let accept = |row: &Arrangement| truth(row, &goal) == Truth::True && fresh(row, &[]);
            let distinction = next(ir, entity, taken);
            let key = super::memo_key::of(format_args!(
                "row|{owner_key}|{goal:?}|{distinction:?}|{copied:?}|{:?}|{:?}",
                copied_values(&decoys),
                copied_values(siblings.arranged),
            ));
            let row = searched.row(key, || {
                arrange_row(ir, entity, &goal, actors, (distinction, owner), &accept)
            })?;
            if !follows(&arranged, &row) {
                return None;
            }
            arranged.push(row);
        }
    }
    // The decoys again after the selected rows. A decoy holds every value the selector reads but
    // the one its conjunct refutes, so the selected rows are then neither the oldest nor the newest
    // record of any value they share with one, and a target keeping one record per value — the
    // newest or the oldest replacing the rest — answers from a decoy.
    if count > 0 {
        let selected = arranged[decoys.len()..].to_vec();
        place_decoys(&mut arranged, taken, &selected);
    }
    Some(arranged)
}

/// The order of the head a branch reads from a selector, where it reads one (ess/27,
/// beyond10x/ess#543), and where the witness gaps the arrangement could not close are recorded.
struct Head<'h> {
    order_by: Option<&'h [Ranking]>,
    gaps: &'h mut Vec<RefusalCause>,
    /// Set where rows the selector already selected left no arrangement ranking the head above
    /// them (beyond10x/ess#618).
    crowded: &'h std::cell::Cell<bool>,
}

/// What [`arrange_head`] reads of its caller: the goal of the `nth` selected row, whether a row
/// satisfies a goal, whether a row's copied values are fresh beside some chosen rows, and whether a
/// sequence of rows placed after the decoys leaves every row-set command it sends decided.
type HeadChecks<'c> = (
    &'c dyn Fn(usize) -> Predicate,
    &'c dyn Fn(&Arrangement, &Predicate) -> bool,
    &'c dyn Fn(&Arrangement, &[Arrangement]) -> bool,
    &'c dyn Fn(&[Arrangement]) -> bool,
);

/// The value `row` holds for the ranking key `name`: its identity where the arrangement sent it
/// as a literal input, its held state, or a stored field it settled.
fn arranged_key(ir: &EssIr, entity: &EntityHandle, row: &Arrangement, name: &str) -> Option<Node> {
    if ordered_head::is_identity(ir, entity, name) {
        if let Some(held) = held(row, name) {
            return Some(held.clone());
        }
        return row.steps.iter().find_map(|step| {
            let ScenarioStep::ExecuteCommand { command, input, .. } = step else {
                return None;
            };
            let command = ir.commands().get(command.name())?;
            command.outcomes.iter().find_map(|outcome| {
                let creates = outcome.subject.as_ref().is_some_and(|subject| {
                    subject.entity == *entity && subject.effect == ResolvedEffect::Creates
                });
                let field = super::published_identity_input(outcome).filter(|_| creates)?;
                input.get(field)?.as_literal().cloned()
            })
        });
    }
    if name == ess_domain::entity::EntitySpec::STATE
        && !ir
            .entity(entity)
            .fields
            .iter()
            .any(|field| field.name == name)
    {
        return Some(Node::Text(row.state.to_string()));
    }
    held(row, name).cloned()
}

/// `field` compared with `value` by `op`, as a predicate over the candidate row.
fn compared(field: &str, op: CompareOp, value: &Node) -> Option<Predicate> {
    Some(Predicate::Compare {
        left: Operand::Fact(FactPath::from_segments([field.to_owned()])),
        op,
        right: Operand::Literal(super::fact_value(value)?),
        kind: ess_primitives::predicate::CompareKind::Value,
    })
}

/// The selected rows of a branch reading the head by `order_by` (`docs/design/ordered-related-head.md`,
/// "Synthesis"): S1, S2 and S3 (or S1 and S2 for `count` two) created in that order, the first key
/// steered so that S2 ranks first, S1 second and S3 last; then, for each key after the first, a
/// tie row created before S2 that agrees with S2 on every key before it and loses on that one. A
/// tie no creating input steers is left out and recorded in `gaps`, and the scenario stands. Rows
/// the selector `already` selects, by their keys, rank below S2 and tie no arranged row
/// (beyond10x/ess#618); where no arrangement does so, `crowded` is set and the rows arranged
/// without regard to them stand with a gap.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn arrange_head(
    ir: &EssIr,
    entity: &EntityHandle,
    order_by: &[Ranking],
    count: usize,
    (goal_for, holds, fresh, placed): HeadChecks<'_>,
    (actors, owner): (&BTreeMap<QualifiedName, ActorRef>, Owner<'_>),
    taken: &mut BTreeSet<InstanceName>,
    gaps: &mut Vec<RefusalCause>,
    (already, crowded): (&[Vec<Node>], &std::cell::Cell<bool>),
) -> Option<Vec<Arrangement>> {
    use std::cmp::Ordering;
    let value = |row: &Arrangement, name: &str| arranged_key(ir, entity, row, name);
    let on = |ranking: &Ranking, left: &Arrangement, right: &Arrangement| {
        ordered_head::on(
            ir,
            entity,
            ranking,
            value(left, &ranking.field).as_ref(),
            value(right, &ranking.field).as_ref(),
        )
    };
    let first = &order_by[0];
    let by_identity = ordered_head::is_identity(ir, entity, &first.field);
    let last = order_by.len() - 1;
    let tie_breaks_up = order_by[last].direction == Direction::Ascending;
    // Distinctions, claimed in ascending order and dealt so that the identities a further
    // distinction moves rank as the arrangement needs them: by identity alone, S2 first; with a key
    // before the identity, the tie row T loses to S2 on it. `accept` checks; the dealing proposes.
    let deal =
        |taken: &mut BTreeSet<InstanceName>, flip: bool| -> (Vec<Distinction>, Distinction) {
            let pool: Vec<Distinction> = (0..=count).map(|_| next(ir, entity, taken)).collect();
            if by_identity {
                let mut ranked: Vec<Distinction> = pool[..count].to_vec();
                if first.direction == Direction::Descending {
                    ranked.reverse();
                }
                // S1 second, S2 first, S3 third.
                let mut dealt = vec![ranked[1], ranked[0]];
                dealt.extend(ranked.get(2).copied());
                (dealt, pool[count])
            } else if tie_breaks_up != flip {
                (pool[..count].to_vec(), pool[count])
            } else {
                (pool[1..].to_vec(), pool[0])
            }
        };
    let (better, worse) = if first.direction == Direction::Descending {
        (CompareOp::Gt, CompareOp::Lt)
    } else {
        (CompareOp::Lt, CompareOp::Gt)
    };
    // How an arranged row ranks against a row the selector already selected, by every key.
    let against = |row: &Arrangement, keys: &[Node]| {
        for (ranking, key) in order_by.iter().zip(keys) {
            match ordered_head::on(
                ir,
                entity,
                ranking,
                value(row, &ranking.field).as_ref(),
                Some(key),
            )? {
                Ordering::Equal => {}
                decided => return Some(decided),
            }
        }
        Some(Ordering::Equal)
    };
    // S2 ranks above every row already selected, and no arranged row ties one on every key.
    let clear = |selected: &[Arrangement]| {
        already.iter().all(|keys| {
            against(&selected[1], keys) == Some(Ordering::Less)
                && selected
                    .iter()
                    .all(|row| against(row, keys) != Some(Ordering::Equal))
        })
    };
    // The first already selected row on the first key, which S2 is steered above where the rows
    // arranged without regard to it do not clear it.
    let leading = already
        .iter()
        .filter_map(|keys| keys.first())
        .min_by(|left, right| {
            ordered_head::on(ir, entity, first, Some(left), Some(right)).unwrap_or(Ordering::Equal)
        });
    let rank = |rows_at: &[Distinction], above: Option<&Node>| -> Option<Vec<Arrangement>> {
        let mut selected: Vec<Arrangement> = Vec::new();
        for (nth, distinction) in rows_at.iter().enumerate() {
            let mut goal = goal_for(nth);
            let wanted = match nth {
                0 => None,
                1 => Some(Ordering::Less),
                _ => Some(Ordering::Greater),
            };
            if let (Some(wanted), false) = (wanted, by_identity) {
                let op = if wanted == Ordering::Less {
                    better
                } else {
                    worse
                };
                if let Some(steer) = value(&selected[0], &first.field)
                    .and_then(|held| compared(&first.field, op, &held))
                {
                    goal = Predicate::All(vec![goal, steer]);
                }
            }
            if let (1, Some(above), false) = (nth, above, by_identity) {
                if let Some(steer) = compared(&first.field, better, above) {
                    goal = Predicate::All(vec![goal, steer]);
                }
            }
            let accept = |row: &Arrangement| {
                holds(row, &goal)
                    && fresh(row, &selected)
                    && wanted.is_none_or(|wanted| on(first, row, &selected[0]) == Some(wanted))
                    && (nth < 2 || on(first, row, &selected[1]) == Some(Ordering::Greater))
                    && (above.is_none()
                        || already.iter().all(|keys| {
                            let ranked = against(row, keys);
                            ranked != Some(Ordering::Equal)
                                && (nth != 1 || ranked == Some(Ordering::Less))
                        }))
            };
            selected.push(arrange_row(
                ir,
                entity,
                &goal,
                actors,
                (*distinction, owner),
                &accept,
            )?);
        }
        placed(&selected).then_some(selected)
    };
    let (rows_at, mut tie_at) = deal(taken, false);
    let mut unregarded = rank(&rows_at, None);
    // Where a key's declared range leaves no value beyond S1 on the side S2 must take, S1 is dealt
    // the distinction at the other end of the pool and the rows are steered from there; only an
    // arrangement that otherwise fails is dealt again, so every other suite keeps its rows.
    if unregarded.is_none() && !by_identity {
        let kept = taken.clone();
        let (rows_at, flipped) = deal(taken, true);
        unregarded = rank(&rows_at, None);
        if unregarded.is_some() {
            tie_at = flipped;
        } else {
            *taken = kept;
        }
    }
    // Rows the selector already selects — the related rows another selector's test placed in this
    // one's scope (beyond10x/ess#618) — were created before S1: where S2 does not rank above them,
    // or an arranged row ties one, the head would be one of them, the first created, or no head at
    // all under `ties: unordered`. The rows are arranged again, S2 steered above them.
    let selected = match (unregarded, leading) {
        (Some(selected), _) if clear(&selected) => selected,
        (unregarded, Some(leading)) => {
            let kept = taken.clone();
            let (rows_at, again) = deal(taken, false);
            if let Some(selected) = rank(&rows_at, Some(leading)).filter(|selected| clear(selected))
            {
                tie_at = again;
                selected
            } else {
                *taken = kept;
                let selected = unregarded?;
                crowded.set(true);
                gaps.push(gap(
                    format!("{}: `{}`", entity.name(), first.field),
                    ordered_head::CROWDED,
                ));
                selected
            }
        }
        (unregarded, None) => unregarded?,
    };
    // The tie rows, each created before S2.
    let mut ties: Vec<Arrangement> = Vec::new();
    for at in 1..order_by.len() {
        if by_identity {
            break;
        }
        let ranking = &order_by[at];
        // The last key of a total order; never one under `ties: unordered`, which holds none.
        let identity = ordered_head::is_identity(ir, entity, &ranking.field);
        if identity && value(&selected[1], &ranking.field).is_none() {
            gaps.push(gap(
                format!("{}: `{}`", entity.name(), ranking.field),
                ordered_head::MINTED,
            ));
            continue;
        }
        let mut goal = vec![goal_for(1)];
        for earlier in &order_by[..at] {
            if let Some(pinned) = value(&selected[1], &earlier.field)
                .and_then(|held| compared(&earlier.field, CompareOp::Eq, &held))
            {
                goal.push(pinned);
            }
        }
        if !identity {
            let op = if ranking.direction == Direction::Descending {
                CompareOp::Lt
            } else {
                CompareOp::Gt
            };
            if let Some(steer) = value(&selected[1], &ranking.field)
                .and_then(|held| compared(&ranking.field, op, &held))
            {
                goal.push(steer);
            }
        }
        let goal = Predicate::All(goal);
        let chosen: Vec<Arrangement> = selected.iter().chain(&ties).cloned().collect();
        let accept = |row: &Arrangement| {
            holds(row, &goal)
                && fresh(row, &chosen)
                && order_by[..at]
                    .iter()
                    .all(|earlier| on(earlier, row, &selected[1]) == Some(Ordering::Equal))
                && on(ranking, row, &selected[1]) == Some(Ordering::Greater)
        };
        let distinction = if identity {
            tie_at
        } else {
            next(ir, entity, taken)
        };
        let Some(tie) = arrange_row(ir, entity, &goal, actors, (distinction, owner), &accept)
        else {
            gaps.push(gap(
                format!("{}: `{}`", entity.name(), ranking.field),
                ordered_head::UNSTEERED,
            ));
            continue;
        };
        ties.push(tie);
    }
    let mut placed_rows = vec![selected[0].clone()];
    placed_rows.extend(ties.iter().cloned());
    placed_rows.extend(selected[1..].iter().cloned());
    // Ties placed before S2 that leave a row-set command the steps send undecided are left out,
    // named, and the scenario stands on S1, S2 and S3.
    if !ties.is_empty() && !placed(&placed_rows) {
        gaps.push(gap(
            format!("{}: a tie created before the head", entity.name()),
            ordered_head::UNSTEERED,
        ));
        return Some(selected);
    }
    Some(placed_rows)
}

/// The owner the rows of a selector are created under (beyond10x/ess#553, #621).
#[derive(Clone, Copy)]
struct Owner<'o> {
    /// The subject the send addresses, which the rows are filed under by their owner link.
    under: Option<&'o InstanceName>,
    /// The literal identities of the rows of the owning entity the steps so far hold.
    held: &'o [FactValue],
    /// The related row the rows are created naming, where the selector compares a field of
    /// theirs with the input naming it (beyond10x/ess#682).
    linked: Option<&'o Linked>,
    /// The addressed subject `under` names, as the setup left it, where the rows' creator is
    /// steered on it ([`Arranging::held_under`]): its refusals of that subject on its stored
    /// fields are decided per input on the values it settled.
    subject: Option<&'o Arrangement>,
}

impl Owner<'_> {
    /// No subject, and no held owner a goal names.
    const NONE: Owner<'static> = Owner {
        under: None,
        held: &[],
        linked: None,
        subject: None,
    };

    /// Whether `goal` pins the owner link of `entity` to the identity of a row the steps hold: a
    /// conjunct `via == <literal>` naming it, as a published value written into a selector's
    /// filter leaves it (beyond10x/ess#621). Such a row is created naming that owner, not under an
    /// owner of its own, which no goal pinning the link to another row's identity would select.
    fn names_held(&self, ir: &EssIr, entity: &EntityHandle, goal: &Predicate) -> bool {
        let Some(owned) = ir.owner_of(entity) else {
            return false;
        };
        let mut conjuncts: Vec<&Predicate> = Vec::new();
        conjoined(goal, &mut conjuncts);
        conjuncts.iter().any(|conjunct| match conjunct {
            Predicate::Compare {
                left: Operand::Fact(path),
                op: CompareOp::Eq,
                right: Operand::Literal(value),
                ..
            }
            | Predicate::Compare {
                left: Operand::Literal(value),
                op: CompareOp::Eq,
                right: Operand::Fact(path),
                ..
            } => path.segments() == [owned.via.to_owned()] && self.held.contains(value),
            _ => false,
        })
    }
}

/// Every conjunct of `predicate`, nested conjunctions flattened.
fn conjoined<'p>(predicate: &'p Predicate, out: &mut Vec<&'p Predicate>) {
    match predicate {
        Predicate::All(children) => {
            for child in children {
                conjoined(child, out);
            }
        }
        other => out.push(other),
    }
}

/// The literal identities of the rows of `entity`'s owner the steps `before` leave, where `entity`
/// has an owner and the rows are not filed under an addressed subject; empty otherwise.
fn held_owners(
    ir: &EssIr,
    entity: &EntityHandle,
    before: &[ScenarioStep],
    under: Option<&InstanceName>,
) -> Vec<FactValue> {
    let Some(owned) = ir.owner_of(entity).filter(|_| under.is_none()) else {
        return Vec::new();
    };
    let Ok(rows) = walk(ir, before, false) else {
        return Vec::new();
    };
    rows.held
        .iter()
        .filter(|row| row.entity == owned.owner)
        .filter_map(|row| row.identity.as_ref()?.as_literal())
        .filter_map(super::fact_value)
        .collect()
}

/// The addressed subject's link, state and settled rows [`arrange_row`] files its rows under.
type HeldSubject = (
    BTreeMap<String, InstanceName>,
    BTreeMap<InstanceName, StateName>,
    super::related_guard::HeldRows,
);

/// The subject `owner` addresses as the row the entity's owner link names, where it addresses one.
fn held_under_subject(ir: &EssIr, entity: &EntityHandle, owner: Owner<'_>) -> Option<HeldSubject> {
    let subject = owner.subject?;
    let link = ir.owner_of(entity)?;
    Some((
        BTreeMap::from([(link.via.to_owned(), subject.instance.clone())]),
        BTreeMap::from([(subject.instance.clone(), subject.state.clone())]),
        super::related_guard::HeldRows::from([(subject.instance.clone(), subject.settled.clone())]),
    ))
}

/// One row `accept` takes, its creating input steered by `goal`; where no creator's input maps every
/// field `goal` reads — an `Optional` field one creator leaves unwritten — by the conjuncts over the
/// required fields alone, and then by nothing. `accept` decides; the steering only proposes.
fn arrange_row(
    ir: &EssIr,
    entity: &EntityHandle,
    goal: &Predicate,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, owner): (Distinction, Owner<'_>),
    accept: &dyn Fn(&Arrangement) -> bool,
) -> Option<Arrangement> {
    SEARCHES.with(|count| count.set(count.get() + 1));
    let optional: BTreeSet<&str> = ir
        .entity(entity)
        .fields
        .iter()
        .filter(|field| field.type_ref.is_optional())
        .map(|field| field.name.as_str())
        .collect();
    let required = |predicate: &Predicate| {
        !predicate
            .fact_paths()
            .iter()
            .any(|path| optional.contains(path.namespace()))
    };
    let relaxed = match goal {
        Predicate::All(children) => Predicate::All(
            children
                .iter()
                .filter(|child| required(child))
                .cloned()
                .collect(),
        ),
        other if required(other) => other.clone(),
        _ => Predicate::Always,
    };
    if let Some(linked) = owner.linked {
        // Every row names the related row the send names, and only rows created naming it are
        // taken: the link conjunct is out of `goal`, and this is what holds it.
        let accept = |row: &Arrangement| linked.names(row) && accept(row);
        let create = |steer: &Predicate, accept: &dyn Fn(&Arrangement) -> bool| {
            super::arrange_toward_held(
                ir,
                entity,
                steer,
                actors,
                distinction,
                &linked.fields,
                (&linked.held, &linked.rows),
                accept,
            )
        };
        return [goal.clone(), relaxed, Predicate::Always]
            .iter()
            .find_map(|steer| create(steer, &accept))
            .or_else(|| {
                // Rows whose creator copies the related row's identity name it through the row it
                // is sent, which is the linked one.
                copied::steered_held(
                    ir,
                    entity,
                    goal,
                    actors,
                    (distinction, &|_| distinction),
                    &linked.fields,
                    (&linked.held, &linked.rows),
                    &accept,
                )
            })
            .or_else(|| {
                arrange_then_updated(ir, entity, goal, actors, distinction, &create, &accept)
            });
    }
    // Rows filed under the addressed subject, their creator's input steered on the subject as it
    // was created, so a refusal of that subject comparing it with the input passes: a child row
    // sent the tenant its parent holds.
    let held_subject = held_under_subject(ir, entity, owner);
    let create = |steer: &Predicate, accept: &dyn Fn(&Arrangement) -> bool| {
        if let Some((fields, held, rows)) = &held_subject {
            // Where the rows' creator guards a second related row on the input too, that row is
            // created for the input sent ([`super::arrange_toward_beside`]).
            return super::arrange_toward_held(
                ir,
                entity,
                steer,
                actors,
                distinction,
                fields,
                (held, rows),
                accept,
            )
            .or_else(|| {
                super::arrange_toward_beside(
                    ir,
                    entity,
                    steer,
                    actors,
                    distinction,
                    fields,
                    (held, rows),
                    accept,
                )
            });
        }
        if owner.under.is_none() && owner.names_held(ir, entity, steer) {
            arrange_toward_named_owner(ir, entity, steer, actors, distinction, accept)
        } else {
            arrange_toward_owned(ir, entity, steer, actors, distinction, owner.under, accept)
        }
    };
    copied::steered(ir, entity, goal, actors, (distinction, owner.under), accept)
        .or_else(|| {
            [goal.clone(), relaxed, Predicate::Always]
                .iter()
                .find_map(|steer| create(steer, accept))
        })
        .or_else(|| arrange_then_updated(ir, entity, goal, actors, distinction, &create, accept))
}

/// How [`arrange_row`] creates one row toward a steer, the row taken where `accept` takes it.
type Create<'c> = dyn Fn(&Predicate, &dyn Fn(&Arrangement) -> bool) -> Option<Arrangement> + 'c;

/// One row `accept` takes, created toward the conjuncts of `goal` no `updates:` branch writes and
/// then sent that branch, its input steered toward the conjuncts over the fields it writes from its
/// input (beyond10x/ess#626): a field the creating command leaves unset, or sets to one value
/// alone, that a later command sets. Tried only where no creation alone is taken. A branch guarded
/// by the row's stored fields, by a related row or a row set, or decided by an injected external
/// outcome, is not used: its input is not this function's to choose.
fn arrange_then_updated(
    ir: &EssIr,
    entity: &EntityHandle,
    goal: &Predicate,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    create: &Create<'_>,
    accept: &dyn Fn(&Arrangement) -> bool,
) -> Option<Arrangement> {
    let mut conjuncts: Vec<&Predicate> = Vec::new();
    conjoined(goal, &mut conjuncts);
    let terminal = &ir.entity(entity).lifecycle.terminal;
    for driver in ir.drivers_of(entity) {
        if !matches!(driver.effect, ResolvedEffect::Updates)
            || driver.outcome.test_strategy == ess_domain::command::TestStrategy::InjectFault
            || subject_fact::uses(driver.command)
            || super::related_guard::uses(driver.command)
            || uses(driver.command)
        {
            continue;
        }
        // The fields the branch writes from its input unchanged, by the input each is written from.
        let mapped: BTreeMap<&str, &str> = driver
            .outcome
            .sets
            .iter()
            .filter(|set| set.conversion.is_none())
            .filter_map(|set| match &set.value {
                ResolvedPayloadValue::InputField { field, .. } => {
                    Some((set.target.as_str(), field.as_str()))
                }
                _ => None,
            })
            .collect();
        let writes = |predicate: &Predicate| {
            predicate
                .fact_paths()
                .iter()
                .any(|path| mapped.contains_key(path.namespace()))
        };
        let (later, first): (Vec<&Predicate>, Vec<&Predicate>) = conjuncts
            .iter()
            .copied()
            .partition(|conjunct| writes(conjunct));
        if later.is_empty() {
            continue;
        }
        let onto = |path: &FactPath| match path.segments().split_first() {
            Some((head, tail)) => mapped.get(head.as_str()).map_or_else(
                || path.clone(),
                |field| {
                    FactPath::from_segments(
                        field
                            .split('.')
                            .map(str::to_owned)
                            .chain(tail.iter().cloned()),
                    )
                },
            ),
            None => path.clone(),
        };
        let toward = super::map_paths(&Predicate::All(later.into_iter().cloned().collect()), &onto);
        let mut guards = vec![&toward];
        guards.extend(when(driver.outcome));
        let Ok(inputs) = candidates(ir, driver.command, &guards, distinction) else {
            continue;
        };
        // The row `created` leaves once the branch is sent to it with the first input `accept`
        // takes the result of.
        let updated = |created: &Arrangement| {
            if terminal.contains(&created.state) {
                return None;
            }
            inputs.iter().find_map(|input| {
                if super::selects_branch(
                    ir,
                    driver.command,
                    driver.outcome,
                    Some(&created.state),
                    input,
                ) != Ok(true)
                {
                    return None;
                }
                let invoked = super::invoke_with(
                    ir,
                    &driver,
                    Some(&created.instance),
                    actors,
                    &BTreeMap::new(),
                    input,
                );
                let mut next = created.clone();
                next.steps.extend(invoked.steps);
                next.source.extend(invoked.source);
                next.absorb(driver.outcome, invoked.settled);
                accept(&next).then_some(next)
            })
        };
        let steer = Predicate::All(first.into_iter().cloned().collect());
        if let Some(created) = create(&steer, &|row| updated(row).is_some()) {
            return updated(&created);
        }
    }
    None
}

/// What one branch's arrangement reads per selector of its command, in the order the selectors
/// first appear: the filter with the input and subject written in, the `forall` predicates of the
/// row-set guards over it, and the fields the branch copies from the rows it selects.
struct Plan<'p> {
    command: &'p ResolvedCommand,
    outcome: &'p ResolvedOutcome,
    selections: &'p [&'p ResolvedRowSelection],
    filters: Vec<Predicate>,
    /// The subject each selector's rows are arranged under, by their owner link (beyond10x/ess#553),
    /// as the setup left it.
    owners: Vec<Option<&'p Arrangement>>,
    /// Whether the rows arranged under the subject are created steered on it
    /// ([`Arranging::held_under`]).
    held_under: bool,
    /// The related row each selector's rows are created naming, where one is linked
    /// (beyond10x/ess#682).
    links: &'p [Option<Linked>],
    foralls: Vec<Vec<Predicate>>,
    copied: Vec<Vec<&'p str>>,
    /// The order of the head the branch reads from each selector, where it reads one (ess/27).
    heads: Vec<Option<&'p [Ranking]>>,
    /// Whether an attempt found no arrangement ranking a head above the rows its selector already
    /// selected (beyond10x/ess#618).
    crowded: std::cell::Cell<bool>,
    /// What the selectors arranged so far left, one level per selector, for the counts and the
    /// refuted `forall` of the attempt that arranged them ([`Plan::arrange`]).
    levels: std::cell::RefCell<Vec<Level>>,
    /// What the searches for this branch's rows found, and every search before it under the same
    /// context ([`Searched`]).
    searched: Searched,
}

/// What one attempt of [`Plan::arrange`] arranges: the steps, the rows and the witness gaps.
type Attempt = (Vec<ScenarioStep>, Vec<Arrangement>, Vec<RefusalCause>);

/// What [`Plan::arrange`] left after one selector: the count and the refuted `forall` it was
/// arranged for, what the next selector starts from, or the index of the selector whose rows could
/// not be arranged, and how many beside searches arranging it cut.
struct Level {
    key: (usize, Option<usize>),
    left: Result<Left, usize>,
    cuts: usize,
}

/// The state [`Plan::arrange`] carries from one selector to the next.
#[derive(Clone)]
struct Left {
    steps: Vec<ScenarioStep>,
    taken: BTreeSet<InstanceName>,
    arranged: Vec<Arrangement>,
    gaps: Vec<RefusalCause>,
    failing: Vec<(usize, Vec<related_rows::Test>, Predicate)>,
}

/// How [`Plan::new`] closes a predicate over the input and subject, and the values the send
/// supplies.
type Closing<'c> = (
    &'c dyn Fn(&Predicate) -> Predicate,
    &'c BTreeMap<String, ScenarioValue>,
);

/// The selections of a branch and, beside each, the owner row arranged under it (beyond10x/ess#553)
/// and the related row its rows are created naming (beyond10x/ess#682).
type Selections<'p> = (
    &'p [&'p ResolvedRowSelection],
    &'p [Option<(Predicate, Arrangement)>],
    &'p [Option<Linked>],
);

impl<'p> Plan<'p> {
    /// The plan for `outcome` of `command` over `selections`, each predicate `closed`. A comparison
    /// of a field the linked row names with an input naming an arranged instance in `supplied` is
    /// decided first ([`decided_by`]): the rows are created naming that row, and the send names
    /// the instance, so no value written in for the input decides it
    /// (story:row-set-beside-named-rows-suite-tells-every-order-apart).
    fn new(
        command: &'p ResolvedCommand,
        outcome: &'p ResolvedOutcome,
        (selections, unders, links): Selections<'p>,
        (closed, supplied): Closing<'_>,
        searched: Searched,
    ) -> Self {
        let decided = |predicate: &Predicate, linked: Option<&Linked>| {
            linked.map_or_else(
                || predicate.clone(),
                |linked| {
                    decided_by(
                        predicate,
                        &|field| linked.fields.get(field).cloned(),
                        supplied,
                    )
                },
            )
        };
        let foralls = selections
            .iter()
            .zip(links)
            .map(|(selection, linked)| {
                command
                    .outcomes
                    .iter()
                    .filter_map(|other| match &other.condition {
                        ResolvedCondition::RelatedSet {
                            selection: guarded,
                            test,
                            ..
                        } if guarded == *selection => test
                            .predicate()
                            .map(|predicate| closed(&decided(predicate, linked.as_ref()))),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        Self {
            command,
            outcome,
            selections,
            filters: selections
                .iter()
                .zip(unders)
                .zip(links)
                .map(|((selection, under), linked)| {
                    let link = under
                        .as_ref()
                        .map(|(link, _)| link)
                        .or_else(|| linked.as_ref().map(|linked| &linked.conjunct));
                    let filter = link.map_or_else(
                        || selection.filter.clone(),
                        |link| without_link(&selection.filter, link),
                    );
                    closed(&decided(&filter, linked.as_ref()))
                })
                .collect(),
            owners: unders
                .iter()
                .map(|under| under.as_ref().map(|(_, row)| row))
                .collect(),
            held_under: false,
            links,
            foralls,
            copied: selections
                .iter()
                .map(|selection| copied(outcome, selection))
                .collect(),
            heads: selections
                .iter()
                .map(|selection| head_order(outcome, selection))
                .collect(),
            crowded: std::cell::Cell::new(false),
            levels: std::cell::RefCell::new(Vec::new()),
            searched,
        }
    }

    /// The subject selector `at`'s rows are filed under, and that subject as the setup left it
    /// where they are created steered on it ([`Arranging::held_under`]).
    fn owner(&self, at: usize) -> (Option<&InstanceName>, Option<&Arrangement>) {
        let row = self.owners[at];
        (
            row.map(|row| &row.instance),
            row.filter(|_| self.held_under),
        )
    }

    /// No refuting row, then one refuting each `forall`, named `(selector, index)`.
    fn variants(&self) -> Vec<Option<(usize, usize)>> {
        std::iter::once(None)
            .chain(
                self.foralls
                    .iter()
                    .enumerate()
                    .flat_map(|(at, tests)| (0..tests.len()).map(move |index| Some((at, index)))),
            )
            .collect()
    }

    /// The steps after `before` that arrange `counts[i]` rows of selector `i`, each selector's
    /// after the one before it, the `forall` `violate` names refuted; and the rows arranged. Where
    /// some selector's rows cannot be arranged, the index of the first such selector: what it and
    /// the selectors before it arrange reads only their own counts and a `violate` naming one of
    /// them, so every attempt agreeing with this one up to that selector fails there too
    /// (beyond10x/ess#624).
    fn arrange(
        &self,
        ir: &EssIr,
        counts: &[usize],
        violate: Option<(usize, usize)>,
        actors: &BTreeMap<QualifiedName, ActorRef>,
        before: &[ScenarioStep],
        supplied: &BTreeMap<String, ScenarioValue>,
    ) -> Result<Attempt, usize> {
        // The selectors an earlier attempt arranged for the same counts and refuted `forall`, from
        // the first, left what they left then: what a selector arranges reads only what the
        // selectors before it left, its own count and a `violate` naming it, and `before`,
        // `supplied` and `actors` are the same for every attempt of this plan. The next attempt
        // differs from the last in the counts of its later selectors only, so the earlier ones are
        // not arranged again. The beside searches they cut count as cut again, as a search
        // answered from memory counts them ([`super::made`]).
        let key = |at: usize| {
            (
                counts[at],
                violate.filter(|(of, _)| *of == at).map(|(_, index)| index),
            )
        };
        let mut levels = self.levels.borrow_mut();
        let kept = levels
            .iter()
            .enumerate()
            .take_while(|(at, level)| level.key == key(*at))
            .count();
        levels.truncate(kept);
        super::related_guard::add_cuts(levels.iter().map(|level| level.cuts).sum());
        let mut left = match levels.last().map(|level| &level.left) {
            Some(Err(at)) => return Err(*at),
            Some(Ok(left)) => left.clone(),
            None => Left {
                steps: before.to_vec(),
                taken: captured(before),
                arranged: Vec::new(),
                gaps: Vec::new(),
                failing: Vec::new(),
            },
        };
        for at in kept..self.selections.len() {
            SELECTORS.with(|count| count.set(count.get() + 1));
            let cut = super::related_guard::cuts();
            let made =
                self.arrange_selector(ir, at, (counts, violate), actors, supplied, &mut left);
            levels.push(Level {
                key: key(at),
                left: made.map(|()| left.clone()),
                cuts: super::related_guard::cuts().saturating_sub(cut),
            });
            made?;
        }
        drop(levels);
        let Left {
            mut steps,
            mut taken,
            mut arranged,
            mut gaps,
            failing,
        } = left;
        // Last, so that no row arranged for another selector makes it pass: one candidate per test
        // failing it, above the head where the branch reads one.
        for (at, tests, own) in failing {
            let made = self.failing(
                ir,
                (supplied, actors),
                (at, &tests, &own),
                (&mut taken, &mut steps),
                &mut gaps,
            );
            arranged.extend(made);
        }
        Ok((steps, arranged, gaps))
    }

    /// Selector `at`'s rows arranged after what `left` holds, as [`Self::arrange`] arranges them,
    /// and added to it; the selector's index where they cannot be arranged.
    fn arrange_selector(
        &self,
        ir: &EssIr,
        at: usize,
        (counts, violate): (&[usize], Option<(usize, usize)>),
        actors: &BTreeMap<QualifiedName, ActorRef>,
        supplied: &BTreeMap<String, ScenarioValue>,
        left: &mut Left,
    ) -> Result<(), usize> {
        let Left {
            steps,
            taken,
            arranged,
            gaps,
            failing,
        } = left;
        let selection = self.selections[at];
        // A selector reading values this branch does not publish is another branch's to read.
        if !publishes(self.outcome, selection) {
            return Ok(());
        }
        // Its published operands, as the rows arranged so far supply them (ess/27,
        // beyond10x/ess#549): the selectors supplying them come first.
        let filters = self.resolved(ir, supplied, steps);
        if reads_published(&filters[at], &selection.reads) {
            return Err(at);
        }
        // A selector testing each candidate's related rows (ess/27, beyond10x/ess#551) selects
        // its candidates by the rest of its `where:`, and the related rows are arranged after.
        let tests = related_rows::tests(&filters[at]).map_err(|()| at)?;
        let own = related_rows::stripped(&filters[at]);
        let others: Vec<Predicate> = self
            .selections
            .iter()
            .zip(&filters)
            .enumerate()
            .filter(|(other, (sibling, _))| {
                *other != at
                    && sibling.entity == selection.entity
                    && publishes(self.outcome, sibling)
            })
            .map(|(_, (_, filter))| related_rows::stripped(filter))
            .collect();
        let (under, subject) = self.owner(at);
        let rows = arrange_rows(
            ir,
            &selection.entity,
            &own,
            &self.foralls[at],
            (
                counts[at],
                violate.filter(|(of, _)| *of == at).map(|(_, index)| index),
            ),
            &self.copied[at],
            Siblings {
                filters: &others,
                arranged: &*arranged,
            },
            &mut Head {
                order_by: self.heads[at],
                gaps: &mut *gaps,
                crowded: &self.crowded,
            },
            actors,
            &mut *taken,
            (&*steps, under, self.links[at].as_ref(), subject),
            &self.searched,
        )
        .ok_or(at)?;
        for row in &rows {
            steps.extend(row.steps.iter().cloned());
        }
        let related = if tests.is_empty() {
            Vec::new()
        } else {
            let mut context = self.context(ir, supplied, actors, (&mut *taken, &mut *steps));
            let related =
                related_rows::for_selected(&mut context, &tests, &selection.entity, &own, &rows)
                    .ok_or(at)?;
            failing.push((at, tests, own));
            related
        };
        arranged.extend(rows);
        arranged.extend(related);
        if let Some(order_by) = self.heads[at].filter(|_| counts[at] >= 2) {
            if !selection.reads.is_empty() {
                let decoys = self.cross_decoys(
                    ir,
                    (at, order_by),
                    supplied,
                    (&filters[at], &others),
                    actors,
                    &mut *taken,
                    (&mut *steps, &*arranged),
                    &mut *gaps,
                );
                arranged.extend(decoys);
            }
        }
        Ok(())
    }

    /// What arranging related rows for this branch reads (ess/27, beyond10x/ess#551).
    fn context<'c>(
        &'c self,
        ir: &'c EssIr,
        supplied: &'c BTreeMap<String, ScenarioValue>,
        actors: &'c BTreeMap<QualifiedName, ActorRef>,
        (taken, steps): (&'c mut BTreeSet<InstanceName>, &'c mut Vec<ScenarioStep>),
    ) -> related_rows::Context<'c> {
        related_rows::Context {
            ir,
            command: self.command,
            outcome: self.outcome,
            supplied,
            actors,
            taken,
            steps,
            searched: &self.searched,
        }
    }

    /// One candidate of selector `at` per test of `tests`, meeting `own` and failing that test,
    /// ranked above the head the branch reads from the selector, where it reads one, as the rows
    /// `steps` leave rank it.
    fn failing(
        &self,
        ir: &EssIr,
        (supplied, actors): (
            &BTreeMap<String, ScenarioValue>,
            &BTreeMap<QualifiedName, ActorRef>,
        ),
        (at, tests, own): (usize, &[related_rows::Test], &Predicate),
        (taken, steps): (&mut BTreeSet<InstanceName>, &mut Vec<ScenarioStep>),
        gaps: &mut Vec<RefusalCause>,
    ) -> Vec<Arrangement> {
        let selection = self.selections[at];
        let above = self.heads[at].and_then(|order_by| {
            let first = order_by.first()?;
            let rows = walk(ir, steps, false).ok()?;
            let reading = Reading::new(ir, self.command, supplied, &rows)
                .ok()?
                .for_outcome(self.outcome);
            let head = reading
                .head(selection, order_by, self.ties(selection))
                .ok()?;
            Some(related_rows::Above {
                first,
                value: row_key(ir, head, &first.field),
            })
        });
        let at = format!("{}/{}", self.command.name, self.outcome.name);
        let mut context = self.context(ir, supplied, actors, (taken, steps));
        related_rows::failing(
            &mut context,
            (&at, &selection.entity),
            own,
            tests,
            above.as_ref(),
            gaps,
        )
    }

    /// How the head this branch reads from `selection` treats ties, where it reads one.
    fn ties(&self, selection: &ResolvedRowSelection) -> Ties {
        reads(self.outcome)
            .into_iter()
            .find_map(|read| match &read.value {
                ResolvedPayloadValue::RelatedHead {
                    selection: read,
                    ties,
                    ..
                } if read == selection => Some(*ties),
                _ => None,
            })
            .unwrap_or(Ties::Total)
    }

    /// Every filter with the published values it reads written in, as the rows `steps` leave
    /// supply them; a value no row supplies yet is kept as written.
    fn resolved(
        &self,
        ir: &EssIr,
        supplied: &BTreeMap<String, ScenarioValue>,
        steps: &[ScenarioStep],
    ) -> Vec<Predicate> {
        if self
            .selections
            .iter()
            .all(|selection| selection.reads.is_empty())
        {
            return self.filters.clone();
        }
        let Ok(rows) = walk(ir, steps, false) else {
            return self.filters.clone();
        };
        let Ok(reading) = Reading::new(ir, self.command, supplied, &rows) else {
            return self.filters.clone();
        };
        let reading = reading.for_outcome(self.outcome);
        self.selections
            .iter()
            .zip(&self.filters)
            .map(|(selection, filter)| {
                if selection.reads.is_empty() || !publishes(self.outcome, selection) {
                    return filter.clone();
                }
                let values: Vec<Option<Node>> = selection
                    .reads
                    .iter()
                    .map(|read| reading.published_value(read).ok())
                    .collect();
                written_published(filter, &selection.reads, &values)
            })
            .collect()
    }

    /// The cross decoys of selector `at`, whose head the branch reads by `order_by` and whose
    /// filter reads a published value (`docs/design/published-value-operand.md`, "Synthesis",
    /// item 5): for each other selected row of the selector supplying that value, one row meeting
    /// every conjunct but the operand's, carrying that other row's value there, ranked above the
    /// inner head on the first key, with a copied value of its own. A target scoping the inner read
    /// by the wrong outer row, or by none, then answers a cross decoy. One no creating input places
    /// is left out and named in `gaps`; the scenario stands.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn cross_decoys(
        &self,
        ir: &EssIr,
        (at, order_by): (usize, &[Ranking]),
        supplied: &BTreeMap<String, ScenarioValue>,
        (resolved, siblings): (&Predicate, &[Predicate]),
        actors: &BTreeMap<QualifiedName, ActorRef>,
        taken: &mut BTreeSet<InstanceName>,
        (steps, arranged): (&mut Vec<ScenarioStep>, &[Arrangement]),
        gaps: &mut Vec<RefusalCause>,
    ) -> Vec<Arrangement> {
        use std::cmp::Ordering;
        let selection = self.selections[at];
        let entity = &selection.entity;
        let Some(first) = order_by.first() else {
            return Vec::new();
        };
        let Ok(rows) = walk(ir, steps, false) else {
            return Vec::new();
        };
        let Ok(reading) = Reading::new(ir, self.command, supplied, &rows) else {
            return Vec::new();
        };
        let reading = reading.for_outcome(self.outcome);
        let ties = reads(self.outcome)
            .into_iter()
            .find_map(|read| match &read.value {
                ResolvedPayloadValue::RelatedHead {
                    selection: read,
                    ties,
                    ..
                } if read == selection => Some(*ties),
                _ => None,
            })
            .unwrap_or(Ties::Total);
        let Ok(head) = reading.head(selection, order_by, ties) else {
            return Vec::new();
        };
        let head_first = row_key(ir, head, &first.field);
        let copied = &self.copied[at];
        let head_copied: Vec<Option<Node>> = copied
            .iter()
            .map(|field| row_key(ir, head, field))
            .collect();
        let values: Vec<Option<Node>> = selection
            .reads
            .iter()
            .map(|read| reading.published_value(read).ok())
            .collect();
        let better = if first.direction == Direction::Descending {
            CompareOp::Gt
        } else {
            CompareOp::Lt
        };
        let truth = |row: &Arrangement, predicate: &Predicate| {
            subject_fact::row_truth_with(
                ir,
                entity,
                &row.settled,
                &row.unwritten,
                Some(&row.state),
                predicate,
                None,
            )
        };
        let mut out: Vec<Arrangement> = Vec::new();
        for (index, read) in selection.reads.iter().enumerate() {
            let Some(source) = source_of(self.outcome, read.event.name(), &read.field) else {
                continue;
            };
            // Only a value read from another selector's rows has other rows to scope by.
            let Some(outer) = read_selection(&source.value) else {
                continue;
            };
            let Some(Ok(outer_head)) = reading.read(&source.value) else {
                continue;
            };
            let (Ok(candidates), Ok(members)) =
                (reading.candidates(outer), reading.members(outer, None))
            else {
                continue;
            };
            let others: Vec<Node> = candidates
                .iter()
                .zip(&members)
                .filter(|(row, member)| {
                    member.selected == Truth::True && !std::ptr::eq(**row, outer_head.row)
                })
                .filter_map(|(row, _)| {
                    let other = ReadRow {
                        row,
                        field: outer_head.field,
                        type_ref: outer_head.type_ref,
                        settled_as: String::new(),
                    };
                    read_value(ir, &other)?.as_literal().cloned()
                })
                .filter(|other| Some(other) != values[index].as_ref())
                .collect();
            for other in others {
                let mut moved = values.clone();
                moved[index] = Some(other);
                let mut goal = vec![written_published(
                    &self.filters[at],
                    &selection.reads,
                    &moved,
                )];
                if let Some(steer) = head_first
                    .as_ref()
                    .and_then(|held| compared(&first.field, better, held))
                {
                    goal.push(steer);
                }
                let goal = Predicate::All(goal);
                let accept = |row: &Arrangement| {
                    truth(row, resolved) == Truth::False
                        && truth(row, &goal) == Truth::True
                        && siblings
                            .iter()
                            .all(|sibling| truth(row, sibling) == Truth::False)
                        && ordered_head::on(
                            ir,
                            entity,
                            first,
                            arranged_key(ir, entity, row, &first.field).as_ref(),
                            head_first.as_ref(),
                        ) == Some(Ordering::Less)
                        && copied.iter().zip(&head_copied).all(|(field, held)| {
                            arranged_key(ir, entity, row, field).is_some_and(|value| {
                                !zero(&value)
                                    && Some(&value) != held.as_ref()
                                    && arranged.iter().chain(&out).all(|earlier| {
                                        arranged_key(ir, entity, earlier, field).as_ref()
                                            != Some(&value)
                                    })
                            })
                        })
                };
                let distinction = next(ir, entity, taken);
                let owners_held = held_owners(ir, entity, steps, None);
                let placed = arrange_row(
                    ir,
                    entity,
                    &goal,
                    actors,
                    (
                        distinction,
                        Owner {
                            under: None,
                            held: &owners_held,
                            linked: None,
                            subject: None,
                        },
                    ),
                    &accept,
                )
                .filter(|row| {
                    let mut after = steps.clone();
                    after.extend(row.steps.iter().cloned());
                    walk(ir, &after, true).is_ok()
                });
                match placed {
                    Some(row) => {
                        steps.extend(row.steps.iter().cloned());
                        out.push(row);
                    }
                    None => gaps.push(gap(
                        format!(
                            "{}: `{}` scoped by another `{}`",
                            self.command.name,
                            entity.name(),
                            outer.entity.name()
                        ),
                        ordered_head::CROSS_UNSTEERED,
                    )),
                }
            }
        }
        out
    }
}

/// The order of the first head `outcome` reads from `selection`, where it reads one.
fn head_order<'o>(
    outcome: &'o ResolvedOutcome,
    selection: &ResolvedRowSelection,
) -> Option<&'o [Ranking]> {
    reads(outcome)
        .into_iter()
        .find_map(|read| match &read.value {
            ResolvedPayloadValue::RelatedHead {
                selection: read,
                order_by,
                ..
            } if read == selection => Some(order_by.as_slice()),
            _ => None,
        })
}

/// Why no scenario can decide the rows `selection` selects, where none can: it is unscoped, or it
/// reads a member of a struct identity no row holds as a literal.
fn decidable(
    ir: &EssIr,
    command: &ResolvedCommand,
    selection: &ResolvedRowSelection,
) -> Result<(), &'static str> {
    if !scoped(ir, command, selection) {
        return Err(
            "selects rows by no equality between a String or Uuid field and the input or the \
             addressed subject, so the rows it counts are not only the scenario's own",
        );
    }
    if unprojected_identity(ir, selection) {
        return Err(
            "reads a member of a struct identity every declared creation publishes only as an \
             observed value, never from its input: a struct held by reference has no member \
             projection, so the rows it selects are never decided",
        );
    }
    Ok(())
}

/// What [`prepare`] arranges: the subject's setup with the rows, the input sent, and the witness
/// gaps the scenario stands with.
pub(super) type Prepared = (Setup, BTreeMap<String, Node>, Vec<RefusalCause>);

/// The rows a branch of a row-set command is witnessed on, the subject it addresses where it
/// addresses one, the input it is sent, and the witness gaps it stands with: the first
/// arrangement — of the counts [`COUNTS`] names per selector, [`HEAD_COUNTS`] for a selector whose
/// head the branch reads, and for a `forall`, with or without a refuting row — on which the rows
/// its steps leave select this branch and no branch answered before it.
///
/// Where no arrangement stands and a selector compares its rows' field with an input naming a
/// related row their creator refuses while missing, the arrangement is tried once more with that
/// row created first, the send naming it and every row created naming it (beyond10x/ess#682).
/// Where the send addresses that related row as its subject, the rows name the subject.
/// That row is filled so the creator's refusals over its stored fields pass, and the creator's
/// input steered by its settled values, so a refusal comparing it with the input passes too.
/// Where that fails too, a refusal for want of an arrangement names the creator's guard that
/// refused instead: the one refusing a missing row where no such row could be arranged, and
/// otherwise the ones over its stored fields that the arranged row does not refute.
///
/// Prepared once per model, branch, actors and context while the model is remembered, and shared
/// by every later request ([`super::prepare_memo`]).
pub(super) fn prepare(preparing: &Preparing<'_>) -> super::prepare_memo::Shared {
    super::prepare_memo::prepare(preparing, || prepared(preparing))
}

/// What [`prepare`] reads: the model it arranges on, the branch and the actors. Every request
/// names the arrangement model only, the one model of
/// [`InvocationModels`](super::caller::InvocationModels) a preparation reads; a field added here
/// is a part of the memory's key ([`super::prepare_memo`]).
pub(super) struct Preparing<'p> {
    pub(super) arrangement: &'p EssIr,
    pub(super) command: &'p ResolvedCommand,
    pub(super) outcome: &'p ResolvedOutcome,
    pub(super) actors: &'p BTreeMap<QualifiedName, ActorRef>,
}

/// [`prepare`], made afresh: where no arrangement stands with a row for every reference the
/// input names, once more with every Optional input reference left out
/// ([`super::related_guard::without_optional_references`]). An absent Optional reference reads no
/// row and selects no `when_related` branch over it, so the `when:` guards over it are met with it
/// absent: weft's `CreateSecret/created` in the `Account` scope beside `name-taken` (2026-11-26).
/// Where that stands with none either, once more with the addressed subject holding the fields
/// the branch's own selector tests for presence ([`prepared_holding_subject`]).
fn prepared(preparing: &Preparing<'_>) -> Result<Prepared, RefusalCause> {
    let refused = match prepared_with_every_reference(preparing) {
        Err(refused) => refused,
        prepared => return prepared,
    };
    prepared_without_optional_references(preparing)
        .or_else(|| prepared_holding_subject(preparing))
        .ok_or(refused)
}

/// [`prepared_with_every_reference`] with every Optional input reference left out, where the
/// command has one; `None` where it has none or no arrangement stands.
fn prepared_without_optional_references(preparing: &Preparing<'_>) -> Option<Prepared> {
    let reduced = super::related_guard::uses(preparing.command)
        .then(|| {
            super::related_guard::without_optional_references(preparing.command, preparing.outcome)
        })
        .flatten()?;
    let own = reduced
        .outcomes
        .iter()
        .find(|branch| branch.name == preparing.outcome.name)?;
    prepared_with_every_reference(&Preparing {
        arrangement: preparing.arrangement,
        command: &reduced,
        outcome: own,
        actors: preparing.actors,
    })
    .ok()
}

/// The branch arranged on an addressed subject searched for holding every field its own selector
/// tests `defined(subject.<field>)` on ([`held_presence`]), the selector selecting a row there:
/// `in-terminal-step` over `defined(subject.step)`, where `step` is written only by the
/// command's own accepting branch, needs a subject an earlier send of it moved into a step.
/// `None` where the selector tests no such field or no such arrangement stands.
fn prepared_holding_subject(preparing: &Preparing<'_>) -> Option<Prepared> {
    if held_presence(preparing.outcome).is_empty() {
        return None;
    }
    let models = &super::caller::InvocationModels::plain(preparing.arrangement);
    [Arranging::SUBJECT_HELD, Arranging::SUBJECT_HELD_LINKED]
        .into_iter()
        .find_map(|arranging| {
            match prepare_with(
                models,
                preparing.command,
                preparing.outcome,
                preparing.actors,
                arranging,
            ) {
                Ok((prepared, true)) => Some(prepared),
                _ => None,
            }
        })
}

/// `defined(<field>)` for every field `f` of the addressed subject the branch's own selector tests
/// `defined(subject.f)` on, outside a `not`: the presence its rows are selected beside.
fn held_presence(outcome: &ResolvedOutcome) -> Vec<Predicate> {
    fn walk(predicate: &Predicate, out: &mut Vec<Predicate>) {
        match predicate {
            Predicate::Defined(path)
                if path.namespace() == ess_domain::command::set_effects::SUBJECT_NAMESPACE =>
            {
                if let [_, field] = path.segments() {
                    let held = Predicate::Defined(FactPath::from_segments([field.as_str()]));
                    if !out.contains(&held) {
                        out.push(held);
                    }
                }
            }
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, out);
                }
            }
            Predicate::Exists(quantified) | Predicate::Forall(quantified) => {
                walk(&quantified.body, out);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let ResolvedCondition::RelatedSet { selection, .. } = &outcome.condition {
        walk(&selection.filter, &mut out);
    }
    out
}

/// The input field naming a row (`via`) that `outcome`'s own selector selects by comparing the
/// selected entity's identity with it, and the rest of that selector as the addressed subject
/// `setup` arranged decides it ([`subject_decided`]): for `all: [plan_id == input.plan_id,
/// defined(subject.step), exists: {in: steps, as: s, that: s.name == subject.step}]` on a subject
/// holding step `a`, `plan_id` and `all: [exists: {in: steps, as: s, that: s.name == "a"}]`. The
/// row so named is the one record selected ([`pins_identity`]), so it is arranged holding that.
/// `None` where the selector compares no such identity, or the identity has several members.
fn pinned_named<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
    setup: &Setup,
) -> Option<(&'c str, Predicate)> {
    let ResolvedCondition::RelatedSet { selection, .. } = &outcome.condition else {
        return None;
    };
    let identity = &ir.entity(&selection.entity).identity.name;
    let conjuncts = match &selection.filter {
        Predicate::All(children) => children.as_slice(),
        other => std::slice::from_ref(other),
    };
    let equates = |conjunct: &Predicate, field: &str| {
        let Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq,
            right: Operand::Fact(right),
            ..
        } = conjunct
        else {
            return false;
        };
        let pair = |row: &FactPath, sent: &FactPath| {
            row.segments() == std::slice::from_ref(identity) && input_field(sent) == Some(field)
        };
        pair(left, right) || pair(right, left)
    };
    let field = super::related_guard::rows(command)
        .into_iter()
        .filter(|(_, entity)| **entity == selection.entity)
        .map(|(via, _)| via.field())
        .find(|field| conjuncts.iter().any(|conjunct| equates(conjunct, field)))?;
    let rest: Vec<Predicate> = conjuncts
        .iter()
        .filter(|conjunct| !equates(conjunct, field))
        .cloned()
        .collect();
    let absent = reading(command, outcome)
        .zip(setup.instance.as_ref())
        .and_then(|(subject, instance)| walked_row(ir, &setup.steps, &subject.entity, instance))
        .map(|(_, _, unwritten)| unwritten)
        .unwrap_or_default();
    let written = written_in(&Predicate::All(rest), &|path| {
        subject_value(path, &setup.settled)
    });
    Some((field, subject_decided(&written, &setup.settled, &absent)))
}

/// [`prepared`] with the command as `preparing` names it.
fn prepared_with_every_reference(
    &Preparing {
        arrangement,
        command,
        outcome,
        actors,
    }: &Preparing<'_>,
) -> Result<Prepared, RefusalCause> {
    let models = &super::caller::InvocationModels::plain(arrangement);
    // Beside rows the input names (ess/32, beyond10x/ess#554) the rows are created naming those
    // rows first, so a refusal over them is witnessed beside rows the row set selects wherever
    // the precedence order lets them stand.
    let attempt = |arranging| {
        prepare_with(models, command, outcome, actors, arranging).map(|(prepared, _)| prepared)
    };
    // An arrangement standing only where no selector selects a row is kept for last: a branch true
    // of a nonempty set is witnessed on one wherever some arrangement stands with it
    // (story:row-set-beside-named-rows-suite-tells-every-order-apart).
    let mut unselected = None;
    // Where the attempts beside named rows ran the linked one, the searches it cut: it did not
    // stand selected there, so it is not tried again below, where it would answer the same.
    let mut linked_ran: Option<usize> = None;
    let fresh = ATTEMPTS.with(|work| work.get().1);
    if super::related_guard::uses(command)
        && super::related_guard::several_present(models.arrangement.format())
    {
        for arranging in beside_attempts(models.arrangement.format(), command, outcome) {
            let before = super::related_guard::cuts();
            let tried = prepare_with(models, command, outcome, actors, arranging);
            if arranging == Arranging::LINKED && !fresh {
                linked_ran = Some(super::related_guard::cuts().saturating_sub(before));
            }
            match tried {
                Ok((prepared, true)) => return Ok(prepared),
                Ok((prepared, false)) => {
                    unselected.get_or_insert(prepared);
                }
                Err(_) => {}
            }
        }
    }
    let link = || {
        selections_of(command).ok().and_then(|selections| {
            selections
                .iter()
                .find_map(|selection| related_link(models.arrangement, command, selection))
        })
    };
    // The send's input lists filled toward the literals a selector pins its membership to, where
    // one does ([`listed`]): a branch the plain input selects no row on.
    let listing = || {
        selections_of(command)
            .ok()
            .filter(|selections| !listed(models.arrangement, selections).holding.is_empty())
            .map(|_| prepare_with(models, command, outcome, actors, Arranging::LISTED))
    };
    let refused = match prepare_with(models, command, outcome, actors, Arranging::default()) {
        Ok((prepared, true)) => return Ok(prepared),
        // Standing only where the selector selects no row, it is kept unless the related rows
        // linked first, or named as the send names them, let some row stand selected: a branch
        // true of a nonempty set is witnessed on one, so a target refusing on any selected row
        // fails it (story:row-set-beside-named-rows-suite-tells-every-order-apart).
        Ok((prepared, false)) => {
            if link().is_some() {
                for arranging in [
                    Arranging::LINKED,
                    Arranging::HELD_UNDER,
                    Arranging::SEND_ROWS,
                ] {
                    if let (Arranging::LINKED, Some(cut)) = (arranging, linked_ran) {
                        super::related_guard::add_cuts(cut);
                        continue;
                    }
                    if let Ok((linked, true)) =
                        prepare_with(models, command, outcome, actors, arranging)
                    {
                        return Ok(linked);
                    }
                }
            }
            if let Some(Ok((listed, true))) = listing() {
                return Ok(listed);
            }
            return Ok(unselected.unwrap_or(prepared));
        }
        Err(refused) => match unselected {
            Some(prepared) => return Ok(prepared),
            None => match listing() {
                Some(Ok((listed, _))) => return Ok(listed),
                _ => refused,
            },
        },
    };
    let Some(link) = link() else {
        return Err(refused);
    };
    // Here the linked attempt beside named rows, where it ran, failed: had it stood, unselected or
    // not, it would have been returned above.
    let linked = match linked_ran {
        Some(cut) => {
            super::related_guard::add_cuts(cut);
            Err(())
        }
        None => attempt(Arranging::LINKED).map_err(|_| ()),
    };
    linked
        .or_else(|()| attempt(Arranging::HELD_UNDER).map_err(|_| ()))
        .or_else(|()| attempt(Arranging::SEND_ROWS).map_err(|_| ()))
        .map_err(|()| {
            guarded_creator(
                models.arrangement,
                (command, outcome),
                &link,
                actors,
                refused,
            )
        })
}

thread_local! {
    /// How many arrangements [`prepare_with`] was asked for on this thread, and whether the linked
    /// attempt is tried again after it ran beside named rows ([`row_set_attempts`]).
    static ATTEMPTS: std::cell::Cell<(u64, bool)> = const { std::cell::Cell::new((0, false)) };
}

/// `run`'s result, with how many arrangements [`prepare_with`] was asked for on this thread while
/// it ran. Where `fresh` is set, the linked attempt is tried again after it ran beside named rows,
/// as before. The work a test bounds; not part of the suite.
#[doc(hidden)]
pub fn row_set_attempts<R>(fresh: bool, run: impl FnOnce() -> R) -> (R, u64) {
    let (asked, was) = ATTEMPTS.with(std::cell::Cell::get);
    ATTEMPTS.with(|work| work.set((asked, fresh)));
    let out = run();
    let (after, _) = ATTEMPTS.with(std::cell::Cell::get);
    ATTEMPTS.with(|work| work.set((after, was)));
    (out, after - asked)
}

/// How many arrangements [`prepare_with`] was asked for on this thread ([`ATTEMPTS`]).
pub(super) fn taken_attempts() -> u64 {
    ATTEMPTS.with(std::cell::Cell::get).0
}

/// Adds `more` to the arrangements [`prepare_with`] was asked for on this thread.
pub(super) fn add_attempts(more: u64) {
    ATTEMPTS.with(|work| {
        let (count, fresh) = work.get();
        work.set((count + more, fresh));
    });
}

/// Whether the linked attempt is tried again after it ran beside named rows on this thread
/// ([`row_set_attempts`]).
pub(super) fn attempts_fresh() -> bool {
    ATTEMPTS.with(std::cell::Cell::get).1
}

/// How one arrangement of [`prepare_with`] is tried.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Arranging {
    /// The related rows the selectors link are arranged first ([`linked`]).
    link: bool,
    /// The named rows sought where a refusal answered later holds, by bit
    /// ([`super::related_guard::named_rows`]).
    later: u8,
    /// Only rows on which every row-set refusal answered after the branch holds stand.
    eager: bool,
    /// The rows a selector reads under the addressed subject are created with their creator's
    /// input steered on that subject as the setup left it ([`super::arrange_toward_held`]), so a
    /// creator refusing the subject on its stored fields compared with its input passes: a child
    /// row sent the tenant its parent holds. Tried after [`Self::LINKED`], so every arrangement an
    /// earlier attempt stands with keeps its steps.
    held_under: bool,
    /// Which rows the creator of a selector's rows names in every other field it sets from an input
    /// naming a row ([`linked`]).
    others: Others,
    /// What the send's input lists hold.
    lists: Lists,
    /// How the addressed subject is arranged.
    subject: Subject,
}

/// How the addressed subject is arranged in one arrangement of [`prepare_with`].
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Subject {
    /// As the branch, or the sibling addressing it, arranges it ([`subject_setup`]).
    #[default]
    Plain,
    /// Searched for holding every field the branch's own selector tests `defined(subject.<field>)`
    /// on ([`held_presence`]), and the row the selector selects by the identity an input names
    /// sought holding the rest of the selector on it ([`pinned_named`]). Tried after every other
    /// arrangement refused ([`prepared_holding_subject`]).
    Holding,
}

/// What the send's input lists hold in one arrangement of [`prepare_with`].
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Lists {
    /// What the plain input holds ([`input_for`]).
    #[default]
    Plain,
    /// Every input list a selector reads by membership holds the literals the selector pins its
    /// compared field to, beside an element that is none of them ([`listed`]). Tried after the
    /// plain input stood with no selected row, or not at all.
    Literals,
}

/// The rows a selector's rows name in every field their creator sets from an input naming a row,
/// beside the linked one ([`linked`]).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Others {
    /// A row of their own ([`creator_row`]).
    #[default]
    Own,
    /// The row the send names through the same input, where it names one: the rows a `forall`
    /// comparing such a field with the input refutes, or holds on, so its default refusal, and its
    /// accepting branch on a selected row, are witnessed
    /// (story:row-set-beside-named-rows-suite-tells-every-order-apart). Tried after every other
    /// arrangement.
    Sent,
    /// The linked row itself, where the input names a row of its entity: rows only a creator sent
    /// one row twice lays, such as a wire from an input-facing port, which a creator refusing
    /// such a port only where its two ports differ lays from `Connect(p, p)`. A row-set refusal is
    /// so witnessed beside a refusal over the linked row that holds there, so a target answering
    /// that refusal first fails it (story:row-set-beside-named-rows-suite-tells-every-order-apart).
    /// Tried after [`Self::Own`] for the same rows.
    Linked,
}

impl Arranging {
    const LINKED: Self = Self {
        link: true,
        later: 0,
        eager: false,
        held_under: false,
        others: Others::Own,
        lists: Lists::Plain,
        subject: Subject::Plain,
    };

    /// The plain arrangement, the send's input lists filled toward a selector's literals.
    const LISTED: Self = Self {
        link: false,
        lists: Lists::Literals,
        ..Self::LINKED
    };

    /// [`Self::LINKED`], the rows under the addressed subject steered on it.
    const HELD_UNDER: Self = Self {
        held_under: true,
        ..Self::LINKED
    };

    /// [`Self::LINKED`], the creator's other rows the send's own.
    const SEND_ROWS: Self = Self {
        others: Others::Sent,
        ..Self::LINKED
    };

    /// The plain arrangement, the addressed subject holding the fields the branch's own selector
    /// tests for presence ([`prepared_holding_subject`]).
    const SUBJECT_HELD: Self = Self {
        link: false,
        subject: Subject::Holding,
        ..Self::LINKED
    };

    /// [`Self::SUBJECT_HELD`], the related rows the selectors link arranged first.
    const SUBJECT_HELD_LINKED: Self = Self {
        subject: Subject::Holding,
        ..Self::LINKED
    };
}

/// The arrangements tried first for a branch of a command guarding on a row set beside rows its
/// input names (ess/32, beyond10x/ess#554), in order; the first that stands is the scenario.
///
/// * A refusal over a named row ([`beside_named`]) first holds rows on which every row-set
///   refusal answered after it holds too, as many as the count asks for, so a target reading the
///   row set first fails it.
/// * A row-set refusal first holds named rows on which refusals answered after it hold, as many
///   of them as an arrangement stands with, so a target reading those first fails it.
/// * Then the rows are created naming the named rows, as for every branch.
fn beside_attempts(
    format: ess_domain::system::FormatVersion,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Vec<Arranging> {
    let mut attempts = Vec::new();
    if beside_named(format, command, outcome) {
        attempts.extend([true, false].map(|link| Arranging {
            link,
            later: 0,
            eager: true,
            held_under: false,
            others: Others::Own,
            lists: Lists::Plain,
            subject: Subject::Plain,
        }));
    }
    if outcome.error.is_some() && matches!(outcome.condition, ResolvedCondition::RelatedSet { .. })
    {
        let rows = super::related_guard::vias(command).len().min(4);
        for later in (1..1u8 << rows).rev() {
            attempts.extend([true, false].map(|link| Arranging {
                link,
                later,
                eager: false,
                held_under: false,
                others: Others::Own,
                lists: Lists::Plain,
                subject: Subject::Plain,
            }));
            attempts.push(Arranging {
                later,
                others: Others::Linked,
                ..Arranging::LINKED
            });
        }
    }
    attempts.push(Arranging::LINKED);
    attempts
}

/// Whether every row-set refusal of `command` the precedence plan reads after `outcome` holds on
/// `rows` for the send `supplied` ([`Arranging::eager`]).
fn later_sets_hold(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    supplied: &BTreeMap<String, ScenarioValue>,
    rows: &Rows,
) -> bool {
    let before: BTreeSet<&OutcomeName> = precedence::answers_before(ir.format(), command, outcome)
        .into_iter()
        .map(|branch| &branch.name)
        .collect();
    let Ok(reading) = Reading::new(ir, command, supplied, rows) else {
        return false;
    };
    let reading = reading.for_outcome(outcome);
    command
        .outcomes
        .iter()
        .filter(|branch| branch.error.is_some() && branch.name != outcome.name)
        .filter(|branch| !before.contains(&branch.name))
        .filter(|branch| matches!(branch.condition, ResolvedCondition::RelatedSet { .. }))
        .all(|branch| matches!(reading.takes(branch), Ok(Some(Truth::True))))
}

/// `refused`, where it is the refusal for want of an arrangement, restated as the guard of the
/// creator `link` names that refused (beyond10x/ess#682): the creator's input was never the gap,
/// so the help about writing filtered fields from an input does not apply. Every refusal over the
/// related row's stored fields is decided at once, on every row [`rows_tried`] arranges and every
/// input [`steered_inputs`] tries beside it; where none leaves them all passed, the fewest that
/// some arrangement leaves refusing are named, together where several such sets differ. Where no
/// related row can be arranged, or some arrangement passes them all, that is the guard refusing a
/// missing row. Every other refusal is kept.
fn guarded_creator(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    link: &Link,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    refused: RefusalCause,
) -> RefusalCause {
    let RefusalCause::NoWitness(unarranged) = &refused else {
        return refused;
    };
    if unarranged.reason != ROWS_UNARRANGED {
        return refused;
    }
    // A creator copying the related row's identity declares no guard to restate.
    let Some(guard) = &link.guard else {
        return refused;
    };
    let at = format!(
        "{}/{}: `{}` created by `{}`",
        command.name, outcome.name, link.field, link.creator
    );
    if let Some(creator) = ir.commands().get(&link.creator) {
        let rows = rows_tried(ir, link, actors, Distinction::PLAIN);
        let left: Vec<Vec<usize>> = rows
            .iter()
            .flat_map(|row| left_refusing(ir, link, creator, row))
            .collect();
        let fewest = left.iter().map(Vec::len).min().unwrap_or(0);
        if fewest > 0 {
            let mut closest: Vec<&Vec<usize>> = Vec::new();
            for set in left.iter().filter(|set| set.len() == fewest) {
                if !closest.contains(&set) {
                    closest.push(set);
                }
            }
            let named: BTreeSet<usize> =
                closest.iter().flat_map(|set| set.iter().copied()).collect();
            let guards: Vec<String> = named
                .iter()
                .map(|&index| {
                    let refusal = &link.refusals[index];
                    format!(
                        "`{}` (`when_related: {{via: input.{}, predicate: {}}}`)",
                        refusal.branch,
                        link.via,
                        flow(&refusal.predicate.to_node())
                    )
                })
                .collect();
            let mut states: Vec<String> = Vec::new();
            for row in &rows {
                let state = format!("`{}`", row.state);
                if !states.contains(&state) {
                    states.push(state);
                }
            }
            let states = joined(&states, "or");
            let entity = link.entity.name();
            let sentence = if guards.len() == 1 {
                format!(
                    "{at}, whose {} refuses the `{entity}` arranged for the rows to name: no \
                     arrangement tried, resting in {states}, with an input steered toward passing \
                     the creator's guards passes them all, and the closest leave it refusing",
                    guards.concat(),
                )
            } else {
                let leaves = if closest.len() == 1 {
                    "them all"
                } else {
                    "some of them"
                };
                format!(
                    "{at}, whose {} refuse the `{entity}` arranged for the rows to name: no \
                     arrangement tried, resting in {states}, with an input steered toward passing \
                     them passes them all, and each of the closest leaves {leaves} refusing",
                    joined(&guards, "and"),
                )
            };
            return gap(sentence, ROWS_REFUSING_CREATOR);
        }
    }
    gap(
        format!(
            "{at}, whose `{}` refuses a missing `{}` (`when_related: {{via: input.{}, exists: \
             false}}`)",
            guard,
            link.entity.name(),
            link.via,
        ),
        ROWS_GUARDED_CREATOR,
    )
}

/// `items` in prose: `a`, `a <word> b`, `a, b <word> c`.
fn joined(items: &[String], word: &str) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} {word} {last}", rest.join(", ")),
        _ => items.concat(),
    }
}

/// [`prepare`], the related rows its selectors link arranged first where `link` holds; and whether
/// some selector selects a row on the arrangement that stands.
#[allow(clippy::too_many_lines)]
fn prepare_with(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    attempt: Arranging,
) -> Result<(Prepared, bool), RefusalCause> {
    ATTEMPTS.with(|work| {
        let (asked, fresh) = work.get();
        work.set((asked + 1, fresh));
    });
    let ir = models.arrangement;
    let link = attempt.link;
    let selections = selections_of(command)?;
    let at = || format!("{}/{}", command.name, outcome.name);
    for selection in &selections {
        decidable(ir, command, selection).map_err(|reason| gap(at(), reason))?;
        related_rows::untied(ir, &at(), &selection.filter)?;
    }
    let mut input = if attempt.lists == Lists::Literals {
        listed_input(ir, command, outcome, &listed(ir, &selections))?
    } else {
        input_for(ir, command, outcome, Distinction::PLAIN)?
    };
    let held = if attempt.subject == Subject::Holding {
        held_presence(outcome)
    } else {
        Vec::new()
    };
    let mut setup = subject_setup(ir, command, outcome, actors, &held)?;
    // A row the branch refuses as missing is named by an identity no row carries (ess/32).
    let missing = super::related_guard::missing_named(outcome)
        .filter(|_| super::related_guard::uses(command));
    if let Some(via) = missing {
        let fresh = super::fresh_identity(ir, command, via, Some(&input))?;
        input.insert(via.to_owned(), fresh);
    }
    // The rows the input names beside the row set (ess/32, beyond10x/ess#554), arranged first so
    // no branch over them answers before this one, and the send naming them: chosen on the values
    // a row holds where only some inputs leave this branch to answer there.
    let named = if super::related_guard::uses(command) {
        // On a subject held for the selector, the row it selects by the identity an input names
        // is that named row, sought holding the selector on that subject.
        let pinned = (attempt.subject == Subject::Holding)
            .then(|| pinned_named(ir, command, outcome, &setup))
            .flatten();
        let selected = pinned.as_ref().map(|(field, selects)| (*field, selects));
        let named = super::related_guard::named_rows(
            ir,
            command,
            outcome,
            actors,
            (attempt.later, selected),
        )?;
        input = input_beside(ir, (command, outcome), &named, (input, missing))?;
        let named = named.named;
        for (via, row) in &named {
            // A row two inputs name is arranged once.
            if !setup.bound.values().any(|bound| *bound == row.instance) {
                setup.steps.extend(row.steps.iter().cloned());
                setup.source.extend(row.source.iter().cloned());
            }
            setup.bound.insert((*via).to_owned(), row.instance.clone());
            // A value the branch copies from a row the input names is that row's, not the one
            // the subject's arrangement pointed the input at before.
            if let Some((_, entity)) = super::related_guard::rows(command)
                .into_iter()
                .find(|(read, _)| read.field() == *via)
            {
                super::related::settle(ir, outcome, &mut setup, (via, entity), row);
            }
        }
        named
            .into_iter()
            .map(|(via, row)| (via.to_owned(), row))
            .collect()
    } else {
        Vec::new()
    };
    let subject_ref = reading(command, outcome);
    let supplied = supply(
        ir,
        command,
        &input,
        subject_ref,
        setup.instance.as_ref(),
        &setup.bound,
    );
    // Rows a selector reads under the addressed subject, by their owner link, are arranged under
    // that subject, which their own commands then read as the steps leave it (beyond10x/ess#553):
    // the reviews a reopen counts, filed under the incident it reopens and approved there.
    let unders: Vec<Option<(Predicate, Arrangement)>> = selections
        .iter()
        .map(|selection| under_subject(ir, command, selection, &setup, &supplied))
        .collect();
    // Steering the rows under the subject on it changes nothing where no rows are filed there.
    if attempt.held_under && unders.iter().all(Option::is_none) {
        return Err(gap(at(), ROWS_UNARRANGED));
    }
    let links = if link {
        linked(
            ir,
            command,
            &selections,
            &unders,
            actors,
            (&mut setup, &named, attempt.others),
        )
    } else {
        selections.iter().map(|_| None).collect()
    };
    let supplied = supply(
        ir,
        command,
        &input,
        subject_ref,
        setup.instance.as_ref(),
        &setup.bound,
    );
    if !sends_when(ir, command, outcome, &input, &supplied) {
        return Err(gap(at(), WHEN_UNSENT));
    }
    // As the reader decides the send ([`Reader::closed`]), from `ess/23`: the subject's `Optional`
    // fields no step wrote are absent there too ([`subject_decided`]).
    let elementwise = subject_fact::identity_selectors(ir);
    let subject_absent = selections
        .iter()
        .any(|selection| tests_subject_presence(&selection.filter))
        .then(|| {
            addressed(command, &supplied)
                .zip(setup.instance.as_ref())
                .and_then(|((entity, _), instance)| walked_row(ir, &setup.steps, entity, instance))
        })
        .flatten()
        .map(|(_, _, unwritten)| unwritten)
        .unwrap_or_default();
    let closed = |predicate: &Predicate| {
        let predicate = &if elementwise {
            elementwise_input(predicate, &input)
        } else {
            predicate.clone()
        };
        let written = written_in(predicate, &|path| {
            input_value(path, &input).or_else(|| subject_value(path, &setup.settled))
        });
        subject_decided(&written, &setup.settled, &subject_absent)
    };
    // The addressed subject is held while those rows are arranged, so their own commands read it
    // as the steps leave it; every such selector names the same subject.
    let _held = unders
        .iter()
        .flatten()
        .next()
        .and_then(|(_, row)| addressed(command, &supplied).map(|(entity, _)| (entity, row)))
        .map(|(entity, row)| subject_fact::holding(ir, entity, row));
    let mut plan = Plan::new(
        command,
        outcome,
        (&selections, &unders, &links),
        (&closed, &supplied),
        Searched::new(ir, actors),
    );
    plan.held_under = attempt.held_under;
    // A head is arranged only where a creating command steers its first key: a field set from the
    // input, or an identity the input names (ess/27, beyond10x/ess#543).
    for (selection, order_by) in selections.iter().zip(&plan.heads) {
        let Some(first) = order_by.and_then(|order_by| order_by.first()) else {
            continue;
        };
        if !ordered_head::steerable(ir, &selection.entity, &first.field) {
            let reason = if ordered_head::is_identity(ir, &selection.entity, &first.field) {
                ordered_head::MINTED
            } else if ordered_head::minted(ir, &selection.entity, &first.field) {
                ordered_head::MINTED_KEY
            } else {
                ordered_head::UNSTEERED
            };
            return Err(gap(format!("{}: `{}`", at(), first.field), reason));
        }
    }
    // A selector scoped by a value the target mints reads rows no scenario can arrange against it
    // (ess/27, beyond10x/ess#549): the branch alone is refused.
    for selection in selections
        .iter()
        .filter(|selection| publishes(outcome, selection))
    {
        for read in &selection.reads {
            let Some(source) = source_of(outcome, read.event.name(), &read.field) else {
                continue;
            };
            let (ResolvedPayloadValue::RelatedSelection {
                selection: outer,
                field,
                ..
            }
            | ResolvedPayloadValue::RelatedHead {
                selection: outer,
                field,
                ..
            }) = &source.value
            else {
                continue;
            };
            let mints = if ordered_head::is_identity(ir, &outer.entity, field) {
                !ordered_head::steerable(ir, &outer.entity, field)
            } else {
                ordered_head::minted(ir, &outer.entity, field)
            };
            if mints {
                return Err(gap(
                    format!(
                        "{}: `{}` where {}",
                        at(),
                        selection.entity.name(),
                        selection.filter
                    ),
                    ordered_head::SCOPE_MINTED,
                ));
            }
        }
    }
    // Every combination of the selectors' counts is tried in the order it always was, the first
    // selector's count varying slowest, and each with its `forall` variants in turn; the first that
    // stands is the scenario. Only attempts that cannot stand are passed over (beyond10x/ess#624):
    // those agreeing with a failed one up to the selector whose rows it could not arrange, and, for
    // a branch no rows can take, every attempt after the first whose rows were decided. What is
    // left is cut at `ARRANGEMENTS` attempts, the branch refused as having more than synthesis
    // tries.
    //
    // Nor is an attempt arranging a row for a selector the branch needs to select none
    // ([`emptied`]): such a row is a row of a set the branch requires empty, and it fails there
    // whatever the other selectors arrange. Those are passed over once an attempt has failed on its
    // rows, so the failure a refused branch names is the one the first such attempt met.
    let unstandable = unstandable(ir, command, outcome);
    let emptied = emptied(ir, command, outcome, &plan, (&unders, &links));
    let variants = plan.variants();
    let mut first_failure: Option<String> = None;
    let mut tried = 0;
    let mut search = |heads: &[usize]| {
        let lists: Vec<&[usize]> = plan
            .heads
            .iter()
            .map(|head| if head.is_some() { heads } else { &COUNTS[..] })
            .collect();
        let last = lists.len() - 1;
        let mut next = vec![0; lists.len()];
        loop {
            let counts: Vec<usize> = lists
                .iter()
                .zip(&next)
                .map(|(list, at)| list[*at])
                .collect();
            // The selector up to which every attempt agreeing with these counts fails as these did.
            let mut agreed = 0;
            // The first selector arranging a row the branch needs none of: every attempt agreeing
            // with these counts up to it fails.
            let barred = first_failure
                .as_ref()
                .and_then(|_| (0..counts.len()).find(|at| emptied[*at] && counts[*at] > 0));
            if let Some(at) = barred {
                agreed = at;
            }
            for violate in variants.iter().filter(|_| barred.is_none()) {
                if violate.is_some_and(|(at, _)| counts[at] == 0) {
                    continue;
                }
                if tried == ARRANGEMENTS {
                    return Search::Cut;
                }
                tried += 1;
                TRIED.with(|count| count.set(count.get() + 1));
                let (steps, arranged, gaps) =
                    match plan.arrange(ir, &counts, *violate, actors, &setup.steps, &supplied) {
                        Ok(made) => made,
                        Err(failed) => {
                            agreed = agreed.max(failed);
                            continue;
                        }
                    };
                agreed = last;
                let rows = match walk(ir, &steps, true) {
                    Ok(rows) => rows,
                    Err(why) => {
                        first_failure.get_or_insert(why);
                        continue;
                    }
                };
                if let Err(why) = consistent(ir, command, outcome, &supplied, &rows) {
                    first_failure.get_or_insert(why);
                    continue;
                }
                if attempt.eager && !later_sets_hold(ir, command, outcome, &supplied, &rows) {
                    first_failure.get_or_insert_with(|| {
                        "a row-set refusal answered later does not hold".into()
                    });
                    continue;
                }
                let selected = counts.iter().any(|count| *count > 0);
                return Search::Found(steps, arranged, gaps, rows, selected);
            }
            if unstandable && first_failure.is_some() {
                return Search::Exhausted;
            }
            // The next counts: selector `agreed`'s next, every later selector's first.
            for later in &mut next[agreed + 1..] {
                *later = 0;
            }
            let mut at = agreed;
            loop {
                next[at] += 1;
                if next[at] < lists[at].len() {
                    break;
                }
                next[at] = 0;
                if at == 0 {
                    return Search::Exhausted;
                }
                at -= 1;
            }
        }
    };
    let cut = || {
        gap(
            format!("{}: {ARRANGEMENTS} arrangements tried", at()),
            ROWS_SEARCH_CUT,
        )
    };
    let searched = search(&HEAD_COUNTS);
    if matches!(searched, Search::Cut) {
        return Err(cut());
    }
    if let Search::Found(steps, arranged, gaps, rows, selected) = searched {
        let mut found = setup;
        found.steps = steps;
        for row in &arranged {
            found.source.extend(row.source.iter().cloned());
        }
        for selection in &selections {
            found
                .source
                .insert(EntityRef::from(&selection.entity).into());
        }
        found
            .settled
            .extend(selected_values(ir, command, outcome, &supplied, &rows));
        return Ok(((found, input, gaps), selected));
    }
    // A branch whose rows take it with one selected row and never more never observes its order.
    if plan.heads.iter().any(Option::is_some) {
        // Rows another selector's test placed in a head's scope that no arrangement ranks the head
        // above are named as such (beyond10x/ess#618), not as a branch admitting one row.
        let crowded = plan.crowded.get();
        match search(&[1]) {
            Search::Found(..) => {
                let reason = if crowded {
                    ordered_head::CROWDED
                } else {
                    ordered_head::UNOBSERVABLE
                };
                return Err(gap(at(), reason));
            }
            Search::Cut => return Err(cut()),
            Search::Exhausted => {}
        }
    }
    // A selector reading a field no declared command writes is refused by that field
    // (downstream report, 2026-10-18); of several selectors, the first that reads one.
    Err(selections
        .iter()
        .find_map(|selection| {
            super::set_effects::unwritten(ir, &selection.entity, &selection.filter)
        })
        .unwrap_or_else(|| {
            let reason = if first_failure
                .as_deref()
                .is_some_and(|why| why.contains(UNFOLLOWED))
            {
                ROWS_UNFOLLOWED
            } else {
                ROWS_UNARRANGED
            };
            gap(
                first_failure.map_or_else(at, |why| format!("{}: {why}", at())),
                reason,
            )
        }))
}

/// The conjunct of a selector comparing its rows' owner link with the input naming the subject the
/// send addresses (beyond10x/ess#553), and that subject as the setup arranged it: the selected
/// entity is owned by the subject's, and the input names the arranged row. `None` for every other
/// selector, which is arranged as it was.
fn under_subject(
    ir: &EssIr,
    command: &ResolvedCommand,
    selection: &ResolvedRowSelection,
    setup: &Setup,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Option<(Predicate, Arrangement)> {
    let instance = setup.instance.as_ref()?;
    let (entity, named) = addressed(command, supplied)?;
    let owned = ir.owner_of(&selection.entity)?;
    if owned.owner != *entity
        || !matches!(named, ScenarioValue::Instance { instance: held } if held == instance)
    {
        return None;
    }
    let conjuncts = match &selection.filter {
        Predicate::All(children) => children.as_slice(),
        other => std::slice::from_ref(other),
    };
    let link = conjuncts.iter().find(|conjunct| {
        let Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq,
            right: Operand::Fact(right),
            ..
        } = conjunct
        else {
            return false;
        };
        let matches = |row: &FactPath, sent: &FactPath| {
            row.segments() == [owned.via.to_owned()]
                && input_field(sent).is_some_and(|field| supplied.get(field) == Some(named))
        };
        matches(left, right) || matches(right, left)
    })?;
    // The subject as the setup's steps leave it, its unwritten `Optional` fields included.
    let (state, settled, unwritten) = walked_row(ir, &setup.steps, entity, instance)?;
    let row = Arrangement {
        instance: instance.clone(),
        state,
        steps: setup.steps.clone().into(),
        source: setup.source.clone(),
        settled,
        unwritten,
        unobserved: BTreeSet::new(),
    };
    Some((link.clone(), row))
}

/// The row of `entity` named `instance` as `steps` leave it: its state, the values it settled and
/// the `Optional` fields no step wrote. `None` where the steps leave no such row, or change rows
/// in a way [`walk`] does not follow.
pub(super) fn walked_row(
    ir: &EssIr,
    steps: &[ScenarioStep],
    entity: &EntityHandle,
    instance: &InstanceName,
) -> Option<(StateName, BTreeMap<String, Determined>, BTreeSet<String>)> {
    let walked = walk(ir, steps, false).ok()?;
    let left = walked
        .held
        .into_iter()
        .find(|row| row.entity == *entity && row.instance.as_ref() == Some(instance))?;
    Some((left.state, left.settled, left.unwritten))
}

/// `filter` without the conjunct `link`, which arranging the rows under the subject holds.
fn without_link(filter: &Predicate, link: &Predicate) -> Predicate {
    match filter {
        Predicate::All(children) => {
            let kept: Vec<Predicate> = children
                .iter()
                .filter(|child| *child != link)
                .cloned()
                .collect();
            match <[Predicate; 1]>::try_from(kept) {
                Ok([only]) => only,
                Err(kept) => Predicate::All(kept),
            }
        }
        other if other == link => Predicate::Always,
        other => other.clone(),
    }
}

/// A selector's conjunct `<field> == input.<input>` where a creating command of its rows sets
/// `<field>` from the input its related guard reads, a row of `entity` (beyond10x/ess#682): a
/// creator refusing with `when_related: {via: input.<input>, exists: false}`, and perhaps with
/// predicates over that row's stored fields, whose rows name a related row the send must name too.
struct Link {
    conjunct: Predicate,
    input: String,
    field: String,
    entity: EntityHandle,
    /// The creating command, the input of it the guard reads and the branch refusing the row
    /// missing: none where the creator copies the related row's identity and declares no guard.
    creator: QualifiedName,
    via: String,
    guard: Option<OutcomeName>,
    /// Every other field the creator sets from an input naming a row its guards read, by that
    /// input (ess/32, beyond10x/ess#554): where the send names such a row too, the rows are
    /// created naming it.
    others: Vec<(String, String)>,
    /// The creator's branch creating the rows.
    creating: OutcomeName,
    /// The creator's branches refusing the row on its stored fields, in declaration order.
    refusals: Vec<StoredRefusal>,
}

/// A branch of a creator refusing its related row on the row's stored fields
/// (`when_related: {via: input.<x>, predicate: …}`, with an `error:`).
struct StoredRefusal {
    branch: OutcomeName,
    predicate: Predicate,
    /// Whether the branch reads the row alone: no input guard beside it, no further row and no
    /// input in its predicate. Only such a refusal is passed by filling the row; one comparing the
    /// row with the input is passed by steering the creator's input.
    stored_only: bool,
}

impl StoredRefusal {
    /// Whether this refusal answers for `row`, created and resting as arranged, and `creator`
    /// sent `input`: anything but `False`, as [`super::related_guard::present_for`] decides it.
    fn refuses(
        &self,
        ir: &EssIr,
        (entity, row): (&EntityHandle, &Arrangement),
        creator: &ResolvedCommand,
        input: &BTreeMap<String, Node>,
    ) -> bool {
        subject_fact::row_truth_with(
            ir,
            entity,
            &row.settled,
            &row.unwritten,
            Some(&row.state),
            &self.predicate,
            Some((creator, input)),
        ) != Truth::False
    }

    /// The `Optional` stored fields of `entity` this refusal reads beside the input: a refusal
    /// comparing a field the row leaves unwritten with the input is decided on no value, so a row
    /// with each of them written is tried. It is taken only where some input then passes every
    /// refusal ([`passes_all`]): a field read in the refusing polarity stays unwritten.
    fn compared_optional<'e>(&self, ir: &'e EssIr, entity: &EntityHandle) -> Vec<&'e str> {
        if self.stored_only {
            return Vec::new();
        }
        let read: BTreeSet<String> = self
            .predicate
            .fact_paths()
            .iter()
            .map(|path| path.namespace().to_owned())
            .collect();
        ir.entity(entity)
            .fields
            .iter()
            .filter(|field| field.type_ref.is_optional() && read.contains(&field.name))
            .map(|field| field.name.as_str())
            .collect()
    }
}

/// The related row a selector's rows are created naming, arranged before them, and the conjunct of
/// the selector it holds (beyond10x/ess#682).
struct Linked {
    conjunct: Predicate,
    /// The row's field, by the related row it names.
    fields: BTreeMap<String, InstanceName>,
    /// The state the arrangement leaves the related row in.
    held: BTreeMap<InstanceName, StateName>,
    /// The values the arrangement settled for each related row, which the creator's refusals over
    /// its stored fields are decided on, per input ([`super::related_guard::present_for`]): the
    /// row created for the link, or the rows the send's own input names
    /// ([`super::related_guard::named_rows`]).
    rows: super::related_guard::HeldRows,
}

impl Linked {
    /// Whether `row` names the related row in every field the link writes.
    fn names(&self, row: &Arrangement) -> bool {
        self.fields.iter().all(|(field, instance)| {
            let Some(ScenarioValue::Instance { instance: named }) =
                row.settled.get(field).map(|determined| &determined.value)
            else {
                return false;
            };
            named == instance
        })
    }
}

/// The [`Link`] of `selection`, where it has one.
#[allow(clippy::too_many_lines)]
fn related_link(
    ir: &EssIr,
    command: &ResolvedCommand,
    selection: &ResolvedRowSelection,
) -> Option<Link> {
    let mut conjuncts: Vec<&Predicate> = Vec::new();
    conjoined(&selection.filter, &mut conjuncts);
    conjuncts.into_iter().find_map(|conjunct| {
        let Predicate::Compare {
            left: Operand::Fact(left),
            op: CompareOp::Eq,
            right: Operand::Fact(right),
            ..
        } = conjunct
        else {
            return None;
        };
        let pair = |row: &FactPath, sent: &FactPath| {
            let [field] = row.segments() else {
                return None;
            };
            let input = input_field(sent)?;
            command
                .input
                .iter()
                .any(|declared| declared.name == input)
                .then(|| (field.clone(), input.to_owned()))
        };
        let (field, input) = pair(left, right).or_else(|| pair(right, left))?;
        let (entity, creator, via, (guard, refusals), (others, creating)) =
            ir.drivers_of(&selection.entity)
                .iter()
                .filter(|driver| matches!(driver.effect, ResolvedEffect::Creates))
                .find_map(|driver| {
                    let set = driver
                        .outcome
                        .sets
                        .iter()
                        .find(|set| set.target == field && set.conversion.is_none())?;
                    // A creator copying the related row's identity names that row through its input
                    // and declares no guard over it.
                    if let ResolvedPayloadValue::RelatedField {
                        via: ResolvedRelatedVia::Input { field: from, .. },
                        through,
                        entity,
                        field: read,
                        ..
                    } = &set.value
                    {
                        return (through.is_empty() && *read == ir.entity(entity).identity.name)
                            .then(|| {
                                (
                                    entity.clone(),
                                    driver.command.name.clone(),
                                    from.clone(),
                                    (None, Vec::new()),
                                    (Vec::new(), driver.outcome.name.clone()),
                                )
                            });
                    }
                    let ResolvedPayloadValue::InputField { field: from, .. } = &set.value else {
                        return None;
                    };
                    // From ess/32 a creator reading several rows links through whichever of them the
                    // field is set from (beyond10x/ess#554); below it, through its first alone.
                    let several = super::related_guard::several_present(ir.format());
                    let (via, related) = super::related_guard::reads(driver.command)
                        .filter(|(via, _)| *via == from.as_str())
                        .or_else(|| {
                            several
                                .then(|| {
                                    super::related_guard::vias(driver.command)
                                        .into_iter()
                                        .find(|(via, _)| *via == from.as_str())
                                })
                                .flatten()
                        })?;
                    let others: Vec<(String, String)> = if several {
                        let vias = super::related_guard::vias(driver.command);
                        driver
                            .outcome
                            .sets
                            .iter()
                            .filter(|set| set.target != field && set.conversion.is_none())
                            .filter_map(|set| match &set.value {
                                ResolvedPayloadValue::InputField { field: input, .. }
                                    if input.as_str() != via
                                        && vias.iter().any(|(read, _)| *read == input.as_str()) =>
                                {
                                    Some((set.target.clone(), input.as_str().to_owned()))
                                }
                                _ => None,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    // A creator reading the row's fields declares the branch refusing it missing,
                    // which validation requires (`non_exhaustive_branches`).
                    let (guard, refusals) = creator_guards(driver.command, via);
                    Some((
                        related.clone(),
                        driver.command.name.clone(),
                        via.to_owned(),
                        (Some(guard?), refusals),
                        (others, driver.outcome.name.clone()),
                    ))
                })?;
        Some(Link {
            conjunct: conjunct.clone(),
            input,
            field,
            entity,
            creator,
            via,
            guard,
            refusals,
            others,
            creating,
        })
    })
}

/// Whether `input` of the command `creator` names a row of `entity` ([`Others::Linked`]).
fn names_entity(ir: &EssIr, creator: &QualifiedName, input: &str, entity: &EntityHandle) -> bool {
    ir.commands().get(creator).is_some_and(|creator| {
        super::related_guard::vias(creator)
            .into_iter()
            .any(|(via, read)| via == input && read == entity)
    })
}

/// The branches of `creator` refusing the related row `input.<via>` names: the one refusing it
/// missing, where declared, and those refusing it on its stored fields.
fn creator_guards(
    creator: &ResolvedCommand,
    via: &str,
) -> (Option<OutcomeName>, Vec<StoredRefusal>) {
    let mut missing = None;
    let mut refusals = Vec::new();
    for branch in creator
        .outcomes
        .iter()
        .filter(|branch| branch.error.is_some())
    {
        let ResolvedCondition::Related {
            via: read,
            test,
            input,
            also,
            ..
        } = &branch.condition
        else {
            continue;
        };
        if read.field() != via {
            continue;
        }
        match test {
            ess_compiler::ir::ResolvedRelatedTest::Absent => {
                missing.get_or_insert_with(|| branch.name.clone());
            }
            ess_compiler::ir::ResolvedRelatedTest::Holds { predicate } => {
                refusals.push(StoredRefusal {
                    branch: branch.name.clone(),
                    predicate: predicate.clone(),
                    stored_only: input.is_none()
                        && also.is_empty()
                        && !predicate.fact_paths().iter().any(|path| {
                            path.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
                        }),
                });
            }
        }
    }
    (missing, refusals)
}

/// The related row `link` names, arranged at `distinction` (beyond10x/ess#682): the plain row,
/// created and left in the initial state of its lifecycle, where some input of the creator passes
/// every refusal over it at once ([`passes_all`]); otherwise the first row arranged toward one of
/// [`row_targets`] on which some input does; otherwise the plain row.
fn related_row(
    ir: &EssIr,
    link: &Link,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Option<Arrangement> {
    let creator = ir.commands().get(&link.creator);
    let passes = |row: &Arrangement| passes_all(ir, link, creator, row);
    let plain = plain_row(ir, link, actors, distinction);
    if plain.as_ref().is_some_and(passes) {
        return plain;
    }
    row_targets(ir, link)
        .iter()
        .find_map(|target| {
            super::arrange_toward_filter(ir, &link.entity, target, actors, distinction, &|row| {
                holds(ir, link, target, row) && passes(row)
            })
        })
        .or(plain)
}

/// Every related row of `link` an arrangement tries: the plain row, and a row toward each of
/// [`row_targets`] where one holding it can be arranged.
fn rows_tried(
    ir: &EssIr,
    link: &Link,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Vec<Arrangement> {
    let targets = row_targets(ir, link);
    plain_row(ir, link, actors, distinction)
        .into_iter()
        .chain(targets.iter().filter_map(|target| {
            super::arrange_toward_filter(ir, &link.entity, target, actors, distinction, &|row| {
                holds(ir, link, target, row)
            })
        }))
        .collect()
}

/// The related row of `link` as the plain arrangement creates it, in its lifecycle's initial state.
fn plain_row(
    ir: &EssIr,
    link: &Link,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Option<Arrangement> {
    let initial = ir.entity(&link.entity).lifecycle.initial.clone();
    super::arrange_first(ir, &link.entity, &[initial], actors, distinction, &[]).ok()
}

/// What a related row of `link` is arranged toward beside the plain row, in the order tried: every
/// refusal over the row alone refuted, with each `Optional` field a refusal compares with the input
/// written ([`StoredRefusal::compared_optional`]); each such refusal refuted on its own; and those
/// fields written on their own, and left unwritten on their own. Empty and repeated targets are
/// left out.
fn row_targets(ir: &EssIr, link: &Link) -> Vec<Predicate> {
    let refuted: Vec<Predicate> = link
        .refusals
        .iter()
        .filter(|refusal| refusal.stored_only)
        .map(|refusal| Predicate::Not(Box::new(refusal.predicate.clone())))
        .collect();
    let mut defined: Vec<Predicate> = Vec::new();
    for field in link
        .refusals
        .iter()
        .flat_map(|refusal| refusal.compared_optional(ir, &link.entity))
    {
        let written =
            Predicate::Defined(FactPath::from_segments(std::iter::once(field.to_owned())));
        if !defined.contains(&written) {
            defined.push(written);
        }
    }
    let conjunction = |parts: Vec<Predicate>| match <[Predicate; 1]>::try_from(parts) {
        Ok([only]) => only,
        Err(parts) => Predicate::All(parts),
    };
    let mut targets: Vec<Predicate> = Vec::new();
    let absent = conjunction(
        defined
            .iter()
            .map(|written| Predicate::Not(Box::new(written.clone())))
            .collect(),
    );
    let tried = std::iter::once(conjunction(
        refuted.iter().chain(&defined).cloned().collect(),
    ))
    .chain(refuted.iter().cloned())
    .chain([conjunction(defined), absent]);
    for target in tried {
        if !matches!(&target, Predicate::All(parts) if parts.is_empty())
            && !targets.contains(&target)
        {
            targets.push(target);
        }
    }
    targets
}

/// Whether `row` holds `target`, read without an input.
fn holds(ir: &EssIr, link: &Link, target: &Predicate, row: &Arrangement) -> bool {
    subject_fact::row_truth_with(
        ir,
        &link.entity,
        &row.settled,
        &row.unwritten,
        Some(&row.state),
        target,
        None,
    ) == Truth::True
}

/// The inputs of `creator` tried beside `row`: steered on the row's settled values toward passing
/// every refusal of `link` at once, and toward passing each alone, each comparison it grounds
/// tried held and refuted on its own, from the plain witness and from one moved off it (a value
/// the row holds may be the plain one, which no candidate then refutes); the input with nothing
/// sent where no steering yields one.
fn steered_inputs(
    ir: &EssIr,
    link: &Link,
    creator: &ResolvedCommand,
    row: &Arrangement,
) -> Vec<BTreeMap<String, Node>> {
    let every: Vec<Predicate> = link
        .refusals
        .iter()
        .map(|refusal| refusal.predicate.clone())
        .collect();
    let mut inputs: Vec<BTreeMap<String, Node>> = Vec::new();
    for set in std::iter::once(every.clone()).chain(every.iter().map(|one| vec![one.clone()])) {
        let mut steering = subject_fact::grounded(ir, &link.entity, &row.settled, &set);
        steering.extend(subject_fact::input_presence(ir, &link.entity, &set));
        let negated: Vec<Predicate> = steering
            .iter()
            .map(|guard| Predicate::Not(Box::new(guard.clone())))
            .collect();
        let guard_sets = std::iter::once(steering.iter().collect::<Vec<&Predicate>>())
            .chain(steering.iter().chain(&negated).map(|guard| vec![guard]));
        for guards in guard_sets {
            for distinction in [Distinction::PLAIN, Distinction::further(1)] {
                for input in candidates(ir, creator, &guards, distinction).unwrap_or_default() {
                    if !inputs.contains(&input) {
                        inputs.push(input);
                    }
                }
            }
        }
    }
    if inputs.is_empty() {
        inputs.push(BTreeMap::new());
    }
    inputs
}

/// Beside `row`, for each input [`steered_inputs`] tries, the refusals of `link` that answer, by
/// their index in declaration order: every refusal is decided at once, per input.
fn left_refusing(
    ir: &EssIr,
    link: &Link,
    creator: &ResolvedCommand,
    row: &Arrangement,
) -> Vec<Vec<usize>> {
    steered_inputs(ir, link, creator, row)
        .iter()
        .map(|input| {
            link.refusals
                .iter()
                .enumerate()
                .filter(|(_, refusal)| refusal.refuses(ir, (&link.entity, row), creator, input))
                .map(|(at, _)| at)
                .collect()
        })
        .collect()
}

/// Whether some input tried beside `row` passes every refusal of `link` at once; trivially where
/// the creator refuses the row on none of its fields.
fn passes_all(
    ir: &EssIr,
    link: &Link,
    creator: Option<&ResolvedCommand>,
    row: &Arrangement,
) -> bool {
    if link.refusals.is_empty() {
        return true;
    }
    creator.is_some_and(|creator| {
        left_refusing(ir, link, creator, row)
            .iter()
            .any(Vec::is_empty)
    })
}

/// `node` in YAML flow style, each text quoted where a plain scalar would not read back as it.
fn flow(node: &Node) -> String {
    match node {
        Node::Text(text) => flow_text(text),
        Node::Seq(items) => format!(
            "[{}]",
            items.iter().map(flow).collect::<Vec<_>>().join(", ")
        ),
        Node::Map(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, value)| format!("{}: {}", flow_text(key), flow(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

/// `text` as a YAML flow scalar: plain where it starts with a letter or `(`, holds only letters,
/// digits, spaces and `_.=!<>()+-/`, and reads as no boolean or null; double-quoted otherwise.
fn flow_text(text: &str) -> String {
    let plain = text.starts_with(|first: char| first.is_ascii_alphabetic() || first == '(')
        && !text.ends_with(' ')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _.=!<>()+-/".contains(c))
        && !["true", "false", "null", "yes", "no", "on", "off", "y", "n"]
            .contains(&text.to_ascii_lowercase().as_str());
    if plain {
        text.to_owned()
    } else {
        serde_json::to_string(text).unwrap_or_else(|_| format!("{text:?}"))
    }
}

/// Beside each selector, the related row its rows are created naming where it has a [`Link`] and
/// is not arranged under the addressed subject: created after `setup`'s steps ([`related_row`]),
/// once per input, and bound to that input of the send. Its settled values go with it, so the
/// creator's input is steered to pass a refusal comparing the row with the input.
///
/// Where the send's input already names the related row, one of the rows `named` arranged for
/// it (ess/32, beyond10x/ess#554), the rows are created naming that row instead, and naming a row
/// of their own for every other row the creator sets a field from ([`creator_row`]) —
/// or, for [`Others::Sent`], naming the row the send names through the same input, where it names
/// one.
///
/// Where the command addresses that related row as its subject through the input the selector
/// compares, the rows are created naming the subject ([`addressed_related`]).
fn linked(
    ir: &EssIr,
    command: &ResolvedCommand,
    selections: &[&ResolvedRowSelection],
    unders: &[Option<(Predicate, Arrangement)>],
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (setup, named, others): (&mut Setup, &[(String, Arrangement)], Others),
) -> Vec<Option<Linked>> {
    let mut created: BTreeMap<String, Arrangement> = BTreeMap::new();
    // The creator's other rows, by the input naming them: created once, and never the send's.
    let mut beside: BTreeMap<String, Arrangement> = BTreeMap::new();
    let named_row = |input: &str| {
        named
            .iter()
            .find(|(via, _)| via == input)
            .map(|(_, row)| row)
    };
    selections
        .iter()
        .zip(unders)
        .map(|(selection, under)| {
            if under.is_some() {
                return None;
            }
            let link = related_link(ir, command, selection)?;
            if let Some(row) = named_row(&link.input) {
                let mut fields = BTreeMap::from([(link.field.clone(), row.instance.clone())]);
                let mut held = BTreeMap::from([(row.instance.clone(), row.state.clone())]);
                let mut rows = BTreeMap::from([(row.instance.clone(), row.settled.clone())]);
                for (field, input) in &link.others {
                    let sent = match others {
                        Others::Own => None,
                        Others::Sent => named_row(input),
                        Others::Linked => {
                            names_entity(ir, &link.creator, input, &link.entity).then_some(row)
                        }
                    };
                    let other = if let Some(other) = sent {
                        other.clone()
                    } else if let Some(other) = beside.get(input) {
                        other.clone()
                    } else if let Some(other) = creator_row(ir, &link, input, actors, beside.len())
                    {
                        setup.steps.extend(other.steps.iter().cloned());
                        setup.source.extend(other.source.iter().cloned());
                        beside.insert(input.clone(), other.clone());
                        other
                    } else {
                        named_row(input)?.clone()
                    };
                    fields.insert(field.clone(), other.instance.clone());
                    held.insert(other.instance.clone(), other.state.clone());
                    rows.insert(other.instance.clone(), other.settled);
                }
                return Some(Linked {
                    conjunct: link.conjunct,
                    fields,
                    held,
                    rows,
                });
            }
            // A row the send names as missing (ess/32) has no rows created naming it.
            if super::related_guard::uses(command) {
                return None;
            }
            let row = if let Some(row) = created.get(&link.input) {
                row.clone()
            } else if let Some(row) = addressed_related(ir, command, &link, setup) {
                // The send's own subject is the related row: the rows are created naming it as
                // the steps so far leave it, never a second row the send does not name.
                if !passes_all(ir, &link, ir.commands().get(&link.creator), &row) {
                    return None;
                }
                created.insert(link.input.clone(), row.clone());
                row
            } else {
                if setup.bound.contains_key(&link.input) {
                    return None;
                }
                let mut taken = captured(&setup.steps);
                let distinction = next(ir, &link.entity, &mut taken);
                let row = related_row(ir, &link, actors, distinction)?;
                setup.steps.extend(row.steps.iter().cloned());
                setup.source.extend(row.source.iter().cloned());
                setup.bound.insert(link.input.clone(), row.instance.clone());
                created.insert(link.input.clone(), row.clone());
                row
            };
            Some(Linked {
                conjunct: link.conjunct,
                fields: BTreeMap::from([(link.field, row.instance.clone())]),
                held: BTreeMap::from([(row.instance.clone(), row.state)]),
                rows: BTreeMap::from([(row.instance, row.settled)]),
            })
        })
        .collect()
}

/// The subject the send addresses, as the setup's steps leave it, where the input `link`
/// compares names it: a branch of `command` addresses an existing row of the linked entity
/// through that input (`instance: <input>`). `None` for every other selector, whose related row
/// [`linked`] arranges of its own.
fn addressed_related(
    ir: &EssIr,
    command: &ResolvedCommand,
    link: &Link,
    setup: &Setup,
) -> Option<Arrangement> {
    let instance = setup.instance.as_ref()?;
    let addresses = command
        .outcomes
        .iter()
        .filter_map(|outcome| outcome.subject.as_ref())
        .any(|subject| {
            subject.effect != ResolvedEffect::Creates
                && subject.entity == link.entity
                && matches!(&subject.instance,
                    ResolvedInstance::Supplied { field } if field.name == link.input)
        });
    if !addresses {
        return None;
    }
    let (state, settled, unwritten) = walked_row(ir, &setup.steps, &link.entity, instance)?;
    Some(Arrangement {
        instance: instance.clone(),
        state,
        steps: super::Steps::default(),
        source: BTreeSet::new(),
        settled,
        unwritten,
        unobserved: BTreeSet::new(),
    })
}

/// A row the creator `link` names reads through its `input`, other than the row it links through,
/// that every branch over it passes on the way to the creating branch: the rows a selector selects
/// are created naming it, so they name no row of the scenario's own send but the linked one
/// (ess/32, beyond10x/ess#554).
fn creator_row(
    ir: &EssIr,
    link: &Link,
    input: &str,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    index: usize,
) -> Option<Arrangement> {
    if index >= 4 {
        return None;
    }
    let creator = ir.commands().get(&link.creator)?;
    let creating = creator
        .outcomes
        .iter()
        .find(|outcome| outcome.name == link.creating)?;
    super::related_guard::creator_row(ir, (creator, creating), input, actors, index)
}

/// The top-level input field `path` names, as `input.<field>`.
fn input_field(path: &FactPath) -> Option<&str> {
    match path.segments() {
        [root, field] if root == ess_domain::command::subject_fact::INPUT_NAMESPACE => {
            Some(field.as_str())
        }
        _ => None,
    }
}

/// Whether the send `input` holds the `when:` beside `outcome`'s guard over a row its input names,
/// where it carries one, each input `supplied` as an arranged instance naming that row
/// (story:row-set-beside-named-rows-suite-tells-every-order-apart). A comparison of two such
/// inputs is decided by whether they name the same row; any other reading of one is not, and the
/// send is refused.
fn sends_when(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    input: &BTreeMap<String, Node>,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> bool {
    let ResolvedCondition::Related {
        input: Some(guard), ..
    } = &outcome.condition
    else {
        return true;
    };
    let named = |path: &FactPath| match supplied.get(super::related_guard::guard_input(path)?)? {
        ScenarioValue::Instance { instance } => Some(instance.clone()),
        _ => None,
    };
    let decided = rows_compared(guard, &named);
    if decided
        .fact_paths()
        .into_iter()
        .any(|path| named(path).is_some())
    {
        return false;
    }
    flatten(ir, command, input).is_ok_and(|facts| facts.decide(&decided) == Decision::Satisfied)
}

/// `predicate` with each equality or inequality between two inputs `named` gives an instance for
/// decided by whether the instances are one ([`sends_when`]). Every other leaf is left as it is.
pub(super) fn rows_compared(
    predicate: &Predicate,
    named: &dyn Fn(&FactPath) -> Option<InstanceName>,
) -> Predicate {
    let decide = |child: &Predicate| rows_compared(child, named);
    match predicate {
        Predicate::All(children) => Predicate::All(children.iter().map(decide).collect()),
        Predicate::Any(children) => Predicate::Any(children.iter().map(decide).collect()),
        Predicate::Not(inner) => Predicate::Not(Box::new(decide(inner))),
        Predicate::Compare {
            left: Operand::Fact(left),
            op: op @ (CompareOp::Eq | CompareOp::Ne),
            right: Operand::Fact(right),
            ..
        } => match (named(left), named(right)) {
            (Some(left), Some(right)) if (left == right) == (*op == CompareOp::Eq) => {
                Predicate::Always
            }
            (Some(_), Some(_)) => Predicate::Never,
            _ => predicate.clone(),
        },
        other => other.clone(),
    }
}

/// `predicate` with each equality between a row's field and an input field decided where both name
/// an arranged instance (beyond10x/ess#553): a review filed under the incident a reopen names. Every
/// other leaf is left as it is.
fn instances_decided(
    predicate: &Predicate,
    settled: &BTreeMap<String, Determined>,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Predicate {
    decided_by(
        predicate,
        &|field| match &settled.get(field)?.value {
            ScenarioValue::Instance { instance } => Some(instance.clone()),
            _ => None,
        },
        supplied,
    )
}

/// [`instances_decided`] on the instance `named` gives for a row's field, where it gives one.
fn decided_by(
    predicate: &Predicate,
    named: &dyn Fn(&str) -> Option<InstanceName>,
    supplied: &BTreeMap<String, ScenarioValue>,
) -> Predicate {
    let decide = |child: &Predicate| decided_by(child, named, supplied);
    match predicate {
        Predicate::All(children) => Predicate::All(children.iter().map(decide).collect()),
        Predicate::Any(children) => Predicate::Any(children.iter().map(decide).collect()),
        Predicate::Not(inner) => Predicate::Not(Box::new(decide(inner))),
        Predicate::Compare {
            left: Operand::Fact(left),
            op: op @ (CompareOp::Eq | CompareOp::Ne),
            right: Operand::Fact(right),
            ..
        } => {
            let instance = |row: &FactPath, sent: &FactPath| {
                let [field] = row.segments() else {
                    return None;
                };
                let held = named(field)?;
                let ScenarioValue::Instance { instance: given } =
                    supplied.get(input_field(sent)?)?
                else {
                    return None;
                };
                Some(held == *given)
            };
            match instance(left, right).or_else(|| instance(right, left)) {
                Some(same) if same == (*op == CompareOp::Eq) => Predicate::Always,
                Some(_) => Predicate::Never,
                None => predicate.clone(),
            }
        }
        other => other.clone(),
    }
}

/// Every scenario of `suite` sending a row-set command whose required branch the rows its steps
/// leave do not decide, taken out of the suite and refused naming the send.
pub(super) fn contradictions(
    ir: &EssIr,
    suite: &mut ConformanceSuite,
    refusals: &mut Vec<Refusal>,
) {
    contradictions_among(ir, suite, refusals, |_| true);
}

/// [`contradictions`] over the one-time disclosure scenarios alone, which `disclosure::augment`
/// arranges after the per-reading check. Every other scenario was checked in its own caller
/// reading, whose model has the caller's values written in; walked again over the model as
/// declared, a row field written from the caller (`sets: {owner: {caller: user_id}}`) is read as
/// unknown and a branch its rows decided is refused (`caller_arranged_rows`, 2026-11-26).
pub(super) fn disclosure_contradictions(
    ir: &EssIr,
    suite: &mut ConformanceSuite,
    refusals: &mut Vec<Refusal>,
) {
    contradictions_among(ir, suite, refusals, |id| {
        matches!(id, crate::scenario::ScenarioId::Disclosure { .. })
    });
}

/// [`contradictions`] over the scenarios whose id `among` keeps.
fn contradictions_among(
    ir: &EssIr,
    suite: &mut ConformanceSuite,
    refusals: &mut Vec<Refusal>,
    among: impl Fn(&crate::scenario::ScenarioId) -> bool,
) {
    if !ir.commands().values().any(uses) {
        return;
    }
    let refused: Vec<(crate::scenario::ScenarioId, String)> = suite
        .scenarios
        .iter()
        .filter(|(id, _)| among(id))
        .filter(|(_, scenario)| {
            scenario.steps.iter().any(|step| {
                matches!(step, ScenarioStep::ExecuteCommand { command, .. }
                    if ir.commands().get(command.name()).is_some_and(uses))
            })
        })
        .filter_map(|(id, scenario)| {
            walk(ir, &scenario.steps, true)
                .err()
                .map(|why| (id.clone(), why))
        })
        .collect();
    for (id, why) in refused {
        suite.scenarios.remove(&id);
        refusals.push(Refusal::about(
            &id,
            RefusalCause::NoWitness(WitnessGap {
                path: why,
                type_ref: "row set".into(),
                reason: "sends a row-set command whose required branch the rows the scenario \
                         arranges do not decide",
            }),
        ));
    }
}

/// The subject a branch of a row-set command is sent for: its own, or — for a refusal naming none —
/// the existing one its siblings address through the input, which its selector's `subject.` reads.
pub(super) fn reading<'c>(
    command: &'c ResolvedCommand,
    outcome: &'c ResolvedOutcome,
) -> Option<&'c ess_compiler::ir::ResolvedSubject> {
    outcome.subject.as_ref().or_else(|| {
        command
            .outcomes
            .iter()
            .filter_map(|other| other.subject.as_ref())
            .find(|subject| {
                subject.effect != ResolvedEffect::Creates
                    && matches!(subject.instance, ResolvedInstance::Supplied { .. })
            })
    })
}

/// The subject a branch of a row-set command is sent for, arranged: the branch's own; for a
/// refusal naming none, the one its siblings address through the input, left where it was
/// arranged; nothing for a creation, beyond what its own arrangement needs (an owner). An
/// addressed subject is searched for holding every predicate of `held` where it names any
/// ([`super::prepare_steered`]).
fn subject_setup(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    held: &[Predicate],
) -> Result<Setup, RefusalCause> {
    let own = outcome
        .subject
        .as_ref()
        .is_some_and(|subject| matches!(subject.instance, ResolvedInstance::Supplied { .. }));
    // A creation addresses no existing record: arranging the one its siblings address would arrange
    // the very identity it is sent to create (ess/23, beyond10x/ess#463).
    let creates = outcome
        .subject
        .as_ref()
        .is_some_and(|subject| subject.effect == ResolvedEffect::Creates);
    let addressing = if own {
        Some(outcome)
    } else if creates && subject_fact::identity_selectors(ir) {
        None
    } else {
        command.outcomes.iter().find(|other| {
            other.subject.as_ref().is_some_and(|subject| {
                subject.effect != ResolvedEffect::Creates
                    && matches!(subject.instance, ResolvedInstance::Supplied { .. })
            })
        })
    };
    let mut setup = match (addressing, &outcome.subject) {
        (Some(branch), _) if !held.is_empty() => {
            super::prepare_steered(ir, branch, actors, Distinction::PLAIN, held)?
        }
        (Some(branch), _) => prepare_in(ir, branch, actors, None, Distinction::PLAIN)?,
        (None, Some(_)) => prepare_in(ir, outcome, actors, None, Distinction::PLAIN)?,
        (None, None) => Setup::none(),
    };
    if !own && addressing.is_some() {
        // A refusal changes nothing: the subject rests where it was arranged.
        setup.after.clone_from(&setup.before);
    }
    Ok(setup)
}

/// Every top-level input field `predicate` reads under `input.`.
pub(super) fn input_reads(predicate: &Predicate) -> impl Iterator<Item = &str> {
    predicate.fact_paths().into_iter().filter_map(|path| {
        let (root, rest) = path.segments().split_first()?;
        (root == ess_domain::command::subject_fact::INPUT_NAMESPACE)
            .then(|| rest.first().map(String::as_str))
            .flatten()
    })
}

/// Every field `outcome` copies from a row `selection` selects, once each, in name order.
fn copied<'o>(outcome: &'o ResolvedOutcome, selection: &ResolvedRowSelection) -> Vec<&'o str> {
    reads(outcome)
        .into_iter()
        .filter_map(|read| match &read.value {
            ResolvedPayloadValue::RelatedSelection {
                selection: read,
                field,
                ..
            }
            | ResolvedPayloadValue::RelatedHead {
                selection: read,
                field,
                ..
            } if read == selection => Some(field.as_str()),
            _ => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// What one search of [`prepare`] ends in: the first arrangement that stands, with its steps,
/// rows, witness gaps, the rows the steps leave and whether some selector selects a row; none; or
/// the cut at [`ARRANGEMENTS`].
enum Search {
    Found(
        Vec<ScenarioStep>,
        Vec<Arrangement>,
        Vec<RefusalCause>,
        Rows,
        bool,
    ),
    Exhausted,
    Cut,
}

/// Whether no rows can take `outcome` (beyond10x/ess#624): it reads the one row or the head a
/// selector selects, or its own guard needs a selected row, of an entity no declared command
/// creates. Only a creation adds a row to those [`walk`] leaves, so [`consistent`] finds none
/// there and fails every attempt it is asked about, whatever the counts.
fn unstandable(ir: &EssIr, command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    // What `consistent` passes without reading a row.
    if matches!(
        outcome.condition,
        ResolvedCondition::ExistingInstance
            | ResolvedCondition::UnknownInstance
            | ResolvedCondition::WrongState
            | ResolvedCondition::InputAbsent
    ) || (outcome.error.is_some() && matches!(outcome.condition, ResolvedCondition::When { .. }))
        || !rows_decide(ir.format(), command, outcome)
    {
        return false;
    }
    let guarded = match &outcome.condition {
        ResolvedCondition::RelatedSet {
            selection, test, ..
        } if test.decide(&[]) == Truth::False => Some(selection),
        _ => None,
    };
    let created = |entity: &EntityHandle| {
        ir.commands().values().any(|command| {
            command.outcomes.iter().any(|outcome| {
                outcome.subject.as_ref().is_some_and(|subject| {
                    subject.entity == *entity && subject.effect == ResolvedEffect::Creates
                })
            })
        })
    };
    reads(outcome)
        .into_iter()
        .filter_map(|read| read_selection(&read.value))
        .chain(guarded)
        .any(|selection| !created(&selection.entity))
}

/// Per selector, the link its rows are filed under and the linked row it reads, as
/// `prepare_with` resolves them.
type LinksOf<'a> = (&'a [Option<(Predicate, Arrangement)>], &'a [Option<Linked>]);

/// Per selector of `plan`, whether every row it selects is a row of a set `outcome` needs empty,
/// so no attempt arranging one for it stands. A set is needed empty where [`consistent`] decides
/// `outcome` on the rows ([`rows_decide`]) and the set is the selector of a refusal answering
/// before `outcome` that refuses on any selected row (`exists: true`, no input guard), or of
/// `outcome` itself where it is taken on none (`exists: false`). Another selector's rows are rows
/// of that set where its filter holds every conjunct of the set's filter — written over the same
/// input, without a related-row test or a published operand, and over the same linked row or
/// subject — since the arrangement takes only rows its whole filter holds of, and nothing arranged
/// after them moves or deletes them: every later row is created afresh. A row of the set left
/// undecided fails as well, as an unknown set.
fn emptied(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    plan: &Plan<'_>,
    (unders, links): LinksOf<'_>,
) -> Vec<bool> {
    let count = plan.selections.len();
    let decided = !matches!(
        outcome.condition,
        ResolvedCondition::ExistingInstance
            | ResolvedCondition::UnknownInstance
            | ResolvedCondition::WrongState
            | ResolvedCondition::InputAbsent
    ) && (outcome.error.is_none()
        || !matches!(outcome.condition, ResolvedCondition::When { .. }))
        && rows_decide(ir.format(), command, outcome);
    if !decided {
        return vec![false; count];
    }
    let before = precedence::answers_before(ir.format(), command, outcome);
    let refuses_any = |branch: &ResolvedOutcome, selection: &ResolvedRowSelection, exists: bool| {
        matches!(
            &branch.condition,
            ResolvedCondition::RelatedSet {
                selection: guarded,
                test: ResolvedRowSetTest::Exists(test),
                input: None,
            } if guarded == selection && *test == exists
        )
    };
    let conjuncts = |predicate: &Predicate| -> Vec<Predicate> {
        match predicate {
            Predicate::All(children) => children.clone(),
            // A filter that was its link alone holds of every row filed under that link.
            Predicate::Always => Vec::new(),
            other => vec![other.clone()],
        }
    };
    let link = |at: usize| {
        (
            unders[at].as_ref().map(|(link, row)| (link, &row.instance)),
            links[at]
                .as_ref()
                .map(|linked| (&linked.conjunct, &linked.fields)),
        )
    };
    // The selectors whose set `outcome` needs empty, by their filters' conjuncts.
    let sets: Vec<(usize, Vec<Predicate>)> = (0..count)
        .filter(|at| {
            let selection = plan.selections[*at];
            selection.reads.is_empty()
                && related_rows::tests(&plan.filters[*at]).is_ok_and(|tests| tests.is_empty())
                && (refuses_any(outcome, selection, false)
                    || before.iter().any(|branch| {
                        branch.error.is_some() && refuses_any(branch, selection, true)
                    }))
        })
        .map(|at| (at, conjuncts(&plan.filters[at])))
        .collect();
    (0..count)
        .map(|at| {
            let selection = plan.selections[at];
            let own = related_rows::stripped(&plan.filters[at]);
            let held = conjuncts(&own);
            selection.reads.is_empty()
                // A row whose identity the filter pins is one record with a decoy sharing it.
                && !(subject_fact::identity_selectors(ir) && pins_identity(ir, &selection.entity, &own))
                && sets.iter().any(|(set, needed)| {
                    plan.selections[*set].entity == selection.entity
                        && link(*set) == link(at)
                        && needed.iter().all(|conjunct| held.contains(conjunct))
                })
        })
        .collect()
}

thread_local! {
    /// How many arrangements [`prepare`] has tried on this thread (beyond10x/ess#624).
    static TRIED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `run` returns, and how many arrangements of row counts [`prepare`] tried on this thread
/// while it ran.
pub(super) fn counting<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = TRIED.with(std::cell::Cell::get);
    let out = run();
    (out, TRIED.with(std::cell::Cell::get) - before)
}

/// The count of [`TRIED`] on this thread.
pub(super) fn taken_tried() -> u64 {
    TRIED.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`TRIED`] on this thread.
pub(super) fn add_tried(more: u64) {
    TRIED.with(|it| it.set(it.get() + more));
}

thread_local! {
    /// How many rows [`arrange_row`] has searched for on this thread by creating rows toward a goal,
    /// rather than taken from what a search under the same key found ([`Searched`]).
    static SEARCHES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `run` returns, and how many rows [`arrange_row`] searched for on this thread while it ran.
pub(super) fn searches_counting<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = SEARCHES.with(std::cell::Cell::get);
    let out = run();
    (out, SEARCHES.with(std::cell::Cell::get) - before)
}

/// The count of [`SEARCHES`] on this thread.
pub(super) fn taken_searches() -> u64 {
    SEARCHES.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`SEARCHES`] on this thread.
pub(super) fn add_searches(more: u64) {
    SEARCHES.with(|it| it.set(it.get() + more));
}

thread_local! {
    /// How many selectors [`Plan::arrange`] has arranged on this thread, rather than taken from what
    /// an earlier attempt of the same branch arranged for the same counts.
    static SELECTORS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `run` returns, and how many selectors [`Plan::arrange`] arranged on this thread while it
/// ran, rather than taking them from what an earlier attempt arranged.
pub(super) fn selectors_counting<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = SELECTORS.with(std::cell::Cell::get);
    let out = run();
    (out, SELECTORS.with(std::cell::Cell::get) - before)
}

/// The count of [`SELECTORS`] on this thread.
pub(super) fn taken_selectors() -> u64 {
    SELECTORS.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`SELECTORS`] on this thread.
pub(super) fn add_selectors(more: u64) {
    SELECTORS.with(|it| it.set(it.get() + more));
}
