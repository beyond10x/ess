//! The row a `when_related:` guard reads (source format `ess/18`, beyond10x/ess#211).
//!
//! A command guarded by a row of another entity — the one whose identity an input field carries —
//! is reached by arranging that row, or by arranging its absence, and pointing the input at it. So
//! every branch of such a command is arranged here:
//!
//! * the `exists: false` branch is sent an identity no row carries — a fresh one, as an
//!   `unknown_instance:` scenario sends — beside two rows of the entity that carry others, so an
//!   implementation answering "some row exists" rather than "this row exists" fails it;
//! * every other branch is sent the identity of a row the scenario creates, between two decoys, and
//!   is selected by that row's stored fields crossed with the input: the predicate branches on the
//!   side of their predicate that selects them, the default on the side that selects none. The
//!   input is searched as a `when_subject` predicate's is, with each comparison between the row and
//!   the input grounded on the row's value, so a predicate is witnessed true in its own scenario and
//!   false in its siblings'.
//!
//! A missing row decides every predicate `Unknown`, and selects only `exists: false` — never a
//! predicate branch and never the default.
//!
//! A refusal naming no subject, beside a branch acting on an existing row, is sent for a row that
//! branch could act on. A driver running such a command for another scenario arranges the related
//! row first ([`drive`]). Every other family that would send the command — a boundary, an unknown
//! identity, an illegal move — has no row to point it at, and is refused at [`super::reach`] with
//! the strategy named, rather than sent for a row it did not arrange.
//!
//! A command reading several rows through its input (ess/22, beyond10x/ess#283) is arranged one row
//! at a time: each scenario around the row its branch reads ([`projection`]), every other row
//! present beside it with nothing selected that the precedence order answers before the branch
//! ([`beside`], [`Around`]), and, for a refusal, the overlaps the order decides sent first
//! ([`overlaps`]). A row beside is searched for from no arrangement at all, and the search for one
//! already open further up is cut ([`opening`], beyond10x/ess#474).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{
    EntityHandle, EssIr, PrecedencePlan, ResolvedCommand, ResolvedCondition, ResolvedEffect,
    ResolvedInstance, ResolvedOutcome, ResolvedPayloadValue, ResolvedRelatedTest,
    ResolvedRelatedVia,
};
use ess_domain::command::precedence::Phase;
use ess_domain::command::TestStrategy;
use ess_domain::name::QualifiedName;
use ess_primitives::facts::FactPath;
use ess_primitives::node::Node;
use ess_primitives::predicate::{Predicate, Truth};

use super::{
    arrange_first, candidates, decides, flatten, fresh_identity, prepare_in, state_default,
    subject_fact, ActorRef, Arrangement, Distinction, RefusalCause, Setup,
};
use crate::witness::MAX_CANDIDATES;

mod rewritten;
pub(super) mod stored;

/// The step between the blocks of distinctions the related rows are arranged at: the number
/// [`super::related`] uses, for the reason it gives (every enum of up to twelve variants reads a
/// decoy one away from the row as another variant).
const BLOCK: usize = 27_720;

/// The block a scenario's own related rows start at, and the one a driver's start at: apart, so an
/// arrangement that drives such a command before the branch under test names no row twice.
const OWN: usize = 5;
const DRIVEN: usize = 7;

/// The block a related row of an entity already being arranged is created in, one level deep
/// ([`nested`]): apart from both, so it names no row a scenario or a driver arranges.
const NESTED: usize = 9;

/// The block the companions of a named row are created in (beyond10x/ess#270, [`surround`]): apart
/// from every other, so they name no row a scenario, a driver or a nested arrangement does.
const COMPANION: usize = 11;

/// The blocks the rows a scenario names beside the one it is arranged around are created in, one
/// per further row (beyond10x/ess#283, [`beside`]): a scenario's own from `BESIDE`, a driver's from
/// `BESIDE_DRIVEN`, and the rows of the overlaps a scenario sends ([`overlaps`]) from `OVERLAP`,
/// each four blocks wide and apart from every block above.
const BESIDE: usize = 13;
const BESIDE_DRIVEN: usize = 17;
const OVERLAP: usize = 21;

/// Input for a related-row overlap and the arranged identities it references.
type BoundInput = (
    BTreeMap<String, Node>,
    BTreeMap<String, crate::scenario::InstanceName>,
);

/// The distinction the related row of the `distinction`th witness is arranged at, in block `base`:
/// four apart, so no row and no decoy either side of it (one away) is another witness's, and every
/// further instance a driver arranges reads a related row of its own (beyond10x/ess#211).
fn block_start(base: usize, distinction: Distinction) -> usize {
    BLOCK * base + 4 * distinction.get()
}

/// The further witness an input is searched at when the one at `distinction` grounds nothing: `1`
/// for the plain witness, and past every further instance's own number otherwise, so a further
/// instance's retry never sends another instance's input.
fn retry(distinction: Distinction) -> Distinction {
    match distinction.get() {
        0 => Distinction::further(1),
        nth => Distinction::further(MAX_CANDIDATES * nth + 1),
    }
}

/// One further related row a branch is witnessed on: every predicate of the first list false on
/// it, every one of the second true.
pub(super) type Goal = (Vec<Predicate>, Vec<Predicate>);

/// Whether the related row `outcome`'s guard reads is the row its creation is owned by, named
/// through the same input field (`PostEntry` into an `Account` that owns `Entry`, guarded on
/// `input.account_id`): then that row is arranged once, as the related row, and not a second time
/// as the owner — which would bind the field the guard needs to point at before it could.
pub(super) fn owner_is_related(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> bool {
    focus(ir, command, outcome)
        .is_some_and(|(via, related)| owns_through(ir, outcome, via, related))
}

/// Whether `outcome` creates a row owned by a row of `related`, its owner link set from the input
/// `via` names unchanged.
fn owns_through(
    ir: &EssIr,
    outcome: &ResolvedOutcome,
    via: &ResolvedRelatedVia,
    related: &EntityHandle,
) -> bool {
    let Some(subject) = outcome
        .subject
        .as_ref()
        .filter(|subject| subject.effect == ResolvedEffect::Creates)
    else {
        return false;
    };
    let Some(belongs) = ir.owner_of(&subject.entity) else {
        return false;
    };
    belongs.owner == *related
        && outcome.sets.iter().any(|set| {
            set.target == belongs.via
                && set.conversion.is_none()
                && matches!(&set.value, ResolvedPayloadValue::InputField { field, .. } if field == via.field())
        })
}

/// Whether the document's format arranges a related row of an entity already being arranged, one
/// level deep ([`nested`]): from `ess/20`, the format whose `state` operand in `when_related` needs
/// it (beyond10x/ess#229). Below it such a run stops, as it did before that format existed.
pub(super) fn nests(ir: &EssIr) -> bool {
    ir.format().major() >= ess_domain::system::FormatVersion::V20.major()
}

/// Whether this command's related guards read a row of `entity`.
pub(super) fn reads_entity(command: &ResolvedCommand, entity: &EntityHandle) -> bool {
    rows(command).iter().any(|(_, related)| *related == entity)
}

/// Whether any branch of this command reads a related row; a command guarding on the rows a list
/// of references names is arranged by [`super::related_list`] instead (ess/28).
pub(super) fn uses(command: &ResolvedCommand) -> bool {
    !super::related_list::uses(command)
        && command
            .outcomes
            .iter()
            .any(|outcome| matches!(outcome.condition, ResolvedCondition::Related { .. }))
}

/// Whether this strategy arranges the scenario for `outcome`: every branch of a command reading a
/// related row that the row decides, which is all of them but an injected fault and a replay.
///
/// Not the creating half of create-or-update (`unknown_instance:` with `creates:`), which validates
/// beside a related guard only under the one rule (`ess/27`, ESS-COMMAND-004 before it): an
/// identity no row carries answers it at step 2, before the related row is read at step 4, so it is
/// sent as any creation is, and the row its input names left unarranged — a target reading that
/// row first refuses it (beyond10x/ess#641). A driver storing a row through it does the same.
pub(super) fn routes(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    uses(command)
        && outcome.replays.is_none()
        && !super::existence::creates_unknown(outcome)
        && !matches!(
            outcome.condition,
            ResolvedCondition::External { .. }
                | ResolvedCondition::ExternalWhen { .. }
                | ResolvedCondition::ExternalSubject { .. }
                // The command's own identity, checked first: the existence family arranges it.
                | ResolvedCondition::ExistingInstance
                // Under the one rule (ess/27) answered before the related row is read, by the
                // held state or by a request with no input document: their own families
                // arrange them, the related row left for a target reading it first to trip on.
                | ResolvedCondition::SubjectState { .. }
                | ResolvedCondition::StateChange { .. }
                | ResolvedCondition::SubjectField { .. }
                | ResolvedCondition::SubjectPredicate { .. }
                | ResolvedCondition::InputAbsent
        )
}

/// Whether `outcome` is an external branch of a command reading a related row through its input
/// (beyond10x/ess#464), which [`routes`] leaves out — its boundaries and further witnesses are its
/// siblings' — but whose own scenario, and every run driving a row through it, is sent naming a
/// present row no `when_related` branch claims ([`prepare_at_in`], [`drive`]).
pub(super) fn arranges_external(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    uses(command)
        && stored::field(command).is_none()
        && outcome.replays.is_none()
        && is_external(outcome)
}

/// Whether `outcome` is an external branch of a command whose `when_related` guard reads a stored
/// reference of the addressed row (ess/22, beyond10x/ess#304), sent by the plain witness `setup`
/// for a row whose reference is not known to be left out (beyond10x/ess#464). Which row such a
/// reference names is not arranged for an external branch, so a missing one — or no addressed row
/// at all, for a branch naming no subject of its own — would answer before it.
pub(super) fn stored_external(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    setup: &Setup,
) -> bool {
    is_external(outcome)
        && outcome.replays.is_none()
        && stored::field(command).is_some_and(|(field, _)| {
            setup.settled.get(field).is_none_or(|held| {
                !matches!(
                    held.value,
                    crate::scenario::ScenarioValue::Literal { value: Node::Null }
                )
            })
        })
}

/// The refusal of a [`stored_external`] branch, naming the `when_related` branches over the
/// stored reference.
pub(super) fn stored_external_refused(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> RefusalCause {
    let field = stored::field(command).map_or("", |(field, _)| field);
    let claiming: Vec<String> = command
        .outcomes
        .iter()
        .filter_map(|branch| match &branch.condition {
            ResolvedCondition::Related { test, .. } => Some(match test {
                ResolvedRelatedTest::Absent => format!("`{}` (exists: false)", branch.name),
                ResolvedRelatedTest::Holds { predicate } => {
                    format!("`{}` ({predicate})", branch.name)
                }
            }),
            _ => None,
        })
        .collect();
    RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "`{}` forced on a row whose stored reference `subject.{field}` no `when_related` \
             branch claims: none of {}; such a reference is not arranged for an external branch",
            outcome.name,
            claiming.join(", ")
        ),
        tried: 0,
        cut: 0,
    }
}

/// Whether `outcome` is decided by a provider.
fn is_external(outcome: &ResolvedOutcome) -> bool {
    matches!(
        outcome.condition,
        ResolvedCondition::External { .. }
            | ResolvedCondition::ExternalWhen { .. }
            | ResolvedCondition::ExternalSubject { .. }
    )
}

/// Whether `input`, or an arranged row `bound` names, points the command's related guards at a
/// row: a reference sent, or one an arrangement bound. A reference left out reads no row, and
/// selects no `when_related` branch.
pub(super) fn reads_row(
    command: &ResolvedCommand,
    input: &BTreeMap<String, Node>,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
) -> bool {
    rows(command).iter().any(|(via, _)| {
        bound.contains_key(via.field())
            || ess_compiler::ir::read_input(input, via.field())
                .is_some_and(|value| !matches!(value, Node::Null))
    })
}

/// The refusal of an external branch for which no present related row and input leave the
/// branch to answer (beyond10x/ess#464), naming the `when_related` branches that claim it. A cause
/// that is no unmet guard — a row that cannot be arranged at all — is its own.
pub(super) fn external_unwitnessed(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    cause: RefusalCause,
) -> RefusalCause {
    let RefusalCause::GuardUnsatisfiable { tried, cut, .. } = cause else {
        return cause;
    };
    let claiming: Vec<String> = command
        .outcomes
        .iter()
        .filter_map(|branch| match &branch.condition {
            ResolvedCondition::Related {
                via,
                test: ResolvedRelatedTest::Holds { predicate },
                input,
                ..
            } => Some(match input {
                Some(guard) => format!("`{}` ({via}: {predicate} and {guard})", branch.name),
                None => format!("`{}` ({via}: {predicate})", branch.name),
            }),
            _ => None,
        })
        .collect();
    RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "`{}` forced beside a present related row on which no `when_related` branch claims \
             the input: none of {}",
            outcome.name,
            claiming.join(", ")
        ),
        tried,
        cut,
    }
}

/// Whether the forced external `outcome` answers `command` sent `input` for the present related
/// row `row` (beyond10x/ess#464): its own guard holds; no input-guarded refusal and no accepting
/// `when:` the precedence plan reads before it claims the input; and no `when_related` predicate
/// branch the plan reads before it holds on the row with its input guard, one the row leaves
/// undecided counting as holding. A predicate refusal's place depends on the format (`ess/22`
/// reads it at step 5 beside `wrong_state:` or several rows), so that plan is built in the model's
/// format ([`super::precedence::answers_before`]).
fn leaves_external(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    row: &Arrangement,
    input: &BTreeMap<String, Node>,
) -> Result<bool, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    if let Some(predicate) = subject_fact::external_input(&outcome.condition) {
        if !decides(&facts, &[predicate], true)? {
            return Ok(false);
        }
    }
    let refusals: Vec<&Predicate> = super::sibling_refusals(ir.format(), command, outcome)
        .filter_map(super::when)
        .collect();
    if !decides(&facts, &refusals, false)?
        || super::claimed_by(
            &facts,
            &super::earlier_accepting(ir.format(), command, outcome),
        )
    {
        return Ok(false);
    }
    for branch in super::precedence::answers_before(ir.format(), command, outcome) {
        let ResolvedCondition::Related {
            test: ResolvedRelatedTest::Holds { predicate },
            ..
        } = &branch.condition
        else {
            continue;
        };
        match subject_fact::guard_truth_with(
            ir,
            entity,
            &row.settled,
            &row.unwritten,
            Some(&row.state),
            predicate,
            Some((command, input)),
        ) {
            Truth::False => continue,
            Truth::Unknown => return Ok(false),
            Truth::True => {}
        }
        let refuted = match input_guard(branch) {
            Some(guard) => decides(&facts, &[guard], false)?,
            None => false,
        };
        if !refuted {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether the present row `row`, crossed with `input`, leaves `outcome` to answer: the branch
/// [`selects`] picks there — or, for an external branch, which no row selects, the one no sibling
/// claims ([`leaves_external`]). The pick is read from `picks` where the row's picks are kept
/// ([`row_picks`]).
fn chooses(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    (row, picks): (&Arrangement, Option<&subject_fact::RowPicks>),
    input: &BTreeMap<String, Node>,
) -> bool {
    if is_external(outcome) {
        return leaves_external(ir, command, outcome, entity, row, input).unwrap_or(false);
    }
    let decide = || {
        super::made::related_picking();
        selects(ir, command, entity, Some(row), input)
            .map(|branch| branch.map(|branch| branch.name.clone()))
    };
    match picks {
        Some(picks) => picks.answer(input, decide),
        None => decide(),
    }
    .ok()
    .flatten()
    .is_some_and(|name| name == outcome.name)
}

/// The `when:` of every input-guarded refusal the precedence plan answers before `outcome`. On any
/// related row, an input one of them holds for is in what [`selects`] collects, so the branch it
/// picks is that refusal, one answering before it, or none of a tie: never `outcome`, whatever the
/// row holds. Decided once per input ([`InputClaims`]), not once per row searched. Empty for an
/// external `outcome`, which [`leaves_external`] decides.
fn answered_first_claims<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Vec<&'c Predicate> {
    if is_external(outcome) {
        return Vec::new();
    }
    super::precedence::answers_before(ir.format(), command, outcome)
        .into_iter()
        .filter(|branch| super::is_input_guarded_refusal(branch))
        .filter_map(input_guard)
        .collect()
}

/// The values of the fields an [`InputClaims`] guard reads, and whether a guard holds for them.
type ClaimedInput = (BTreeMap<String, Node>, bool);

/// Whether an input-guarded refusal answered before the searched branch claims an input
/// ([`answered_first_claims`]), kept for one row search by the input alone: every row the search
/// reaches is sent the same candidates, and the answer reads no row.
struct InputClaims<'c> {
    guards: Vec<&'c Predicate>,
    /// The input fields the guards read.
    reads: BTreeSet<String>,
    kept: RefCell<std::collections::HashMap<u64, Vec<ClaimedInput>>>,
}

impl<'c> InputClaims<'c> {
    fn new(ir: &EssIr, command: &'c ResolvedCommand, outcome: &ResolvedOutcome) -> Self {
        let guards = answered_first_claims(ir, command, outcome);
        let reads = guards
            .iter()
            .flat_map(|guard| guard.fact_paths())
            .map(|path| path.namespace().to_owned())
            .collect();
        Self {
            guards,
            reads,
            kept: RefCell::new(std::collections::HashMap::new()),
        }
    }

    /// Whether a guard reads the input field `field` names, or a member of it.
    fn reads(&self, field: &str) -> bool {
        self.reads
            .contains(field.split('.').next().unwrap_or(field))
    }

    /// `true` where one of the guards holds for `input`; `false` where none does, or where the
    /// input does not flatten or a guard leaves it undecided, which [`chooses`] then decides as
    /// before. A guard reads only the fields [`Self::reads`] names, so the answer is kept under
    /// their values: an input holding the same values there, flattened, is decided the same way,
    /// and one that does not flatten is refused by [`selects`] as well.
    fn claims(
        &self,
        ir: &EssIr,
        command: &ResolvedCommand,
        input: &BTreeMap<String, Node>,
    ) -> bool {
        if self.guards.is_empty() {
            return false;
        }
        let read: BTreeMap<String, Node> = input
            .iter()
            .filter(|(field, _)| self.reads.contains(*field))
            .map(|(field, value)| (field.clone(), value.clone()))
            .collect();
        let key = subject_fact::input_key(&read);
        if let Some(known) = self.kept.borrow().get(&key).and_then(|kept| {
            kept.iter()
                .find(|(asked, _)| *asked == read)
                .map(|(_, claimed)| *claimed)
        }) {
            return known;
        }
        let claimed = flatten(ir, command, input).is_ok_and(|facts| {
            self.guards
                .iter()
                .any(|guard| matches!(decides(&facts, &[guard], true), Ok(true)))
        });
        self.kept
            .borrow_mut()
            .entry(key)
            .or_default()
            .push((read, claimed));
        claimed
    }
}

/// The candidate inputs one row search ([`with_row_where`]) tries on its rows, by the guards they
/// were searched over. The search's command and distinction are fixed, and a row enters the guards
/// only through the comparisons grounded on its stored values, so the rows a search reaches mostly
/// ask the same question: the creator of a row other commands need searched its related row's rows
/// asking it once per row reached, each answer a copy of every candidate input.
#[derive(Default)]
struct SearchedOnce {
    kept: RefCell<Vec<SearchedInputs>>,
}

/// The guards one [`SearchedOnce`] question was searched over, whether the retry distinction was
/// searched too, and the candidates found.
type SearchedInputs = (
    Vec<Predicate>,
    bool,
    Result<Vec<BTreeMap<String, Node>>, crate::witness::WitnessGap>,
);

impl SearchedOnce {
    /// The candidates searched over `guards` (with the retry distinction where `retried`), from
    /// memory where this search asked it before, else `search`'s, kept.
    fn inputs(
        &self,
        guards: &[&Predicate],
        retried: bool,
        search: impl FnOnce() -> Result<Vec<BTreeMap<String, Node>>, crate::witness::WitnessGap>,
    ) -> Result<Vec<BTreeMap<String, Node>>, crate::witness::WitnessGap> {
        let same = |kept: &SearchedInputs| {
            kept.1 == retried
                && kept.0.len() == guards.len()
                && kept
                    .0
                    .iter()
                    .zip(guards)
                    .all(|(kept, asked)| kept == *asked)
        };
        if let Some((_, _, found)) = self.kept.borrow().iter().find(|kept| same(kept)) {
            return found.clone();
        }
        let found = search();
        self.kept.borrow_mut().push((
            guards.iter().map(|guard| (*guard).clone()).collect(),
            retried,
            found.clone(),
        ));
        found
    }
}

/// The branches `command` selects on `row` for each input asked so far, kept for the model
/// remembered innermost ([`super::made::row_picks`]) under a key of their own; `None` for a
/// command the model does not declare as such (one projected onto one row), or a model not
/// remembered.
///
/// [`selects`] reads only the model, the command, the row's state, stored fields and unwritten
/// fields, and the input. Every branch of a command guarding on one related row searches the same
/// rows with the same inputs and differs only in the branch it accepts, so a command of many
/// `when_related:` refusals decided the same guards once per refusal.
fn row_picks(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    row: &Arrangement,
) -> Option<std::rc::Rc<subject_fact::RowPicks>> {
    let declared = ir
        .commands()
        .get(&command.name)
        .is_some_and(|declared| std::ptr::eq(declared, command));
    if !declared || !super::made::remembers(ir) {
        return None;
    }
    let key = super::memo_key::of(format_args!(
        "\u{0}related|{}|{entity:?}|{:?}|{:?}|{:?}",
        command.name, row.state, row.settled, row.unwritten
    ));
    super::made::row_picks(ir, key)
}

/// The refusal for a family that has no related row to send the command for.
pub(super) fn unarranged() -> RefusalCause {
    RefusalCause::StrategyWithoutGuard {
        strategy: TestStrategy::ArrangeRelatedRow,
    }
}

/// The input field the command's related guards read and the entity whose row it names, for an
/// arrangement outside this module that chooses the row's surroundings (an aggregate view's rows,
/// beyond10x/ess#272).
pub(super) fn reads(command: &ResolvedCommand) -> Option<(&str, &EntityHandle)> {
    read(command).map(|(via, entity)| (via.field(), entity))
}

/// Whether `bound` points the command's one related guard at a row the arrangement already
/// captured, and every branch reading that row tests only that it is missing (`exists: false`, no
/// input guard beside it). A captured row exists, so no such branch answers, and every other branch
/// is selected as it would be without the guard: a creator sent with a captured row in that input
/// is decided by the rest of its input alone (a downstream adopter's report of 2026-10-20, an
/// `affects:` row whose creating command refuses a missing related row). That holds whatever the
/// branch answers with: one emitting an event instead of naming an error is passed over the same
/// way, as a captured row never takes it either.
///
/// A branch testing the row's stored fields (`predicate:`, no input guard beside it) is passed
/// over the same way where `held` gives the state the arrangement holds the captured row in and
/// that state alone refutes the predicate: the creating command of rows a cascade moves, refusing
/// a related row in another state (an adopter's report, row 14).
pub(super) fn present_in(
    ir: &EssIr,
    command: &ResolvedCommand,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    held: &BTreeMap<crate::scenario::InstanceName, super::StateName>,
) -> bool {
    if several(command) || stored::field(command).is_some() {
        return false;
    }
    let Some((via, entity)) = reads(command) else {
        return false;
    };
    let Some(instance) = bound.get(via) else {
        return false;
    };
    let refuted = |predicate: &Predicate| {
        held.get(instance).is_some_and(|state| {
            subject_fact::row_truth_with(
                ir,
                entity,
                &BTreeMap::new(),
                &BTreeSet::new(),
                Some(state),
                predicate,
                None,
            ) == Truth::False
        })
    };
    command
        .outcomes
        .iter()
        .all(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Absent,
                input: None,
                ..
            } => true,
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Holds { predicate },
                input: None,
                also,
                ..
            } if also.is_empty() => refuted(predicate),
            ResolvedCondition::Related { .. } => false,
            _ => true,
        })
}

/// The values the arrangement settled for each captured row it holds, where it knows them.
pub(super) type HeldRows =
    BTreeMap<crate::scenario::InstanceName, BTreeMap<String, super::Determined>>;

/// [`present_in`] for a creator whose stored-field refusal also reads its own input — `{any: [not
/// defined(input.tenant), tenant != input.tenant]}` — which no held state alone refutes: whether
/// `input` passes every refusal over the captured row `bound` names, decided on the values `rows`
/// settled for that row (row 29, 0.69.0). `false` wherever [`present_in`] would refuse on other
/// grounds, or the row's values are not known. A refusal a left-out value leaves `Unknown` is not passed
/// over: the interpreter stops on it as undecidable.
///
/// From `ess/32` a creator reading several rows through its input is decided the same way where
/// every one of them is a captured row whose values are known ([`several_present`]): the creating
/// command of the rows a row set beside those rows selects, sent naming the rows the scenario's own
/// send names (beyond10x/ess#554).
pub(super) fn present_for(
    ir: &EssIr,
    command: &ResolvedCommand,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    (held, rows): (
        &BTreeMap<crate::scenario::InstanceName, super::StateName>,
        &HeldRows,
    ),
    input: &BTreeMap<String, Node>,
) -> bool {
    if stored::field(command).is_some() {
        return false;
    }
    if several(command) {
        return several_present(ir.format())
            && present_on(
                ir,
                command,
                bound,
                (held, rows),
                input,
                &self::rows(command),
            );
    }
    let Some((via, entity)) = read(command) else {
        return false;
    };
    present_on(ir, command, bound, (held, rows), input, &[(via, entity)])
}

/// Whether `format` arranges a creator reading several rows through its input on captured rows
/// ([`present_for`]): from `ess/32` (beyond10x/ess#554), so no suite below it moves.
pub(super) fn several_present(format: ess_domain::system::FormatVersion) -> bool {
    format.major() >= ess_domain::system::FormatVersion::V32.major()
}

/// [`present_for`] over the rows `read` lists, each the captured row `bound` names through its
/// `via` with the values `rows` settled for it: every branch reading one of them is an
/// `exists: false` branch, which a captured row never takes whether it emits or names an error, or
/// a branch over its stored fields those values refute crossed with `input`, which is passed over
/// the same way whether it emits or names an error (`kind == Linked` on a member settled `Plain`).
fn present_on(
    ir: &EssIr,
    command: &ResolvedCommand,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    (held, rows): (
        &BTreeMap<crate::scenario::InstanceName, super::StateName>,
        &HeldRows,
    ),
    input: &BTreeMap<String, Node>,
    read: &[(&ResolvedRelatedVia, &EntityHandle)],
) -> bool {
    let captured = |field: &str| {
        let (_, entity) = read.iter().find(|(via, _)| via.field() == field)?;
        let instance = bound.get(field)?;
        Some((*entity, instance, rows.get(instance)?))
    };
    if read.iter().any(|(via, _)| captured(via.field()).is_none()) {
        return false;
    }
    // A `when:` beside a branch's test only narrows it: a row the test passes over is passed over
    // whatever the input, and a row it holds on where the send refutes the `when:`
    // (story:row-set-beside-named-rows-suite-tells-every-order-apart).
    command
        .outcomes
        .iter()
        .all(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Absent,
                ..
            } => true,
            ResolvedCondition::Related {
                via,
                test: ResolvedRelatedTest::Holds { predicate },
                input: guard,
                also,
                ..
            } if also.is_empty() => {
                guard
                    .as_ref()
                    .is_some_and(|guard| refuted_on(ir, command, guard, bound, input))
                    || captured(via.field()).is_some_and(|(entity, instance, settled)| {
                        subject_fact::row_truth_with(
                            ir,
                            entity,
                            settled,
                            &BTreeSet::new(),
                            held.get(instance),
                            predicate,
                            Some((command, input)),
                        ) == Truth::False
                    })
            }
            ResolvedCondition::Related { .. } => false,
            _ => true,
        })
}

/// The input field `path` reads in a `when:` beside a branch's guard, which names the input
/// namespace's fields bare, or as `input.<field>`.
pub(super) fn guard_input(path: &FactPath) -> Option<&str> {
    match path.segments() {
        [field] => Some(field.as_str()),
        [root, field] if root == ess_domain::command::subject_fact::INPUT_NAMESPACE => {
            Some(field.as_str())
        }
        _ => None,
    }
}

/// Whether the send `input`, its fields in `bound` naming captured rows, refutes `guard`, the
/// `when:` beside a branch over a named row ([`present_on`]): a comparison of two such fields is
/// decided by whether they name the same row, and any other reading of one decides nothing.
fn refuted_on(
    ir: &EssIr,
    command: &ResolvedCommand,
    guard: &Predicate,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    input: &BTreeMap<String, Node>,
) -> bool {
    let named = |path: &FactPath| bound.get(guard_input(path)?).cloned();
    let decided = super::row_set::rows_compared(guard, &named);
    !decided
        .fact_paths()
        .into_iter()
        .any(|path| named(path).is_some())
        && flatten(ir, command, input).is_ok_and(|facts| {
            matches!(
                facts.decide(&decided),
                crate::decision::Decision::Refuted(_)
            )
        })
}

/// Every row `command`'s input names that `bound` leaves unnamed, each the input field naming it
/// and a row of its entity on which no branch over it answers before `outcome` whatever the input
/// ([`beside_row`]), arranged on its own in the driven blocks of `distinction`, as
/// [`drive_several`] arranges the rows beside the one it drives. For the creator of a cascade's
/// rows sent naming a captured row in one input and a row it reads through another input the
/// cascade's filter does not bind: a generation started on the run a cancellation moves needs a
/// node of its own beside it. `None` where `bound` names every row the command reads, where one is
/// read through anything but an input, and where no bounded arrangement holds such a row.
pub(super) fn beside_bound(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Option<Vec<(String, Arrangement)>> {
    if stored::field(command).is_some() {
        return None;
    }
    let unbound: Vec<(&ResolvedRelatedVia, &EntityHandle)> = rows(command)
        .into_iter()
        .filter(|(via, _)| !bound.contains_key(via.field()))
        .collect();
    if unbound.is_empty()
        || unbound.len() > 4
        || unbound
            .iter()
            .any(|(via, _)| !matches!(via, ResolvedRelatedVia::Input { .. }))
    {
        return None;
    }
    unbound
        .into_iter()
        .enumerate()
        .map(|(index, (via, entity))| {
            let at = block_start(BESIDE_DRIVEN + index, distinction);
            beside_row(ir, (command, outcome), (via, entity), actors, (at, true))
                .map(|row| (via.field().to_owned(), row))
        })
        .collect()
}

/// [`beside_bound`], each row arranged for the send `input` rather than for every input: a row of
/// its entity on which no branch over it answering before `outcome` is selected once `input` is
/// sent ([`row_for`]), steered on what `input` carries. For the creator of rows a captured row is
/// guarded for, which also guards a second row on the same tenant: no row holds for every input,
/// and the one that holds for the input sent is a row of that tenant. `None` where `bound` names
/// every row the command reads, where one is read through anything but an input, and where no
/// bounded arrangement holds such a row for `input`.
pub(super) fn beside_steered(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, input): (Distinction, &BTreeMap<String, Node>),
) -> Option<Vec<(String, Arrangement)>> {
    if stored::field(command).is_some() {
        return None;
    }
    let unbound: Vec<(&ResolvedRelatedVia, &EntityHandle)> = rows(command)
        .into_iter()
        .filter(|(via, _)| !bound.contains_key(via.field()))
        .collect();
    if unbound.is_empty()
        || unbound.len() > 4
        || unbound
            .iter()
            .any(|(via, _)| !matches!(via, ResolvedRelatedVia::Input { .. }))
    {
        return None;
    }
    unbound
        .into_iter()
        .enumerate()
        .map(|(index, (via, entity))| {
            let at = block_start(BESIDE_DRIVEN + index, distinction);
            row_for(ir, (command, outcome), (via, entity), actors, (at, input))
                .map(|row| (via.field().to_owned(), row))
        })
        .collect()
}

/// The hints a row of `entity` is searched with for the send `input`: the predicates the command
/// holds of it, each comparison with the input grounded on the value `input` carries
/// ([`subject_fact::grounded_on_input`]), and the presence of every stored field they compare, held
/// and left out: an `Optional` tenant is the tenant sent, or absent where none is sent. A field
/// they compare plainly ([`subject_fact::plain_presence`]) is only held: a row leaving it out
/// leaves the comparison `Unknown`.
fn hints_for(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
    input: &BTreeMap<String, Node>,
) -> Vec<Predicate> {
    let mut hints = predicates.to_vec();
    hints.extend(subject_fact::grounded_on_input(
        ir, entity, input, predicates,
    ));
    let plain = subject_fact::plain_presence(ir, entity, predicates);
    for held in subject_fact::compared_presence(ir, entity, predicates) {
        if !plain.contains(&held) {
            hints.push(Predicate::Not(Box::new(held.clone())));
        }
        hints.push(held);
    }
    hints
}

/// Whether `node` holds every `Optional` field the guards `predicates` compare with the input and
/// never test for presence ([`subject_fact::plain_presence`]). On a row leaving one out the
/// comparison is `Unknown`, which synthesis reads as not taken and the interpreter reports
/// unsupported, so such a row leaves no branch to answer.
fn holds_plain(
    ir: &EssIr,
    entity: &EntityHandle,
    predicates: &[Predicate],
    node: &Arrangement,
) -> bool {
    subject_fact::plain_presence(ir, entity, predicates)
        .iter()
        .all(|held| {
            subject_fact::guard_truth_with(
                ir,
                entity,
                &node.settled,
                &node.unwritten,
                Some(&node.state),
                held,
                None,
            ) == Truth::True
        })
}

/// Whether the row `node` of `entity`, named through `field`, is left `Unknown` for `outcome` by
/// the comparisons alone that branches over it make plainly between an `Optional` field it holds
/// and the input ([`subject_fact::plain_presence`]), and by nothing else: no branch over it that
/// [`answers_before`] `outcome` is undecided on any other count, nor carries a `when:` over the
/// input. Such a comparison is decided by the input sent, steered on the values the row holds.
fn undecided_by_plain(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (field, entity, node): (&str, &EntityHandle, &Arrangement),
) -> bool {
    let mut compared = false;
    for branch in &command.outcomes {
        let ResolvedCondition::Related {
            via,
            test: ResolvedRelatedTest::Holds { predicate },
            ..
        } = &branch.condition
        else {
            continue;
        };
        if via.field() != field || !answers_before(command, outcome, branch) {
            continue;
        }
        let held = subject_fact::guard_truth_with(
            ir,
            entity,
            &node.settled,
            &node.unwritten,
            Some(&node.state),
            predicate,
            None,
        );
        if input_guard(branch).is_some() && held != Truth::False {
            return false;
        }
        if held == Truth::Unknown {
            if subject_fact::plain_presence(ir, entity, std::slice::from_ref(predicate)).is_empty()
            {
                return false;
            }
            compared = true;
        }
    }
    compared
}

/// A row of `entity`, which `via` of `command` names, that leaves `outcome` to answer once `input`
/// is sent ([`leaves_to`]), arranged at the further witness `at`: [`beside_row`] for one input. The
/// row a creator is sent beside the rows it is guarded on the same tenant over. `None` where no
/// bounded arrangement holds such a row, and where the search for it is already open
/// ([`opening`]).
fn row_for(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (at, input): (usize, &BTreeMap<String, Node>),
) -> Option<Arrangement> {
    let _open = opening(ir, command, via.field())?;
    let predicates = predicates_over(command, via.field());
    let leaves = |node: &Arrangement| {
        leaves_to(
            ir,
            (command, outcome),
            (via.field(), entity, node),
            Some(input),
        )
        .is_ok_and(|truth| truth == Truth::True)
    };
    if super::provided::serves(ir, entity) {
        return super::provided::search(ir, entity, Distinction::further(at), |node| {
            Ok(leaves(node).then_some(()))
        })
        .ok()
        .map(|(row, ())| row);
    }
    let leaves = |node: &Arrangement| holds_plain(ir, entity, &predicates, node) && leaves(node);
    let hints = hints_for(ir, entity, &predicates, input);
    search_rows(ir, entity, actors, (at, None), &hints, |node| {
        Ok(leaves(node))
    })
    .or_else(|| row_at(ir, entity, actors, at, &[]).filter(|node| leaves(node)))
}

/// [`steering_for`] over the rows `bound` names alone: the comparisons the refusals over each of
/// them make with the input, grounded on its settled values, and the presence tests of the input
/// they read, where the command reads rows `bound` leaves unnamed ([`beside_steered`] arranges
/// them once an input is chosen).
pub(super) fn steering_bound(
    ir: &EssIr,
    command: &ResolvedCommand,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    rows: &HeldRows,
) -> Vec<Predicate> {
    let mut steering = Vec::new();
    for (via, entity) in self::rows(command) {
        let Some(settled) = bound
            .get(via.field())
            .and_then(|instance| rows.get(instance))
        else {
            continue;
        };
        let refusals = predicates_over(command, via.field());
        steering.extend(subject_fact::grounded(ir, entity, settled, &refusals));
        steering.extend(subject_fact::input_presence(ir, entity, &refusals));
    }
    steering
}

/// [`present_for`] over every row `command` reads, each the captured row `bound` names with the
/// values `rows` settled for it, at every format: the creator of a cascade's rows sent beside rows
/// [`beside_bound`] arranged, whose values are all known, so no format gate is needed.
pub(super) fn present_beside(
    ir: &EssIr,
    command: &ResolvedCommand,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    (held, rows): (
        &BTreeMap<crate::scenario::InstanceName, super::StateName>,
        &HeldRows,
    ),
    input: &BTreeMap<String, Node>,
) -> bool {
    stored::field(command).is_none()
        && present_on(
            ir,
            command,
            bound,
            (held, rows),
            input,
            &self::rows(command),
        )
}

/// The input guards that steer a creator's candidates toward one [`present_for`] admits: each
/// refusal's comparisons with the input grounded on the values `rows` settled for the captured
/// row `bound` names, and each presence test of the input it reads. Empty where that row's values
/// are not known.
pub(super) fn steering_for(
    ir: &EssIr,
    command: &ResolvedCommand,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    rows: &HeldRows,
) -> Vec<Predicate> {
    // From `ess/32` each of several rows steers by the refusals over it alone ([`present_for`]).
    let read: Vec<(&ResolvedRelatedVia, &EntityHandle)> = if several(command) {
        if !several_present(ir.format()) {
            return Vec::new();
        }
        self::rows(command)
    } else {
        let Some(read) = read(command) else {
            return Vec::new();
        };
        vec![read]
    };
    let mut steering = Vec::new();
    for (via, entity) in read {
        let Some(settled) = bound
            .get(via.field())
            .and_then(|instance| rows.get(instance))
        else {
            return Vec::new();
        };
        let refusals: Vec<Predicate> = command
            .outcomes
            .iter()
            .filter(|outcome| outcome.error.is_some())
            .filter_map(|outcome| match &outcome.condition {
                ResolvedCondition::Related {
                    via: over,
                    test: ResolvedRelatedTest::Holds { predicate },
                    input: None,
                    ..
                } if !several(command) || over.field() == via.field() => Some(predicate.clone()),
                _ => None,
            })
            .collect();
        steering.extend(subject_fact::grounded(ir, entity, settled, &refusals));
        steering.extend(subject_fact::input_presence(ir, entity, &refusals));
    }
    steering
}

/// The input field the command's related guards read and the entity whose row it names.
fn read(command: &ResolvedCommand) -> Option<(&ResolvedRelatedVia, &EntityHandle)> {
    command
        .outcomes
        .iter()
        .find_map(|outcome| match &outcome.condition {
            ResolvedCondition::Related { via, entity, .. } => Some((via, entity)),
            _ => None,
        })
}

/// Whether the one row the command's related guards read through a required input is the row
/// `outcome` addresses: the same entity, named by the same input field. No such row can be present
/// beside an identity no row carries, nor missing beside a stored addressed row.
pub(super) fn reads_addressed_row(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    if several(command) || optional(command) {
        return false;
    }
    let Some((ResolvedRelatedVia::Input { field: via, .. }, entity)) = read(command) else {
        return false;
    };
    outcome.subject.as_ref().is_some_and(|subject| {
        subject.entity == *entity
            && matches!(&subject.instance, ResolvedInstance::Supplied { field } if field.name == *via)
    })
}

/// Whether the one row the command's related guards read through a required input is the row one
/// of its non-creating branches addresses ([`reads_addressed_row`]).
fn reads_any_addressed_row(command: &ResolvedCommand) -> bool {
    command.outcomes.iter().any(|outcome| {
        outcome
            .subject
            .as_ref()
            .is_some_and(|subject| !matches!(subject.effect, ResolvedEffect::Creates))
            && reads_addressed_row(command, outcome)
    })
}

/// Whether a scenario of `outcome`, arranged around the row `focus` names on a command reading
/// several related rows, sets up beside it, apart from the subject, the row one of the command's
/// non-creating branches addresses through a required input, while a branch declared before
/// `outcome` holds a predicate over that row's stored fields. The input names the row arranged
/// beside, whose stored values are not the ones sent, so that earlier branch answers in place of
/// `outcome`. Arranged around the addressed row itself, or with no predicate over it declared
/// first, the scenario is kept.
fn addressed_beside_an_earlier_predicate(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    focus: &str,
) -> bool {
    let Some(position) = command
        .outcomes
        .iter()
        .position(|declared| declared.name == outcome.name)
    else {
        return false;
    };
    let earlier = &command.outcomes[..position];
    several(command)
        && rows(command).iter().any(|(via, entity)| {
            matches!(via, ResolvedRelatedVia::Input { .. })
                && !via.type_ref().is_optional()
                && via.field() != focus
                && command.outcomes.iter().any(|declared| {
                    declared.subject.as_ref().is_some_and(|subject| {
                        !matches!(subject.effect, ResolvedEffect::Creates)
                            && subject.entity == **entity
                            && matches!(&subject.instance,
                                ResolvedInstance::Supplied { field } if field.name == via.field())
                    })
                })
                && earlier.iter().any(|declared| {
                    matches!(&declared.condition, ResolvedCondition::Related {
                        via: read,
                        test: ResolvedRelatedTest::Holds { .. },
                        ..
                    } if read.field() == via.field())
                })
        })
}

/// Every related row the command's guards read — the `via` naming it and its entity — in the
/// order first declared: one, but on a command reading several rows through its input (ess/22,
/// beyond10x/ess#283).
pub(super) fn rows(command: &ResolvedCommand) -> Vec<(&ResolvedRelatedVia, &EntityHandle)> {
    let mut rows: Vec<(&ResolvedRelatedVia, &EntityHandle)> = Vec::new();
    for outcome in &command.outcomes {
        if let ResolvedCondition::Related {
            via, entity, also, ..
        } = &outcome.condition
        {
            // ess/28: every row an `all:` branch lists is one of the command's rows.
            let listed = std::iter::once((via, entity))
                .chain(also.iter().map(|row| (&row.via, &row.entity)));
            for (via, entity) in listed {
                if !rows.iter().any(|(read, _)| read.field() == via.field()) {
                    rows.push((via, entity));
                }
            }
        }
    }
    rows
}

/// Why an `exists: false` branch over the row its command addresses has no scenario
/// ([`absent_addressed`]).
pub(super) const ABSENT_ADDRESSED: &str =
    "reads the row the command addresses, and under the one rule (ess/27) an identity no row \
     carries is answered by that row's existence first (`unknown_instance:`, else the declared \
     not-found refusal, else no declared outcome), so the branch is never reached";

/// The input field of `outcome`, where it is an `exists: false` branch over the row a branch of
/// `command` addresses, under the one rule (`ess/27`): the addressed row's existence answers a
/// missing identity first, so no request reaches it (weft's formations, 2026-11-26).
pub(super) fn absent_addressed<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &'c ResolvedOutcome,
) -> Option<&'c str> {
    let ResolvedCondition::Related {
        via,
        test: ResolvedRelatedTest::Absent,
        ..
    } = &outcome.condition
    else {
        return None;
    };
    (ir.format().major() >= ess_domain::command::precedence::ONE_RULE.major()
        && addresses_through(command, via.field()))
    .then(|| via.field())
}

/// Whether a branch of `command` addresses an existing record whose identity the input `field`
/// carries: a subject it does not create, named by that field.
fn addresses_through(command: &ResolvedCommand, field: &str) -> bool {
    command.outcomes.iter().any(|outcome| {
        outcome.subject.as_ref().is_some_and(|subject| {
            subject.effect != ResolvedEffect::Creates
                && matches!(&subject.instance, ResolvedInstance::Supplied { field: named }
                    if named.name == field)
        })
    })
}

/// Whether the command's guards read more than one related row (ess/22, beyond10x/ess#283). Its
/// scenarios are then arranged around one row at a time ([`projection`]), with every other row
/// arranged beside it so that its guards select nothing ([`beside`]).
pub(super) fn several(command: &ResolvedCommand) -> bool {
    rows(command).len() > 1
}

/// The input field naming each row the command's guards read and its entity, in the order first
/// declared.
pub(super) fn vias(command: &ResolvedCommand) -> Vec<(&str, &EntityHandle)> {
    rows(command)
        .into_iter()
        .map(|(via, entity)| (via.field(), entity))
        .collect()
}

/// Whether `outcome` refuses a missing row its input names, with no `when:` beside it, or a present
/// one on its stored fields, with or without a `when:` over the input beside it: the refusals
/// [`named_rows`] arranges a scenario of, the send holding that `when:`
/// (story:row-set-beside-named-rows-suite-tells-every-order-apart).
pub(super) fn named_refusal(outcome: &ResolvedOutcome) -> bool {
    outcome.error.is_some()
        && match &outcome.condition {
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Absent,
                input: None,
                ..
            } => true,
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Holds { .. },
                also,
                ..
            } => also.is_empty(),
            _ => false,
        }
}

/// The row a scenario of `outcome` is arranged around: the one its own guard reads; for a branch
/// reading none, the first whose row it copies a value from or files its creation under, else the
/// first declared.
fn focus<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Option<(&'c ResolvedRelatedVia, &'c EntityHandle)> {
    let rows = rows(command);
    if let ResolvedCondition::Related { via, .. } = &outcome.condition {
        return rows
            .into_iter()
            .find(|(read, _)| read.field() == via.field());
    }
    rows.iter()
        .copied()
        .find(|(via, entity)| {
            !super::related::guarded_fields(ir, outcome, (via.field(), entity)).is_empty()
                || owns_through(ir, outcome, via, entity)
        })
        .or_else(|| rows.first().copied())
}

/// `command` as the guards over the row `field` names read it: every branch reading another row
/// left out. Where every other row is arranged so that nothing answering before the branch under
/// test is selected there ([`answers_before`]), this command selects that branch where the whole
/// one does.
fn projection(command: &ResolvedCommand, field: &str) -> ResolvedCommand {
    let mut projected = command.clone();
    projected
        .outcomes
        .retain(|outcome| match &outcome.condition {
            ResolvedCondition::Related { via, .. } => via.field() == field,
            _ => true,
        });
    projected
}

/// `command` with the Optional input references `fields` names left out (ess/22,
/// beyond10x/ess#304): every branch reading a row through one of them dropped, and each input
/// itself, so a run sends none of them and reads no row there.
fn leaving_out(command: &ResolvedCommand, fields: &[&str]) -> ResolvedCommand {
    let mut reduced = command.clone();
    reduced.outcomes.retain(|outcome| match &outcome.condition {
        ResolvedCondition::Related { via, .. } => !fields.contains(&via.field()),
        _ => true,
    });
    reduced
        .input
        .retain(|input| !fields.contains(&input.name.as_str()));
    reduced
}

/// The branch of `projected` standing for `outcome`, where it kept one.
fn kept<'p>(
    projected: &'p ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Result<&'p ResolvedOutcome, RefusalCause> {
    projected
        .outcomes
        .iter()
        .find(|branch| branch.name == outcome.name)
        .ok_or_else(unarranged)
}

/// Every predicate a branch of the command holds of the row `field` names, in declaration order.
fn predicates_over(command: &ResolvedCommand, field: &str) -> Vec<Predicate> {
    command
        .outcomes
        .iter()
        .filter_map(|outcome| over(outcome, field).cloned())
        .collect()
}

/// The predicate `outcome` holds of the row `field` names: its `when_related:` predicate over that
/// row, or from ess/28 the one an `all:` element states over it. `None` where it reads that row with
/// none, or reads it not at all.
fn over<'o>(outcome: &'o ResolvedOutcome, field: &str) -> Option<&'o Predicate> {
    let ResolvedCondition::Related {
        via, test, also, ..
    } = &outcome.condition
    else {
        return None;
    };
    if via.field() == field {
        return match test {
            ResolvedRelatedTest::Holds { predicate } => Some(predicate),
            ResolvedRelatedTest::Absent => None,
        };
    }
    also.iter()
        .find(|row| row.via.field() == field)
        .map(|row| &row.predicate)
}

/// Whether `outcome` requires the row `field` names as one of the further rows of an `all:` branch
/// (ess/28), rather than as the row its guard reads first.
fn lists(outcome: &ResolvedOutcome, field: &str) -> bool {
    matches!(&outcome.condition, ResolvedCondition::Related { also, .. }
        if also.iter().any(|row| row.via.field() == field))
}

/// `projected`, read with the rows `others` arranged beside its focus row: each branch requiring
/// further rows at once (ess/28, `all:`) decided on those rows — reading the focus row alone where
/// every further row holds its predicate there, dropped where one does not. The branch under test
/// reads its further rows as arranged for it ([`leaves_to`]), and one a row leaves undecided is
/// read on the focus row alone, which only narrows what the search admits.
fn decided_beside(
    ir: &EssIr,
    projected: &ResolvedCommand,
    under_test: &ResolvedOutcome,
    others: &[Beside<'_>],
) -> ResolvedCommand {
    let mut decided = projected.clone();
    decided.outcomes.retain_mut(|branch| {
        let ResolvedCondition::Related { also, .. } = &mut branch.condition else {
            return true;
        };
        if also.is_empty() {
            return true;
        }
        let refuted = branch.name != under_test.name
            && also.iter().any(|row| {
                others
                    .iter()
                    .find(|other| other.via.field() == row.via.field())
                    .is_some_and(|other| {
                        subject_fact::guard_truth_with(
                            ir,
                            other.entity,
                            &other.row.settled,
                            &other.row.unwritten,
                            Some(&other.row.state),
                            &row.predicate,
                            None,
                        ) == Truth::False
                    })
            });
        also.clear();
        !refuted
    });
    decided
}

/// A row a scenario names beside the one it is arranged around (beyond10x/ess#283): one of its own
/// entity on which no branch the precedence order answers before the branch under test is selected.
pub(super) struct Beside<'c> {
    via: &'c ResolvedRelatedVia,
    entity: &'c EntityHandle,
    row: Arrangement,
}

impl Beside<'_> {
    /// Whether a branch of `command` over this row compares its stored fields with the input, so
    /// the row that leaves the branch under test to answer depends on the input sent.
    fn reads_input(&self, ir: &EssIr, command: &ResolvedCommand) -> bool {
        predicates_over(command, self.via.field())
            .iter()
            .any(|predicate| subject_fact::reads_input(ir, self.entity, predicate))
    }
}

/// Whether a branch over another row, holding, answers before `outcome` in the precedence order
/// (beyond10x/ess#283). Nothing does before a missing row's `exists: false`, an input-guarded
/// refusal, `wrong_state` or `existing_instance`, all answered before any present row's predicate;
/// before a present-related predicate refusal, a refusal over another row declared earlier does;
/// before anything else, every branch over another row does — a refusal answers first, and two
/// acceptances are one request selecting two branches.
fn answers_before(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    branch: &ResolvedOutcome,
) -> bool {
    let declared = |of: &ResolvedOutcome| {
        command
            .outcomes
            .iter()
            .position(|declared| declared.name == of.name)
    };
    match &outcome.condition {
        ResolvedCondition::Related {
            test: ResolvedRelatedTest::Absent,
            ..
        }
        | ResolvedCondition::WrongState
        // The addressed row's existence, at step 3 from ess/27: before any present row's predicate.
        | ResolvedCondition::UnknownInstance
        | ResolvedCondition::ExistingInstance => false,
        _ if super::is_input_guarded_refusal(outcome) => false,
        ResolvedCondition::Related {
            test: ResolvedRelatedTest::Holds { .. },
            ..
        } if outcome.error.is_some() => {
            branch.error.is_some() && declared(branch) < declared(outcome)
        }
        _ => true,
    }
}

/// Whether the row `row` of `entity`, named through `field`, leaves `outcome` to answer: whether no
/// branch over it that [`answers_before`] `outcome` holds there, crossed with `input` where one is
/// chosen. `Unknown` where a predicate or its input guard is not decided — without an input, every
/// one that reads it.
fn leaves_to(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (field, entity, row): (&str, &EntityHandle, &Arrangement),
    input: Option<&BTreeMap<String, Node>>,
) -> Result<Truth, RefusalCause> {
    let facts = input
        .map(|input| flatten(ir, command, input).map_err(RefusalCause::WitnessRejected))
        .transpose()?;
    // ess/28: a row the branch under test lists in `all:` holds the predicate it states over it.
    let mut leaves = if lists(outcome, field) {
        over(outcome, field).map_or(Truth::True, |required| {
            subject_fact::guard_truth_with(
                ir,
                entity,
                &row.settled,
                &row.unwritten,
                Some(&row.state),
                required,
                input.map(|input| (command, input)),
            )
        })
    } else {
        Truth::True
    };
    for branch in &command.outcomes {
        let ResolvedCondition::Related {
            via,
            test: ResolvedRelatedTest::Holds { predicate },
            ..
        } = &branch.condition
        else {
            continue;
        };
        if via.field() != field || !answers_before(command, outcome, branch) {
            continue;
        }
        let held = subject_fact::guard_truth_with(
            ir,
            entity,
            &row.settled,
            &row.unwritten,
            Some(&row.state),
            predicate,
            input.map(|input| (command, input)),
        );
        let guarded = match (input_guard(branch), &facts) {
            (None, _) => Truth::True,
            (Some(guard), Some(facts)) => {
                if decides(facts, &[guard], true)? {
                    Truth::True
                } else {
                    Truth::False
                }
            }
            (Some(_), None) => Truth::Unknown,
        };
        leaves = leaves.and(held.and(guarded).not());
    }
    Ok(leaves)
}

thread_local! {
    /// The searches for a row beside open on this thread, innermost last ([`opening`]).
    static BESIDE_OPEN: RefCell<OpenBeside> = const {
        RefCell::new(OpenBeside {
            open: Vec::new(),
            cut: 0,
        })
    };
}

/// The searches for a row beside in progress (beyond10x/ess#474).
struct OpenBeside {
    /// Each search's model, by address, and the command and input it arranges a row for.
    open: Vec<(*const EssIr, QualifiedName, String)>,
    /// How many searches [`opening`] cut because the same one was already open.
    cut: usize,
}

/// One search for a row beside, open until dropped ([`opening`]).
struct Opened;

impl Drop for Opened {
    fn drop(&mut self) {
        BESIDE_OPEN.with(|open| {
            open.borrow_mut().open.pop();
        });
    }
}

/// Opens the search for the row beside that `field` of `command` reads, or cuts it — `None` —
/// where that same search is already open further up (beyond10x/ess#474).
///
/// A row beside is searched for from no arrangement at all, whatever is being arranged around the
/// run that needs it: it is a row of its own, which no outer arrangement moves, so its entity being
/// arranged elsewhere bounds nothing about it. What does not end is a creation of that row whose
/// run needs the same row beside again — the row's creation searching for itself. That search is
/// the one cut, so at most one search per row a command reads is open at once and every
/// arrangement ends. A search that ended before is never cut: one open twice repeats itself.
fn opening(ir: &EssIr, command: &ResolvedCommand, field: &str) -> Option<Opened> {
    BESIDE_OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let search = (
            std::ptr::from_ref(ir),
            command.name.clone(),
            field.to_owned(),
        );
        if open.open.contains(&search) {
            open.cut += 1;
            return None;
        }
        open.open.push(search);
        Some(Opened)
    })
}

/// How many searches for a row beside [`opening`] has cut on this thread: a search during which it
/// moved reached a row beside whose search was already open.
pub(super) fn cuts() -> usize {
    BESIDE_OPEN.with(|open| open.borrow().cut)
}

/// Counts `more` searches as cut, for a search answered from memory that cut them when it ran
/// ([`super::made`]).
pub(super) fn add_cuts(more: usize) {
    BESIDE_OPEN.with(|open| open.borrow_mut().cut += more);
}

/// The searches for a row beside open on this thread, as the key of what a search inside them
/// made ([`super::made`]): which of them [`opening`] cuts depends on it. An arrangement of a setup
/// run as its own scenario ([`own_opening`]) cuts the same arrangement inside it, so the open ones
/// are part of the key too.
pub(super) fn open_key() -> String {
    open_key_of(|_| true)
}

/// [`open_key`] of only the searches and setup runs open for a command in `commands`, and how many
/// setup runs are open as their own scenario in all. A computation that sends no command outside
/// `commands` opens no other search, so these are the only open ones [`opening`] and
/// [`own_opening`] can cut inside it. A setup run open for another command still counts toward
/// [`OWN_NESTING`], which decides whether a run inside may be arranged as its own scenario: a
/// creation refused under that bound, inside a send arranged as its own scenario, was answered from
/// memory where the bound did not apply, and refused there too.
pub(super) fn open_key_within(commands: &BTreeSet<QualifiedName>) -> String {
    open_key_of(|command| commands.contains(command))
}

/// [`open_key`] of the open searches and setup runs whose command `keeps` takes, and the number of
/// setup runs open as their own scenario.
fn open_key_of(keeps: impl Fn(&QualifiedName) -> bool) -> String {
    let beside = BESIDE_OPEN.with(|open| {
        open.borrow()
            .open
            .iter()
            .filter(|(_, command, _)| keeps(command))
            .map(|(model, command, field)| format!("{model:p}:{command}:{field}"))
            .collect::<Vec<_>>()
            .join(",")
    });
    OWN_OPEN.with(|open| {
        let open = open.borrow();
        let own: Vec<String> = open
            .iter()
            .filter(|(_, command, _)| keeps(command))
            .map(|(model, command, outcome)| format!("{model:p}:{command}/{outcome}"))
            .collect();
        if open.is_empty() {
            beside
        } else {
            format!("{beside}|own:{}|{}", own.join(","), open.len())
        }
    })
}

/// A row of `entity`, which `via` of `command` names, that leaves `outcome` to answer
/// ([`leaves_to`]) whatever the input — or, where not `strict`, one no branch answering before it
/// is known to hold on without the input, which the input search then decides ([`Around`]) —
/// arranged at the further witness `at`. `None` where no bounded arrangement holds such a row, and
/// where the search for it is already open ([`opening`]).
fn beside_row(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (at, strict): (usize, bool),
) -> Option<Arrangement> {
    let _open = opening(ir, command, via.field())?;
    let predicates = predicates_over(command, via.field());
    let truth = |node: &Arrangement| {
        leaves_to(ir, (command, outcome), (via.field(), entity, node), None).unwrap_or(Truth::False)
    };
    // A row the deployment provides and no outcome creates is an entity fixture of its own, as the
    // row the scenario is arranged around is (ess/33): a second input names a second provided row.
    if super::provided::serves(ir, entity) {
        let provided = |takes: &dyn Fn(Truth) -> bool| {
            super::provided::search(ir, entity, Distinction::further(at), |node| {
                Ok(takes(truth(node)).then_some(()))
            })
            .ok()
            .map(|(row, ())| row)
        };
        return provided(&|held| held == Truth::True).or_else(|| {
            (!strict)
                .then(|| provided(&|held| held != Truth::False))
                .flatten()
        });
    }
    // A row leaving out an `Optional` field a guard compares plainly with the input is decided
    // only by reading its absence as not taken ([`holds_plain`]): it is never the row that leaves
    // `outcome` to answer for sure, and the search is steered to one that holds the field. A row
    // that holds it, `strict`, is left undecided by those comparisons alone, which the input sent
    // beside it decides: the creator's input is steered on the values the row holds.
    let truth = |node: &Arrangement| match truth(node) {
        Truth::True if !holds_plain(ir, entity, &predicates, node) => Truth::Unknown,
        Truth::Unknown
            if strict
                && holds_plain(ir, entity, &predicates, node)
                && undecided_by_plain(ir, (command, outcome), (via.field(), entity, node)) =>
        {
            Truth::True
        }
        held => held,
    };
    let hints = [
        predicates.clone(),
        subject_fact::plain_presence(ir, entity, &predicates),
    ]
    .concat();
    search_rows(ir, entity, actors, (at, None), &hints, |node| {
        Ok(truth(node) == Truth::True)
    })
    .or_else(|| row_at(ir, entity, actors, at, &[]).filter(|node| truth(node) == Truth::True))
    .or_else(|| {
        (!strict)
            .then(|| {
                search_rows(ir, entity, actors, (at, None), &hints, |node| {
                    Ok(truth(node) != Truth::False)
                })
            })
            .flatten()
    })
}

/// The refusal for a row beside [`beside_row`] found none of.
fn beside_refused(
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
) -> RefusalCause {
    RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "a row of `{}` for `{via}` of `{}` on which no branch answering before `{}` is \
             selected, beside the row the scenario is arranged around",
            entity.name(),
            command.name,
            outcome.name
        ),
        tried: 1,
        cut: 0,
    }
}

/// For every row the command's guards read but the one `focus` names, a row of its entity
/// ([`beside_row`]) arranged in the blocks from `base` at `distinction`. Refused where no bounded
/// arrangement holds such a row.
fn beside<'c>(
    ir: &EssIr,
    (command, outcome): (&'c ResolvedCommand, &ResolvedOutcome),
    focus: &str,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (base, strict): (usize, bool),
) -> Result<Vec<Beside<'c>>, RefusalCause> {
    let mut arranged = Vec::new();
    for (index, (via, entity)) in rows(command)
        .into_iter()
        .filter(|(via, _)| via.field() != focus)
        .enumerate()
    {
        if index >= 4 {
            return Err(unarranged());
        }
        let at = block_start(base + index, distinction);
        let row = beside_row(ir, (command, outcome), (via, entity), actors, (at, strict))
            .ok_or_else(|| beside_refused((command, outcome), (via, entity)))?;
        arranged.push(Beside { via, entity, row });
    }
    Ok(arranged)
}

/// Every row `command`'s input names, for the scenario of `outcome` arranged around a row set
/// beside them (ess/32, beyond10x/ess#554): the input field naming it and a row on which no branch
/// over it answering before `outcome` is selected, or, where `outcome` refuses over that row's
/// stored fields, one on which its predicate holds and nothing over that row before it does. The
/// row set's own arrangement follows these rows, and the send names them. Refused where no bounded
/// arrangement holds such a row, and for a branch over the row that is no such refusal.
///
/// Where bit `index` of `later` is set, the `index`th row is first sought among those on which a
/// refusal over it the precedence order answers after `outcome` holds ([`later_row`]), so a target
/// answering that refusal first fails the scenario.
///
/// A row is sought that serves whatever the input. Where a branch over it compares its stored
/// fields with the input, no such row may exist: one is then taken on which nothing that serves is
/// known to fail without the input, and its input field is listed in [`NamedRows::steered`], for
/// the input sent to be chosen on the values it holds (`row_set::input_beside`), as the
/// input of a scenario arranged around one row is.
///
/// Where `selected` names an input field, the row it names is the one `outcome`'s own row set
/// selects by its identity, and is sought holding the rest of that selector, the predicate beside
/// the field, as a refusal's row holds its predicate ([`refused_over`]).
pub(super) fn named_rows<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (later, selected): (u8, Option<(&str, &Predicate)>),
) -> Result<NamedRows<'c>, RefusalCause> {
    let mut named: Vec<(&'c str, Arrangement)> = Vec::new();
    let mut steered: Vec<&'c str> = Vec::new();
    let mut read: Vec<&EntityHandle> = Vec::new();
    let own = equated(outcome);
    let before: BTreeSet<&ess_domain::command::OutcomeName> =
        super::precedence::answers_before(ir.format(), command, outcome)
            .into_iter()
            .map(|branch| &branch.name)
            .collect();
    let later_whens = later_whens((command, outcome), later, &before);
    for (index, (via, entity)) in rows(command).into_iter().enumerate() {
        if index >= 4 {
            return Err(unarranged());
        }
        let equal = (own.as_slice(), later_whens.as_slice(), &before);
        if let Some(row) = named_again(
            ir,
            (command, outcome),
            (via.field(), entity),
            (&named, &read),
            equal,
        )? {
            named.push((via.field(), row));
            read.push(entity);
            continue;
        }
        let at = block_start(1 + index, Distinction::PLAIN);
        let row = match &outcome.condition {
            // A `when:` beside the predicate is the send's to hold, which names these rows.
            ResolvedCondition::Related {
                via: own,
                test: ResolvedRelatedTest::Holds { predicate },
                also,
                ..
            } if own.field() == via.field() && also.is_empty() && outcome.error.is_some() => {
                let _open = opening(ir, command, via.field()).ok_or_else(unarranged)?;
                refused_over(ir, (command, outcome, predicate), (via, entity), actors, at)
            }
            // The missing row is named by an identity no row carries ([`missing_named`]).
            ResolvedCondition::Related {
                via: own,
                test: ResolvedRelatedTest::Absent,
                input: None,
                ..
            } if own.field() == via.field() && outcome.error.is_some() => continue,
            ResolvedCondition::Related { via: own, .. } if own.field() == via.field() => {
                return Err(unarranged());
            }
            // The row `outcome`'s own row set selects by the identity this field names.
            _ if selected.is_some_and(|(field, _)| field == via.field()) => {
                let (_, selects) = selected.ok_or_else(unarranged)?;
                refused_over(ir, (command, outcome, selects), (via, entity), actors, at)
            }
            // A row a refusal answered after `outcome` holds on, where `later` asks for one.
            _ if later & (1 << index) != 0 => Some((
                later_row(ir, (command, outcome), (via, entity), actors, at)
                    .ok_or_else(unarranged)?,
                false,
            )),
            _ => serving_beside(ir, (command, outcome), (via, entity), actors, at),
        };
        let (row, left_to_input) =
            row.ok_or_else(|| beside_refused((command, outcome), (via, entity)))?;
        if left_to_input {
            steered.push(via.field());
        }
        named.push((via.field(), row));
        read.push(entity);
    }
    Ok(NamedRows { named, steered })
}

/// Whether a branch of `command` over the row `field` names compares its stored fields with the
/// input, so the row that leaves a branch to answer depends on the input sent.
fn reads_input_over(
    ir: &EssIr,
    command: &ResolvedCommand,
    (field, entity): (&str, &EntityHandle),
) -> bool {
    predicates_over(command, field)
        .iter()
        .any(|predicate| subject_fact::reads_input(ir, entity, predicate))
}

/// The row [`named_rows`] names through `via` for `outcome`, which refuses with `predicate` over
/// that row's stored fields, or whose own row set selects that row on `predicate`: one on which the
/// predicate holds and no branch over the row answering before `outcome` does, whatever the input;
/// else, where a branch over it reads the input, one on which neither is known to fail without it,
/// `true` beside it, for the input to decide. The search is steered toward the predicate too.
fn refused_over(
    ir: &EssIr,
    (command, outcome, predicate): (&ResolvedCommand, &ResolvedOutcome, &Predicate),
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
) -> Option<(Arrangement, bool)> {
    let truth = |node: &Arrangement| {
        subject_fact::guard_truth_with(
            ir,
            entity,
            &node.settled,
            &node.unwritten,
            Some(&node.state),
            predicate,
            None,
        )
        .and(
            leaves_to(ir, (command, outcome), (via.field(), entity, node), None)
                .unwrap_or(Truth::False),
        )
    };
    let mut predicates = predicates_over(command, via.field());
    if !predicates.contains(predicate) {
        predicates.push(predicate.clone());
    }
    let search = |takes: &dyn Fn(Truth) -> bool| {
        search_rows(ir, entity, actors, (at, None), &predicates, |node| {
            Ok(takes(truth(node)))
        })
    };
    search(&|truth| truth == Truth::True)
        .map(|row| (row, false))
        .or_else(|| {
            reads_input_over(ir, command, (via.field(), entity))
                .then(|| search(&|truth| truth != Truth::False))
                .flatten()
                .map(|row| (row, true))
        })
}

/// The row [`named_rows`] names through `via` for `outcome` where no branch over it decides the
/// scenario: one every branch over it passes, where it leaves `outcome` to answer, so the command
/// creating the row set's rows can be sent naming it too; else one on which nothing over it
/// answers before `outcome`. Each whatever the input; else, where a branch over the row reads the
/// input, each on which nothing is known to fail without it, `true` beside it, for the input to
/// decide.
fn serving_beside(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
) -> Option<(Arrangement, bool)> {
    let serving = |strict: bool| {
        command
            .outcomes
            .iter()
            .filter(|accepting| accepting.error.is_none())
            .find_map(|accepting| {
                beside_row(
                    ir,
                    (command, accepting),
                    (via, entity),
                    actors,
                    (at, strict),
                )
            })
            .filter(|row| {
                leaves_to(ir, (command, outcome), (via.field(), entity, row), None)
                    .is_ok_and(|leaves| leaves == Truth::True || !strict && leaves != Truth::False)
            })
            .or_else(|| beside_row(ir, (command, outcome), (via, entity), actors, (at, strict)))
    };
    serving(true).map(|row| (row, false)).or_else(|| {
        reads_input_over(ir, command, (via.field(), entity))
            .then(|| serving(false))
            .flatten()
            .map(|row| (row, true))
    })
}

/// The rows [`named_rows`] arranged for a scenario beside a row set.
pub(super) struct NamedRows<'c> {
    /// Each row by the input field naming it.
    pub(super) named: Vec<(&'c str, Arrangement)>,
    /// The input fields naming a row that leaves the branch to answer only for some inputs: the
    /// input sent is chosen on the values those rows hold (`row_set::input_beside`).
    pub(super) steered: Vec<&'c str>,
}

/// Whether, sent with `input`, the row `row` that `field` of `command` names leaves `outcome` to
/// answer ([`leaves_to`]), and, where `outcome` refuses over that row's stored fields, its
/// predicate holds there: the input [`named_rows`] leaves to be chosen on such a row.
pub(super) fn serves_input(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (field, row): (&str, &Arrangement),
    input: &BTreeMap<String, Node>,
) -> bool {
    let Some((_, entity)) = rows(command)
        .into_iter()
        .find(|(via, _)| via.field() == field)
    else {
        return false;
    };
    let own = match &outcome.condition {
        ResolvedCondition::Related {
            via,
            test: ResolvedRelatedTest::Holds { predicate },
            ..
        } if via.field() == field => subject_fact::guard_truth_with(
            ir,
            entity,
            &row.settled,
            &row.unwritten,
            Some(&row.state),
            predicate,
            Some((command, input)),
        ),
        _ => Truth::True,
    };
    own == Truth::True
        && leaves_to(ir, (command, outcome), (field, entity, row), Some(input))
            .is_ok_and(|leaves| leaves == Truth::True)
}

/// Every comparison a branch over the row `field` of `command` names makes with the input,
/// grounded on the values `row` holds ([`subject_fact::grounded`]): literals the input search
/// tries, as [`Around::hints`] are for a row arranged beside another.
pub(super) fn grounded_on(
    ir: &EssIr,
    command: &ResolvedCommand,
    (field, row): (&str, &Arrangement),
) -> Vec<Predicate> {
    rows(command)
        .into_iter()
        .find(|(via, _)| via.field() == field)
        .map(|(_, entity)| {
            subject_fact::grounded(ir, entity, &row.settled, &predicates_over(command, field))
        })
        .unwrap_or_default()
}

/// The inputs a `when:` equates ([`named_again`]): the refusal's own pairs, each later refusal's
/// predicate with its pairs, and the branches the precedence plan reads before the refusal.
type Equal<'e> = (
    &'e [(&'e str, &'e str)],
    &'e [(&'e Predicate, Vec<(&'e str, &'e str)>)],
    &'e BTreeSet<&'e ess_domain::command::OutcomeName>,
);

/// The row already `named` that the input `field` names again in the scenario of `outcome`
/// ([`named_rows`]). A `when:` beside the refusal equating the two inputs (`own`) holds only where
/// both name that row: it is named again where it serves here too, and the scenario is refused
/// where it does not. So is the row a later refusal equating them (`later_whens`) holds on, where
/// it serves as [`later_row`]'s rows do: no refusal over it the precedence plan reads `before`
/// `outcome` holds there; so that refusal holds beside `outcome`.
fn named_again(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (field, entity): (&str, &EntityHandle),
    (named, read): (&[(&str, Arrangement)], &[&EntityHandle]),
    (own, later_whens, before): Equal<'_>,
) -> Result<Option<Arrangement>, RefusalCause> {
    let pairs = |list: &[(&str, &str)], other: &str| {
        list.iter()
            .any(|(a, b)| (*a, *b) == (field, other) || (*b, *a) == (field, other))
    };
    let same = named.iter().zip(read).find_map(|((other, row), read)| {
        if *read != entity {
            return None;
        }
        let required = pairs(own, other);
        let later_holds = later_whens.iter().any(|(predicate, equal)| {
            pairs(equal, other)
                && subject_fact::guard_truth_with(
                    ir,
                    entity,
                    &row.settled,
                    &row.unwritten,
                    Some(&row.state),
                    predicate,
                    None,
                ) == Truth::True
        });
        (required || later_holds).then_some((row, required))
    });
    let Some((row, required)) = same else {
        return Ok(None);
    };
    let serving = if required {
        serves(ir, (command, outcome), (field, entity, row))
    } else {
        earlier_pass(ir, (command, before), (field, entity, row))
    };
    if serving {
        Ok(Some(row.clone()))
    } else if required {
        Err(unarranged())
    } else {
        Ok(None)
    }
}

/// Every refusal over a row's stored fields the precedence plan reads after `outcome` (not among
/// `before`), over a row whose bit `later` sets ([`named_rows`]): its predicate and the inputs its
/// `when:` equates.
fn later_whens<'c>(
    (command, outcome): (&'c ResolvedCommand, &ResolvedOutcome),
    later: u8,
    before: &BTreeSet<&ess_domain::command::OutcomeName>,
) -> Vec<(&'c Predicate, Vec<(&'c str, &'c str)>)> {
    let mut whens = Vec::new();
    for (index, (via, _)) in rows(command).into_iter().enumerate() {
        if index >= 8 || later & (1 << index) == 0 {
            continue;
        }
        for branch in &command.outcomes {
            if let ResolvedCondition::Related {
                via: over,
                test: ResolvedRelatedTest::Holds { predicate },
                also,
                ..
            } = &branch.condition
            {
                if over.field() == via.field()
                    && also.is_empty()
                    && branch.error.is_some()
                    && branch.name != outcome.name
                    && !before.contains(&branch.name)
                {
                    whens.push((predicate, equated(branch)));
                }
            }
        }
    }
    whens
}

/// The pairs of inputs the `when:` beside `outcome`'s guard over a named row requires equal: its
/// conjuncts `input.a == input.b` ([`named_rows`]).
fn equated(outcome: &ResolvedOutcome) -> Vec<(&str, &str)> {
    let ResolvedCondition::Related {
        input: Some(guard), ..
    } = &outcome.condition
    else {
        return Vec::new();
    };
    let conjuncts = match guard {
        Predicate::All(children) => children.iter().collect(),
        other => vec![other],
    };
    let sent = guard_input;
    conjuncts
        .into_iter()
        .filter_map(|conjunct| match conjunct {
            Predicate::Compare {
                left: ess_primitives::predicate::Operand::Fact(left),
                op: ess_primitives::predicate::CompareOp::Eq,
                right: ess_primitives::predicate::Operand::Fact(right),
                ..
            } => Some((sent(left)?, sent(right)?)),
            _ => None,
        })
        .collect()
}

/// Whether no refusal over `field`'s stored fields among those `before` names holds on `row`
/// ([`named_rows`], as [`later_row`] decides it).
fn earlier_pass(
    ir: &EssIr,
    (command, before): (
        &ResolvedCommand,
        &BTreeSet<&ess_domain::command::OutcomeName>,
    ),
    (field, entity, row): (&str, &EntityHandle, &Arrangement),
) -> bool {
    command
        .outcomes
        .iter()
        .filter(|branch| before.contains(&branch.name) && branch.error.is_some())
        .all(|branch| match &branch.condition {
            ResolvedCondition::Related {
                via,
                test: ResolvedRelatedTest::Holds { predicate },
                ..
            } if via.field() == field => {
                subject_fact::guard_truth_with(
                    ir,
                    entity,
                    &row.settled,
                    &row.unwritten,
                    Some(&row.state),
                    predicate,
                    None,
                ) == Truth::False
            }
            _ => true,
        })
}

/// Whether `row`, arranged for another input, serves as the row `field` names in the scenario of
/// `outcome` ([`named_rows`]): its predicate holds there where `outcome` refuses over that row,
/// and every branch over it answering before `outcome` is passed over.
fn serves(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (field, entity, row): (&str, &EntityHandle, &Arrangement),
) -> bool {
    let holds = match &outcome.condition {
        ResolvedCondition::Related {
            via,
            test: ResolvedRelatedTest::Holds { predicate },
            ..
        } if via.field() == field => {
            subject_fact::guard_truth_with(
                ir,
                entity,
                &row.settled,
                &row.unwritten,
                Some(&row.state),
                predicate,
                None,
            ) == Truth::True
        }
        ResolvedCondition::Related { via, .. } if via.field() == field => false,
        _ => true,
    };
    holds
        && leaves_to(ir, (command, outcome), (field, entity, row), None)
            .is_ok_and(|leaves| leaves == Truth::True)
}

/// A row of `entity`, which `via` of `command` names, on which a refusal over its stored fields
/// that the precedence plan reads after `outcome` holds, while every refusal over it the plan
/// reads before `outcome` does not; the first such refusal in declaration order that a bounded
/// arrangement holds. `None` where there is none.
fn later_row(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
) -> Option<Arrangement> {
    let _open = opening(ir, command, via.field())?;
    let predicates = predicates_over(command, via.field());
    let before: BTreeSet<&ess_domain::command::OutcomeName> =
        super::precedence::answers_before(ir.format(), command, outcome)
            .into_iter()
            .map(|branch| &branch.name)
            .collect();
    // A refusal over the row's stored fields alone, by its predicate; `None` for any other branch.
    let over_row = |branch: &'_ ResolvedOutcome| -> Option<Predicate> {
        match &branch.condition {
            ResolvedCondition::Related {
                via: over,
                test: ResolvedRelatedTest::Holds { predicate },
                ..
            } if over.field() == via.field() && branch.error.is_some() => Some(predicate.clone()),
            _ => None,
        }
    };
    let truth = |node: &Arrangement, predicate: &Predicate| {
        subject_fact::guard_truth_with(
            ir,
            entity,
            &node.settled,
            &node.unwritten,
            Some(&node.state),
            predicate,
            None,
        )
    };
    let earlier: Vec<Predicate> = command
        .outcomes
        .iter()
        .filter(|branch| before.contains(&branch.name))
        .filter_map(over_row)
        .collect();
    command
        .outcomes
        .iter()
        .filter(|branch| branch.name != outcome.name && !before.contains(&branch.name))
        .filter(|branch| {
            matches!(&branch.condition, ResolvedCondition::Related { also, .. }
                if also.is_empty())
        })
        .filter_map(over_row)
        .find_map(|predicate| {
            search_rows(ir, entity, actors, (at, None), &predicates, |node| {
                Ok(truth(node, &predicate) == Truth::True
                    && earlier
                        .iter()
                        .all(|earlier| truth(node, earlier) == Truth::False))
            })
        })
}

/// The input field naming the row `outcome` refuses as missing, among those [`named_rows`] leaves
/// unarranged, where it is such a refusal.
pub(super) fn missing_named(outcome: &ResolvedOutcome) -> Option<&str> {
    match &outcome.condition {
        ResolvedCondition::Related {
            via,
            test: ResolvedRelatedTest::Absent,
            input: None,
            ..
        } if outcome.error.is_some() => Some(via.field()),
        _ => None,
    }
}

/// A row of `entity`, which `via` of the creator `command` names, that every branch over it passes
/// on the way to `creating` ([`beside_row`]), arranged at block `base`: the row a row set's rows are
/// created naming where the scenario's own send names no row through `via` (ess/32,
/// beyond10x/ess#554).
pub(super) fn creator_row(
    ir: &EssIr,
    (command, creating): (&ResolvedCommand, &ResolvedOutcome),
    via: &str,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    base: usize,
) -> Option<Arrangement> {
    let (via, entity) = rows(command)
        .into_iter()
        .find(|(read, _)| read.field() == via)?;
    beside_row(
        ir,
        (command, creating),
        (via, entity),
        actors,
        (block_start(BESIDE + base, Distinction::PLAIN), true),
    )
}

/// The rows arranged beside the one a scenario is arranged around, as the input search for that
/// row reads them (beyond10x/ess#283): `outcome` is the branch under test in the whole `command`.
#[derive(Clone, Copy)]
struct Around<'a> {
    command: &'a ResolvedCommand,
    outcome: &'a ResolvedOutcome,
    rows: &'a [Beside<'a>],
    /// Whether a row whose guards read the input is admitted whatever input is chosen, to be
    /// arranged for the input that is ([`steered_beside`]).
    relaxed: bool,
    /// The field values a caller chose for the row this arrangement is the creating branch of:
    /// entered as `fixed` input of the focus row's search ([`arranged_at`]).
    chosen: Option<&'a BTreeMap<String, Node>>,
    /// For each row of `rows`, what it answered for the inputs asked before, kept for the model
    /// ([`BesideAnswers`]); `None` where nothing is kept.
    answers: &'a [Option<std::rc::Rc<BesideAnswers>>],
}

impl Around<'_> {
    /// Every comparison a predicate over a row beside makes with the input, grounded on that row
    /// ([`subject_fact::grounded`]): literals the input search tries, so an input on which no such
    /// branch holds is among the candidates.
    fn hints(&self, ir: &EssIr) -> Vec<Predicate> {
        self.rows
            .iter()
            .flat_map(|row| {
                subject_fact::grounded(
                    ir,
                    row.entity,
                    &row.row.settled,
                    &predicates_over(self.command, row.via.field()),
                )
            })
            .collect()
    }

    /// Whether, sent with `input`, every row beside leaves the branch under test to answer.
    fn admits(&self, ir: &EssIr, input: &BTreeMap<String, Node>) -> bool {
        self.rows.iter().enumerate().all(|(at, row)| {
            if self.relaxed && row.reads_input(ir, self.command) {
                return true;
            }
            let decide = || {
                BESIDE_CHECKS.with(|count| count.set(count.get() + 1));
                leaves_to(
                    ir,
                    (self.command, self.outcome),
                    (row.via.field(), row.entity, &row.row),
                    Some(input),
                )
                .is_ok_and(|truth| truth == Truth::True)
            };
            match self.answers.get(at).and_then(Option::as_ref) {
                Some(answers) => answers.answer(input, decide),
                None => decide(),
            }
        })
    }
}

/// Whether one row beside leaves the branch under test to answer, for each input asked so far
/// ([`Around::admits`]), kept for the model remembered innermost ([`beside_answers`]).
///
/// [`leaves_to`] reads only the model, the command, the branch, the field the row is read through,
/// the row's entity, state, stored and unwritten fields, and the input. Every arrangement of a
/// branch around one row asks it of the same rows beside, arranged the same way, for every input
/// it tries on every row it reaches: a creator beside a row-set refusal on a command reading four
/// rows asked it again for each of thousands of searches, which held most of a synthesis.
#[derive(Default)]
pub(super) struct BesideAnswers {
    /// The answer for each input asked so far, under a hash of the input: an input is compared
    /// whole only with the inputs of its hash.
    answered: RefCell<std::collections::HashMap<u64, Answered>>,
}

/// The inputs of one hash a [`BesideAnswers`] keeps, each with its answer.
type Answered = Vec<(BTreeMap<String, Node>, bool)>;

impl BesideAnswers {
    /// The answer kept for `input`, else `decide`'s, kept for the next ask.
    fn answer(&self, input: &BTreeMap<String, Node>, decide: impl FnOnce() -> bool) -> bool {
        let key = subject_fact::input_key(input);
        let known = self.answered.borrow().get(&key).and_then(|kept| {
            kept.iter()
                .find(|(asked, _)| asked == input)
                .map(|(_, answer)| *answer)
        });
        if let Some(known) = known {
            return known;
        }
        let fresh = decide();
        self.answered
            .borrow_mut()
            .entry(key)
            .or_default()
            .push((input.clone(), fresh));
        fresh
    }
}

/// The [`BesideAnswers`] of `row` beside the row `outcome` of `command` is arranged around, kept
/// for the model remembered innermost; `None` for a command the model does not declare as such
/// (one projected onto fewer rows, or with references left out), or a model not remembered.
fn beside_answers(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    row: &Beside<'_>,
) -> Option<std::rc::Rc<BesideAnswers>> {
    let declared = ir
        .commands()
        .get(&command.name)
        .is_some_and(|declared| std::ptr::eq(declared, command))
        && command
            .outcomes
            .iter()
            .any(|branch| std::ptr::eq(branch, outcome));
    if !declared || !super::made::remembers(ir) {
        return None;
    }
    let key = super::memo_key::of(format_args!(
        "\u{0}beside|{}|{}|{}|{:?}|{:?}|{:?}|{:?}",
        command.name,
        outcome.name,
        row.via.field(),
        row.entity,
        row.row.state,
        row.row.settled,
        row.row.unwritten
    ));
    super::made::kept(ir, &format!("beside answers|{key}"), BesideAnswers::default)
}

/// Whether, sent with `input`, the row `beside` names leaves `outcome` to answer.
fn passes(
    ir: &EssIr,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    beside: &Beside<'_>,
    input: &BTreeMap<String, Node>,
) -> Result<bool, RefusalCause> {
    leaves_to(
        ir,
        (command, outcome),
        (beside.via.field(), beside.entity, &beside.row),
        Some(input),
    )
    .map(|truth| truth == Truth::True)
}

/// The row whose predicate `goal` is a boundary of: the first branch over a row whose
/// [`boundary_goals`] name it.
fn goal_row<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    goal: &Goal,
) -> Option<(&'c ResolvedRelatedVia, &'c EntityHandle)> {
    command.outcomes.iter().find_map(|branch| {
        let ResolvedCondition::Related { via, .. } = &branch.condition else {
            return None;
        };
        boundary_goals(ir, command, branch)
            .iter()
            .any(|(known, _)| known == goal)
            .then(|| {
                rows(command)
                    .into_iter()
                    .find(|(read, _)| read.field() == via.field())
            })
            .flatten()
    })
}

/// A branch's input guard: its `when:`, or the `when:` beside its `when_related:`.
fn input_guard(outcome: &ResolvedOutcome) -> Option<&Predicate> {
    match &outcome.condition {
        ResolvedCondition::When { predicate } => Some(predicate),
        ResolvedCondition::Related { input, .. } => input.as_ref(),
        _ => None,
    }
}

/// Every predicate a branch of the command holds of the related row, in declaration order.
fn predicates(command: &ResolvedCommand) -> Vec<Predicate> {
    command
        .outcomes
        .iter()
        .filter_map(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Holds { predicate },
                ..
            } => Some(predicate.clone()),
            _ => None,
        })
        .collect()
}

/// The command's `exists: false` branch, where it declares one.
fn absent_branch(command: &ResolvedCommand) -> Option<&ResolvedOutcome> {
    command.outcomes.iter().find(|outcome| {
        matches!(
            outcome.condition,
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Absent,
                ..
            }
        )
    })
}

/// Which branch the command selects for this input, with the related row `row` present — or absent,
/// where it is `None` — if exactly one does.
///
/// A missing row is answered by the `exists: false` branch: before any other below the one rule
/// (the #211 ruling), and from it (`ess/27`) after the addressed row's existence and held state,
/// which are not asked here. An `unknown_instance:` branch, the creating half of create-or-update
/// included, is witnessed for an identity no row carries without this row ([`routes`]), and a
/// held-state branch by its own family. With the row present, a predicate it does not decide (a
/// field the arrangement did not determine, or one it left out that a predicate reading the input
/// compares, which the interpreter stops on as undecidable, row 29) selects nothing and is not
/// guessed at. A predicate reading no input is
/// read as a guard ([`subject_fact::guard_truth_with`]): a member of a field the row leaves out
/// does not take it (beyond10x/ess#234). A refusal the precedence plan reads before
/// the others selected is taken before them ([`answering_refusal`]): an input-guarded refusal
/// before any branch it overlaps (beyond10x/ess#178), as everywhere else. `existing_instance:` is
/// answered before either and is not asked here: the command's own identity is the existence
/// family's to arrange. A row-set refusal is read over no selected rows: the rows its selector
/// selects are the scenario's to leave, and the row-set walk checks them.
fn selects<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    entity: &EntityHandle,
    row: Option<&Arrangement>,
    input: &BTreeMap<String, Node>,
) -> Result<Option<&'c ResolvedOutcome>, RefusalCause> {
    let Some(row) = row else {
        return Ok(absent_branch(command));
    };
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    let mut selected = Vec::new();
    for branch in command.outcomes.iter().filter(|branch| read_on_row(branch)) {
        if let ResolvedCondition::Related { test, .. } = &branch.condition {
            match test {
                ResolvedRelatedTest::Absent => continue,
                ResolvedRelatedTest::Holds { predicate } => {
                    match (if subject_fact::reads_input(ir, entity, predicate) {
                        subject_fact::row_truth_with
                    } else {
                        subject_fact::guard_truth_with
                    })(
                        ir,
                        entity,
                        &row.settled,
                        &row.unwritten,
                        Some(&row.state),
                        predicate,
                        Some((command, input)),
                    ) {
                        Truth::True => {}
                        Truth::False => continue,
                        Truth::Unknown => return Ok(None),
                    }
                }
            }
        }
        if let Some(guard) = input_guard(branch) {
            if !decides(&facts, &[guard], true)? {
                continue;
            }
        }
        selected.push(branch);
    }
    if let Some(first) = answering_refusal(ir, command, &selected) {
        selected = vec![first];
    }
    Ok(match selected.as_slice() {
        [] => command.outcomes.iter().find(|branch| state_default(branch)),
        [only] => Some(*only),
        _ => None,
    })
}

/// Whether [`selects`] reads `branch` on a present related row: not a fallback, nor a branch
/// another family selects before the row is read.
fn read_on_row(branch: &ResolvedOutcome) -> bool {
    !state_default(branch)
        && !matches!(
            branch.condition,
            ResolvedCondition::External { .. }
                | ResolvedCondition::ExternalWhen { .. }
                | ResolvedCondition::ExternalSubject { .. }
                | ResolvedCondition::ExistingInstance
                // Selected from the addressed row's held state, before this row is read.
                | ResolvedCondition::WrongState
                // Selected from the addressed row's existence (ess/27), before this row's
                // predicates are read.
                | ResolvedCondition::UnknownInstance
                // Under the one rule (ess/27) selected by the addressed row's held state, or
                // by a request with no input document, before this row is read; the
                // arrangement leaves them unselected.
                | ResolvedCondition::SubjectState { .. }
                | ResolvedCondition::StateChange { .. }
                | ResolvedCondition::SubjectField { .. }
                | ResolvedCondition::SubjectPredicate { .. }
                | ResolvedCondition::InputAbsent
        )
        // A row-set refusal is decided by the rows the scenario's steps leave, not by this
        // row. The run arranges rows of its own, which its selector selects none of, so a
        // refusal its test refutes over no rows (`exists: true`, a name already taken) is
        // passed over here; one that holds over no rows (`exists: false`) still answers.
        // Counted as selected, a uniqueness refusal answered every input, so a creator beside
        // it was never driven (a downstream catalog, 2026-11-26). The row-set walk of every
        // finished scenario checks the rows its steps leave (`row_set::contradictions`).
        && !refuted_over_no_rows(branch)
}

/// Whether no input selects `outcome` on the present row `row` ([`chooses`]), whatever it holds
/// (`docs/design/synthesis-related-row-search-bound.md`, option D): `outcome`'s own predicate over
/// the row is false there, or another branch [`selects`] reads holds there under no input guard
/// while `outcome` is no refusal [`answering_refusal`] could take before it.
///
/// Only a predicate that reads no input is read, as the guard [`selects`] reads it: the row alone
/// decides it, so it reads the same beside every input. One reading the input is never decided
/// here, even where the row seems to settle it: without an input `defined(input.<field>)` reads
/// as false, not unknown. An external branch, which [`leaves_external`] decides, is never refused
/// here.
fn refused_whatever_input(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    row: &Arrangement,
) -> bool {
    if is_external(outcome) {
        return false;
    }
    let held = |branch: &ResolvedOutcome| match &branch.condition {
        ResolvedCondition::Related {
            test: ResolvedRelatedTest::Holds { predicate },
            ..
        } if !subject_fact::reads_input(ir, entity, predicate) => {
            Some(subject_fact::guard_truth_with(
                ir,
                entity,
                &row.settled,
                &row.unwritten,
                Some(&row.state),
                predicate,
                None,
            ))
        }
        _ => None,
    };
    if held(outcome) == Some(Truth::False) {
        return true;
    }
    let answers_first = super::is_input_guarded_refusal(outcome) || is_related_refusal(outcome);
    !answers_first
        && command.outcomes.iter().any(|branch| {
            branch.name != outcome.name
                && read_on_row(branch)
                && input_guard(branch).is_none()
                && held(branch) == Some(Truth::True)
        })
}

/// Of the branches `selected` for one request, in declaration order, the refusal that answers it
/// before the others: the first of them the precedence plan reads in a phase before the accepting
/// branches. The plan is built in the model's format, since a `when_related:` predicate refusal's
/// phase depends on it (`ess/22` reads it at step 5 beside `wrong_state:` or several rows,
/// beyond10x/ess#282, #283; a stored reference's from #304).
///
/// The rule covers the refusals a request selects by its input or by the related row: the
/// input-guarded refusals and the `when_related:` predicate refusals; of two of them the plan reads
/// the first declared first (validation keeps two selected related refusals ambiguous, so that
/// adds no tie-break between them). Which branches answer first is the plan's alone. Among the
/// accepting branches synthesis takes no order and asks for exactly one.
fn answering_refusal<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    selected: &[&'c ResolvedOutcome],
) -> Option<&'c ResolvedOutcome> {
    let accepting = Phase::Accepting.position();
    PrecedencePlan::new(command, ir.format())
        .iter()
        .filter(|(phase, _)| phase.position() < accepting)
        .map(|(_, branch)| branch)
        .filter(|branch| super::is_input_guarded_refusal(branch) || is_related_refusal(branch))
        .find(|branch| selected.iter().any(|chosen| chosen.name == branch.name))
}

/// Whether `outcome` is a refusal guarded by a row set (`when_related: {entity, where, …}`) whose
/// test is false where the selector selects no row: `exists: true`, or a count no empty set meets.
fn refuted_over_no_rows(outcome: &ResolvedOutcome) -> bool {
    let ResolvedCondition::RelatedSet { test, .. } = &outcome.condition else {
        return false;
    };
    outcome.error.is_some()
        && match test {
            ess_compiler::ir::ResolvedRowSetTest::Exists(exists) => *exists,
            ess_compiler::ir::ResolvedRowSetTest::Count { op, bound } => !op.holds(0, *bound),
            ess_compiler::ir::ResolvedRowSetTest::Forall(_) => false,
        }
}

/// Whether `outcome` is a `when_related:` predicate refusal.
fn is_related_refusal(outcome: &ResolvedOutcome) -> bool {
    outcome.error.is_some()
        && matches!(
            outcome.condition,
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Holds { .. },
                ..
            }
        )
}

/// Whether the command's present-related predicate refusals answer after the addressed row's held
/// state and before every accepting branch, so the wrong-state family sends the overlap that
/// tells the two apart ([`wrong_state_overlap`]).
///
/// On a stored reference (beyond10x/ess#304) and over several rows (#283) the row is read after the
/// addressed row's existence and held state, and the wrong-state family arranges it there whether
/// or not a refusal is declared. Otherwise it is the precedence plan's answer, built in the model's
/// format: whether it reads a `when_related:` predicate refusal in a phase after the held state and
/// before the accepting branches.
pub(super) fn orders_present_related_refusal(ir: &EssIr, command: &ResolvedCommand) -> bool {
    if stored::field(command).is_some() || several(command) {
        return true;
    }
    let (held, accepting) = (Phase::HeldState.position(), Phase::Accepting.position());
    PrecedencePlan::new(command, ir.format())
        .iter()
        .any(|(phase, branch)| {
            is_related_refusal(branch) && held < phase.position() && phase.position() < accepting
        })
}

/// Arrange a present related row that selects the predicate refusal, while the addressed
/// subject is already in the wrong state. This is the overlap the wrong-state scenario must send
/// to distinguish the ess/22 order from a target that reads the related row first.
#[allow(
    clippy::too_many_lines,
    reason = "one arrangement, read in the order the precedence plan answers its branches"
)]
pub(super) fn wrong_state_overlap(
    ir: &EssIr,
    command: &ResolvedCommand,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    addressed: &mut Arrangement,
) -> Result<BoundInput, RefusalCause> {
    // The held state answers before a stored reference is read: the subject is sent as its
    // arrangement left it (beyond10x/ess#304).
    if stored::field(command).is_some() {
        return Ok((stored::wrong_state_input(ir, command)?, BTreeMap::new()));
    }
    // Several rows (beyond10x/ess#283): the row of the first present-related refusal arranged to
    // select it, as for one row, and every other row present beside it — a missing one would be
    // answered before the held state.
    if several(command) {
        let refusing = command.outcomes.iter().find(|outcome| {
            outcome.error.is_some()
                && matches!(
                    outcome.condition,
                    ResolvedCondition::Related {
                        test: ResolvedRelatedTest::Holds { .. },
                        ..
                    }
                )
        });
        // Without a present-related refusal every row is arranged beside: none is selected.
        let (focused, (input, mut bound)) =
            match refusing.and_then(|refusal| focus(ir, command, refusal)) {
                Some((via, _)) => {
                    let projected = projection(command, via.field());
                    (
                        via.field(),
                        wrong_state_overlap(ir, &projected, actors, addressed)?,
                    )
                }
                None => (
                    "",
                    (
                        plain_input(ir, command, Distinction::PLAIN)?,
                        BTreeMap::new(),
                    ),
                ),
            };
        // The held state answers before any present row's predicate: any row it can read will do.
        let held = command
            .outcomes
            .iter()
            .find(|outcome| outcome.condition == ResolvedCondition::WrongState)
            .or_else(|| command.outcomes.iter().find(|outcome| is_absent(outcome)))
            .ok_or_else(unarranged)?;
        let others = beside(
            ir,
            (command, held),
            focused,
            actors,
            Distinction::PLAIN,
            (BESIDE, true),
        )?;
        for other in others {
            addressed.steps.extend(other.row.steps);
            addressed.source.extend(other.row.source);
            addressed.source.insert(entity_ref(other.entity));
            bound.insert(other.via.field().to_owned(), other.row.instance);
        }
        return Ok((input, bound));
    }
    // Under the one rule `wrong_state:` answers for the branch step 5 selects: where an accepting
    // related branch moves the subject, the row is arranged to select it, since a row selecting
    // the refusal selects no move at step 5 (`docs/design/generic-language-features.md` § G4).
    let moving = missing_late(ir, command)
        .then(|| {
            command.outcomes.iter().find(|outcome| {
                outcome.error.is_none()
                    && matches!(
                        outcome.condition,
                        ResolvedCondition::Related {
                            test: ResolvedRelatedTest::Holds { .. },
                            ..
                        }
                    )
                    && outcome
                        .subject
                        .as_ref()
                        .is_some_and(|subject| subject.effect.transition().is_some())
            })
        })
        .flatten();
    let refusal = moving
        .or_else(|| {
            command.outcomes.iter().find(|outcome| {
                outcome.error.is_some()
                    && matches!(
                        outcome.condition,
                        ResolvedCondition::Related {
                            test: ResolvedRelatedTest::Holds { .. },
                            ..
                        }
                    )
            })
        })
        .ok_or_else(unarranged)?;
    let (via, entity) = read(command).ok_or_else(unarranged)?;
    let (row, _, input) = with_row(
        ir,
        command,
        refusal,
        entity,
        actors,
        (OWN, Distinction::PLAIN, &[]),
        None,
        None,
        None,
        (&BTreeMap::new(), &addressed.steps, &BTreeMap::new()),
    )?;
    addressed.steps.extend(row.steps);
    addressed.source.extend(row.source);
    addressed.source.insert(entity_ref(entity));
    let bound = BTreeMap::from([(via.field().to_owned(), row.instance)]);
    Ok((input, bound))
}

/// The related row an `unknown_instance:` scenario sends beside an identity no row carries (ess/27):
/// present, so the `exists: false` branch answered at step 1 is not selected, and selecting the
/// first present-related refusal where the command declares one — else the first branch a present
/// row's predicate selects — so a target reading the related row before the addressed row's
/// existence answers that branch and fails. Its steps, the constructs they read, the input chosen
/// on it, and the input field pointed at it. A command reading several rows, or reading its row
/// through an Optional input or a stored field, is not arranged here.
///
/// Only a branch the precedence plan reads after the addressed row's existence is chosen: one read
/// before it would answer the identity's own scenario. Where no predicate branch is read after
/// existence, the row is arranged for the first branch after it that a present row and the input
/// select, its default among them, so it selects nothing read first.
pub(super) fn unknown_identity_overlap(
    ir: &EssIr,
    command: &ResolvedCommand,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Result<(Arrangement, BoundInput), RefusalCause> {
    present_after(ir, command, actors, Phase::Existence, &[])
}

/// A present related row, and the input chosen on it, for the first branch the precedence plan
/// reads after `phase` ([`unknown_identity_overlap`] names the choice), searched beside `known`,
/// the steps arranged before it.
fn present_after(
    ir: &EssIr,
    command: &ResolvedCommand,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    phase: Phase,
    known: &[super::ScenarioStep],
) -> Result<(Arrangement, BoundInput), RefusalCause> {
    if several(command) || optional(command) || stored::field(command).is_some() {
        return Err(unarranged());
    }
    let from = phase.position();
    let later: BTreeSet<&ess_domain::command::OutcomeName> =
        PrecedencePlan::new(command, ir.format())
            .iter()
            .filter(|(read, _)| read.position() > from)
            .map(|(_, branch)| &branch.name)
            .collect();
    let after = || {
        command
            .outcomes
            .iter()
            .filter(|outcome| later.contains(&outcome.name))
    };
    let holds = |outcome: &&ResolvedOutcome| {
        matches!(
            outcome.condition,
            ResolvedCondition::Related {
                test: ResolvedRelatedTest::Holds { .. },
                ..
            }
        )
    };
    let chosen = after()
        .filter(holds)
        .find(|outcome| outcome.error.is_some())
        .or_else(|| after().find(holds))
        .or_else(|| {
            after().find(|outcome| {
                matches!(
                    outcome.condition,
                    ResolvedCondition::When { .. } | ResolvedCondition::Otherwise
                )
            })
        })
        .ok_or_else(unarranged)?;
    let (via, entity) = read(command).ok_or_else(unarranged)?;
    let (mut row, _, input) = with_row(
        ir,
        command,
        chosen,
        entity,
        actors,
        (OWN, Distinction::PLAIN, &[]),
        None,
        None,
        None,
        (&BTreeMap::new(), known, &BTreeMap::new()),
    )?;
    row.source.insert(entity_ref(entity));
    let bound = BTreeMap::from([(via.field().to_owned(), row.instance.clone())]);
    Ok((row, (input, bound)))
}

/// Whether the precedence plan reads the related row's `exists: false` before `phase`, and
/// `attempt`, the branch a scenario's input is chosen for, is an external branch reached by its
/// input alone ([`arranges_external`], beyond10x/ess#464), which names a related row nobody
/// arranged: that branch would answer such a send before the phase the scenario proves.
fn absent_before_external(
    ir: &EssIr,
    command: &ResolvedCommand,
    attempt: &ResolvedOutcome,
    phase: Phase,
) -> bool {
    let at = phase.position();
    arranges_external(command, attempt)
        && !optional(command)
        && PrecedencePlan::new(command, ir.format())
            .iter()
            .any(|(read, branch)| is_absent(branch) && read.position() < at)
}

/// The related row a held-state refusal is sent beside where its input is chosen for an external
/// branch and the row's `exists: false` is read before the held state
/// ([`absent_before_external`]), while no present-related refusal is read between the held state
/// and the accepting branches ([`orders_present_related_refusal`] arranges that case): a present
/// row on which the first branch read after the held state is selected ([`present_after`]),
/// arranged after `addressed`, its steps and constructs added to it. `None` for every other
/// command and branch, whose refusal is reached as before (story
/// `related-guard-wrong-state-beside-external`).
pub(super) fn held_beside_external(
    ir: &EssIr,
    command: &ResolvedCommand,
    attempt: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    addressed: &mut Arrangement,
) -> Option<Result<BoundInput, RefusalCause>> {
    absent_before_external(ir, command, attempt, Phase::HeldState).then(|| {
        let (row, bound) = present_after(ir, command, actors, Phase::HeldState, &addressed.steps)?;
        addressed.steps.extend(row.steps);
        addressed.source.extend(row.source);
        Ok(bound)
    })
}

/// The related row an identity no row carries is sent beside where `attempt`, the branch the
/// scenario's input is chosen for, is an external branch of the command, reached by its input
/// alone ([`arranges_external`], beyond10x/ess#464), and the precedence plan reads the row's
/// `exists: false` before the phase that answers `declared`, the branch the scenario expects
/// ([`unknown_answered_at`]): so an unarranged reference would answer that branch instead (story
/// `related-guard-wrong-state-beside-external`). The row is present, selecting the first branch the
/// plan reads after that phase ([`present_after`]). `None` for every other command and branch,
/// whose scenario is reached as before.
pub(super) fn unknown_beside_external(
    ir: &EssIr,
    command: &ResolvedCommand,
    (declared, attempt): (&ResolvedOutcome, &ResolvedOutcome),
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Option<Result<(Arrangement, BoundInput), RefusalCause>> {
    let answered = unknown_answered_at(ir, command, declared);
    absent_before_external(ir, command, attempt, answered)
        .then(|| present_after(ir, command, actors, answered, &[]))
}

/// The phase that answers an identity no row carries with `declared`: where the precedence plan
/// reads that branch for a `wrong_state:` branch, which answers such an identity only where the
/// command declares no `unknown_instance:` and no not-found refusal (an instance that does not
/// exist rests in no state any move starts from, at the held state), and for an
/// `unknown_instance:`; the addressed row's existence for a not-found refusal, which the plan
/// reads among the external branches but the existence check answers.
fn unknown_answered_at(ir: &EssIr, command: &ResolvedCommand, declared: &ResolvedOutcome) -> Phase {
    match declared.condition {
        ResolvedCondition::WrongState | ResolvedCondition::UnknownInstance => {
            PrecedencePlan::new(command, ir.format())
                .iter()
                .find(|(_, branch)| branch.name == declared.name)
                .map_or(Phase::Existence, |(phase, _)| phase)
        }
        _ => Phase::Existence,
    }
}

/// The arrangement of a branch naming no subject of its own, beside one acting on an existing row
/// the input names: it is sent for a row that branch could act on, so the guard under test is the
/// only thing that refuses it. `None` where no sibling acts on such a row.
///
/// A list of references (`related_list`, beyond10x/ess#761) is arranged the same way: an identity
/// no row carries is answered before the related rows are read, so a refusal sent for no row would
/// be answered by the not-found branch instead.
pub(super) fn beside_acting(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Option<Result<Setup, RefusalCause>> {
    beside_acting_on(ir, command, outcome, actors, distinction, None)
        .map(|arranged| arranged.map(|(setup, _)| setup))
}

/// [`beside_acting`], the row the sibling acts on steered past the refusals of `steer` where one is
/// given ([`steered_subject`]), and what the arrangement left in that row.
fn beside_acting_on(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    steer: Option<&Steer<'_>>,
) -> Option<Result<(Setup, Addressed), RefusalCause>> {
    let (sibling, named) = acting(command)?;
    let entity = sibling.subject.as_ref()?.entity.clone();
    let steered = steer
        .and_then(|steer| steered_subject(ir, sibling, actors, distinction, steer))
        .or_else(|| parted_subject(ir, command, sibling, actors, distinction));
    let arranged = match steered {
        Some(steered) => super::related::arrange(ir, sibling, actors, distinction, steered),
        None => prepare_in(ir, sibling, actors, None, distinction),
    };
    Some(arranged.and_then(|arranged| {
        let instance = arranged.instance.ok_or_else(unarranged)?;
        let addressed = Addressed {
            entity,
            state: arranged.before.clone(),
            settled: arranged.settled.clone(),
        };
        // A complete input-guarded or related-row refusal (ess/34) reads the row back
        // unchanged, so the state and fields it was left in are kept for its snapshot
        // (`story:every-witness-reads-back-its-outcome-effect`); every other branch keeps
        // what it had.
        let complete = super::guarded_complete(outcome);
        Ok((
            Setup {
                steps: arranged.steps,
                source: arranged.source,
                bound: BTreeMap::from([(named.to_owned(), instance)]),
                before: arranged.before.filter(|_| complete),
                settled: if complete {
                    arranged.settled
                } else {
                    BTreeMap::new()
                },
                ..Setup::none()
            },
            addressed,
        ))
    }))
}

/// The first branch of the command acting on an existing row the input names, and that input.
fn acting(command: &ResolvedCommand) -> Option<(&ResolvedOutcome, &str)> {
    command
        .outcomes
        .iter()
        .find_map(|outcome| match &outcome.subject.as_ref()?.instance {
            ResolvedInstance::Supplied { field } if outcome.replays.is_none() => {
                Some((outcome, field.name.as_str()))
            }
            _ => None,
        })
}

/// Whether `outcome` is the `exists: false` branch.
fn is_absent(outcome: &ResolvedOutcome) -> bool {
    matches!(
        outcome.condition,
        ResolvedCondition::Related {
            test: ResolvedRelatedTest::Absent,
            ..
        }
    )
}

/// Whether `outcome` creates the row its own `exists: false` guard reads: `when_related: {via:
/// input.f, exists: false}` on a `creates:` of the entity `f` names, whose new identity is `f`
/// (story:a-creating-branchs-scenario-sends-every-row-it-creates-under-an-identity-of-its-own).
///
/// The guard is then the creation's own existence test, as `existing_instance:` beside it is. A
/// row such a branch creates for an arrangement is created under the arrangement's own identity
/// ([`drive`]), never under the one identity no row carries, which every such row would share.
pub(super) fn creates_if_absent(outcome: &ResolvedOutcome) -> bool {
    let ResolvedCondition::Related {
        via: via @ ResolvedRelatedVia::Input { .. },
        entity,
        test: ResolvedRelatedTest::Absent,
        also,
        ..
    } = &outcome.condition
    else {
        return false;
    };
    also.is_empty()
        && outcome.subject.as_ref().is_some_and(|subject| {
            subject.effect == ResolvedEffect::Creates && &subject.entity == entity
        })
        && super::existence::identity_input(outcome) == Some(via.field())
}

/// One run of a branch of a command reading a related row as an arranging act — a driver bringing
/// its subject into existence or along its lifecycle for another scenario: the related row the
/// branch needs arranged first, under a block of its own, and the input pointed at it, or at an
/// identity no row carries where the branch is the `exists: false` one.
///
/// `input`, where the caller chose it, is sent as it is but for the field `via` names; otherwise
/// one is searched for. `arranging` names the entities whose rows are being arranged around this
/// run, the entity it creates or moves included: a related row of one of them would arrange itself
/// again, so the run stops there and the caller tries its next creator.
///
/// `distinction` is the caller's: the input searched for and the related row arranged are that
/// witness's, so a further instance created through this command carries an identity and a related
/// row of its own rather than the plain instance's.
///
/// `known` are the steps the caller ran to arrange what `bound` names: an owner they create and
/// file no row of the related entity under is one a `cardinality: one` relation still admits a row
/// under (beyond10x/ess#271, [`super::holds_none`]).
// One argument per thing an arranging run is told, and the witness it is for.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    input: Option<&BTreeMap<String, Node>>,
    arranging: &[&EntityHandle],
) -> Result<super::Invocation, RefusalCause> {
    // A stored reference is read from the row being driven, which [`stored::step`] is given.
    if stored::field(driver.command).is_some() {
        return Err(unarranged());
    }
    if several(driver.command) {
        return drive_several(
            ir,
            driver,
            instance,
            actors,
            distinction,
            (bound, known),
            input,
            arranging,
        );
    }
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let field = via.field();
    let names_subject = driver.outcome.subject.as_ref().is_some_and(|subject| {
        matches!(&subject.instance, ResolvedInstance::Supplied { field: named } if named.name == field)
    });
    // A related row bound to the row a search is advancing — the incident a review is filed under,
    // while the incident is arranged — is decided on that row as the steps so far leave it
    // (beyond10x/ess#553). A chosen input naming a held row by the identity it was created under
    // reads that row too: the row beside the one an arrangement searches for, which a predicate
    // compares with this row's field ([`beside_compared`]). It is sent as the literal identity the
    // input holds, so the row this run creates holds that value where a comparison reads it.
    if !names_subject && !is_absent(driver.outcome) {
        let row = match bound.get(field) {
            Some(named) => subject_fact::held(ir, entity, named),
            None => input
                .and_then(|chosen| chosen.get(field))
                .and_then(|value| subject_fact::held_identified(ir, entity, value)),
        };
        if let Some(row) = row {
            return on_held(
                ir,
                driver,
                instance,
                actors,
                distinction,
                bound,
                input,
                &row,
            );
        }
    }
    // Below `ess/20` a related row of an entity already being arranged stops the run, before
    // any branch is looked at, as it always did: a document without an `ess/20` construct
    // synthesizes the suite it did (beyond10x/ess#229, adversary pass 2).
    if names_subject || bound.contains_key(field) || (!nests(ir) && arranging.contains(&entity)) {
        return Err(unarranged());
    }
    // From `ess/20`, a missing row arranges nothing, so the `exists: false` branch is sent
    // whatever is being arranged around it: no row of `entity` is created, and nothing recurses.
    if is_absent(driver.outcome) {
        let input = match input {
            Some(chosen) => {
                let mut chosen = chosen.clone();
                let fresh = fresh_identity(ir, driver.command, field, Some(&chosen))?;
                chosen.insert(field.to_owned(), fresh);
                chosen
            }
            None => without_row(ir, driver.command, entity, field, distinction)?,
        };
        // A creation guarded on its own row's absence creates that row, so the row is created
        // under this arrangement's own identity, as any creating driver's row is: two rows of
        // one scenario never share the identity no row carries
        // (story:a-creating-branchs-scenario-sends-every-row-it-creates-under-an-identity-of-its-own).
        let input = if creates_if_absent(driver.outcome) {
            super::own_identity(ir, driver, distinction, input)
        } else {
            input
        };
        return Ok(super::invoke_with(
            ir, driver, instance, actors, bound, &input,
        ));
    }
    // A related row of an entity already being arranged — the mover that brings a candidate to
    // `Accepted` reading a parent candidate — is arranged one level deep, where it rests in its
    // initial state, and never searched for along its lifecycle (beyond10x/ess#229, adversary pass
    // 1).
    // Reached from `ess/20` only: below it the run stopped above.
    if arranging.contains(&entity) {
        // Where no row one level deep selects the branch — the row would need a related row of
        // its own again — an Optional reference the branch is answered without is left out
        // (ess/22, beyond10x/ess#304): no row is read, so none is arranged.
        return nested(
            ir,
            driver,
            instance,
            actors,
            distinction,
            bound,
            input,
            arranging,
        )
        .or_else(|cause| {
            without_reference(ir, driver, instance, actors, distinction, bound, input).ok_or(cause)
        });
    }
    // An owner the caller already bound for a link input — the one `created_owned` arranged for the
    // subject this run creates — is the owner the run is sent naming: the related row is arranged
    // against it, never against a second owner that would replace it (beyond10x/ess#271).
    searched(
        ir,
        driver,
        instance,
        actors,
        distinction,
        (bound, known),
        (input, &BTreeMap::new()),
        arranging,
    )
    .map(|(invocation, _)| invocation)
}

/// [`drive`] with `input` chosen and the related row steered toward the values it holds: the
/// fields other than the one the guard reads are the arrangement's decision, as a struct identity
/// is (beyond10x/ess#521), so a guard comparing the row with one of them — `revision !=
/// input.revision` — is searched to the side `driver`'s branch needs on the value the run sends.
///
/// The existence family's creation sent for one identity: the input it sends is fixed before the
/// related row is arranged, and the plain search arranges a row of its own distinction, which a
/// compared field of the chosen input need not match. Refused where [`drive_sharing`] is, and
/// for a stored reference, a command reading several rows and an entity `arranging` names: those
/// are [`drive`]'s own, and this is only a second try after it.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive_toward(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    input: &BTreeMap<String, Node>,
    arranging: &[&EntityHandle],
) -> Result<super::Invocation, RefusalCause> {
    if stored::field(driver.command).is_some() || several(driver.command) {
        return Err(unarranged());
    }
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let field = via.field();
    let names_subject = driver.outcome.subject.as_ref().is_some_and(|subject| {
        matches!(&subject.instance, ResolvedInstance::Supplied { field: named } if named.name == field)
    });
    if names_subject
        || bound.contains_key(field)
        || is_absent(driver.outcome)
        || arranging.contains(&entity)
    {
        return Err(unarranged());
    }
    let mut fixed = input.clone();
    fixed.remove(field);
    searched(
        ir,
        driver,
        None,
        actors,
        distinction,
        (bound, known),
        (Some(input), &fixed),
        arranging,
    )
    .map(|(invocation, _)| invocation)
}

/// Every row beside the driven one that reads the chosen input and leaves the branch to answer
/// for another, arranged again for that input at the block it held ([`row_for`]), where one such
/// row is found.
fn resteer_beside(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    (focus_field, actors, distinction): (&str, &BTreeMap<QualifiedName, ActorRef>, Distinction),
    chosen: &BTreeMap<String, Node>,
    others: &mut [Beside<'_>],
) {
    let besides = rows(driver.command)
        .into_iter()
        .filter(|(other, _)| other.field() != focus_field)
        .map(|(other, _)| other.field())
        .collect::<Vec<_>>();
    for other in others {
        let leaves = |row: &Arrangement| {
            leaves_to(
                ir,
                (driver.command, driver.outcome),
                (other.via.field(), other.entity, row),
                Some(chosen),
            )
            .is_ok_and(|truth| truth == Truth::True)
        };
        if !other.reads_input(ir, driver.command) || leaves(&other.row) {
            continue;
        }
        let Some(index) = besides.iter().position(|field| *field == other.via.field()) else {
            continue;
        };
        let at = block_start(BESIDE_DRIVEN + index, distinction);
        if let Some(row) = row_for(
            ir,
            (driver.command, driver.outcome),
            (other.via, other.entity),
            actors,
            (at, chosen),
        ) {
            other.row = row;
        }
    }
}

thread_local! {
    /// The setup runs arranged as their branch's own scenario open on this thread, innermost
    /// last ([`own_opening`]).
    static OWN_OPEN: RefCell<Vec<(*const EssIr, QualifiedName, String)>> =
        const { RefCell::new(Vec::new()) };
    /// How many setup runs were arranged as their own scenario on this thread, how many strict
    /// searches of a run reading several rows ran, and the most arrangements as an own scenario
    /// open at once ([`own_scenario_work`]).
    static OWN_WORK: std::cell::Cell<(u64, u64, usize)> =
        const { std::cell::Cell::new((0, 0, 0)) };
    /// How many own-scenario arrangements carrying chosen values were built, how many setup runs
    /// with chosen values were stopped by the nesting bound, and how many own-scenario
    /// arrangements carrying chosen values were asked for ([`own_overlay_work`]).
    static OWN_OVERLAY_WORK: std::cell::Cell<(u64, u64, u64)> =
        const { std::cell::Cell::new((0, 0, 0)) };
    /// How many input lists a row search whose input fields the arrangement fixed built for a
    /// row, and how many inputs of them it tried there ([`fixed_input_work`]).
    static FIXED_TRIED: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
    /// How many times a row beside was checked on this thread for whether it leaves the branch
    /// under test to answer an input, rather than answered from memory ([`beside_checks`]).
    static BESIDE_CHECKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// How many strict searches of a run reading several rows on this thread found no row beside,
    /// and how many of them searched for the rows rather than answered from memory
    /// ([`strict_beside_refusals`]).
    static STRICT_REFUSED: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
    /// How many runs with their Optional references left out were driven on this thread
    /// ([`drive_left_out`], [`left_out_runs`]).
    static LEFT_OUT_DRIVEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `run` returns, and how many runs of a command reading several rows were driven on this
/// thread while it ran with their Optional references left out ([`drive_left_out`]).
pub(super) fn left_out_runs<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = LEFT_OUT_DRIVEN.with(std::cell::Cell::get);
    let out = run();
    (out, LEFT_OUT_DRIVEN.with(std::cell::Cell::get) - before)
}

/// The count of [`LEFT_OUT_DRIVEN`] on this thread.
pub(super) fn taken_left_out_driven() -> u64 {
    LEFT_OUT_DRIVEN.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`LEFT_OUT_DRIVEN`] on this thread.
pub(super) fn add_left_out_driven(more: u64) {
    LEFT_OUT_DRIVEN.with(|count| count.set(count.get() + more));
}

/// What `run` returns, how many strict searches of a run reading several rows found no row beside
/// on this thread while it ran, and how many of them searched for the rows rather than answered
/// from memory ([`STRICT_REFUSED`], [`BesideRefusals`]).
pub(super) fn strict_beside_refusals<R>(run: impl FnOnce() -> R) -> (R, (u64, u64)) {
    let before = STRICT_REFUSED.with(std::cell::Cell::get);
    let out = run();
    let after = STRICT_REFUSED.with(std::cell::Cell::get);
    (out, (after.0 - before.0, after.1 - before.1))
}

/// The strict searches that found no row beside, and those of them searched, on this thread
/// ([`STRICT_REFUSED`]).
pub(super) fn taken_strict_refused() -> (u64, u64) {
    STRICT_REFUSED.with(std::cell::Cell::get)
}

/// Adds `more` to the counts of [`STRICT_REFUSED`] on this thread.
pub(super) fn add_strict_refused(more: (u64, u64)) {
    STRICT_REFUSED.with(|it| {
        let (refused, searched) = it.get();
        it.set((refused + more.0, searched + more.1));
    });
}

/// The strict searches of a run reading several rows that found no row beside
/// ([`drive_several_strict`]), kept for the model remembered innermost: the refusal and how many
/// searches for a row beside the search cut.
///
/// The rows beside are searched before the input is read: [`beside_row`] reads the model, the
/// command and branch, the row's field and entity, the actors, the witness's distinction and what
/// the thread holds open, and none of the input, the instance driven, the bound rows or the steps
/// before. A creator a row-set refusal's arrangement steers toward a row tries hundreds of inputs,
/// and every run of a mover over a row a stored-row search advances drives the command again with
/// the row searched being the only difference, while the rows beside are refused for the same
/// reason every time. A downstream specification spent about a third of its synthesis repeating
/// those refusals.
///
/// Of the rows held for the runs advancing them ([`subject_fact::holding`]), the key names those
/// of an entity that owns another ([`subject_fact::held_owners_key`]): a search reads a held row
/// through the owner of a row it arranges, and a refusal that read any other held row is not kept
/// ([`subject_fact::held_unowning`]).
#[derive(Default)]
pub(super) struct BesideRefusals {
    refused: RefCell<BTreeMap<super::memo_key::Key, (RefusalCause, usize)>>,
}

/// The key a strict search's refusal is kept under ([`BesideRefusals`]), and the memory it is
/// kept in; `None` for a command the model does not declare as such (one projected onto fewer
/// rows, or with references left out), a model not remembered, and a thread on which every
/// creation is made afresh ([`super::created_memo::unkept`]).
fn beside_refusals(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Option<(std::rc::Rc<BesideRefusals>, super::memo_key::Key)> {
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
    if super::created_memo::is_unkept() {
        return None;
    }
    let kept = super::made::kept(ir, "strict beside refusals", BesideRefusals::default)?;
    let key = super::memo_key::of(format_args!(
        "{}|{outcome}|{:?}|{actors}|{distinction:?}|{}|{:?}|{}|{}|{}|{:?}",
        driver.command.name,
        driver.effect,
        subject_fact::held_owners_key(ir),
        super::earlier_runs::captured(),
        crate::witness::under_test_read_key(),
        open_key(),
        super::dropped_key(),
        super::threads::Context::current(),
        actors = super::memo_key::Actors(actors),
    ));
    Some((kept, key))
}

/// The refusal kept under `memory`'s key ([`beside_refusals`]), the searches for a row beside it
/// cut counted again.
fn kept_refusal(
    memory: Option<&(std::rc::Rc<BesideRefusals>, super::memo_key::Key)>,
) -> Option<RefusalCause> {
    let (cause, cut) = memory.and_then(|(kept, key)| kept.refused.borrow().get(key).cloned())?;
    add_cuts(cut);
    add_strict_refused((1, 0));
    Some(cause)
}

/// `cause`, a strict search's refusal at a row beside, kept under `memory`'s key unless the search
/// asked for a held row the key does not name. `first` is the cut count and
/// [`subject_fact::held_unowning`] as the search began.
fn keep_refusal(
    memory: Option<(std::rc::Rc<BesideRefusals>, super::memo_key::Key)>,
    first: (usize, u64),
    cause: RefusalCause,
) -> RefusalCause {
    add_strict_refused((1, 1));
    if let Some((kept, key)) = memory {
        if subject_fact::held_unowning() == first.1 {
            kept.refused
                .borrow_mut()
                .insert(key, (cause.clone(), cuts().saturating_sub(first.0)));
        }
    }
    cause
}

/// What `run` returns, and how many times a row beside was checked on this thread while it ran
/// for whether it leaves the branch under test to answer an input ([`BESIDE_CHECKS`]).
pub(super) fn beside_checks<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = BESIDE_CHECKS.with(std::cell::Cell::get);
    let out = run();
    (out, BESIDE_CHECKS.with(std::cell::Cell::get) - before)
}

/// The count of [`BESIDE_CHECKS`] on this thread.
pub(super) fn taken_beside_checks() -> u64 {
    BESIDE_CHECKS.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`BESIDE_CHECKS`] on this thread.
pub(super) fn add_beside_checks(more: u64) {
    BESIDE_CHECKS.with(|count| count.set(count.get() + more));
}

/// What `run` returns, how many input lists row searches whose input fields the arrangement fixed
/// built for a row on this thread while it ran, and how many inputs they tried ([`FIXED_TRIED`]).
pub(super) fn fixed_input_work<R>(run: impl FnOnce() -> R) -> (R, (u64, u64)) {
    let before = FIXED_TRIED.with(std::cell::Cell::get);
    let out = run();
    let after = FIXED_TRIED.with(std::cell::Cell::get);
    (out, (after.0 - before.0, after.1 - before.1))
}

/// The input lists built and the inputs tried on a row by searches whose input fields the
/// arrangement fixed, on this thread ([`FIXED_TRIED`]).
pub(super) fn taken_fixed_tried() -> (u64, u64) {
    FIXED_TRIED.with(std::cell::Cell::get)
}

/// Adds `more`, the input lists built and the inputs tried, to [`FIXED_TRIED`] on this thread.
pub(super) fn add_fixed_tried(more: (u64, u64)) {
    FIXED_TRIED.with(|work| {
        let (searched, tried) = work.get();
        work.set((searched + more.0, tried + more.1));
    });
}

/// What `run` returns, how many own-scenario arrangements carrying chosen values were built on
/// this thread while it ran, how many setup runs with chosen values reached the fallback after
/// the strict search failed and were stopped by [`OWN_NESTING`], and how many own-scenario
/// arrangements carrying chosen values were asked for.
pub(super) fn own_overlay_work<R>(run: impl FnOnce() -> R) -> (R, (u64, u64, u64)) {
    let before = OWN_OVERLAY_WORK.with(std::cell::Cell::get);
    let out = run();
    let after = OWN_OVERLAY_WORK.with(std::cell::Cell::get);
    (
        out,
        (after.0 - before.0, after.1 - before.1, after.2 - before.2),
    )
}

/// Counts own-scenario arrangements with chosen values built (`built`), chosen-values runs
/// stopped by the nesting bound (`stopped`) and own-scenario arrangements with chosen values asked
/// for (`asked`).
fn overlay_worked(built: u64, stopped: u64, asked: u64) {
    OWN_OVERLAY_WORK.with(|work| {
        let (b, s, a) = work.get();
        work.set((b + built, s + stopped, a + asked));
    });
}

/// How many arrangements of setup runs as their own scenario ([`as_own_scenario`]) may already be
/// open on this thread when the fallback is asked; at that depth it is not taken, and the strict
/// search's refusal is the answer, as it was before the fallback existed.
///
/// The bound keeps the fallback's work finite. Every arrangement as an own scenario is made at a
/// distinction of its own, derived from the caller's, so no two are equal and no memory finds one
/// again: on a chain of creators each reading two related rows, each level owning the next, an
/// unbounded fallback grows the suite about 3 times per level and the work about 15 times (user CPU
/// at depth 1 to 4: 0.035, 0.236, 2.09 and 33.2 s; depth 5 did not end in 540 s). Nested at most 1
/// level the same chain takes 0.04 to 1.1 s at depth 1 to 8, 2 levels 0.04 to 10.7 s, 3 levels
/// 14.6 s at depth 4. Follow-up: the own-scenario arrangement is numbered so that equal
/// arrangements are found again, after which the bound can go.
const OWN_NESTING: usize = 1;

/// How many arrangements of setup runs as their own scenario are open on this thread.
fn own_depth() -> usize {
    OWN_OPEN.with(|open| open.borrow().len())
}

/// What `run` returns, how many setup runs were arranged as their branch's own scenario on this
/// thread while it ran, how many strict searches of a run reading several rows ran, and the most
/// such arrangements open at once.
pub(super) fn own_scenario_work<R>(run: impl FnOnce() -> R) -> (R, (u64, u64, usize)) {
    let (arranged, strict, deepest) = OWN_WORK.with(|work| {
        let held = work.get();
        work.set((held.0, held.1, 0));
        held
    });
    let out = run();
    let (arranged_after, strict_after, deepest_after) = OWN_WORK.with(|work| {
        let after = work.get();
        work.set((after.0, after.1, after.2.max(deepest)));
        after
    });
    (
        out,
        (
            arranged_after - arranged,
            strict_after - strict,
            deepest_after,
        ),
    )
}

/// Counts arrangements as own scenarios (`arranged`) and strict searches (`strict`).
fn own_worked(arranged: u64, strict: u64) {
    let open = own_depth();
    OWN_WORK.with(|work| {
        let (a, s, deepest) = work.get();
        work.set((a + arranged, s + strict, deepest.max(open)));
    });
}

/// One setup run arranged as its branch's own scenario, open until dropped ([`own_opening`]).
struct OwnOpened;

impl Drop for OwnOpened {
    fn drop(&mut self) {
        OWN_OPEN.with(|open| {
            open.borrow_mut().pop();
        });
    }
}

/// Opens the arrangement of `driver`'s run as its own scenario ([`as_own_scenario`]), or `None`
/// where that same arrangement is already open further up: its own scenario's rows would need
/// the row it is creating, and the arrangement would never end.
fn own_opening(ir: &EssIr, driver: &super::Driver<'_>) -> Option<OwnOpened> {
    OWN_OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let run = (
            std::ptr::from_ref(ir),
            driver.command.name.clone(),
            driver.outcome.name.to_string(),
        );
        if open.contains(&run) {
            return None;
        }
        open.push(run);
        Some(OwnOpened)
    })
}

/// [`drive`] on a command reading several rows (beyond10x/ess#283): [`drive_several_strict`],
/// and where that finds no run for a creating branch, the run arranged as the branch's own
/// scenario is ([`as_own_scenario`]), nested at most [`OWN_NESTING`] deep. A row beside whose guard
/// reads the input holds for no input but some, and a link of the row the creation is filed under
/// compared with the input naming another row needs both rows under one owner. The strict search
/// admits neither, and the branch's own scenario arranges both. Then the run with its Optional
/// references left out ([`drive_left_out`]), and last, where the caller chose the input and a
/// guard over a row tests the input's presence, the strict search with such rows beside arranged
/// for that input ([`BesideFor::Chosen`]). Where all
/// fail, the strict search's refusal is the answer, so every run the strict search finds, and
/// every refusal it gives, stays as it was.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
fn drive_several(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    input: Option<&BTreeMap<String, Node>>,
    arranging: &[&EntityHandle],
) -> Result<super::Invocation, RefusalCause> {
    let strict = drive_several_strict(
        ir,
        driver,
        instance,
        actors,
        distinction,
        (bound, known),
        (input, BesideFor::EveryInput),
        arranging,
    );
    match strict {
        Err(cause)
            if instance.is_none()
                && known.is_empty()
                && own_depth() < OWN_NESTING
                && own_scenario_applies(driver, bound, arranging) =>
        {
            as_own_scenario(ir, driver, actors, distinction, (bound, input)).map_err(|_| cause)
        }
        // A run with chosen values the nesting bound stops: the strict search's refusal stands.
        Err(cause)
            if instance.is_none()
                && input.is_some()
                && known.is_empty()
                && own_depth() >= OWN_NESTING
                && own_scenario_applies(driver, bound, arranging) =>
        {
            overlay_worked(0, 1, 0);
            Err(cause)
        }
        other => other,
    }
    .or_else(|cause| {
        drive_left_out(
            ir,
            driver,
            instance,
            actors,
            distinction,
            (bound, known),
            input,
            arranging,
        )
        .map_err(|_| cause)
    })
    .or_else(|cause| {
        let Some(chosen) = input.filter(|_| {
            rows(driver.command)
                .into_iter()
                .any(|(via, entity)| tests_input_presence(ir, driver.command, (via, entity)))
        }) else {
            return Err(cause);
        };
        drive_several_strict(
            ir,
            driver,
            instance,
            actors,
            distinction,
            (bound, known),
            (input, BesideFor::Chosen(chosen)),
            arranging,
        )
        .map_err(|_| cause)
    })
}

/// Which input a row [`drive_several_strict`] arranges beside the driven one leaves the branch to
/// answer.
#[derive(Clone, Copy)]
enum BesideFor<'i> {
    /// Every input ([`beside_row`]): the row is searched before anything the caller chose is
    /// read, and a refusal there is kept for every input ([`BesideRefusals`]).
    EveryInput,
    /// The input the caller chose ([`row_for`]), for a row whose guards test whether the input
    /// holds a field ([`tests_input_presence`]); every other row for every input, as
    /// [`Self::EveryInput`]. Without an input such a test is unknown, not false
    /// ([`subject_fact`]'s `observed_presence`), so no row may leave the branch to answer every
    /// input while one leaves it to answer the input sent: a folder guarded on the tenant, absent
    /// matching absent, created under the tenant the send carries. Tried last, where every other
    /// route of [`drive_several`] found no run, so every run they find stays as it was.
    Chosen(&'i BTreeMap<String, Node>),
}

impl BesideFor<'_> {
    /// A row of `entity`, which `via` of `driver`'s command names, that leaves its branch to
    /// answer the inputs this names, arranged at the further witness `at`.
    fn row(
        self,
        ir: &EssIr,
        driver: &super::Driver<'_>,
        (via, entity): (&ResolvedRelatedVia, &EntityHandle),
        actors: &BTreeMap<QualifiedName, ActorRef>,
        at: usize,
    ) -> Option<Arrangement> {
        let branch = (driver.command, driver.outcome);
        match self {
            Self::Chosen(chosen) if tests_input_presence(ir, driver.command, (via, entity)) => {
                row_for(ir, branch, (via, entity), actors, (at, chosen))
            }
            _ => beside_row(ir, branch, (via, entity), actors, (at, true)),
        }
    }
}

/// Whether a guard of `command` over the row `via` names tests whether the input holds a field
/// (`defined(input.tenant)`), which only a chosen input decides.
fn tests_input_presence(
    ir: &EssIr,
    command: &ResolvedCommand,
    (via, entity): (&ResolvedRelatedVia, &EntityHandle),
) -> bool {
    !subject_fact::input_presence(ir, entity, &predicates_over(command, via.field())).is_empty()
}

/// [`drive_several`] where neither the strict search nor the branch's own scenario found a run:
/// the run sent with every `Optional` input reference the branch reads no row through left out
/// ([`without_optional_references`]), which reads no row there and selects no `when_related`
/// branch over it, as the branch's own scenario is sent where no arrangement with a row for every
/// reference stands ([`optional_left_out`]). Refused where the branch reads every such reference,
/// where the caller bound one or chose a value for one, and where no row is read once they are
/// left out.
///
/// A row beside whose guard compares it with the input (`delegate != input.poster`) holds for no
/// input but some, so the strict search finds none, and the branch's own scenario is nested at
/// most [`OWN_NESTING`] deep: a note arranged for a later run, posted on a board whose creator
/// reads a row of its own beside another, was refused as reached by no input, though a note
/// posted with no grant needs neither.
///
/// A chosen input is sent as it is ([`drive`]), so a run sent without a reference the caller chose
/// a value for is not the caller's run. A row-set refusal's arrangement steers a creator with one
/// chosen input after another, each naming such a reference: every one of them drove the run
/// again without it after the strict search and the own scenario refused, and on a downstream
/// specification those runs took about three quarters of the synthesis and found nothing.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
fn drive_left_out(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    input: Option<&BTreeMap<String, Node>>,
    arranging: &[&EntityHandle],
) -> Result<super::Invocation, RefusalCause> {
    let left = optional_references(driver.command, driver.outcome);
    if left.iter().any(|field| bound.contains_key(*field)) {
        return Err(unarranged());
    }
    let chose_one = |chosen: &BTreeMap<String, Node>| {
        left.iter()
            .any(|field| chosen.get(*field).is_some_and(|value| *value != Node::Null))
    };
    if input.is_some_and(chose_one) {
        return Err(unarranged());
    }
    let reduced =
        without_optional_references(driver.command, driver.outcome).ok_or_else(unarranged)?;
    if rows(&reduced).is_empty() {
        return Err(unarranged());
    }
    let chosen = input.map(|chosen| {
        let mut chosen = chosen.clone();
        chosen.retain(|field, _| !left.contains(&field.as_str()));
        chosen
    });
    let around = super::Driver {
        command: &reduced,
        outcome: kept(&reduced, driver.outcome)?,
        effect: driver.effect,
    };
    LEFT_OUT_DRIVEN.with(|driven| driven.set(driven.get() + 1));
    drive(
        ir,
        &around,
        instance,
        actors,
        distinction,
        (bound, known),
        chosen.as_ref(),
        arranging,
    )
}

/// Whether a setup run of `driver` may be arranged as its own scenario: a creating branch,
/// every row it reads named by an input the caller has not bound, of an entity no arrangement
/// around the run is already arranging.
fn own_scenario_applies(
    driver: &super::Driver<'_>,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    arranging: &[&EntityHandle],
) -> bool {
    matches!(driver.effect, ResolvedEffect::Creates)
        && rows(driver.command).into_iter().all(|(via, entity)| {
            matches!(via, ResolvedRelatedVia::Input { .. })
                && !bound.contains_key(via.field())
                && !arranging.contains(&entity)
        })
}

/// The run of `driver` arranged as its own scenario is ([`arranged`]), at the caller's
/// `distinction`: the rows the arrangement names joined to `bound`, its steps first, then the
/// send of the input it chose. Refused where the same arrangement is already open
/// ([`own_opening`]) or names a row through a field `bound` already binds.
///
/// Built once per model and context, and answered from memory when asked again
/// ([`super::created_memo::own_arranged`]); a chosen value no branch of the command reads is
/// left out of what is remembered and sent as chosen, and a chosen value of a field naming a row
/// the command's guards read is not passed on at all ([`arranged_chosen`]).
fn as_own_scenario(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, chosen): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        Option<&BTreeMap<String, Node>>,
    ),
) -> Result<super::Invocation, RefusalCause> {
    let _open = own_opening(ir, driver).ok_or_else(unarranged)?;
    own_worked(1, 0);
    let carries = chosen.is_some_and(|chosen| !chosen.is_empty());
    if carries {
        overlay_worked(0, 0, 1);
    }
    let chosen = chosen.map(|chosen| arranged_chosen(driver.command, chosen));
    let chosen = chosen.as_ref();
    let arranged = super::created_memo::own_arranged(
        ir,
        driver,
        actors,
        distinction,
        (bound, chosen),
        || {
            if carries {
                overlay_worked(1, 0, 0);
            }
            own_built(ir, driver, actors, distinction, (bound, chosen))
        },
    )?;
    Ok(own_sent(ir, driver, actors, arranged))
}

/// Of the values a caller chose for the run of `command` arranged as its own scenario, the ones
/// the arrangement reads: every one but those of a field naming a row the command's guards read.
/// The arrangement names those rows itself and sends their identities there, whatever was chosen
/// ([`arranged_at_on`]); a single row is arranged without the chosen values at all
/// ([`arranged_choosing`]). A creator reading four rows, searched for by every run that needs one
/// of its rows, was asked with hundreds of choices differing only in those identities, and each
/// built the same arrangement again ([`super::created_memo::own_arranged`]).
fn arranged_chosen(
    command: &ResolvedCommand,
    chosen: &BTreeMap<String, Node>,
) -> BTreeMap<String, Node> {
    let named = vias(command);
    chosen
        .iter()
        .filter(|(field, _)| !named.iter().any(|(via, _)| via == field))
        .map(|(field, value)| (field.clone(), value.clone()))
        .collect()
}

/// The run of `driver` arranged as its own scenario, up to its send: the steps arranging it,
/// the constructs they depend on, the rows its input names by field, and the input it is sent
/// ([`as_own_scenario`]).
#[derive(Clone)]
pub(super) struct OwnArranged {
    steps: Vec<super::ScenarioStep>,
    source: BTreeSet<crate::scenario::EssSemanticRef>,
    pub(super) bound: BTreeMap<String, crate::scenario::InstanceName>,
    pub(super) input: BTreeMap<String, Node>,
}

/// The run of `driver` arranged as its own scenario, built up to its send ([`as_own_scenario`]).
fn own_built(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, chosen): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        Option<&BTreeMap<String, Node>>,
    ),
) -> Result<OwnArranged, RefusalCause> {
    let models = super::caller::InvocationModels::plain(ir);
    let (setup, input, _) = arranged_choosing(
        &models,
        driver.command,
        driver.outcome,
        actors,
        distinction,
        None,
        chosen,
    )?;
    let mut bound = bound.clone();
    for (field, named) in &setup.bound {
        if bound.insert(field.clone(), named.clone()).is_some() {
            return Err(unarranged());
        }
    }
    Ok(OwnArranged {
        steps: setup.steps,
        source: setup.source,
        bound,
        input,
    })
}

/// The arranged run of `driver` as its own scenario, its send appended ([`as_own_scenario`]).
fn own_sent(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    arranged: OwnArranged,
) -> super::Invocation {
    let mut invocation =
        super::invoke_with(ir, driver, None, actors, &arranged.bound, &arranged.input);
    let mut steps = arranged.steps;
    steps.append(&mut invocation.steps);
    invocation.steps = steps;
    invocation.source.extend(arranged.source);
    invocation
}

/// [`drive`] on a command reading several rows (beyond10x/ess#283): the run driven around one of
/// them, every other row arranged beside it first so that nothing answering before the driven
/// branch can hold there, whatever the input, or for the input the caller chose where `beside`
/// says so ([`BesideFor`]).
///
/// A row beside whose search reached a row beside already being searched for ([`opening`]) is one
/// whose creation needs, somewhere along it, the row it is creating (beyond10x/ess#474): an
/// Optional input reference to it is left out ([`leaving_out`]), so no row is read there, and a
/// required one stops the run. The run nearest the cycle with an Optional reference on it is the
/// one that leaves it out, as the cut search's failure reaches each run in turn on its way up.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
fn drive_several_strict(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    (input, beside): (Option<&BTreeMap<String, Node>>, BesideFor<'_>),
    arranging: &[&EntityHandle],
) -> Result<super::Invocation, RefusalCause> {
    own_worked(0, 1);
    let (via, _) = focus(ir, driver.command, driver.outcome).ok_or_else(unarranged)?;
    let projected = projection(driver.command, via.field());
    kept(&projected, driver.outcome)?;
    // The rows beside every input are searched before anything the caller chose is read: a
    // refusal there is the same for every input, row driven and bound row ([`BesideRefusals`]).
    // Rows for the chosen input are not kept.
    let memory = match beside {
        BesideFor::EveryInput => beside_refusals(ir, driver, actors, distinction),
        BesideFor::Chosen(_) => None,
    };
    if let Some(cause) = kept_refusal(memory.as_ref()) {
        return Err(cause);
    }
    let first = (cuts(), subject_fact::held_unowning());
    let mut others = Vec::new();
    let mut left: Vec<&str> = Vec::new();
    for (index, (other, entity)) in rows(driver.command)
        .into_iter()
        .filter(|(other, _)| other.field() != via.field())
        .enumerate()
    {
        if index >= 4 {
            return Err(unarranged());
        }
        let at = block_start(BESIDE_DRIVEN + index, distinction);
        let before = cuts();
        match beside.row(ir, driver, (other, entity), actors, at) {
            Some(row) => others.push(Beside {
                via: other,
                entity,
                row,
            }),
            None if cuts() > before
                && matches!(other, ResolvedRelatedVia::Input { .. })
                && other.type_ref().is_optional() =>
            {
                left.push(other.field());
            }
            None => {
                let cause = beside_refused((driver.command, driver.outcome), (other, entity));
                return Err(keep_refusal(memory, first, cause));
            }
        }
    }
    // A row beside that leaves the branch to answer for no input but the ones its own search
    // tried, sent beside a chosen input it refuses: arranged again for that input, at the block
    // it held, where one such row is found ([`row_for`]).
    if let Some(chosen) = input {
        resteer_beside(
            ir,
            driver,
            (via.field(), actors, distinction),
            chosen,
            &mut others,
        );
    }
    let mut bound = bound.clone();
    if left.iter().any(|field| bound.contains_key(*field)) {
        return Err(unarranged());
    }
    for other in &others {
        if bound.contains_key(other.via.field()) {
            return Err(unarranged());
        }
        bound.insert(other.via.field().to_owned(), other.row.instance.clone());
    }
    // A predicate over the driven row comparing a field with the input naming a row beside
    // (`region_id != input.region_id`) is decided here on an input the send then replaces with
    // that row's identity: the run is left to the branch's own scenario, which steers the driven
    // row toward the row beside ([`arranged_at_on`]).
    if !beside_compared(ir, &projected, via.field(), &others, &BTreeMap::new()).is_empty() {
        return Err(unarranged());
    }
    // ess/28: a branch over several rows at once is decided on the rows arranged beside.
    let projected = decided_beside(ir, &projected, driver.outcome, &others);
    let reduced = (!left.is_empty()).then(|| leaving_out(&projected, &left));
    let command = reduced.as_ref().unwrap_or(&projected);
    let without = input.filter(|_| !left.is_empty()).map(|chosen| {
        let mut chosen = chosen.clone();
        chosen.retain(|field, _| !left.contains(&field.as_str()));
        chosen
    });
    let chosen = without.as_ref().or(input);
    let around = super::Driver {
        command,
        outcome: kept(command, driver.outcome)?,
        effect: driver.effect,
    };
    let mut invocation = drive(
        ir,
        &around,
        instance,
        actors,
        distinction,
        (&bound, known),
        chosen,
        arranging,
    )?;
    let mut steps = Vec::new();
    for other in others {
        steps.extend(other.row.steps);
        invocation.source.extend(other.row.source);
        invocation.source.insert(entity_ref(other.entity));
    }
    steps.append(&mut invocation.steps);
    invocation.steps = steps;
    Ok(invocation)
}

/// [`drive`] for a creating branch an aggregate view's rows are created through, where rows given
/// one value of the input the guard reads share one related row (beyond10x/ess#272): the run, and
/// the related row it arranged — its steps already the run's — for [`drive_on`] to send a later
/// row against. Refused where [`drive`] would not search for the row: a branch sent naming its
/// own subject or a bound row through the guard's input, the `exists: false` branch, and a related
/// row of an entity `arranging` names.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive_sharing(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    input: &BTreeMap<String, Node>,
    arranging: &[&EntityHandle],
) -> Result<(super::Invocation, Arrangement), RefusalCause> {
    // The aggregate arranges one related row itself; the rows beside it are not its to arrange
    // (beyond10x/ess#283).
    if several(driver.command) {
        return Err(unarranged());
    }
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let names_subject = driver.outcome.subject.as_ref().is_some_and(|subject| {
        matches!(&subject.instance, ResolvedInstance::Supplied { field: named } if named.name == via.field())
    });
    if names_subject
        || bound.contains_key(via.field())
        || is_absent(driver.outcome)
        || arranging.contains(&entity)
    {
        return Err(unarranged());
    }
    searched(
        ir,
        driver,
        None,
        actors,
        distinction,
        (bound, known),
        (Some(input), &BTreeMap::new()),
        arranging,
    )
}

/// The tail of [`drive`]: the related row searched for and arranged, the run sent naming it, and
/// that row with its steps moved into the run's. `fixed` steers the row as [`with_row`] takes it:
/// empty but for [`drive_toward`].
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
fn searched(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    (input, fixed): (Option<&BTreeMap<String, Node>>, &BTreeMap<String, Node>),
    arranging: &[&EntityHandle],
) -> Result<(super::Invocation, Arrangement), RefusalCause> {
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let field = via.field();
    let pins = pins(ir, driver.command, driver.outcome, entity, instance, bound);
    let (mut row, _, input) = with_row(
        ir,
        driver.command,
        driver.outcome,
        entity,
        actors,
        (DRIVEN, distinction, arranging),
        input,
        None,
        None,
        (&pins, known, fixed),
    )?;
    let owners = subject_fact::bind_pinned(
        ir,
        driver.command,
        driver.outcome,
        entity,
        actors,
        &mut row,
        &input,
        &pins,
    )?;
    let mut bound = bound.clone();
    bound.extend(owners);
    bound.insert(field.to_owned(), row.instance.clone());
    let mut invocation = super::invoke_with(ir, driver, instance, actors, &bound, &input);
    let mut steps = std::mem::take(&mut row.steps);
    steps.append(&mut invocation.steps);
    invocation.steps = steps.into();
    invocation.source.extend(row.source.iter().cloned());
    Ok((invocation, row))
}

/// [`drive`] on a related row the caller arranged itself, holding values it chose — an aggregate
/// view's row copying its group key from the row its guard reads (beyond10x/ess#272): `input` sent
/// as it is but for the field the guard reads, which names `row`. Refused where that row, crossed
/// with `input`, does not select `driver`'s branch, rather than sent for a branch it does not reach.
/// The row's own steps are the caller's to run, before this one.
pub(super) fn drive_on(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    row: &Arrangement,
    input: &BTreeMap<String, Node>,
) -> Result<super::Invocation, RefusalCause> {
    if several(driver.command) {
        return Err(unarranged());
    }
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let field = via.field();
    let selected = selects(ir, driver.command, entity, Some(row), input)?;
    if selected.is_none_or(|branch| branch.name != driver.outcome.name) {
        return Err(RefusalCause::GuardUnsatisfiable {
            predicate: format!(
                "the row of `{}` the arrangement named for `input.{field}` of `{}` does not \
                 select `{}`",
                entity.name(),
                driver.command.name,
                driver.outcome.name
            ),
            tried: 1,
            cut: 0,
        });
    }
    let mut bound = bound.clone();
    bound.insert(field.to_owned(), row.instance.clone());
    Ok(super::invoke_with(ir, driver, None, actors, &bound, input))
}

/// [`drive`] on a related row the caller arranged itself, as the steps so far leave it: an input searched
/// for that selects `driver`'s branch on `row`, sent with `bound`, which names `row` through the
/// guard's input (ess/28, beyond10x/ess#564: a view read through a reference is witnessed on rows the
/// scenario points at the referenced rows it arranged).
pub(super) fn drive_held(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    row: &Arrangement,
) -> Result<super::Invocation, RefusalCause> {
    on_held(ir, driver, None, actors, distinction, bound, None, row)
}

/// [`drive`] where the related row is of an entity `arranging` already names: one level deep, a
/// fresh row where its lifecycle starts, and the run sent only where that row selects its branch.
///
/// A row searched for along its lifecycle would be moved by the same commands that are arranging
/// the outer row, and could need a related row of its own again, without end; the initial state
/// needs no move. Inside that nested row's own arrangement the entity is named twice, and a
/// further related row of it is refused, naming why. Where the fresh row does not select the
/// branch — "accept only below an accepted parent" — the refusal says so: the row the guard needs
/// is one this bound does not arrange.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
fn nested(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    chosen: Option<&BTreeMap<String, Node>>,
    arranging: &[&EntityHandle],
) -> Result<super::Invocation, RefusalCause> {
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let field = via.field();
    let refused = |why: &str, tried: usize| RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "a related row of `{}` for `input.{field}` of `{}`, inside an arrangement of `{}`: \
             {why}",
            entity.name(),
            driver.command.name,
            entity.name()
        ),
        tried,
        cut: 0,
    };
    if arranging.iter().filter(|held| **held == entity).count() > 1 {
        return Err(refused(
            "already nested once; a related row of an entity being arranged is arranged one \
             level deep only",
            0,
        ));
    }
    let chain: Vec<&EntityHandle> = arranging.iter().copied().chain([entity]).collect();
    let row = row_at(ir, entity, actors, block_start(NESTED, distinction), &chain)
        .ok_or_else(|| refused("no row of it can be created where its lifecycle starts", 0))?;
    let inputs = if let Some(chosen) = chosen {
        vec![chosen.clone()]
    } else {
        let predicates = predicates(driver.command);
        let grounded = subject_fact::grounded(ir, entity, &row.settled, &predicates);
        let mut searched: Vec<&Predicate> = driver
            .command
            .outcomes
            .iter()
            .filter_map(input_guard)
            .collect();
        searched.extend(grounded.iter());
        candidates(ir, driver.command, &searched, distinction).map_err(RefusalCause::NoWitness)?
    };
    let tried = inputs.len();
    let input = inputs
        .into_iter()
        .find(|input| {
            selects(ir, driver.command, entity, Some(&row), input)
                .ok()
                .flatten()
                .is_some_and(|branch| branch.name == driver.outcome.name)
        })
        .ok_or_else(|| {
            refused(
                &format!(
                    "a fresh row in state `{}` does not select `{}`, and a row in any other state \
                     would be moved by the arrangement it is nested in",
                    row.state, driver.outcome.name
                ),
                tried,
            )
        })?;
    let mut bound = bound.clone();
    bound.insert(field.to_owned(), row.instance.clone());
    let mut invocation = super::invoke_with(ir, driver, instance, actors, &bound, &input);
    let mut steps = row.steps;
    steps.append(&mut invocation.steps);
    invocation.steps = steps.into();
    invocation.source.extend(row.source);
    Ok(invocation)
}

/// [`drive`] where the input the guards read is bound to a row a search is advancing
/// ([`subject_fact::held`], beyond10x/ess#553): no row is arranged, and the run is sent only with an
/// input on which that row, as the steps so far leave it, selects the branch.
// One argument per thing an arranging run is told, as [`drive`] takes them.
#[allow(clippy::too_many_arguments)]
fn on_held(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    chosen: Option<&BTreeMap<String, Node>>,
    row: &Arrangement,
) -> Result<super::Invocation, RefusalCause> {
    let (via, entity) = read(driver.command).ok_or_else(unarranged)?;
    let inputs = held_inputs(ir, driver.command, entity, row, chosen, distinction)?;
    let tried = inputs.len();
    let picks = row_picks(ir, driver.command, entity, row);
    let input = inputs
        .into_iter()
        .find(|input| {
            chooses(
                ir,
                driver.command,
                driver.outcome,
                entity,
                (row, picks.as_deref()),
                input,
            )
        })
        .ok_or_else(|| RefusalCause::GuardUnsatisfiable {
            predicate: format!(
                "the row of `{}` the arrangement is advancing, named by `input.{}` of `{}`, does \
                 not select `{}` as the steps so far leave it",
                entity.name(),
                via.field(),
                driver.command.name,
                driver.outcome.name
            ),
            tried,
            cut: 0,
        })?;
    // A command reading several rows (beyond10x/ess#283) refuses a missing one at step 4 by its own
    // `exists: false` branch, which [`selects`] reads over the held row alone: each other row the
    // chosen input names is arranged first, at a block of its own, and the input names it
    // ([`row_for`]). `AddCard` pointed at a board for the read of a kept reference was sent a job
    // no step created.
    let mut bound = bound.clone();
    let mut before: Vec<super::ScenarioStep> = Vec::new();
    let mut source = BTreeSet::new();
    if several(driver.command) {
        let others: Vec<_> = rows(driver.command)
            .into_iter()
            .filter(|(other, _)| {
                other.field() != via.field()
                    && !bound.contains_key(other.field())
                    && matches!(other, ResolvedRelatedVia::Input { .. })
                    && input
                        .get(other.field())
                        .is_some_and(|sent| !matches!(sent, Node::Null))
            })
            .collect();
        for (index, (other, of)) in others.into_iter().enumerate() {
            let at = block_start(BESIDE_DRIVEN + index, distinction);
            let row = row_for(
                ir,
                (driver.command, driver.outcome),
                (other, of),
                actors,
                (at, &input),
            )
            .ok_or_else(unarranged)?;
            bound.insert(other.field().to_owned(), row.instance.clone());
            before.extend(row.steps.iter().cloned());
            source.extend(row.source);
        }
    }
    let mut invocation = super::invoke_with(ir, driver, instance, actors, &bound, &input);
    before.append(&mut invocation.steps);
    invocation.steps = before;
    invocation.source.extend(source);
    Ok(invocation)
}

/// The inputs a run deciding its related guards on the arranged `row` is tried with: the caller's,
/// where it chose one, or those its input guards and the predicates grounded on `row` ask for.
fn held_inputs(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    row: &Arrangement,
    chosen: Option<&BTreeMap<String, Node>>,
    distinction: Distinction,
) -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
    if let Some(chosen) = chosen {
        return Ok(vec![chosen.clone()]);
    }
    let predicates = predicates(command);
    let grounded = subject_fact::grounded(ir, entity, &row.settled, &predicates);
    let mut searched: Vec<&Predicate> = command.outcomes.iter().filter_map(input_guard).collect();
    searched.extend(grounded.iter());
    candidates(ir, command, &searched, distinction).map_err(RefusalCause::NoWitness)
}

/// [`drive`] with the Optional input reference the command's related guards read left out (ess/22,
/// beyond10x/ess#304), where that selects the branch: no row is read, so none is arranged. `None`
/// for a required reference, a related branch, and a branch the absent reference does not select —
/// with the caller's input as it is but for the reference, where the caller chose one.
fn without_reference(
    ir: &EssIr,
    driver: &super::Driver<'_>,
    instance: Option<&crate::scenario::InstanceName>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    chosen: Option<&BTreeMap<String, Node>>,
) -> Option<super::Invocation> {
    let (ResolvedRelatedVia::Input { field, .. }, _) = read(driver.command)? else {
        return None;
    };
    if !optional(driver.command) {
        return None;
    }
    let input = match chosen {
        Some(chosen) => {
            let mut chosen = chosen.clone();
            chosen.remove(field);
            selects_absent(ir, driver.command, &chosen)
                .ok()
                .flatten()
                .is_some_and(|branch| branch.name == driver.outcome.name)
                .then_some(chosen)?
        }
        None => absent_input(ir, driver.command, driver.outcome, distinction).ok()?,
    };
    Some(super::invoke_with(
        ir, driver, instance, actors, bound, &input,
    ))
}

/// The link inputs over rows of `entity` ([`subject_fact::link_pins`]) the send of `outcome`
/// already names an arranged owner through: `bound`, and the field the branch names its subject
/// by, where `instance` is that subject — the one `super::supply` sends before anything `bound`
/// says (beyond10x/ess#271).
fn pins(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    instance: Option<&crate::scenario::InstanceName>,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
) -> BTreeMap<String, crate::scenario::InstanceName> {
    let mut held = bound.clone();
    if let (Some(subject), Some(instance)) = (&outcome.subject, instance) {
        if let ResolvedInstance::Supplied { field } = &subject.instance {
            held.insert(field.name.clone(), instance.clone());
        }
    }
    subject_fact::link_pins(ir, command, entity, &held)
}

/// A row of the related entity where its lifecycle starts, under the further witness `at`, inside
/// an arrangement of `arranging`.
fn row_at(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
    arranging: &[&EntityHandle],
) -> Option<Arrangement> {
    let initial = ir.entity(entity).lifecycle.initial.clone();
    if arranging.is_empty() {
        return super::first_kept::arranged_first(
            ir,
            entity,
            std::slice::from_ref(&initial),
            actors,
            Distinction::further(at),
        )
        .ok();
    }
    arrange_first(
        ir,
        entity,
        std::slice::from_ref(&initial),
        actors,
        Distinction::further(at),
        arranging,
    )
    .ok()
}

/// The setup and input that reach `outcome` of a command reading a related row: the branch's own
/// subject arranged as for any branch, the related row (or its absence) arranged ahead of it with a
/// decoy either side, and the input pointed at the row — or at an identity no row carries.
///
/// Refused where no row and input the search tries select the branch, and where the branch's own
/// arrangement already binds the input `via` names, which then names two rows at once — but for
/// the row the creation is owned by, which is arranged once, as the related row
/// ([`owner_is_related`]).
/// Every further related row `outcome`'s own predicate is witnessed on, one per connective child:
/// for a conjunction, each conjunct refuted alone with every other held, where the command answers
/// with another branch; for a disjunction — the predicate's, or one among its conjuncts — each
/// disjunct held alone with every other refuted and the remaining conjuncts held, where it answers
/// with this branch. One row on each side of the whole predicate shows only that *some* child is
/// read; these show each one is (the rule `when_subject` follows, beyond10x/ess#155 and #204).
///
/// After them, the far side of every counter limit the predicate compares a stored counter of the
/// related row with (beyond10x/ess#226, [`subject_fact::limit_goals`]): the nearest row a run holds
/// short of the limit, answered by whichever branch the command takes there. The branch's own
/// witness is the first row the search reaches that holds the predicate, which for a counter moved
/// toward its limit is the nearest row at or past it; so a target whose limit is off by one either
/// way fails. Each goal is paired with what it is ([`subject_fact::Further`]).
pub(super) fn boundary_goals(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Vec<(Goal, subject_fact::Further)> {
    let ResolvedCondition::Related {
        test: ResolvedRelatedTest::Holds { predicate },
        ..
    } = &outcome.condition
    else {
        return Vec::new();
    };
    let conjuncts: Vec<&Predicate> = match predicate {
        Predicate::All(children) => children.iter().collect(),
        other => vec![other],
    };
    let mut goals = Vec::new();
    if conjuncts.len() >= 2 {
        goals.extend(isolating(&conjuncts, false));
    }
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
        if disjuncts.len() < 2 {
            continue;
        }
        for (refuted, mut held) in isolating(&disjuncts.iter().collect::<Vec<_>>(), true) {
            held.extend(rest.iter().cloned());
            goals.push((refuted, held));
        }
    }
    // A goal is read under three-valued comparison: one no row and input can meet keeps its
    // place, so every later goal keeps its distinction, and is never searched.
    let mut goals: Vec<(Goal, subject_fact::Further)> = goals
        .into_iter()
        .map(|goal| match three_valued(&goal) {
            Some(read) => (read, subject_fact::Further::Plain),
            None => (goal, subject_fact::Further::Unknowable),
        })
        .collect();
    if let Some((_, entity)) = focus(ir, command, outcome) {
        let counters = subject_fact::counters(ir, entity);
        for (goal, kind) in subject_fact::limit_goals(&counters, predicate, false) {
            if !goals.iter().any(|(known, _)| known == &goal) {
                goals.push((goal, kind));
            }
        }
    }
    goals
}

/// `goal` as a row and input can meet it under three-valued comparison, where a path a goal
/// leaves absent makes every comparison reading it `Unknown`: `None` where a predicate it holds is
/// `Unknown` on every row and input meeting the rest, so nothing meets it; otherwise the goal
/// with each predicate it refutes that is `Unknown` there, which is never true and so already
/// reads as the goal says, replaced by `defined()` of every other path that predicate reads.
/// `not defined(input.tenant)` held alone in
/// `{any: [not defined(input.tenant), tenant != input.tenant]}` leaves `tenant != input.tenant`
/// `Unknown`, not false: the goal is the input left out on a row that holds a `tenant`, the one row
/// on which a target filling the absent input from the row answers otherwise (adversary pass on
/// beyond10x/ess#521's absent-input story).
fn three_valued((falses, trues): &Goal) -> Option<Goal> {
    let mut absent = BTreeSet::new();
    for predicate in falses {
        forced_absent(predicate, false, &mut absent);
    }
    for predicate in trues {
        forced_absent(predicate, true, &mut absent);
    }
    if absent.is_empty() {
        return Some((falses.clone(), trues.clone()));
    }
    if trues
        .iter()
        .any(|predicate| unknown_when_absent(predicate, &absent))
    {
        return None;
    }
    let (unknown, falses): (Vec<&Predicate>, Vec<&Predicate>) = falses
        .iter()
        .partition(|predicate| unknown_when_absent(predicate, &absent));
    let mut trues = trues.clone();
    for path in unknown.iter().flat_map(|predicate| predicate.fact_paths()) {
        let present = Predicate::Defined(path.clone());
        if !gone(path, &absent) && !trues.contains(&present) {
            trues.push(present);
        }
    }
    Some((falses.into_iter().cloned().collect(), trues))
}

/// Whether `path`, or a path it lies under, is one of `absent`.
fn gone(path: &FactPath, absent: &BTreeSet<FactPath>) -> bool {
    let segments = path.segments();
    (1..=segments.len()).any(|end| absent.contains(&FactPath::from_segments(&segments[..end])))
}

/// Every path `predicate` reading as `holds` says leaves absent: `defined(x)` false, and through
/// `not`, the children of an `all` held and of an `any` refuted.
fn forced_absent(predicate: &Predicate, holds: bool, absent: &mut BTreeSet<FactPath>) {
    match predicate {
        Predicate::Defined(path) if !holds => {
            absent.insert(path.clone());
        }
        Predicate::Not(inner) => forced_absent(inner, !holds, absent),
        Predicate::All(children) if holds => {
            for child in children {
                forced_absent(child, holds, absent);
            }
        }
        Predicate::Any(children) if !holds => {
            for child in children {
                forced_absent(child, holds, absent);
            }
        }
        _ => {}
    }
}

/// Whether `predicate` is `Unknown` wherever every path of `absent` is: a leaf reading a value
/// at or under one of them, or the negation of one. Connectives answer `false`, which only ever
/// keeps a goal searched.
fn unknown_when_absent(predicate: &Predicate, absent: &BTreeSet<FactPath>) -> bool {
    use ess_primitives::predicate::Operand;
    let gone = |path: &FactPath| gone(path, absent);
    match predicate {
        Predicate::Not(inner) => unknown_when_absent(inner, absent),
        Predicate::Compare { left, right, .. } => [left, right]
            .into_iter()
            .any(|operand| matches!(operand, Operand::Fact(path) if gone(path))),
        Predicate::Truthy(path)
        | Predicate::AnyOf { path, .. }
        | Predicate::NoneOf { path, .. }
        | Predicate::FoldMatch { path, .. } => gone(path),
        _ => false,
    }
}

/// How [`describe_goal`] starts, so a refusal beside the branch's standing scenario is worded as
/// one about a row of its related guard.
pub(super) const RELATED_BOUNDARY: &str = "a related row on which ";

/// A boundary no arrangement reached, as a refusal states it.
pub(super) fn describe_goal(refuted: &[Predicate], held: &[Predicate]) -> String {
    let list = |predicates: &[Predicate]| {
        predicates
            .iter()
            .map(|predicate| format!("`{predicate}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{RELATED_BOUNDARY}{} is false and {} is true",
        list(refuted),
        if held.is_empty() {
            "nothing else".to_owned()
        } else {
            list(held)
        }
    )
}

/// One goal per child: that child `alone` (true for a disjunct, false for a conjunct), every other
/// the opposite.
fn isolating(children: &[&Predicate], alone: bool) -> Vec<Goal> {
    (0..children.len())
        .map(|index| {
            let (mut falses, mut trues) = (Vec::new(), Vec::new());
            for (other, child) in children.iter().enumerate() {
                if (other == index) == alone {
                    trues.push((*child).clone());
                } else {
                    falses.push((*child).clone());
                }
            }
            (falses, trues)
        })
        .collect()
}

/// [`prepare_at_in`] for a further witness: the subject arranged at `distinction`, the related row in the
/// scenario's own block at that witness's place, and — where `goal` names one — the row searched
/// for until every predicate of the goal reads as it says, crossed with the input sent.
pub(super) fn prepare_at_in(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    goal: Option<&Goal>,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    arranged(models, command, outcome, actors, distinction, goal)
        .map(|(setup, input, _)| (setup, input))
}

/// [`arranged_at`], on a command reading several related rows (beyond10x/ess#283) around the row
/// `outcome`'s own guard reads — or the one `goal` is a boundary of — with every other row
// arranged beside it so that nothing answering before `outcome` is selected there by the input sent
/// ([`Around`]), and, for a refusal over a row, the overlaps the precedence order decides sent first
/// ([`overlaps`]).
fn arranged(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    goal: Option<&Goal>,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    arranged_choosing(models, command, outcome, actors, distinction, goal, None)
}

/// [`arranged`] with the field values `chosen` entered as fixed input of the focus row's search,
/// where the command reads several rows.
fn arranged_choosing(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    goal: Option<&Goal>,
    chosen: Option<&BTreeMap<String, Node>>,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    if !several(command) {
        return arranged_at(models, command, outcome, actors, distinction, goal, None);
    }
    let ir = models.arrangement;
    let (via, _) = match goal {
        Some(goal) => goal_row(ir, command, goal),
        None => focus(ir, command, outcome),
    }
    .ok_or_else(unarranged)?;
    // A row read through the input that the command also addresses is arranged beside the focus
    // row apart from the subject, as two rows, and the input can name only one; where a predicate
    // over that row is declared first, it answers: refused ([`addressed_beside_an_earlier_predicate`]).
    if addressed_beside_an_earlier_predicate(command, outcome, via.field()) {
        return Err(unarranged());
    }
    let around = |via: &ResolvedRelatedVia| {
        arranged_around(
            models,
            (command, outcome),
            actors,
            (distinction, goal, chosen),
            via,
        )
    };
    // A row owned by the focus row's entity, beside it, is filed under an owner of its own, which a
    // guard comparing its link with the input naming the focus row reads apart from the focus row:
    // `bound` beside `other-board: board_id != input.board_id` needs the node filed under the board
    // the input names. Where the focus row finds nothing, that owned row is arranged as the focus,
    // under the owner row arranged beside it (beyond10x/ess#801).
    around(via)
        .or_else(|cause| {
            match goal
                .is_none()
                .then(|| owned_beside(ir, command, via))
                .flatten()
            {
                Some(owned) => around(owned).map_err(|_| cause),
                None => Err(cause),
            }
        })
        .or_else(|cause| {
            if goal.is_some() || chosen.is_some() {
                return Err(cause);
            }
            optional_left_out(models, command, outcome, actors, distinction).map_err(|_| cause)
        })
}

/// The Optional input references of `command`'s related guards, where `outcome` reads none of
/// them: the ones a run may leave out, so that no row is read there.
fn optional_references<'c>(
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Vec<&'c str> {
    let left: Vec<&str> = rows(command)
        .into_iter()
        .filter(|(via, _)| {
            matches!(via, ResolvedRelatedVia::Input { .. }) && via.type_ref().is_optional()
        })
        .map(|(via, _)| via.field())
        .collect();
    let reads = |field: &str| match &outcome.condition {
        ResolvedCondition::Related { via, also, .. } => {
            via.field() == field || also.iter().any(|row| row.via.field() == field)
        }
        _ => false,
    };
    if left.iter().any(|field| reads(field)) {
        return Vec::new();
    }
    left
}

/// `command` with every Optional input reference [`optional_references`] names left out
/// ([`leaving_out`]); `None` where it names none.
pub(super) fn without_optional_references(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Option<ResolvedCommand> {
    let left = optional_references(command, outcome);
    (!left.is_empty()).then(|| leaving_out(command, &left))
}

/// [`arranged_choosing`] where no arrangement with a row for every reference stood: the run sent
/// with every Optional input reference left out, which reads no row there and selects no
/// `when_related` branch over it, as the interpreter reads an absent Optional reference
/// (`interpret::execute::related_absent`, beyond10x/ess#304). The `when:` guards over those
/// references stay, so the input sent meets them with the references absent: weft's
/// `CreateSecret/created` in the `Account` scope, which a scope with a formation never reaches
/// because a formation of the account the input names is a second row no search arranges.
fn optional_left_out(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    let reduced = without_optional_references(command, outcome).ok_or_else(unarranged)?;
    if rows(&reduced).is_empty() {
        return Err(unarranged());
    }
    let own = kept(&reduced, outcome)?;
    arranged_choosing(models, &reduced, own, actors, distinction, None, None)
}

/// Of `command`'s rows other than the one `via` names, the first whose entity the entity of that
/// row owns.
fn owned_beside<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    via: &ResolvedRelatedVia,
) -> Option<&'c ResolvedRelatedVia> {
    let rows = rows(command);
    let (_, owner) = rows.iter().find(|(read, _)| read.field() == via.field())?;
    rows.iter()
        .find(|(other, entity)| {
            other.field() != via.field()
                && ir
                    .owner_of(entity)
                    .is_some_and(|owned| &owned.owner == *owner)
        })
        .map(|(other, _)| *other)
}

/// The tail of [`arranged_choosing`] around the row `via` names.
fn arranged_around(
    models: &super::caller::InvocationModels<'_>,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, goal, chosen): (Distinction, Option<&Goal>, Option<&BTreeMap<String, Node>>),
    via: &ResolvedRelatedVia,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    let ir = models.arrangement;
    let projected = projection(command, via.field());
    let own = kept(&projected, outcome)?;
    let mut others = beside(
        ir,
        (command, outcome),
        via.field(),
        actors,
        distinction,
        (BESIDE, false),
    )?;
    let (mut setup, input, lonely) = match arranged_beside(
        models,
        (command, outcome),
        (&projected, own),
        actors,
        (distinction, goal),
        (&others, false, chosen),
    ) {
        Ok(found) => found,
        // A row beside that holds for no input but the one it was arranged for: arranged again
        // for the input the first try chose ([`steered_beside`]).
        Err(cause) => steered_beside(
            models,
            (command, outcome),
            (&projected, own),
            actors,
            (distinction, goal),
            (&mut others, cause),
            chosen,
        )?,
    };
    if goal.is_none() {
        overlaps(
            models,
            command,
            outcome,
            actors,
            (distinction, via.field()),
            &mut setup,
            &input,
        )?;
    }
    Ok((setup, input, lonely))
}

/// [`arranged_at`] around the focus row of `projected`, the rows `others` arranged beside it, each
/// read by the input sent ([`Around`]): and, where `relaxed` is not set, every one of them leaves
/// `outcome` to answer for that input. Where it is, a row whose guards read the input is
/// admitted whatever input is chosen, for [`steered_beside`] to arrange for the input chosen.
fn arranged_beside(
    models: &super::caller::InvocationModels<'_>,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (projected, own): (&ResolvedCommand, &ResolvedOutcome),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, goal): (Distinction, Option<&Goal>),
    (others, relaxed, chosen): (&[Beside<'_>], bool, Option<&BTreeMap<String, Node>>),
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    let ir = models.arrangement;
    // ess/28: a branch over several rows at once is decided on the rows arranged beside.
    let projected = decided_beside(ir, projected, outcome, others);
    let own = kept(&projected, own)?;
    let answers: Vec<_> = others
        .iter()
        .map(|other| beside_answers(ir, (command, outcome), other))
        .collect();
    let around = Around {
        command,
        outcome,
        rows: others,
        relaxed,
        chosen,
        answers: &answers,
    };
    let (setup, input, lonely) = arranged_at(
        models,
        &projected,
        own,
        actors,
        distinction,
        goal,
        Some(around),
    )?;
    if !relaxed {
        for other in others {
            if !passes(ir, (command, outcome), other, &input)? {
                return Err(RefusalCause::GuardUnsatisfiable {
                    predicate: format!(
                        "a row of `{}` for `{}` of `{}` on which no branch over it is selected by \
                         the input that selects `{}`",
                        other.entity.name(),
                        other.via,
                        command.name,
                        outcome.name
                    ),
                    tried: 1,
                    cut: 0,
                });
            }
        }
    }
    Ok((setup, input, lonely))
}

/// [`arranged_beside`] where the rows beside, each arranged without an input, left no input of
/// which every one of them leaves `outcome` to answer: the creator of rows sent beside a second
/// row it guards on the same tenant, which no row of that tenant holds for every input. `cause`,
/// the refusal of that first try, is the answer where this finds nothing either.
///
/// An input is chosen admitting any row beside whose guards read it ([`Around::relaxed`]), and each
/// such row that does not leave `outcome` to answer for it is arranged again for it ([`row_for`]),
/// at the block it held. The rows then stand, and the arrangement is tried once more with every
/// one of them held to its answer.
fn steered_beside(
    models: &super::caller::InvocationModels<'_>,
    (command, outcome): (&ResolvedCommand, &ResolvedOutcome),
    (projected, own): (&ResolvedCommand, &ResolvedOutcome),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, goal): (Distinction, Option<&Goal>),
    (others, cause): (&mut [Beside<'_>], RefusalCause),
    chosen: Option<&BTreeMap<String, Node>>,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    let ir = models.arrangement;
    if !others.iter().any(|other| other.reads_input(ir, command)) {
        return Err(cause);
    }
    let Ok((_, input, _)) = arranged_beside(
        models,
        (command, outcome),
        (projected, own),
        actors,
        (distinction, goal),
        (&*others, true, chosen),
    ) else {
        return Err(cause);
    };
    for (index, other) in others.iter_mut().enumerate() {
        if !other.reads_input(ir, command) || passes(ir, (command, outcome), other, &input)? {
            continue;
        }
        let at = block_start(BESIDE + index, distinction);
        let Some(row) = row_for(
            ir,
            (command, outcome),
            (other.via, other.entity),
            actors,
            (at, &input),
        ) else {
            return Err(cause);
        };
        other.row = row;
    }
    arranged_beside(
        models,
        (command, outcome),
        (projected, own),
        actors,
        (distinction, goal),
        (&*others, false, chosen),
    )
    .map_err(|_| cause)
}

/// The quantifiers over a stored collection of the row `outcome`'s `when_related:` guard reads,
/// written as the author wrote them, that the row its scenario is arranged on does not witness
/// element by element (`subject_fact::unspread`, beyond10x/ess#240): the strict search found no
/// row and input that do, and the plain search it fell back to holds one entry. Empty where the
/// row witnesses them, the guard reads no such quantifier, or the branch is not arranged.
pub(super) fn unspread(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Vec<String> {
    let Some((_, entity)) = focus(ir, command, outcome) else {
        return Vec::new();
    };
    let predicates = predicates(command);
    if !routes(command, outcome)
        || is_absent(outcome)
        || !subject_fact::has_elementwise(ir, entity, &predicates)
    {
        return Vec::new();
    }
    let Ok((row, _, input)) = with_row(
        ir,
        command,
        outcome,
        entity,
        actors,
        (OWN, Distinction::PLAIN, &[]),
        None,
        None,
        None,
        (&BTreeMap::new(), &[], &BTreeMap::new()),
    ) else {
        return Vec::new();
    };
    if subject_fact::witnesses_elements(ir, command, entity, &predicates, &row, &input) {
        return Vec::new();
    }
    subject_fact::elementwise_guards(ir, entity, &predicates)
}

/// Whether `outcome`'s own scenario ([`prepare_at_in`]) copies a field from the row its guard reads and
/// arranges no second row the guard accepts holding another value there ([`companion`],
/// beyond10x/ess#270): a target copying from "a row the guard accepts" rather than the row named
/// is then not failed by it. The fields copied, where it is; else the copied fields whose type has
/// one value, which no second row can hold otherwise (beyond10x/ess#287); none for a branch copying
/// nothing from that row, without arranging anything.
pub(super) fn unaccompanied(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Vec<String> {
    let Some((via, entity)) = focus(ir, command, outcome) else {
        return Vec::new();
    };
    let copied = super::related::guarded_fields(ir, outcome, (via.field(), entity));
    if !routes(command, outcome) || is_absent(outcome) || copied.is_empty() {
        return Vec::new();
    }
    let lonely = arranged(
        &super::caller::InvocationModels::plain(ir),
        command,
        outcome,
        actors,
        Distinction::PLAIN,
        None,
    )
    .is_ok_and(|(_, _, lonely)| lonely);
    if lonely {
        return copied.into_iter().map(str::to_owned).collect();
    }
    // A field whose type has one value — the one row of a singleton entity a row references — is
    // held alike by every row, so no companion holds another value there (beyond10x/ess#287).
    let related = ir.entity(entity);
    copied
        .into_iter()
        .filter(|copied| {
            related
                .fields
                .iter()
                .chain([&related.identity])
                .find(|field| field.name == *copied)
                .is_some_and(|field| super::singleton::has_one_value(ir, &field.type_ref))
        })
        .map(str::to_owned)
        .collect()
}

/// Whether the command's related guards read through an Optional input (ess/22, beyond10x/ess#304),
/// so a request may leave the reference absent.
pub(super) fn optional(command: &ResolvedCommand) -> bool {
    // On a command reading several rows, every reference may be left absent only where each is
    // Optional (beyond10x/ess#283).
    let rows = rows(command);
    !rows.is_empty() && rows.iter().all(|(via, _)| via.type_ref().is_optional())
}

/// Which branch the command selects for this input with the Optional reference absent, if exactly
/// one does: no row is read and no `when_related` branch is selected, so only the branches that read
/// no related row answer — the first input-guarded refusal whose guard holds, else the one accepting
/// branch whose guard holds, else the default. Held state and the command's own identity are
/// answered before it, as for a present reference, and are not asked here.
fn selects_absent<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    input: &BTreeMap<String, Node>,
) -> Result<Option<&'c ResolvedOutcome>, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    let mut selected = Vec::new();
    for branch in command.outcomes.iter().filter(|branch| {
        !state_default(branch)
            && !matches!(
                branch.condition,
                ResolvedCondition::External { .. }
                    | ResolvedCondition::ExternalWhen { .. }
                    | ResolvedCondition::ExternalSubject { .. }
                    | ResolvedCondition::ExistingInstance
                    | ResolvedCondition::WrongState
                    | ResolvedCondition::Related { .. }
            )
    }) {
        if let Some(guard) = input_guard(branch) {
            if !decides(&facts, &[guard], true)? {
                continue;
            }
        }
        selected.push(branch);
    }
    if let Some(first) = answering_refusal(ir, command, &selected) {
        selected = vec![first];
    }
    Ok(match selected.as_slice() {
        [] => command.outcomes.iter().find(|branch| state_default(branch)),
        [only] => Some(*only),
        _ => None,
    })
}

/// An input that reaches `outcome` with the Optional reference the command's related guards read
/// left out (ess/22, beyond10x/ess#304). Refused for a command whose reference is required, and
/// where no candidate input reaches the branch without it.
pub(super) fn absent_input(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    distinction: Distinction,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    read(command)
        .filter(|(via, _)| optional(command) || matches!(via, ResolvedRelatedVia::Subject { .. }))
        .ok_or_else(unarranged)?;
    if matches!(outcome.condition, ResolvedCondition::Related { .. }) {
        return Err(unarranged());
    }
    // Every input guard of the command, as [`with_row`] searches with: an input-guarded refusal
    // beside the branch must be refuted by the input sent, which a search over the branch's own
    // guard alone does not look for (beyond10x/ess#304 adversary pass 1).
    let guards: Vec<&Predicate> = command.outcomes.iter().filter_map(input_guard).collect();
    for mut input in
        candidates(ir, command, &guards, distinction).map_err(RefusalCause::NoWitness)?
    {
        // Every reference left out: on a command reading several rows, each is Optional
        // ([`optional`], beyond10x/ess#283).
        // A reference named through a member of a struct input (ess/38, beyond10x/ess#640) is
        // left out at the first `Optional` on its route.
        for (via, _) in rows(command) {
            let field = via.field();
            let left_out = super::optional_prefixes(ir, command, field)
                .into_iter()
                .next()
                .unwrap_or_else(|| field.to_owned());
            super::set_at(&mut input, &left_out, None);
        }
        if selects_absent(ir, command, &input)?.is_some_and(|branch| branch.name == outcome.name) {
            return Ok(input);
        }
    }
    Err(unarranged())
}

/// Whether `outcome` is a branch an absent Optional reference selects (ess/22, beyond10x/ess#304):
/// its scenario then carries the absent witness ([`prepare_absent_in`]).
pub(super) fn absent_selects(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> bool {
    if several(command) {
        return routes(command, outcome) && absent_row(ir, command, outcome).is_some();
    }
    routes(command, outcome)
        && optional(command)
        && absent_input(ir, command, outcome, Distinction::PLAIN).is_ok()
}

/// On a command reading several rows (beyond10x/ess#283), the first Optional reference whose
/// absence — every other row arranged beside — selects `outcome`: the row its absent witness leaves
/// out.
fn absent_row<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Option<&'c ResolvedRelatedVia> {
    rows(command)
        .into_iter()
        .filter(|(via, _)| via.type_ref().is_optional())
        .find(|(via, _)| {
            let projected = projection(command, via.field());
            kept(&projected, outcome)
                .is_ok_and(|own| absent_input(ir, &projected, own, Distinction::PLAIN).is_ok())
        })
        .map(|(via, _)| via)
}

/// The setup and input of the absent witness for `outcome` (ess/22, beyond10x/ess#304): the
/// branch's own subject arranged at `distinction`, between two related rows each selecting a
/// present-related refusal where one is found, and the command sent with the Optional reference
/// left out. A target that treats absence as a missing row answers `exists: false`; one that reads
/// some row of the entity answers a refusal; neither answers `outcome`.
pub(super) fn prepare_absent_in(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    if stored::field(command).is_some() {
        return stored::absent_at(models, command, outcome, actors, distinction);
    }
    // Several rows (beyond10x/ess#283): the first Optional reference whose absence selects the
    // branch is left out, every other row arranged beside it.
    if several(command) {
        // Where no run leaves that one reference out with every other row beside it, a run with
        // every Optional reference left out ([`optional_left_out`]): `when:` guards holding a
        // scope to its references leave out several at once (weft's `CreateSecret`, 2026-11-26).
        return absent_beside(models, command, outcome, actors, distinction).or_else(|cause| {
            optional_left_out(models, command, outcome, actors, distinction)
                .map(|(setup, input, _)| (setup, input))
                .map_err(|_| cause)
        });
    }
    absent_at(models, command, outcome, actors, distinction, &[])
}

/// [`prepare_absent_in`] on a command reading several rows: the first Optional reference whose
/// absence selects the branch left out, every other row arranged beside it.
fn absent_beside(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    let ir = models.arrangement;
    let via = absent_row(ir, command, outcome).ok_or_else(unarranged)?;
    let projected = projection(command, via.field());
    let own = kept(&projected, outcome)?;
    let others = beside(
        ir,
        (command, outcome),
        via.field(),
        actors,
        distinction,
        (BESIDE, false),
    )?;
    let (setup, input) = absent_at(models, &projected, own, actors, distinction, &others)?;
    for other in &others {
        if !passes(ir, (command, outcome), other, &input)? {
            return Err(unarranged());
        }
    }
    Ok((setup, input))
}

/// The tail of [`prepare_absent_in`], with the rows `others` names arranged beside the reference
/// left out ([`beside`]).
fn absent_at(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    others: &[Beside<'_>],
) -> Result<(Setup, BTreeMap<String, Node>), RefusalCause> {
    let ir = models.arrangement;
    let (via, entity) = read(command).ok_or_else(unarranged)?;
    let field = via.field();
    let input = absent_input(ir, command, outcome, distinction)?;
    let mut setup = own_arrangement(
        ir,
        command,
        outcome,
        actors,
        distinction,
        (field, entity),
        others,
    )?;
    if setup.bound.contains_key(field) {
        return Err(unarranged());
    }
    place_beside(ir, outcome, &mut setup, others);
    let mut steps = Vec::new();
    if !super::singleton::is_singleton(ir, entity) {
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
    prepend_beside(&mut setup, others);
    Ok((setup, input))
}

/// The branch of `command` the precedence plan answers before `outcome` that refuses wherever the
/// subject's stored link differs from `input.<field>`: a `when_subject:` predicate without an input
/// guard that is `<link> != input.<field>`, or a disjunction holding one. `account_id !=
/// input.account_id` beside a `when_related:` read through `input.account_id`: the related row is
/// arranged apart from the subject, so the send naming it is answered by that refusal first.
fn subject_link_refuses<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
    field: &str,
) -> Option<&'c ResolvedOutcome> {
    fn differs(predicate: &Predicate, field: &str) -> bool {
        match predicate {
            Predicate::Compare {
                left: ess_primitives::predicate::Operand::Fact(left),
                op: ess_primitives::predicate::CompareOp::Ne,
                right: ess_primitives::predicate::Operand::Fact(right),
                ..
            } => [(left, right), (right, left)]
                .into_iter()
                .any(|(link, sent)| {
                    link.segments().len() == 1
                        && link.namespace() != ess_domain::command::subject_fact::INPUT_NAMESPACE
                        && sent.segments().len() == 2
                        && sent.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
                        && sent.segments()[1] == field
                }),
            Predicate::Any(children) => children.iter().any(|child| differs(child, field)),
            _ => false,
        }
    }
    super::precedence::answers_before(ir.format(), command, outcome)
        .into_iter()
        .find(|first| {
            matches!(
                &first.condition,
                ResolvedCondition::SubjectPredicate { predicate, input: None }
                    if differs(predicate, field)
            )
        })
}

/// The inputs a branch of `command` answered before `outcome` compares with the subject's stored
/// `link`, refusing wherever they differ: `<link> != input.<field>` in a `when_subject:` predicate
/// without an input guard, alone or as a disjunct. A send reaching `outcome` names, in each of
/// them, the row the subject's link names.
pub(super) fn compared_with_link(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    link: &str,
) -> BTreeSet<String> {
    link_comparisons(ir, command, outcome)
        .into_iter()
        .filter(|(stored, _)| stored == link)
        .map(|(_, sent)| sent)
        .collect()
}

/// The stored field of `outcome`'s addressed subject that names an `entity` row and that a branch
/// answered before `outcome` compares with `input.<field>`, refusing wherever they differ: the
/// row `input.<field>` names is then the one that link names, wherever `outcome` answers.
fn linked_through<'c>(
    ir: &'c EssIr,
    command: &'c ResolvedCommand,
    outcome: &'c ResolvedOutcome,
    (field, entity): (&str, &EntityHandle),
) -> Option<&'c str> {
    let subject = outcome
        .subject
        .as_ref()
        .or_else(|| acting(command).and_then(|(acts, _)| acts.subject.as_ref()))?;
    let identity = &ir.entity(entity).identity.type_ref;
    let comparisons = link_comparisons(ir, command, outcome);
    ir.entity(&subject.entity)
        .fields
        .iter()
        .find(|held| {
            held.type_ref == *identity
                && comparisons.contains(&(held.name.clone(), field.to_owned()))
        })
        .map(|held| held.name.as_str())
}

/// Each stored link and input a branch of `command` answered before `outcome` compares, refusing
/// wherever they differ ([`compared_with_link`]), as `(link, input)`.
fn link_comparisons(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> BTreeSet<(String, String)> {
    fn compared(predicate: &Predicate, found: &mut BTreeSet<(String, String)>) {
        match predicate {
            Predicate::Compare {
                left: ess_primitives::predicate::Operand::Fact(left),
                op: ess_primitives::predicate::CompareOp::Ne,
                right: ess_primitives::predicate::Operand::Fact(right),
                ..
            } => {
                for (stored, sent) in [(left, right), (right, left)] {
                    if stored.segments().len() == 1
                        && stored.namespace() != ess_domain::command::subject_fact::INPUT_NAMESPACE
                        && sent.segments().len() == 2
                        && sent.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
                    {
                        found.insert((stored.segments()[0].clone(), sent.segments()[1].clone()));
                    }
                }
            }
            Predicate::Any(children) => {
                for child in children {
                    compared(child, found);
                }
            }
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    for first in super::precedence::answers_before(ir.format(), command, outcome) {
        if let ResolvedCondition::SubjectPredicate {
            predicate,
            input: None,
        } = &first.condition
        {
            compared(predicate, &mut found);
        }
    }
    found
}

/// [`prepare_at_in`], and whether the scenario is [`unaccompanied`].
///
/// Under the one rule (`ess/27`) the addressed row's `when_subject:` refusals answer at step 3,
/// before any related row is read, so a branch arranged here is sent only where none of them is
/// selected. The plain arrangement of the addressed row is kept where it refutes every one of them.
/// Where one holds there, or is not decided, the row is arranged as the subject-fact family arranges
/// the command's accepting branch, and the input fields those refusals read are sent as that
/// arrangement chose them ([`steered_subject`]). Where a refusal still holds, the branch is refused
/// naming it, never written with a send the refusal answers: `MovePointer/moved` beside `moved-since:
/// target != input.expected` was sent `expected` other than the stored `target`.
fn arranged_at(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    goal: Option<&Goal>,
    around: Option<Around<'_>>,
) -> Result<(Setup, BTreeMap<String, Node>, bool), RefusalCause> {
    let ir = models.arrangement;
    if stored::field(command).is_some() {
        return stored::arranged_at(models, command, outcome, actors, distinction, goal);
    }
    let mut refusals = subject_refusals(ir, command, outcome);
    // A refusal comparing the subject's stored link with the input the related row is read
    // through is met by the arrangement itself, which sends the row the link names (0.99.7).
    if read(command).is_some_and(|(via, entity)| {
        linked_through(ir, command, outcome, (via.field(), entity)).is_some()
    }) {
        refusals.retain(|refusal| {
            !matches!(
                &refusal.condition,
                ResolvedCondition::SubjectPredicate { predicate, input: None }
                    if compares_a_link(predicate)
            )
        });
    }
    let plain = arranged_at_on(
        models,
        command,
        outcome,
        actors,
        (distinction, goal),
        around,
        None,
    );
    if refusals.is_empty() {
        return plain.map(|(found, _)| found);
    }
    let ((setup, input, lonely), addressed) = plain?;
    let Some(addressed) = addressed else {
        return Ok((setup, input, lonely));
    };
    let truth = addressed.answers(ir, command, &refusals, &input);
    if truth == Truth::False {
        return Ok((setup, input, lonely));
    }
    if let Ok(((again, sent, alone), Some(steered))) = arranged_at_on(
        models,
        command,
        outcome,
        actors,
        (distinction, goal),
        around,
        Some(&Steer {
            refusals: &refusals,
        }),
    ) {
        if steered.answers(ir, command, &refusals, &sent) != Truth::True {
            return Ok((again, sent, alone));
        }
    }
    if truth == Truth::Unknown {
        return Ok((setup, input, lonely));
    }
    let first = refusals
        .iter()
        .find(|refusal| addressed.answers(ir, command, &[*refusal], &input) == Truth::True)
        .map_or_else(String::new, |refusal| refusal.name.to_string());
    Err(RefusalCause::GuardUnsatisfiable {
        predicate: format!(
            "an addressed row of `{}` and an input on which `{}/{first}`, answered before the \
             related row is read, is not selected, beside the row the scenario is arranged around",
            addressed.entity.name(),
            command.name,
        ),
        tried: 2,
        cut: 0,
    })
}

/// The `when_subject:` refusals of `command` the precedence plan reads before `outcome`: the
/// addressed row's stored fields and held state, at step 3 under the one rule (`ess/27`).
fn subject_refusals<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &ResolvedOutcome,
) -> Vec<&'c ResolvedOutcome> {
    super::precedence::answers_before(ir.format(), command, outcome)
        .into_iter()
        .filter(|branch| {
            branch.error.is_some()
                && matches!(
                    branch.condition,
                    ResolvedCondition::SubjectPredicate { .. }
                        | ResolvedCondition::SubjectField { .. }
                        | ResolvedCondition::SubjectState { .. }
                )
        })
        .collect()
}

/// Whether `predicate` refuses wherever a stored link differs from an input: `<link> !=
/// input.<field>`, alone or as a disjunct ([`link_comparisons`]).
fn compares_a_link(predicate: &Predicate) -> bool {
    match predicate {
        Predicate::Compare {
            left: ess_primitives::predicate::Operand::Fact(left),
            op: ess_primitives::predicate::CompareOp::Ne,
            right: ess_primitives::predicate::Operand::Fact(right),
            ..
        } => [(left, right), (right, left)]
            .into_iter()
            .any(|(stored, sent)| {
                stored.segments().len() == 1
                    && stored.namespace() != ess_domain::command::subject_fact::INPUT_NAMESPACE
                    && sent.segments().len() == 2
                    && sent.namespace() == ess_domain::command::subject_fact::INPUT_NAMESPACE
            }),
        Predicate::Any(children) => children.iter().any(compares_a_link),
        _ => false,
    }
}

/// An arrangement's setup, input and whether its row is alone of its entity, with what it left in
/// the row the command addresses, where it arranged one ([`arranged_at_on`]).
type Arranged = ((Setup, BTreeMap<String, Node>, bool), Option<Addressed>);

/// What an arrangement left in the row the command addresses: its entity, the state it rests in
/// and the fields the branches it ran said.
struct Addressed {
    entity: EntityHandle,
    state: Option<super::StateName>,
    settled: BTreeMap<String, super::Determined>,
}

impl Addressed {
    /// Whether one of `refusals` is selected on this row for the send `input`: `True` where one
    /// is, `False` where every one is refuted, `Unknown` where one is not decided.
    fn answers(
        &self,
        ir: &EssIr,
        command: &ResolvedCommand,
        refusals: &[&ResolvedOutcome],
        input: &BTreeMap<String, Node>,
    ) -> Truth {
        let facts = flatten(ir, command, input).ok();
        let mut found = Truth::False;
        for refusal in refusals {
            let mut truth = Truth::True;
            match &self.state {
                Some(state) if !super::admits_held_state(&refusal.condition, state) => continue,
                None if matches!(refusal.condition, ResolvedCondition::SubjectState { .. }) => {
                    truth = Truth::Unknown;
                }
                _ => {}
            }
            if let Some(predicate) = subject_fact::stored(&refusal.condition) {
                match subject_fact::guard_truth_with(
                    ir,
                    &self.entity,
                    &self.settled,
                    &BTreeSet::new(),
                    self.state.as_ref(),
                    &predicate,
                    Some((command, input)),
                ) {
                    Truth::False => continue,
                    Truth::Unknown => truth = Truth::Unknown,
                    Truth::True => {}
                }
            }
            let guard = match &refusal.condition {
                ResolvedCondition::SubjectPredicate { input, .. } => input.as_ref(),
                ResolvedCondition::SubjectField { predicate, .. } => predicate.as_ref(),
                _ => None,
            };
            if let Some(guard) = guard {
                match facts
                    .as_ref()
                    .and_then(|facts| decides(facts, &[guard], true).ok())
                {
                    Some(false) => continue,
                    Some(true) => {}
                    None => truth = Truth::Unknown,
                }
            }
            if truth == Truth::True {
                return Truth::True;
            }
            found = Truth::Unknown;
        }
        found
    }
}

/// The `when_subject:` refusals [`arranged_at`] holds an arrangement to: the addressed row is
/// steered away from those that read no input ([`steered_subject`]), and the input fields the
/// others read are sent where none of them is selected on that row ([`past_refusals`]).
struct Steer<'r> {
    refusals: &'r [&'r ResolvedOutcome],
}

impl Steer<'_> {
    /// The stored-field predicate of each refusal, where it reads the input or not as `reading`
    /// says.
    fn predicates(&self, ir: &EssIr, entity: &EntityHandle, reading: bool) -> Vec<Predicate> {
        self.refusals
            .iter()
            .filter_map(|refusal| subject_fact::stored(&refusal.condition))
            .filter(|predicate| subject_fact::reads_input(ir, entity, predicate) == reading)
            .collect()
    }

    /// The input fields the refusals read: through `input.` in their stored-field predicate, or in
    /// their input guard.
    fn fields(&self) -> BTreeSet<String> {
        let mut read = BTreeSet::new();
        for refusal in self.refusals {
            for path in subject_fact::stored(&refusal.condition)
                .iter()
                .flat_map(Predicate::fact_paths)
            {
                if let [root, field, ..] = path.segments() {
                    if root == ess_domain::command::subject_fact::INPUT_NAMESPACE {
                        read.insert(field.clone());
                    }
                }
            }
            let guard = match &refusal.condition {
                ResolvedCondition::SubjectPredicate { input, .. } => input.as_ref(),
                ResolvedCondition::SubjectField { predicate, .. } => predicate.as_ref(),
                _ => None,
            };
            for path in guard.iter().flat_map(|guard| guard.fact_paths()) {
                if let Some(field) = guard_input(path) {
                    read.insert(field.to_owned());
                }
            }
        }
        read
    }
}

/// The addressed row `branch` acts on, arranged so that no refusal of `steer` reading only the
/// row's stored fields holds there: the row searched for, its creators steered toward the
/// negation of each ([`super::steered_row`]), in the first state `branch` acts from where one is
/// found. The setup holds no `{related: …}` row yet: the caller arranges those, as for the plain
/// [`super::prepare_subject`]. `None` for a branch creating its row, and where no bounded search
/// finds one.
fn steered_subject(
    ir: &EssIr,
    branch: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    steer: &Steer<'_>,
) -> Option<Setup> {
    let subject = branch.subject.as_ref()?;
    let (states, after) = acted_from(ir, subject)?;
    let steering: Vec<Predicate> = steer
        .predicates(ir, &subject.entity, false)
        .into_iter()
        .map(|predicate| Predicate::Not(Box::new(predicate)))
        .collect();
    if steering.is_empty() {
        return None;
    }
    states.into_iter().find_map(|state| {
        let arrangement =
            super::steered_row(ir, &subject.entity, state, actors, distinction, &steering).ok()?;
        Some(acted_on(arrangement, after))
    })
}

/// The states an existing `subject` is acted on from, and the state the branch leaves it in.
/// `None` for a branch creating its row.
fn acted_from<'ir>(
    ir: &'ir EssIr,
    subject: &'ir ess_compiler::ir::ResolvedSubject,
) -> Option<(Vec<&'ir super::StateName>, Option<&'ir super::StateName>)> {
    let lifecycle = &ir.entity(&subject.entity).lifecycle;
    Some(match &subject.effect {
        ResolvedEffect::Creates => return None,
        ResolvedEffect::Moves { transition } => {
            (transition.from.iter().collect(), Some(&transition.to))
        }
        ResolvedEffect::Updates | ResolvedEffect::Preserves => {
            (vec![&lifecycle.initial], Some(&lifecycle.initial))
        }
        ResolvedEffect::Deletes => (vec![&lifecycle.initial], None),
    })
}

/// The setup of the addressed row `arrangement` left, acted on into `after`. It holds no
/// `{related: …}` row yet: the caller arranges those.
fn acted_on(arrangement: Arrangement, after: Option<&super::StateName>) -> Setup {
    Setup {
        related_row: BTreeMap::new(),
        steps: arrangement.steps.into(),
        instance: Some(arrangement.instance),
        bound: BTreeMap::new(),
        source: arrangement.source,
        after: after.cloned(),
        before: Some(arrangement.state),
        settled: arrangement.settled,
        unobserved: arrangement.unobserved,
    }
}

/// The addressed row `branch` acts on, created under an identity that holds every separator a
/// predicate over a related row of `command` cuts that identity at, read through the input naming
/// the row (`split_part(input.unit_id, ":", 1) != input.plan_id`): its creators are steered by
/// `split_part(<identity>, ":", 1) != <identity>`, the part read is not the whole text, so the
/// row is created under a text of parts, its base at the position read and another value beside
/// it. The related row is then steered onto the part the predicate reads, or beside it
/// ([`subject_fact::grounded_on_identity`]), and a target reading the whole text or another part
/// decides the branch the other way (`docs/design/text-split-part.md`). The setup holds no
/// `{related: …}` row yet: the caller arranges those, as for the plain
/// [`super::prepare_subject`]. `None` where no predicate cuts the identity, for a branch creating
/// its row, and where no bounded search finds one.
fn parted_subject(
    ir: &EssIr,
    command: &ResolvedCommand,
    branch: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
) -> Option<Setup> {
    let subject = branch.subject.as_ref()?;
    let ResolvedInstance::Supplied { field } = &subject.instance else {
        return None;
    };
    let (states, after) = acted_from(ir, subject)?;
    let identity = FactPath::from_segments(vec![ir.entity(&subject.entity).identity.name.clone()]);
    let cuts = identity_cuts(&predicates(command), &field.name);
    if cuts.is_empty() {
        return None;
    }
    let steering: Vec<Predicate> = cuts
        .iter()
        .map(|(derived, _)| Predicate::Compare {
            left: ess_primitives::predicate::Operand::Derived(
                derived.with_parent(identity.clone()),
            ),
            op: ess_primitives::predicate::CompareOp::Ne,
            right: ess_primitives::predicate::Operand::Fact(identity.clone()),
            kind: ess_primitives::predicate::CompareKind::Value,
        })
        .collect();
    states.into_iter().find_map(|state| {
        let (arrangement, ()) = subject_fact::search_within(
            ir,
            &subject.entity,
            actors,
            &steering,
            distinction,
            "subject",
            &[],
            |node| {
                let parted =
                    created_identity(ir, &node.steps, &node.instance).is_some_and(|created| {
                        match created {
                            Node::Text(text) => cuts
                                .iter()
                                .all(|(_, separator)| text.contains(separator.as_str())),
                            _ => false,
                        }
                    });
                Ok((node.state == *state && parted).then_some(()))
            },
        )
        .ok()?;
        Some(acted_on(arrangement, after))
    })
}

/// Every `split_part` of the input field `field` one of `predicates` compares, with the separator
/// it cuts at: the call itself, read through `input.<field>`.
fn identity_cuts(
    predicates: &[Predicate],
    field: &str,
) -> Vec<(ess_primitives::predicate::Derived, String)> {
    fn walk(
        predicate: &Predicate,
        field: &str,
        found: &mut Vec<(ess_primitives::predicate::Derived, String)>,
    ) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, field, found);
                }
            }
            Predicate::Not(inner) => walk(inner, field, found),
            Predicate::Compare { left, right, .. } => {
                for operand in [left, right] {
                    let ess_primitives::predicate::Operand::Derived(
                        derived @ ess_primitives::predicate::Derived::Call(expr),
                    ) = operand
                    else {
                        continue;
                    };
                    let Some((ess_primitives::expr::Expr::Read { path, .. }, separator, _)) =
                        expr.split_part()
                    else {
                        continue;
                    };
                    let named = guard_input(path) == Some(field) && path.segments().len() == 2;
                    let cut = (derived.clone(), separator.to_owned());
                    if named && !found.contains(&cut) {
                        found.push(cut);
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for predicate in predicates {
        walk(predicate, field, &mut found);
    }
    found
}

/// `input`, its fields the refusals of `steer` read sent so that none of them is selected on the
/// addressed row `addressed` holds: each comparison of a refusal with the input grounded on the
/// values the row holds ([`subject_fact::grounded`]) and searched beside the command's input
/// guards, and the first candidate taken whose fields leave every refusal refuted, every
/// input-guarded refusal answered before `outcome` refuted ([`answered_first_claims`]) and, where
/// the related row `row` is arranged, `outcome` selected on it. `input` itself where it already
/// leaves every refusal refuted; `None` where no candidate does.
///
/// A field such a refusal reads beside the row (`reader != caller.party` beside
/// `to != input.reader`) is sent as the candidate holds it: with no row arranged, as for an
/// `exists: false` branch, nothing else decided that refusal on the new value, and a scenario of
/// `unknown-turn` was sent with the reader the addressed row names, not the caller's party.
fn past_refusals(
    ir: &EssIr,
    (command, outcome, entity): (&ResolvedCommand, &ResolvedOutcome, &EntityHandle),
    (steer, addressed): (&Steer<'_>, &Addressed),
    row: Option<&Arrangement>,
    (input, distinction): (&BTreeMap<String, Node>, Distinction),
) -> Option<BTreeMap<String, Node>> {
    if addressed.answers(ir, command, steer.refusals, input) == Truth::False {
        return Some(input.clone());
    }
    // A field naming a row the command reads is the arrangement's to send.
    let mut fields = steer.fields();
    for (via, _) in vias(command) {
        fields.remove(via);
    }
    let grounded = subject_fact::grounded(
        ir,
        &addressed.entity,
        &addressed.settled,
        &steer.predicates(ir, &addressed.entity, true),
    );
    let mut guards: Vec<&Predicate> = command.outcomes.iter().filter_map(input_guard).collect();
    guards.extend(grounded.iter());
    let first = answered_first_claims(ir, command, outcome);
    let refutes_first = |next: &BTreeMap<String, Node>| {
        flatten(ir, command, next).is_ok_and(|facts| {
            first
                .iter()
                .all(|guard| matches!(facts.decide(guard), crate::decision::Decision::Refuted(_)))
        })
    };
    let mut tried = candidates(ir, command, &guards, distinction).unwrap_or_default();
    tried.extend(candidates(ir, command, &guards, retry(distinction)).unwrap_or_default());
    tried.into_iter().find_map(|candidate| {
        let mut next = input.clone();
        for field in &fields {
            match candidate.get(field) {
                Some(value) => next.insert(field.clone(), value.clone()),
                None => next.remove(field),
            };
        }
        (addressed.answers(ir, command, steer.refusals, &next) == Truth::False
            && refutes_first(&next)
            && row.is_none_or(|row| chooses(ir, command, outcome, entity, (row, None), &next)))
        .then_some(next)
    })
}

/// [`past_refusals`] where a `steer` is given and the arrangement knows the addressed row; `input`
/// as it is otherwise. Refused where no candidate leaves every refusal refuted.
fn steered_past(
    ir: &EssIr,
    branch: (&ResolvedCommand, &ResolvedOutcome, &EntityHandle),
    (steer, addressed): (Option<&Steer<'_>>, Option<&Addressed>),
    row: Option<&Arrangement>,
    (input, distinction): (BTreeMap<String, Node>, Distinction),
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    match (steer, addressed) {
        (Some(steer), Some(addressed)) => {
            past_refusals(ir, branch, (steer, addressed), row, (&input, distinction))
                .ok_or_else(unarranged)
        }
        _ => Ok(input),
    }
}

/// [`arranged_at`] with the addressed row steered past the refusals of `steer`, where one is
/// given, and what the arrangement left in that row.
#[allow(
    clippy::too_many_lines,
    reason = "one arrangement, read in the order the precedence plan answers its branches"
)]
fn arranged_at_on(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, goal): (Distinction, Option<&Goal>),
    around: Option<Around<'_>>,
    steer: Option<&Steer<'_>>,
) -> Result<Arranged, RefusalCause> {
    let ir = models.arrangement;
    let others = around.map_or(&[][..], |around| around.rows);
    let (via, entity) = read(command).ok_or_else(unarranged)?;
    let field = via.field();
    // A missing row reads no predicate, so no boundary of one is witnessed on it.
    if goal.is_some() && is_absent(outcome) {
        return Err(unarranged());
    }
    // A refusal answered first wherever the subject's stored link differs from the input the
    // guards read the row through: that row is the one the link names, so it is arranged through
    // the link and the input sent naming it, beside the rows `others` names.
    if let Some(link) = linked_through(ir, command, outcome, (field, entity)) {
        let ((mut setup, input, lonely), addressed) = stored::arranged_through_on(
            models,
            command,
            outcome,
            actors,
            (distinction, goal),
            (link, entity),
            steer,
        )?;
        place_beside(ir, outcome, &mut setup, others);
        prepend_beside(&mut setup, others);
        return Ok(((setup, input, lonely), addressed));
    }
    let (mut setup, addressed) = own_arrangement_on(
        ir,
        command,
        outcome,
        actors,
        distinction,
        (field, entity),
        others,
        steer,
    )?;
    let names_subject = outcome.subject.as_ref().is_some_and(|subject| {
        matches!(&subject.instance, ResolvedInstance::Supplied { field: named } if named.name == field)
    });
    if names_subject || setup.bound.contains_key(field) {
        return Err(unarranged());
    }
    // The row the input names, and every row beside it, is arranged apart from the subject, so a
    // held-state refusal answered first that compares the subject's stored link with the input
    // naming one of them would answer instead.
    let read = std::iter::once((field, entity))
        .chain(others.iter().map(|other| (other.via.field(), other.entity)));
    for (named, of) in read {
        if let Some(first) = subject_link_refuses(ir, command, outcome, named) {
            // A row beside that the subject's link must name: the subject is pointed at it, and
            // the input names it ([`place_beside`]).
            let beside = others.iter().find(|other| other.via.field() == named);
            if let (Some(other), Some(link)) =
                (beside, linked_through(ir, command, outcome, (named, of)))
            {
                stored::point(ir, command, &mut setup, link, &other.row)?;
                continue;
            }
            return Err(RefusalCause::GuardUnsatisfiable {
                predicate: format!(
                    "`{}/{}` refuses first wherever the subject's stored link differs from \
                     `input.{named}`, and the row of `{}` the arrangement names through \
                     `input.{named}` is not the one the subject is linked to",
                    command.name,
                    first.name,
                    of.name()
                ),
                tried: 0,
                cut: 0,
            });
        }
    }
    place_beside(ir, outcome, &mut setup, others);
    let mut steps = Vec::new();
    let mut pinned = BTreeMap::new();
    let mut sends = Vec::new();
    let mut lonely = false;
    let input = if is_absent(outcome) {
        // A guard over a row beside is decided on the identity that row was created under, which
        // is what every send naming it carries (beyond10x/ess#693).
        let guards: Vec<&Predicate> = command.outcomes.iter().filter_map(input_guard).collect();
        let read_beside: Vec<&Beside<'_>> = others
            .iter()
            .filter(|other| guards_read(&guards, other.via))
            .collect();
        let on_beside = |input: &mut BTreeMap<String, Node>| {
            for other in &read_beside {
                on_row(ir, input, other.via, &other.row);
            }
        };
        let (input, each) = missing_sends(
            ir,
            command,
            outcome,
            without_row_each(ir, command, entity, field, distinction)?,
            (field, distinction),
            &on_beside,
        )?;
        // Rows of the entity exist, each carrying an identity other than the one sent — but for a
        // singleton entity, which has no identity but the one (beyond10x/ess#287).
        let first = block_start(OWN, distinction);
        let decoys = if super::singleton::is_singleton(ir, entity) {
            Vec::new()
        } else {
            vec![first - 1, first + 1]
        };
        for at in decoys {
            if let Some(decoy) = row_at(ir, entity, actors, at, &[]) {
                steps.extend(decoy.steps);
                setup.source.extend(decoy.source);
            }
        }
        // Every other input guard's input is sent for the missing row too, before the scenario's
        // own send: each is answered by the branch the plan reads first for it — this refusal, or
        // under the one rule an input-guarded refusal its guard selects — so a target reading the
        // row and the input in another order fails. Only for refusals, which change nothing, so the
        // sends leave the row missing for the next. They follow every arrangement step: the
        // record the branch's arrangement names is created before they name it.
        models.mark(super::caller::InvocationPhase::Arrange, &mut sends);
        send_each_without_row(ir, command, actors, &setup.bound, each, &mut sends);
        models.mark(super::caller::InvocationPhase::Act, &mut sends);
        steered_past(
            ir,
            (command, outcome, entity),
            (steer, addressed.as_ref()),
            None,
            (input, distinction),
        )?
    } else {
        // The owners the branch's own arrangement already names for a link input — its subject,
        // or the subject's owner — are the ones it is sent naming: the related row is arranged
        // against them, and never against a second owner the send would not name (#271).
        pinned = pins(
            ir,
            command,
            outcome,
            entity,
            setup.instance.as_ref(),
            &setup.bound,
        );
        let mut fixed = subject_identity(ir, outcome, &setup);
        fixed.extend(subject_read(ir, command, outcome, &setup));
        // The values a caller chose for the row this branch creates are fixed too, but for a field
        // naming a row — the arrangement owns those — and one already decided.
        if let Some(around) = around {
            let owned = vias(around.command);
            for (field, value) in around.chosen.into_iter().flatten() {
                if !fixed.contains_key(field)
                    && !setup.bound.contains_key(field)
                    && !pinned.contains_key(field)
                    && !owned.iter().any(|(via, _)| via == field)
                {
                    fixed.insert(field.clone(), value.clone());
                }
            }
        }
        // An input naming a row beside that a predicate over this row compares with a field of it
        // (`region_id != input.region_id`) is sent holding the identity that row was created
        // under, as the send names it, and this row is steered toward it: its creator, reading a
        // row of that entity through the same value, names the row beside ([`drive`]).
        fixed.extend(beside_compared(ir, command, field, others, &fixed));
        // So is an input naming the row the command acts on, where a predicate over this row
        // compares a field of it with that input (`change_id != input.change_id`): the send names
        // the row arranged, so this row is decided on the identity that row was created under.
        fixed.extend(subject_compared(
            ir, command, outcome, field, &setup, &fixed,
        ));
        // The rows beside are held while the row is searched for: one filed under a row beside —
        // a machine added to the site the send names — is created by a run decided on that row as
        // it was arranged, and never arranges a second row under its name.
        let _beside: Vec<subject_fact::Holding> = others
            .iter()
            .map(|other| subject_fact::holding(ir, other.entity, &other.row))
            .collect();
        let (mut row, first, input) = with_row(
            ir,
            command,
            outcome,
            entity,
            actors,
            (OWN, distinction, &[]),
            None,
            goal,
            around,
            (&pinned, &setup.steps, &fixed),
        )?;
        let input = steered_past(
            ir,
            (command, outcome, entity),
            (steer, addressed.as_ref()),
            Some(&row),
            (input, distinction),
        )?;
        let owners = subject_fact::bind_pinned(
            ir, command, outcome, entity, actors, &mut row, &input, &pinned,
        )?;
        setup.bound.extend(owners);
        lonely = surround(
            ir,
            (command, outcome, entity),
            actors,
            (first, &input),
            (
                &row,
                &super::related::guarded_fields(ir, outcome, (field, entity)),
            ),
            (&mut steps, &mut setup.source),
        );
        observe_read(ir, command, entity, &row, &mut steps, &mut setup.source);
        setup.bound.insert(field.to_owned(), row.instance.clone());
        super::related::settle(ir, outcome, &mut setup, (field, entity), &row);
        setup.related_row.clone_from(&row.settled);
        input
    };
    // The related rows go ahead of the branch's own arrangement, but for rows filed under an owner
    // that arrangement brings into being (`pinned`): those follow it.
    if pinned.is_empty() {
        std::mem::swap(&mut steps, &mut setup.steps);
    }
    setup.steps.append(&mut steps);
    setup.steps.append(&mut sends);
    setup.source.insert(entity_ref(entity));
    prepend_beside(&mut setup, others);
    Ok(((setup, input, lonely), addressed))
}

/// The input field naming the row the branch acts on — `outcome`'s subject, or the one a sibling
/// acts on where `outcome` names none — with the identity the arrangement created that row under,
/// scalar or struct, where a predicate over a related row reads that input as `input.<field>`:
/// the send names the row, so the predicate is decided on that identity and never on a value
/// chosen apart from it (`docs/design/text-split-part.md`). Empty where no predicate reads it,
/// and where the target mints the identity.
fn subject_read(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    setup: &Setup,
) -> BTreeMap<String, Node> {
    let named = match &outcome.subject {
        Some(subject) => match (&subject.instance, &setup.instance) {
            (ResolvedInstance::Supplied { field }, Some(instance)) => {
                Some((field.name.as_str(), instance))
            }
            _ => None,
        },
        None => acting(command)
            .and_then(|(_, named)| setup.bound.get(named).map(|instance| (named, instance))),
    };
    let Some((field, instance)) = named else {
        return BTreeMap::new();
    };
    if !reads_as_input(&predicates(command), field) {
        return BTreeMap::new();
    }
    created_identity(ir, &setup.steps, instance)
        .map(|identity| BTreeMap::from([(field.to_owned(), identity)]))
        .unwrap_or_default()
}

/// The input field naming `outcome`'s subject, with the struct identity the arrangement created
/// that subject under, where the branch is sent the captured instance and the arrangement sent a
/// literal (beyond10x/ess#521): a guard reading a member of it (`input.key.team`) is decided on
/// that value. Empty for a scalar identity, a subject the branch creates, and one the arrangement
/// holds only as an observed value.
fn subject_identity(
    ir: &EssIr,
    outcome: &ResolvedOutcome,
    setup: &Setup,
) -> BTreeMap<String, Node> {
    let (Some(subject), Some(instance)) = (&outcome.subject, &setup.instance) else {
        return BTreeMap::new();
    };
    let ResolvedInstance::Supplied { field } = &subject.instance else {
        return BTreeMap::new();
    };
    super::arranged_identity(ir, &setup.steps, instance)
        .map(|identity| BTreeMap::from([(field.name.clone(), identity)]))
        .unwrap_or_default()
}

/// The branch's own arrangement, ahead of the related row [`prepare_at_in`] arranges for its guard.
///
/// A `{related: …}` value read through the input the guard reads names the guard's own row
/// (`guarded`): it is left out here, arranged once by [`prepare_at_in`], and its values carried from
/// it (beyond10x/ess#270).
fn own_arrangement(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    guarded: super::related::Guarded<'_>,
    others: &[Beside<'_>],
) -> Result<Setup, RefusalCause> {
    own_arrangement_on(
        ir,
        command,
        outcome,
        actors,
        distinction,
        guarded,
        others,
        None,
    )
    .map(|(setup, _)| setup)
}

/// [`own_arrangement`], the addressed row steered past the refusals of `steer` where one is given
/// ([`steered_subject`]), and what the arrangement left in the row the command addresses, where it
/// arranged one.
#[allow(clippy::too_many_arguments)]
fn own_arrangement_on(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    guarded: super::related::Guarded<'_>,
    others: &[Beside<'_>],
    steer: Option<&Steer<'_>>,
) -> Result<(Setup, Option<Addressed>), RefusalCause> {
    // The rows arranged beside the guarded one (beyond10x/ess#283) are the guards' to arrange too.
    let each: Vec<super::related::Guarded<'_>> = std::iter::once(guarded)
        .chain(others.iter().map(|other| (other.via.field(), other.entity)))
        .collect();
    let except = |setup: Setup| {
        if others.is_empty() {
            super::related::arrange_except(ir, outcome, actors, distinction, setup, Some(guarded))
        } else {
            super::related::arrange_except_each(ir, outcome, actors, distinction, setup, &each)
        }
    };
    Ok(match (&outcome.subject, acting(command)) {
        (None, Some(_)) => {
            let (setup, addressed) =
                beside_acting_on(ir, command, outcome, actors, distinction, steer)
                    .expect("a sibling acts on an existing row")?;
            (setup, Some(addressed))
        }
        // A creation owned by the related row: the row is arranged below, once, as the related
        // row, and the owner field points at it — or, on the `exists: false` branch, at none.
        (Some(subject), _) if owner_is_related(ir, command, outcome) => {
            let born = subject
                .into
                .as_ref()
                .unwrap_or(&ir.entity(&subject.entity).lifecycle.initial);
            let setup = except(Setup {
                after: Some(born.clone()),
                ..Setup::none()
            })?;
            (setup, None)
        }
        _ => {
            let existing = outcome.subject.as_ref().filter(|subject| {
                matches!(subject.instance, ResolvedInstance::Supplied { .. })
                    && !matches!(subject.effect, ResolvedEffect::Creates)
            });
            let steered = steer
                .zip(existing)
                .and_then(|(steer, _)| steered_subject(ir, outcome, actors, distinction, steer))
                .or_else(|| parted_subject(ir, command, outcome, actors, distinction));
            let setup = match steered {
                Some(steered) => steered,
                None => super::prepare_subject(ir, outcome, actors, None, distinction)?,
            };
            let addressed = existing.map(|subject| Addressed {
                entity: subject.entity.clone(),
                state: setup.before.clone(),
                settled: setup.settled.clone(),
            });
            (except(setup)?, addressed)
        }
    })
}

/// The rows `others` names, bound to the inputs naming them and their values the branch copies
/// settled ([`super::related::settle`]), before anything the scenario sends is built.
fn place_beside(ir: &EssIr, outcome: &ResolvedOutcome, setup: &mut Setup, others: &[Beside<'_>]) {
    for other in others {
        setup
            .bound
            .insert(other.via.field().to_owned(), other.row.instance.clone());
        super::related::settle(
            ir,
            outcome,
            setup,
            (other.via.field(), other.entity),
            &other.row,
        );
    }
}

/// For each row of `others` whose input a predicate of `command` over the row `focus` names reads
/// as `input.<field>`, the identity that row was created under, keyed by that field: a literal its
/// creating step sent, never a minted one. A field `fixed` already decides is left out.
fn beside_compared(
    ir: &EssIr,
    command: &ResolvedCommand,
    focus: &str,
    others: &[Beside<'_>],
    fixed: &BTreeMap<String, Node>,
) -> BTreeMap<String, Node> {
    let over = predicates_over(command, focus);
    others
        .iter()
        .filter(|other| {
            !fixed.contains_key(other.via.field()) && reads_input_field(&over, other.via.field())
        })
        .filter_map(|other| {
            let identity = created_identity(ir, &other.row.steps, &other.row.instance)?;
            Some((other.via.field().to_owned(), identity))
        })
        .collect()
}

/// The input fields naming a row the arrangement holds — `outcome`'s subject, or the existing row
/// a sibling branch acts on, which a refusal is sent naming (`setup.bound`) — with the literal
/// identity the arrangement created that row under, where a predicate of `command` over the row
/// `focus` names reads the field as `input.<field>` and `fixed` does not decide it yet. A row
/// field compared with it was otherwise decided on a candidate input the send then replaced with
/// the arranged row: a review of another change was taken as one of the change sent. A row whose
/// identity was minted is left out.
fn subject_compared(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    focus: &str,
    setup: &Setup,
    fixed: &BTreeMap<String, Node>,
) -> BTreeMap<String, Node> {
    let subject = outcome
        .subject
        .as_ref()
        .zip(setup.instance.as_ref())
        .and_then(|(subject, instance)| match &subject.instance {
            ResolvedInstance::Supplied { field } => Some((&field.name, instance)),
            ResolvedInstance::Observed { .. } => None,
        });
    let over = predicates_over(command, focus);
    subject
        .into_iter()
        .chain(setup.bound.iter())
        .filter(|(named, _)| {
            named.as_str() != focus
                && !fixed.contains_key(named.as_str())
                && reads_input_field(&over, named)
        })
        .filter_map(|(named, instance)| {
            let identity = created_identity(ir, &setup.steps, instance)?;
            Some((named.clone(), identity))
        })
        .collect()
}

/// Whether one of `predicates` reads the input field `named` as `input.<named>`.
fn reads_input_field(predicates: &[Predicate], named: &str) -> bool {
    predicates.iter().any(|predicate| {
        predicate.fact_paths().iter().any(|path| {
            matches!(path.segments(), [root, field]
                if root == ess_domain::command::subject_fact::INPUT_NAMESPACE && field == named)
        })
    })
}

/// `row` with each stored field that holds a captured instance settled as the literal identity
/// that instance was created under, read off the row's own steps or `steps`
/// ([`created_identity`]); `None` where no field changes, a minted identity among them.
fn literal_instances(
    ir: &EssIr,
    row: &Arrangement,
    steps: &[&[super::ScenarioStep]],
) -> Option<Arrangement> {
    let mut out: Option<Arrangement> = None;
    for (field, held) in &row.settled {
        let crate::scenario::ScenarioValue::Instance { instance } = &held.value else {
            continue;
        };
        let identity = std::iter::once(row.steps.as_slice())
            .chain(steps.iter().copied())
            .find_map(|steps| created_identity(ir, steps, instance));
        if let Some(identity) = identity {
            out.get_or_insert_with(|| row.clone()).settled.insert(
                field.clone(),
                super::Determined {
                    value: crate::scenario::ScenarioValue::literal(identity),
                    type_ref: held.type_ref.clone(),
                },
            );
        }
    }
    out
}

/// The steps creating the rows `others` names, ahead of everything else the scenario arranges.
fn prepend_beside(setup: &mut Setup, others: &[Beside<'_>]) {
    if others.is_empty() {
        return;
    }
    let mut steps = Vec::new();
    for other in others {
        steps.extend(other.row.steps.iter().cloned());
        setup.source.extend(other.row.source.iter().cloned());
        setup.source.insert(entity_ref(other.entity));
    }
    steps.append(&mut setup.steps);
    setup.steps = steps;
}

/// The overlaps the precedence order decides for a refusal over one of several related rows
/// (beyond10x/ess#283), each sent before the scenario's own send and answered by `outcome`, so a
/// target reading the rows in another order fails it. For every other row:
///
/// * where `outcome` is an `exists: false` branch declared before that row's, the row missing too:
///   the first declared missing row answers;
/// * a row selecting one of its own branches `outcome` still answers before — for `exists: false`,
///   any of them, since a missing row answers before every predicate; for a predicate refusal, an
///   accepting branch or a refusal declared after it.
///
/// Only for a refusal, which changes nothing, so every send leaves the scenario as it was. A row
/// no bounded arrangement selects that way with the scenario's input adds no send.
pub(super) fn overlaps(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (distinction, focus): (Distinction, &str),
    setup: &mut Setup,
    input: &BTreeMap<String, Node>,
) -> Result<(), RefusalCause> {
    let ir = models.arrangement;
    if outcome.error.is_none() {
        return Ok(());
    }
    let ResolvedCondition::Related { test, .. } = &outcome.condition else {
        return Ok(());
    };
    let missing = matches!(test, ResolvedRelatedTest::Absent);
    let declared = |branch: &ResolvedOutcome| {
        command
            .outcomes
            .iter()
            .position(|declared| declared.name == branch.name)
    };
    let mut steps = Vec::new();
    let mut sends: Vec<(
        BTreeMap<String, Node>,
        BTreeMap<String, crate::scenario::InstanceName>,
    )> = Vec::new();
    for (index, (via, entity)) in rows(command)
        .into_iter()
        .filter(|(via, _)| via.field() != focus)
        // ess/28: a row the branch lists in `all:` is the one arranged to hold, never replaced.
        .filter(|(via, _)| !lists(outcome, via.field()))
        // A row the subject's link must name, where a refusal answered first compares the two, is
        // never replaced either: any other row is answered by that refusal.
        .filter(|(via, _)| subject_link_refuses(ir, command, outcome, via.field()).is_none())
        .enumerate()
    {
        let over = |branch: &&ResolvedOutcome| {
            matches!(&branch.condition, ResolvedCondition::Related { via: read, .. }
                if read.field() == via.field())
        };
        let later_absent = command
            .outcomes
            .iter()
            .filter(over)
            .find(|branch| is_absent(branch))
            .is_some_and(|branch| declared(branch) > declared(outcome));
        // Under the one rule (`ess/27`) the row a sibling addresses is read for its existence
        // first, and an identity no row carries is answered there (`unknown_instance:`, else the
        // declared not-found refusal, else no declared outcome), so it is never sent missing beside
        // another missing row (weft's formations, 2026-11-26).
        let addressed = ir.format().major() >= ess_domain::command::precedence::ONE_RULE.major()
            && addresses_through(command, via.field());
        if missing && later_absent && !addressed {
            let mut sent = input.clone();
            super::set_at(
                &mut sent,
                via.field(),
                Some(fresh_identity(ir, command, via.field(), Some(input))?),
            );
            let mut bound = setup.bound.clone();
            bound.remove(via.field());
            sends.push((sent, bound));
        }
        let projected = projection(command, via.field());
        let answered_after: Vec<&ResolvedOutcome> = command
            .outcomes
            .iter()
            .filter(over)
            .filter(|branch| !is_absent(branch))
            .filter(|branch| {
                missing || branch.error.is_none() || declared(branch) > declared(outcome)
            })
            .collect();
        let at = block_start(OVERLAP + index.min(3), distinction);
        let predicates = predicates_over(command, via.field());
        let found = answered_after.iter().find_map(|selected| {
            search_rows(ir, entity, actors, (at, None), &predicates, |node| {
                Ok(selects(ir, &projected, entity, Some(node), input)?
                    .is_some_and(|branch| branch.name == selected.name))
            })
        });
        if let Some(row) = found {
            steps.extend(row.steps);
            setup.source.extend(row.source);
            let mut bound = setup.bound.clone();
            bound.insert(via.field().to_owned(), row.instance);
            sends.push((input.clone(), bound));
        }
    }
    if missing {
        sends.extend(earlier_absent(
            command,
            outcome,
            focus,
            (input, &setup.bound),
        ));
    }
    let sends = unclaimed_sends(ir, command, outcome, sends)?;
    send_overlaps(models, command, outcome, actors, sends, steps, setup);
    Ok(())
}

/// Appends to `setup` the rows `steps` arranges and each of [`overlaps`]' `sends` expecting
/// `outcome`, between the arrange and act marks; nothing where no send is left.
fn send_overlaps(
    models: &super::caller::InvocationModels<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    sends: Vec<BoundInput>,
    mut steps: Vec<super::ScenarioStep>,
    setup: &mut Setup,
) {
    if sends.is_empty() {
        return;
    }
    models.mark(super::caller::InvocationPhase::Arrange, &mut steps);
    for (sent, bound) in sends {
        send_each_without_row(
            models.arrangement,
            command,
            actors,
            &bound,
            vec![(sent, outcome)],
            &mut steps,
        );
    }
    models.mark(super::caller::InvocationPhase::Act, &mut steps);
    setup.steps.append(&mut steps);
}

/// Of `sends`, those no input-guarded refusal the plan reads before `outcome` claims ([`overlaps`]):
/// a claimed send is answered by that refusal, never by `outcome`. weft's `CreateSecret` sent
/// `no-such-environment` with `formation_id` left out and `scope: Environment`, which
/// `environment-scope-without-formation` answers (2026-11-26).
#[allow(
    clippy::type_complexity,
    reason = "the input and the bound names of each send, as `overlaps` builds them"
)]
fn unclaimed_sends(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    sends: Vec<(
        BTreeMap<String, Node>,
        BTreeMap<String, crate::scenario::InstanceName>,
    )>,
) -> Result<
    Vec<(
        BTreeMap<String, Node>,
        BTreeMap<String, crate::scenario::InstanceName>,
    )>,
    RefusalCause,
> {
    let mut unclaimed = Vec::with_capacity(sends.len());
    for send in sends {
        if !claimed_first(ir, command, outcome, &send.0)? {
            unclaimed.push(send);
        }
    }
    Ok(unclaimed)
}

/// Whether an input-guarded refusal the precedence plan reads before `outcome` holds on `input`,
/// so that refusal answers the send and `outcome` never does.
fn claimed_first(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    input: &BTreeMap<String, Node>,
) -> Result<bool, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    for branch in super::precedence::answers_before(ir.format(), command, outcome) {
        if !super::is_input_guarded_refusal(branch) {
            continue;
        }
        if let Some(guard) = input_guard(branch) {
            if decides(&facts, &[guard], true)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The send of the `exists: false` branch `outcome` over the row `focus` names with every Optional
/// reference whose `exists: false` is declared earlier left out (beyond10x/ess#283): an absent
/// reference reads no row, and the read carries on past it to the missing one. `None` where no
/// such reference is declared.
fn earlier_absent(
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    focus: &str,
    (input, bound): (
        &BTreeMap<String, Node>,
        &BTreeMap<String, crate::scenario::InstanceName>,
    ),
) -> Option<(
    BTreeMap<String, Node>,
    BTreeMap<String, crate::scenario::InstanceName>,
)> {
    let declared = |of: &ResolvedOutcome| {
        command
            .outcomes
            .iter()
            .position(|declared| declared.name == of.name)
    };
    let earlier: Vec<&str> = rows(command)
        .into_iter()
        .filter(|(via, _)| via.field() != focus && via.type_ref().is_optional())
        .filter(|(via, _)| {
            command
                .outcomes
                .iter()
                .find(|branch| {
                    is_absent(branch)
                        && matches!(&branch.condition, ResolvedCondition::Related { via: read, .. }
                            if read.field() == via.field())
                })
                .is_some_and(|branch| declared(branch) < declared(outcome))
        })
        .map(|(via, _)| via.field())
        .collect();
    if earlier.is_empty() {
        return None;
    }
    let mut sent = input.clone();
    let mut bound = bound.clone();
    for field in earlier {
        sent.remove(field);
        bound.remove(field);
    }
    Some((sent, bound))
}

/// The row's fields the guards read, observed before the command where a view shows them: the row
/// is a fact the scenario is about, not one it assumes.
fn observe_read(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    row: &Arrangement,
    steps: &mut Vec<super::ScenarioStep>,
    source: &mut BTreeSet<crate::scenario::EssSemanticRef>,
) {
    let read_fields: BTreeSet<String> = predicates(command)
        .iter()
        .flat_map(|predicate| subject_fact::read_by(ir, entity, predicate))
        .collect();
    if let Ok((observed, view)) = subject_fact::observe_fields(ir, entity, &read_fields, row) {
        steps.extend(observed);
        source.insert(view.into());
    }
}

/// The named row `row` between its decoys, at `first` in its block, pushed onto `steps`: a decoy
/// one before it and one after, each selecting another branch where one is found — and, where the
/// branch copies fields from the named row (`copied`, beyond10x/ess#270), a companion the guard
/// accepts too created before all of them and another after all of them ([`companion`]), so the
/// named row is neither the first nor the last row the guard accepts. Whether the branch copies a
/// field and neither companion was found.
fn surround(
    ir: &EssIr,
    (command, outcome, entity): (&ResolvedCommand, &ResolvedOutcome, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (first, input): (usize, &BTreeMap<String, Node>),
    (row, copied): (&Arrangement, &[&str]),
    (steps, source): (
        &mut Vec<super::ScenarioStep>,
        &mut BTreeSet<crate::scenario::EssSemanticRef>,
    ),
) -> bool {
    // A singleton entity has no row beside the named one, so it is alone (beyond10x/ess#287).
    if super::singleton::is_singleton(ir, entity) {
        steps.extend(row.steps.iter().cloned());
        source.extend(row.source.iter().cloned());
        return false;
    }
    // The companions' witnesses lie in a block of their own, one either side of its start: no
    // other row's, and one away from a multiple of `BLOCK`, so an enum reads another variant there.
    let base = first + BLOCK * (COMPANION - OWN);
    let branch = (command, outcome, entity);
    // A row beside the named one created under the identity the named row was created under is a
    // second row under one identity, which no target holds: it is not arranged. Only a row the
    // search steered onto an identity a guard reads meets one there (beyond10x/ess#693).
    let held = created_identity(ir, &row.steps, &row.instance);
    let apart = |beside: Option<Arrangement>| {
        beside.filter(|beside| {
            held.is_none() || created_identity(ir, &beside.steps, &beside.instance) != held
        })
    };
    let [before, after] = [(base - 1, Side::Below), (base + 1, Side::Above)].map(|(at, side)| {
        apart(companion(
            ir,
            branch,
            actors,
            at,
            input,
            (row, copied),
            side,
        ))
    });
    let lonely = !copied.is_empty() && before.is_none() && after.is_none();
    let owner = super::owner_of_row(ir, entity, &row.settled).map(|(_, owner)| owner.clone());
    let mut named = row.steps.clone();
    if let Some(before) = before {
        // A companion filed under the named row's owner follows the step creating that owner.
        let captured = owner.as_ref().and_then(|owner| {
            named.iter().position(|step| {
                matches!(step, super::ScenarioStep::CaptureInstance { instance, .. }
                    if instance == owner)
            })
        });
        match captured {
            Some(at) => {
                let after = at + 1;
                named.splice(after..after, before.steps);
            }
            None => steps.extend(before.steps),
        }
        source.extend(before.source);
    }
    for at in [first - 1, first + 1] {
        if at == first + 1 {
            steps.append(&mut named);
            source.extend(row.source.iter().cloned());
        }
        if let Some(decoy) = apart(decoy(ir, branch, actors, at, input, (row, copied))) {
            steps.extend(decoy.steps);
            source.extend(decoy.source);
        }
    }
    if let Some(after) = after {
        steps.extend(after.steps);
        source.extend(after.source);
    }
    lonely
}

/// A row beside the one the input names, under the further witness `at`: one on which the same
/// input selects another branch, where the stored-row search finds one, so an implementation
/// reading it in place of the named row answers otherwise — else the plain row there.
///
/// `copied` are the fields the branch copies from the named row (`{related: …}` through the
/// guard's input, beyond10x/ess#270): a row that also holds another value in each is searched for
/// first, so an implementation copying from it publishes another value.
fn decoy(
    ir: &EssIr,
    (command, outcome, entity): (&ResolvedCommand, &ResolvedOutcome, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
    input: &BTreeMap<String, Node>,
    (named, copied): (&Arrangement, &[&str]),
) -> Option<Arrangement> {
    let predicates = predicates(command);
    let other = |node: &Arrangement| {
        selects(ir, command, entity, Some(node), input)
            .map(|branch| branch.is_some_and(|branch| branch.name != outcome.name))
    };
    let apart = (!copied.is_empty())
        .then(|| {
            let steers = plain_steers(ir, entity, actors, at, named, copied);
            search_rows(
                ir,
                entity,
                actors,
                (at, None),
                &steered(&predicates, &steers),
                |node| Ok(other(node)? && copied.iter().all(|f| differs(node, named, f))),
            )
        })
        .flatten();
    apart
        .or_else(|| search_rows(ir, entity, actors, (at, None), &predicates, other))
        .or_else(|| row_at(ir, entity, actors, at, &[]))
}

/// The side of the named row's value a companion's copied values are sought on.
#[derive(Debug, Clone, Copy)]
enum Side {
    Below,
    Above,
}

/// A value next to `value` on `side` of it, for a value with an order: a text one character
/// shorter (a prefix sorts first) or with its last character repeated, a number one less or one
/// more. `None` for a value with no order to be on a side of — an enum variant, a flag — or no
/// next value.
fn beyond(value: &Node, side: Side) -> Option<Node> {
    match (value, side) {
        (Node::Text(text), Side::Below) => {
            let mut shorter = text.clone();
            shorter.pop()?;
            Some(Node::Text(shorter))
        }
        (Node::Text(text), Side::Above) => {
            let last = text.chars().last()?;
            Some(Node::Text(format!("{text}{last}")))
        }
        (Node::Number(number), side) => {
            let step = ess_primitives::facts::Number::decimal_literal(match side {
                Side::Below => "-1",
                Side::Above => "1",
            })?;
            number.checked_add(step).map(Node::Number)
        }
        _ => None,
    }
}

/// A second row the guard accepts beside the one the input names, under the further witness `at`
/// (beyond10x/ess#270): one on which the same input selects `outcome` too, holding another value
/// than the named row in the fields the branch copies from it (`copied`), so an implementation
/// copying from a row the guard accepts other than the one named publishes another value.
///
/// Searched for in three passes, each first under the named row's owner, where it has one — a row
/// filed elsewhere would answer a guard comparing the row's owner otherwise — then anywhere: every
/// copied field holding the value next to the named row's on `side` of it ([`beyond`]) where the
/// field is ordered, and another value where not, so the named row's value lies strictly between
/// two companions'; then every copied field holding another value; then at least one — a field
/// the guard pins to one value differs in no row it accepts. `None` where the branch copies
/// nothing, or no pass finds a row.
fn companion(
    ir: &EssIr,
    (command, outcome, entity): (&ResolvedCommand, &ResolvedOutcome, &EntityHandle),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
    input: &BTreeMap<String, Node>,
    (named, copied): (&Arrangement, &[&str]),
    side: Side,
) -> Option<Arrangement> {
    if copied.is_empty() {
        return None;
    }
    let predicates = predicates(command);
    let plain = plain_steers(ir, entity, actors, at, named, copied);
    let targets: Vec<(&str, Option<Node>)> = copied
        .iter()
        .map(|field| {
            let target = literal(named, field).and_then(|value| beyond(&value, side));
            (*field, target)
        })
        .collect();
    let ordered: Vec<(&str, Node)> = targets
        .iter()
        .filter_map(|(field, target)| {
            target
                .clone()
                .or_else(|| {
                    plain
                        .iter()
                        .find(|(held, _)| held == field)
                        .map(|(_, v)| v.clone())
                })
                .map(|value| (*field, value))
        })
        .collect();
    let on_side = |node: &Arrangement| {
        targets.iter().all(|(field, target)| match target {
            Some(target) => literal(node, field).as_ref() == Some(target),
            None => differs(node, named, field),
        })
    };
    let every = |node: &Arrangement| copied.iter().all(|field| differs(node, named, field));
    let any = |node: &Arrangement| copied.iter().any(|field| differs(node, named, field));
    let passes: [Pass<'_>; 3] = [(&ordered, &on_side), (&plain, &every), (&plain, &any)];
    // Which passes take the same rows: `on_side` takes what `every` takes where no copied field has
    // a value on a side, and `every` what `any` takes where one field is copied.
    let takes_alike = |earlier: usize, later: usize| {
        let sides = targets.iter().all(|(_, target)| target.is_none());
        let one = copied.len() == 1;
        match (earlier, later) {
            (0, 1) => sides,
            (1, 2) => one,
            (0, 2) => sides && one,
            _ => false,
        }
    };
    let owner = super::owner_of_row(ir, entity, &named.settled).map(|(_, owner)| owner);
    let unders: Vec<subject_fact::Under<'_>> = owner
        .into_iter()
        .map(|owner| Some((owner, false)))
        .chain([None])
        .collect();
    let fresh = COMPANION_WORK.with(|work| work.get().2);
    COMPANION_WORK.with(|work| {
        let (asked, searched, fresh) = work.get();
        work.set((asked + 1, searched, fresh));
    });
    // Each pass that found nothing, with the searches it cut ([`cuts`]).
    let mut empty: Vec<(usize, usize)> = Vec::new();
    for (index, (steers, accepts)) in passes.into_iter().enumerate() {
        // A pass steered toward the same values as one that found nothing, taking the same rows,
        // runs the same searches and finds nothing either: only the searches they cut are counted.
        let repeated = empty
            .iter()
            .find(|(earlier, _)| passes[*earlier].0 == steers && takes_alike(*earlier, index));
        if let (Some((_, cut)), false) = (repeated, fresh) {
            add_cuts(*cut);
            empty.push((index, *cut));
            continue;
        }
        let before = cuts();
        let hints = steered(&predicates, steers);
        for under in &unders {
            COMPANION_WORK.with(|work| {
                let (asked, searched, fresh) = work.get();
                work.set((asked, searched + 1, fresh));
            });
            let found = search_rows(ir, entity, actors, (at, *under), &hints, |node| {
                Ok(selects(ir, command, entity, Some(node), input)?
                    .is_some_and(|branch| branch.name == outcome.name)
                    && accepts(node))
            });
            if found.is_some() {
                return found;
            }
        }
        empty.push((index, cuts().saturating_sub(before)));
    }
    None
}

thread_local! {
    /// How many times [`companion`] was asked and how many stored-row searches it ran on this
    /// thread, and whether a pass alike to one that found nothing is searched again
    /// ([`companion_work`]).
    static COMPANION_WORK: std::cell::Cell<(u64, u64, bool)> = const { std::cell::Cell::new((0, 0, false)) };
}

/// `run`'s result, with how many times a companion row was searched for ([`companion`]) and how
/// many stored-row searches that took on this thread while it ran. Where `fresh` is set, a pass
/// alike to one that found nothing is searched again, as every pass was before. The work a test
/// bounds; not part of the suite.
#[doc(hidden)]
pub fn companion_work<R>(fresh: bool, run: impl FnOnce() -> R) -> (R, u64, u64) {
    let (asked, searched, was) = COMPANION_WORK.with(std::cell::Cell::get);
    COMPANION_WORK.with(|work| work.set((asked, searched, fresh)));
    let out = run();
    let (after_asked, after_searched, _) = COMPANION_WORK.with(std::cell::Cell::get);
    COMPANION_WORK.with(|work| work.set((after_asked, after_searched, was)));
    (out, after_asked - asked, after_searched - searched)
}

/// How many times [`companion`] was asked and how many stored-row searches it ran on this thread
/// ([`COMPANION_WORK`]).
pub(super) fn taken_companion_work() -> (u64, u64) {
    let (asked, searched, _) = COMPANION_WORK.with(std::cell::Cell::get);
    (asked, searched)
}

/// Adds `more`, the askings and the searches, to the counts of [`COMPANION_WORK`] on this thread.
pub(super) fn add_companion_work(more: (u64, u64)) {
    COMPANION_WORK.with(|work| {
        let (asked, searched, fresh) = work.get();
        work.set((asked + more.0, searched + more.1, fresh));
    });
}

/// Whether a pass alike to one that found nothing is searched again on this thread
/// ([`companion_work`]).
pub(super) fn companion_fresh() -> bool {
    COMPANION_WORK.with(std::cell::Cell::get).2
}

/// The arrangements as an own scenario, the strict searches and the most arrangements open at
/// once on this thread ([`OWN_WORK`]).
pub(super) fn taken_own_work() -> (u64, u64, usize) {
    OWN_WORK.with(std::cell::Cell::get)
}

/// Adds `more` to [`OWN_WORK`] on this thread: the first two counts are summed and the most open
/// at once is the larger of the two, as [`own_worked`] keeps it.
pub(super) fn add_own_work(more: (u64, u64, usize)) {
    OWN_WORK.with(|work| {
        let (arranged, strict, deepest) = work.get();
        work.set((arranged + more.0, strict + more.1, deepest.max(more.2)));
    });
}

/// The own-scenario arrangements carrying chosen values built, the chosen-values runs the nesting
/// bound stopped, and the arrangements carrying chosen values asked for, on this thread
/// ([`OWN_OVERLAY_WORK`]).
pub(super) fn taken_own_overlay_work() -> (u64, u64, u64) {
    OWN_OVERLAY_WORK.with(std::cell::Cell::get)
}

/// Adds `more`, the arrangements built, the runs stopped and the arrangements asked for, to
/// [`OWN_OVERLAY_WORK`] on this thread.
pub(super) fn add_own_overlay_work(more: (u64, u64, u64)) {
    OWN_OVERLAY_WORK.with(|work| {
        let (built, stopped, asked) = work.get();
        work.set((built + more.0, stopped + more.1, asked + more.2));
    });
}

/// Whether a search for a row beside, or an arrangement as an own scenario, is open on this
/// thread ([`BESIDE_OPEN`], [`OWN_OPEN`]).
pub(super) fn beside_or_own_open() -> bool {
    BESIDE_OPEN.with(|open| !open.borrow().open.is_empty()) || own_depth() > 0
}

/// One pass of the [`companion`] search: the values its rows are steered toward, and what it takes.
type Pass<'a> = (&'a [(&'a str, Node)], &'a dyn Fn(&Arrangement) -> bool);

/// What `row` holds in `field`, where it is a literal.
fn literal(row: &Arrangement, field: &str) -> Option<Node> {
    match &row.settled.get(field)?.value {
        crate::scenario::ScenarioValue::Literal { value } => Some(value.clone()),
        _ => None,
    }
}

/// Whether `node` holds another value in `field` than `named`.
fn differs(node: &Arrangement, named: &Arrangement, field: &str) -> bool {
    let held = |row: &Arrangement| row.settled.get(field).map(|held| held.value.clone());
    held(node) != held(named)
}

/// The value the plain row at the further witness `at` holds in each of `copied` where it differs
/// from what `named` holds there: the value a row apart from the named one is steered toward.
fn plain_steers<'f>(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    at: usize,
    named: &Arrangement,
    copied: &[&'f str],
) -> Vec<(&'f str, Node)> {
    let Some(plain) = row_at(ir, entity, actors, at, &[]) else {
        return Vec::new();
    };
    copied
        .iter()
        .filter_map(|field| {
            let other = literal(&plain, field)?;
            (Some(&other) != literal(named, field).as_ref()).then_some((*field, other))
        })
        .collect()
}

/// The command's predicates, then each side of every predicate joined with each field holding its
/// value in `steers`, then those values alone: the stored-row search tries the literals its hints
/// name, so a row on either side of the guard is tried with them.
fn steered(predicates: &[Predicate], steers: &[(&str, Node)]) -> Vec<Predicate> {
    let steers: Vec<Predicate> = steers
        .iter()
        .filter_map(|(field, value)| {
            Some(Predicate::AnyOf {
                path: FactPath::new(field).ok()?,
                values: vec![super::fact_value(value)?],
            })
        })
        .collect();
    let mut hints = predicates.to_vec();
    if steers.is_empty() {
        return hints;
    }
    for predicate in predicates {
        for side in [
            predicate.clone(),
            Predicate::Not(Box::new(predicate.clone())),
        ] {
            hints.push(Predicate::All(
                std::iter::once(side)
                    .chain(steers.iter().cloned())
                    .collect(),
            ));
        }
    }
    hints.extend(steers);
    hints
}

/// The first row of `entity` the stored-row search reaches under the further witness `at`, filed
/// under `under` where it names an owner, that `accepts` takes.
fn search_rows(
    ir: &EssIr,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (at, under): (usize, subject_fact::Under<'_>),
    hints: &[Predicate],
    accepts: impl Fn(&Arrangement) -> Result<bool, RefusalCause>,
) -> Option<Arrangement> {
    subject_fact::search_under(
        ir,
        entity,
        actors,
        hints,
        (Distinction::further(at), "related decoy"),
        &[],
        under,
        |node| Ok(accepts(node)?.then_some(())),
    )
    .map(|(row, ())| row)
    .ok()
}

/// The input that reaches the `exists: false` branch: a fresh identity for `field`, and — where the
/// command declares an input-guarded refusal, else an accepting branch guarded by its input — an
/// input that guard takes, so the witness holds the precedence order: on a missing row,
/// `exists: false` answers before an input refusal and before any accepting branch, whatever the
/// input. A refusal is preferred because it is the nearest step after `exists: false`.
fn without_row(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    field: &str,
    distinction: Distinction,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let inputs = without_row_each(ir, command, entity, field, distinction)?;
    if !missing_late(ir, command) {
        return inputs.into_iter().next().ok_or_else(unarranged);
    }
    // Under the one rule an input-guarded refusal answers before the row is read: the input sent
    // for the missing row is one no such refusal claims.
    for input in &inputs {
        if input_refusal_taking(ir, command, input)?.is_none() {
            return Ok(input.clone());
        }
    }
    let fresh = inputs
        .first()
        .and_then(|input| input.get(field).cloned())
        .ok_or_else(unarranged)?;
    unclaimed(ir, command, (field, &fresh), distinction, &|_| {})
}

/// Whether the command's precedence plan reads a missing row the input names after the addressed
/// row's existence and held state and after the input-guarded refusals: under the one rule
/// (`docs/design/generic-language-features.md` § G4), where its `exists: false` branch leads
/// [`Phase::PresentRelated`].
fn missing_late(ir: &EssIr, command: &ResolvedCommand) -> bool {
    PrecedencePlan::new(command, ir.format())
        .branches(Phase::PresentRelated)
        .iter()
        .any(|branch| {
            matches!(
                branch.condition,
                ResolvedCondition::Related {
                    via: ResolvedRelatedVia::Input { .. },
                    test: ResolvedRelatedTest::Absent,
                    ..
                }
            )
        })
}

/// Under the one rule, `input` with the one row the command reads through a required input pointed
/// at an identity no row carries, and `bound` without that field: a send the addressed record's
/// existence and held state answer before the missing row (`docs/design/generic-language-features.md`
/// § G4), so a target reading the row first answers its `exists: false` and fails. `None` below the
/// rule, on a command reading several rows, an Optional reference or a stored one, and where the
/// row read is the one the command addresses ([`reads_addressed_row`]): naming an identity no row
/// carries there is the addressed record's own absence, which existence answers.
#[allow(
    clippy::type_complexity,
    reason = "the input and the bound names one send is built from"
)]
pub(super) fn missing_row_send(
    ir: &EssIr,
    command: &ResolvedCommand,
    input: &BTreeMap<String, Node>,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
) -> Option<(
    BTreeMap<String, Node>,
    BTreeMap<String, crate::scenario::InstanceName>,
)> {
    if !missing_late(ir, command)
        || several(command)
        || optional(command)
        || stored::field(command).is_some()
        || reads_any_addressed_row(command)
    {
        return None;
    }
    let (via, _) = read(command)?;
    let field = via.field();
    let fresh = fresh_identity(ir, command, field, Some(input)).ok()?;
    let mut missing = input.clone();
    super::set_at(&mut missing, field, Some(fresh));
    let mut unbound = bound.clone();
    unbound.remove(field);
    Some((missing, unbound))
}

/// The first input-guarded refusal the plan reads whose guard `input` satisfies: the branch that
/// answers `input` before any related row is read under the one rule. `None` where none does.
fn input_refusal_taking<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    input: &BTreeMap<String, Node>,
) -> Result<Option<&'c ResolvedOutcome>, RefusalCause> {
    let facts = flatten(ir, command, input).map_err(RefusalCause::WitnessRejected)?;
    for refusal in PrecedencePlan::new(command, ir.format()).branches(Phase::InputRefusal) {
        if !super::is_input_guarded_refusal(refusal) {
            continue;
        }
        if let Some(guard) = input_guard(refusal) {
            if decides(&facts, &[guard], true)? {
                return Ok(Some(*refusal));
            }
        }
    }
    Ok(None)
}

/// The `exists: false` scenario's own input for the missing row, and every other input sent for
/// that row first with the branch expected to answer it. Below the one rule the missing row answers
/// first, so the first input is the scenario's and each other is answered by `outcome`. Under the
/// rule an input-guarded refusal answers before the row is read: the scenario's own input is the
/// first that no such refusal claims (a further one searched for where every one is claimed), and
/// each other input is answered by the refusal claiming it, or by `outcome` where none does.
#[allow(
    clippy::type_complexity,
    reason = "the inputs and the branch each is answered by, read once by the caller"
)]
fn missing_sends<'c>(
    ir: &EssIr,
    command: &'c ResolvedCommand,
    outcome: &'c ResolvedOutcome,
    inputs: Vec<BTreeMap<String, Node>>,
    (field, distinction): (&str, Distinction),
    decided: &dyn Fn(&mut BTreeMap<String, Node>),
) -> Result<
    (
        BTreeMap<String, Node>,
        Vec<(BTreeMap<String, Node>, &'c ResolvedOutcome)>,
    ),
    RefusalCause,
> {
    // Each input is decided on the rows beside it names, as it is sent; one that comes out as an
    // input already held is the same send, and is not written twice (beyond10x/ess#693).
    let mut held: Vec<BTreeMap<String, Node>> = Vec::with_capacity(inputs.len());
    for mut input in inputs {
        decided(&mut input);
        if !held.contains(&input) {
            held.push(input);
        }
    }
    let inputs = held;
    if !missing_late(ir, command) {
        let mut each = inputs.into_iter();
        let own = each.next().ok_or_else(unarranged)?;
        return Ok((own, each.map(|input| (input, outcome)).collect()));
    }
    let mut answered = Vec::with_capacity(inputs.len());
    for input in inputs {
        let taking = input_refusal_taking(ir, command, &input)?;
        answered.push((input, taking));
    }
    let own = if let Some(at) = answered.iter().position(|(_, taking)| taking.is_none()) {
        answered.remove(at).0
    } else {
        let fresh = answered
            .first()
            .and_then(|(input, _)| input.get(field).cloned())
            .ok_or_else(unarranged)?;
        unclaimed(ir, command, (field, &fresh), distinction, decided)?
    };
    Ok((
        own,
        answered
            .into_iter()
            .map(|(input, taking)| (input, taking.unwrap_or(outcome)))
            .collect(),
    ))
}

/// An input naming `fresh` in `field` that no input-guarded refusal claims: the first the plain
/// candidates hold, else the first the candidates directed away from every such refusal's guard
/// hold (beyond10x/ess#731). Where none does, the refusal names the refusal that took the input.
fn unclaimed(
    ir: &EssIr,
    command: &ResolvedCommand,
    (field, fresh): (&str, &Node),
    distinction: Distinction,
    decided: &dyn Fn(&mut BTreeMap<String, Node>),
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    let guards: Vec<&Predicate> = command
        .outcomes
        .iter()
        .filter(|outcome| super::is_input_guarded_refusal(outcome))
        .filter_map(input_guard)
        .collect();
    let negated: Vec<Predicate> = guards
        .iter()
        .map(|guard| Predicate::Not(Box::new((*guard).clone())))
        .collect();
    let goals: Vec<&Predicate> = negated.iter().collect();
    let every = Predicate::All(negated.clone());
    let together: [&Predicate; 1] = [&every];
    let mut passes: Vec<&[&Predicate]> = vec![&[]];
    if !goals.is_empty() {
        passes.push(&goals);
    }
    if goals.len() > 1 {
        passes.push(&together);
    }
    let mut taken: Option<(&ResolvedOutcome, &Predicate)> = None;
    let mut tried = 0;
    // The plain candidates first, so an input found there is the one it always was; then those
    // directed to refute each input-guarded refusal; last those directed to refute all of them in
    // one goal, which the search over separate guards never asks for (beyond10x/ess#804).
    for directed in passes {
        for mut input in
            candidates(ir, command, directed, distinction).map_err(RefusalCause::NoWitness)?
        {
            super::set_at(&mut input, field, Some(fresh.clone()));
            decided(&mut input);
            tried += 1;
            match input_refusal_taking(ir, command, &input)? {
                None => return Ok(input),
                Some(refusal) => {
                    if taken.is_none() {
                        taken = input_guard(refusal).map(|guard| (refusal, guard));
                    }
                }
            }
        }
    }
    let Some((refusal, guard)) = taken else {
        return Err(unarranged());
    };
    let cut = crate::witness::cut_short(ir, command, &goals, distinction, false);
    Err(super::unsatisfied(
        &guards,
        format!(
            "{}, every such input taken first by `{}` ({guard})",
            super::rendered(&guards, false),
            refusal.name
        ),
        tried,
        cut,
    ))
}

/// Sends each of `others` for the missing row, each answered by the refusal it names: the
/// `exists: false` refusal (beyond10x/ess#227), or under the one rule an input-guarded refusal the
/// input selects. Only for refusals, which change nothing, so every send leaves the row missing for
/// the next.
fn send_each_without_row(
    ir: &EssIr,
    command: &ResolvedCommand,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    bound: &BTreeMap<String, crate::scenario::InstanceName>,
    others: Vec<(BTreeMap<String, Node>, &ResolvedOutcome)>,
    steps: &mut Vec<super::ScenarioStep>,
) {
    let command_ref = super::CommandRef::new(command.name.clone());
    for (other, outcome) in others {
        let Some(error) = &outcome.error else {
            continue;
        };
        let supplied = super::supply(ir, command, &other, None, None, bound);
        let expected = super::expect_error(ir, outcome, error, &supplied, &BTreeMap::new());
        steps.push(super::ScenarioStep::ExecuteCommand {
            command: command_ref.clone(),
            actor: actors.get(&command.name).cloned(),
            input: supplied,
            caller: BTreeMap::new(),
        });
        steps.push(super::ScenarioStep::ExpectOutcome {
            outcome: super::OutcomeRef::new(command_ref.clone(), outcome.name.clone()),
        });
        steps.push(expected);
    }
}

/// [`without_row`] for every input guard of the command: one input per input-guarded refusal and
/// per accepting branch guarded by its input, each taken by that guard, in that order, without
/// repeats — so the `exists: false` scenario sends the missing row with each of them, and a target
/// answering any one of those branches before reading the row fails (beyond10x/ess#227). Where no
/// guard is satisfied, the plain witness.
fn without_row_each(
    ir: &EssIr,
    command: &ResolvedCommand,
    entity: &EntityHandle,
    field: &str,
    distinction: Distinction,
) -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
    let fresh = fresh_identity(ir, command, field, None)?;
    let refusals = command
        .outcomes
        .iter()
        .filter(|outcome| super::is_input_guarded_refusal(outcome))
        .filter_map(input_guard);
    let accepting: Vec<&Predicate> = refusals
        .chain(
            command
                .outcomes
                .iter()
                .filter(|outcome| outcome.error.is_none())
                .filter_map(input_guard),
        )
        .collect();
    let mut inputs: Vec<BTreeMap<String, Node>> = Vec::new();
    for guard in &accepting {
        let found =
            candidates(ir, command, &[*guard], distinction).map_err(RefusalCause::NoWitness)?;
        for input in found {
            let facts = flatten(ir, command, &input).map_err(RefusalCause::WitnessRejected)?;
            if decides(&facts, &[*guard], true)? {
                if !inputs.contains(&input) {
                    inputs.push(input);
                }
                break;
            }
        }
    }
    if inputs.is_empty() {
        inputs.extend(
            candidates(ir, command, &[], distinction)
                .map_err(RefusalCause::NoWitness)?
                .into_iter()
                .take(1),
        );
    }
    if inputs.is_empty() {
        return Err(RefusalCause::GuardUnsatisfiable {
            predicate: format!("no row of `{}` for `input.{field}`", entity.name()),
            tried: 0,
            cut: 0,
        });
    }
    Ok(inputs
        .into_iter()
        .map(|mut input| {
            super::set_at(&mut input, field, Some(fresh.clone()));
            input
        })
        .collect())
}

/// A row of the related entity and an input that together select `outcome`, and the distinction
/// the row was arranged at.
///
/// The row is searched for as a `when_subject` branch's is (`subject_fact::search_within`): every
/// creator, and the moves after it, steered toward the command's predicates over the row, so each
/// side of a predicate over a stored field alone — `plan == Basic` — is reached on a row that holds
/// it. For each row the input is searched with every row/input comparison grounded on the row's
/// value; where the caller chose the input, only that one is tried. `(base, distinction,
/// arranging)` names the block of distinctions the row is arranged in, the witness it is for — its
/// place in the block and the distinction its input is searched at — and the entities being
/// arranged around it. A `goal` further requires every predicate it names to read as it says on
/// the row, crossed with the input.
///
/// `fixed` are the input fields whose value the arrangement already decided — a struct identity
/// the subject was created under, sent as the captured instance (beyond10x/ess#521): every input
/// tried holds that value there, and the row is steered toward it instead, so a guard reading a
/// member of it is decided on the value the command is sent.
// One argument per thing the search is told (the goal joined the seven, beyond10x/ess#211).
#[allow(clippy::too_many_arguments)]
fn with_row(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (base, distinction, arranging): (usize, Distinction, &[&EntityHandle]),
    chosen: Option<&BTreeMap<String, Node>>,
    goal: Option<&Goal>,
    around: Option<Around<'_>>,
    (pins, known, fixed): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
        &BTreeMap<String, Node>,
    ),
) -> Result<(Arrangement, usize, BTreeMap<String, Node>), RefusalCause> {
    with_row_where(
        ir,
        command,
        outcome,
        entity,
        actors,
        (base, distinction, arranging),
        (chosen, goal, around),
        (pins, known, fixed),
        &|_| true,
    )
}

/// [`with_row`], offering the branch only the rows `admits` takes: a row it refuses is passed over
/// and the search goes on along it, and on to the next creator.
#[allow(
    clippy::type_complexity,
    reason = "the arguments of `with_row`, grouped as it reads them"
)]
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn with_row_where(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    entity: &EntityHandle,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    (base, distinction, arranging): (usize, Distinction, &[&EntityHandle]),
    (chosen, goal, around): (
        Option<&BTreeMap<String, Node>>,
        Option<&Goal>,
        Option<Around<'_>>,
    ),
    (pins, known, fixed): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
        &BTreeMap<String, Node>,
    ),
    admits: &dyn Fn(&Arrangement) -> bool,
) -> Result<(Arrangement, usize, BTreeMap<String, Node>), RefusalCause> {
    let mut guards: Vec<&Predicate> = command.outcomes.iter().filter_map(input_guard).collect();
    // An external branch's own guard, so an input it admits is among the candidates
    // (beyond10x/ess#464).
    if let Some(predicate) = subject_fact::external_input(&outcome.condition) {
        guards.push(predicate);
    }
    let predicates = predicates(command);
    // A related row's instant ordered against the current time is arranged only through its
    // creator's input, as a `now_offset` (ess/22, A3); one nothing can carry is refused by name.
    if let Some(refusal) = subject_fact::now_uncarried(ir, entity, &predicates, false) {
        return Err(refusal);
    }
    // The input field this row is sent through, where an input guard reads it: the send names the
    // row, so the guard reads the identity the row was created under (beyond10x/ess#693). So does a
    // guard over a row beside reading that field: `tools` of a second row must name the identity
    // this row is sent under, not one chosen before it. So does a predicate over this row reading
    // that input as `input.<field>` (`split_part(input.unit_id, ":", 1) != input.plan_id`): it is
    // decided on the identity the row is sent under, `docs/design/text-split-part.md`.
    let own_via = read(command).map(|(via, _)| via).filter(|via| {
        guards_read(&guards, via) || beside_reads(around, via) || reads_own_via(&predicates, via)
    });
    let first = block_start(base, distinction);
    // The rows beside this one (beyond10x/ess#283): their comparisons with the input are tried
    // too, and an input is taken only where each leaves the branch to answer.
    let beside_hints = around.map(|around| around.hints(ir)).unwrap_or_default();
    let meets = |node: &Arrangement, input: &BTreeMap<String, Node>| {
        goal.is_none_or(|(falses, trues)| {
            let truth = |predicate: &Predicate| {
                subject_fact::row_truth_with(
                    ir,
                    entity,
                    &node.settled,
                    &node.unwritten,
                    Some(&node.state),
                    predicate,
                    Some((command, input)),
                )
            };
            falses.iter().all(|child| truth(child) == Truth::False)
                && trues.iter().all(|child| truth(child) == Truth::True)
        })
    };
    // The `defined(input.x)` tests the row's guards read, as input guards (`input_presence`).
    let presence = subject_fact::input_presence(ir, entity, &predicates);
    let claims = InputClaims::new(ir, command, outcome);
    let searched_once = SearchedOnce::default();
    // Whether a send renames a field `claims` reads to a row's identity ([`on_row`]): this row's
    // own, or a row's beside it.
    let renames_claimed = own_via
        .into_iter()
        .chain(
            around
                .map_or(&[][..], |around| around.rows)
                .iter()
                .map(|other| other.via)
                .filter(|via| guards_read(&guards, via)),
        )
        .any(|via| claims.reads(via.field()));
    // The inputs searched on a row: the command's input guards, every row/input comparison
    // grounded on the row, the rows beside it, and the further guards `extra`.
    let searched_inputs = |node: &Arrangement,
                           extra: &[Predicate]|
     -> Result<Vec<BTreeMap<String, Node>>, RefusalCause> {
        let grounded = subject_fact::grounded(ir, entity, &node.settled, &predicates);
        let mut searched = guards.clone();
        searched.extend(grounded.iter());
        searched.extend(beside_hints.iter());
        searched.extend(extra.iter());
        let inputs = searched_once
            .inputs(&searched, !grounded.is_empty(), || {
                let mut inputs = candidates(ir, command, &searched, distinction)?;
                if !grounded.is_empty() {
                    if let Ok(further) = candidates(ir, command, &searched, retry(distinction)) {
                        inputs.extend(further);
                    }
                }
                Ok(inputs)
            })
            .map_err(RefusalCause::NoWitness)?;
        // A predicate comparing the row's link to its owner with an input naming an owner is
        // decided only on an input naming an arranged owner: the row's own, or a second one
        // (beyond10x/ess#271). The caller sends the owner named through `Setup::bound`, and a
        // link input already bound (`pins`) names that owner whatever is chosen here.
        let mut inputs = subject_fact::naming_owners(ir, command, entity, node, inputs, pins);
        // An input field the arrangement decided is sent holding that value, whatever was
        // searched here (beyond10x/ess#521). Candidates that differed only there are one input
        // now, tried once where it first stands: a copy decides as the first did.
        for input in &mut inputs {
            input.extend(fixed.clone());
        }
        if !fixed.is_empty() {
            add_fixed_tried((1, 0));
            let mut seen = BTreeSet::new();
            inputs.retain(|input| seen.insert(input.clone()));
        }
        Ok(inputs)
    };
    // The rows passed over unsearched because no input selects `outcome` on them, while
    // `passing` holds; see `found` below.
    let passing = std::cell::Cell::new(true);
    let passed_over: RefCell<Vec<Arrangement>> = RefCell::new(Vec::new());
    // On a row `admits` takes, the first input tried that selects `outcome` there — and, `strict`,
    // witnesses every quantifier over a stored collection element by element. `pass` lets a row
    // on which no input selects `outcome` be passed over before its inputs are searched.
    let selecting_on = |node: &Arrangement,
                        strict: bool,
                        pass: bool|
     -> Result<Option<BTreeMap<String, Node>>, RefusalCause> {
        if !admits(node) {
            return Ok(None);
        }
        // A stored field holding a row the steps captured is decided on the identity that row
        // was created under, which is what a comparison with the input reads.
        let beside_steps: Vec<&[super::ScenarioStep]> = std::iter::once(known)
            .chain(
                around
                    .map_or(&[][..], |around| around.rows)
                    .iter()
                    .map(|other| other.row.steps.as_slice()),
            )
            .collect();
        let literal = literal_instances(ir, node, &beside_steps);
        let node = literal.as_ref().unwrap_or(node);
        // Every input tried would be refused here (design option D): the row is never the one
        // found, and only its input search could have answered, with a failure.
        if pass && passing.get() && refused_whatever_input(ir, command, outcome, entity, node) {
            if chosen.is_none() {
                passed_over.borrow_mut().push(node.clone());
            }
            return Ok(None);
        }
        let picks = row_picks(ir, command, entity, node);
        // The input as it is sent: every field naming a row whose identity a guard reads holds
        // that row's identity — this row's, and each row's beside it (beyond10x/ess#693).
        let decides = |input: &BTreeMap<String, Node>| {
            meets(node, input)
                && around.is_none_or(|around| around.admits(ir, input))
                && !claims.claims(ir, command, input)
                && chooses(
                    ir,
                    command,
                    outcome,
                    entity,
                    (node, picks.as_deref()),
                    input,
                )
                && (!strict
                    || subject_fact::witnesses_elements(
                        ir,
                        command,
                        entity,
                        &predicates,
                        node,
                        input,
                    ))
        };
        let takes = |input: &BTreeMap<String, Node>| {
            if !fixed.is_empty() {
                add_fixed_tried((0, 1));
            }
            // An input an earlier input-guarded refusal claims is claimed on every send made of
            // it where no field the refusal reads is renamed to a row below: the send and its
            // renamed twin both select that refusal, so neither is taken.
            if !renames_claimed && claims.claims(ir, command, input) {
                return None;
            }
            let mut input = input.clone();
            if let Some(via) = own_via {
                on_row(ir, &mut input, via, node);
            }
            let rows = around.map_or(&[][..], |around| around.rows);
            let mut same = input.clone();
            for other in rows {
                if guards_read(&guards, other.via) {
                    on_row(ir, &mut input, other.via, &other.row);
                }
            }
            if decides(&input) {
                return Some(input);
            }
            // A guard reading this row's input beside another input naming a row of the same
            // entity, `input.app_id == input.peer_id`, may need one row named through both: the
            // send naming this row through each such input is tried too, where the branch is left
            // to answer on this row read through it (beyond10x/ess#693).
            own_via.and_then(|_| created_identity(ir, &node.steps, &node.instance))?;
            let mut renamed = Vec::new();
            for other in rows {
                if !guards_read(&guards, other.via) {
                    continue;
                }
                if other.entity == entity {
                    on_row(ir, &mut same, other.via, node);
                    renamed.push(other.via.field());
                } else {
                    on_row(ir, &mut same, other.via, &other.row);
                }
            }
            (!renamed.is_empty()
                && decides(&same)
                && renamed.iter().all(|field| {
                    leaves_to(ir, (command, outcome), (field, entity, node), Some(&same))
                        .is_ok_and(|truth| truth == Truth::True)
                }))
            .then_some(same)
        };
        let found = if let Some(chosen) = chosen {
            takes(chosen)
        } else {
            searched_inputs(node, &[])?
                .into_iter()
                .find_map(|input| takes(&input))
        };
        // A row's guard testing whether an Optional input is sent is decided only on an input
        // that leaves it out, which the plain inputs never do: those inputs are tried where the
        // plain ones select nothing on this row, so a row they already decide keeps its input.
        if found.is_some() || chosen.is_some() || presence.is_empty() {
            return Ok(found);
        }
        Ok(searched_inputs(node, &presence)
            .unwrap_or_default()
            .into_iter()
            .find_map(|input| takes(&input)))
    };
    // A row that selects `outcome` only through a step setting off a binding that writes what the
    // guards read holds those values until the binding runs, and a target running it at once
    // answers otherwise: it is passed over, and the first such binding named where nothing else
    // is found ([`rewritten`]). The steps before the send are the row's own, the branch's own
    // arrangement (`known`) and the rows beside.
    let read = rewritten::read(ir, entity, &predicates);
    let before: Vec<&[super::ScenarioStep]> = std::iter::once(known)
        .chain(
            around
                .map_or(&[][..], |around| around.rows)
                .iter()
                .map(|other| other.row.steps.as_slice()),
        )
        .collect();
    let passed: RefCell<Option<rewritten::Rewrite>> = RefCell::new(None);
    let selecting = |node: &Arrangement,
                     strict: bool,
                     pass: bool|
     -> Result<Option<BTreeMap<String, Node>>, RefusalCause> {
        let found = selecting_on(node, strict, pass)?;
        if found.is_some() {
            if let Some(rewrite) = rewritten::rewriting(ir, entity, &read, node, &before) {
                passed.borrow_mut().get_or_insert(rewrite);
                return Ok(None);
            }
        }
        Ok(found)
    };
    // The row is steered toward the values the decided input fields hold, beside the command's own
    // predicates (beyond10x/ess#521); with none decided, the hints are those predicates alone.
    // An input guard over the field the row is sent through is carried onto the row's identity, so
    // a row on either side of it is tried (beyond10x/ess#693).
    let hints = [
        predicates.clone(),
        subject_fact::grounded_on_input(ir, entity, fixed, &predicates),
        own_via.map_or_else(Vec::new, |via| on_identity(ir, entity, &guards, via)),
        // A predicate over this row reading the input it is sent through is carried onto the
        // row's identity too, every other input held where the arrangement fixed it
        // (`docs/design/text-split-part.md`).
        own_via.map_or_else(Vec::new, |via| {
            subject_fact::grounded_on_identity(ir, entity, fixed, &predicates, via.field())
        }),
    ]
    .concat();
    // A search that finds no row meeting the guards decided on the identities sent — this row's,
    // and each row's beside it — is refused naming them (beyond10x/ess#693).
    let sent_as: Vec<&str> = own_via
        .into_iter()
        .chain(
            around
                .map_or(&[][..], |around| around.rows)
                .iter()
                .map(|other| other.via)
                .filter(|via| guards_read(&guards, via)),
        )
        .map(ResolvedRelatedVia::field)
        .collect();
    let decided: Vec<String> = sent_as
        .iter()
        .flat_map(|field| reading_only(&guards, field))
        .map(|guard| format!("`{guard}`"))
        .collect();
    let label = if decided.is_empty() {
        "related row".to_owned()
    } else {
        format!(
            "related row, its input decided on the rows sent under {},",
            decided.join(" and ")
        )
    };
    // A row the deployment provides and no outcome creates is resolved as an entity fixture in
    // each of its states (ess/33); one an outcome creates is arranged by it, as before. That search
    // stops at the first row whose input search fails, so it passes no row over unsearched: one
    // row per state.
    let search = |hints: &[Predicate], strict: bool, under: subject_fact::Under<'_>| {
        if under.is_none() && super::provided::serves(ir, entity) {
            return super::provided::search(ir, entity, Distinction::further(first), |node| {
                selecting(node, strict, false)
            });
        }
        subject_fact::search_under(
            ir,
            entity,
            actors,
            hints,
            (Distinction::further(first), label.as_str()),
            arranging,
            under,
            |node| selecting(node, strict, true),
        )
    };
    // Where a quantifier over a stored collection of the row compares its elements with the input,
    // a row and input that witness it element by element are searched for first
    // (`subject_fact::witnesses_elements`, beyond10x/ess#240), and the plain search runs only where
    // none does. Every other command searches once, as it always did.
    let elementwise = subject_fact::has_elementwise(ir, entity, &predicates);
    let searched = |hints: &[Predicate], under: subject_fact::Under<'_>| {
        if elementwise {
            search(hints, true, under).or_else(|_| search(hints, false, under))
        } else {
            search(hints, false, under)
        }
    };
    // A comparison of a stored `Optional` field with the input steers no creator, so every row
    // the plain search reaches may leave that field out, and the comparison is `Unknown` on all of
    // them. Where the plain search finds nothing, it runs once more steered toward rows holding
    // each such field (`subject_fact::compared_presence`) and, where the caller chose the input,
    // toward the values it sends there, so a row the plain search decides keeps its witness.
    let present = subject_fact::compared_presence(ir, entity, &predicates);
    let steered = [
        hints.clone(),
        present.clone(),
        chosen.map_or_else(Vec::new, |chosen| {
            subject_fact::grounded_on_input(ir, entity, chosen, &predicates)
        }),
    ]
    .concat();
    let run = |under: subject_fact::Under<'_>| match searched(&hints, under) {
        Err(cause) if !present.is_empty() => searched(&steered, under).map_err(|_| cause),
        found => found,
    };
    // A link input already bound to an owner (`pins`) is sent naming that owner, so the side of a
    // link comparison where it names the row's own is reached only on a row filed under it: where
    // the row under an owner of its own selects no branch here, it is searched for there
    // (beyond10x/ess#271), and refused naming the first search's cause where that fails too.
    //
    // Where no pin speaks for one, a row of an owned entity is searched for under the row a search
    // is advancing that owns it ([`subject_fact::holding`], beyond10x/ess#553): the review a seal
    // stores, filed under the incident it seals, whose own commands read that incident.
    let attempt = || match run(None) {
        Ok(found) => Ok(found),
        Err(cause) => retry_under(ir, entity, (pins, known), cause, run),
    };
    // A row passed over unsearched is never the one found, and a search of rows keeps a failed
    // input search only as its cause where it finds no row: a row found is the row found trying
    // every row. Where none is found and the input search of a row passed over fails, the cause
    // could be that row's, so the search runs again trying every row.
    let mut found = attempt();
    if found.is_err()
        && passed_over
            .take()
            .iter()
            .any(|row| searched_inputs(row, &[]).is_err())
    {
        passing.set(false);
        found = attempt();
    }
    let (row, input) = found.map_err(|cause| match passed.take() {
        Some(rewrite) => rewritten::refused(command, outcome, entity, &rewrite, &cause),
        None => cause,
    })?;
    Ok((row, first, input))
}

/// Whether one of `guards`, the command's input guards, reads the input field `via` names a row
/// through. A row read through a stored field is named by no input, so no input guard reads it.
fn guards_read(guards: &[&Predicate], via: &ResolvedRelatedVia) -> bool {
    let ResolvedRelatedVia::Input { field, .. } = via else {
        return false;
    };
    guards.iter().any(|guard| {
        guard.fact_paths().iter().any(|path| {
            if !ess_domain::command::input_path::is_path(field) {
                return path.namespace() == field;
            }
            // A member of a struct input (ess/38, beyond10x/ess#640): a read at or below it.
            let segments: Vec<&str> = path.segments().iter().map(String::as_str).collect();
            ess_domain::command::input_path::reads_member(&segments, field)
        })
    })
}

/// Whether a predicate over a row arranged beside reads the input field `via` names a row through,
/// as `input.<field>`.
fn beside_reads(around: Option<Around<'_>>, via: &ResolvedRelatedVia) -> bool {
    let (Some(around), ResolvedRelatedVia::Input { field, .. }) = (around, via) else {
        return false;
    };
    around
        .rows
        .iter()
        .any(|row| reads_as_input(&predicates_over(around.command, row.via.field()), field))
}

/// Whether one of `predicates` over a row reads the input field `field` as `input.<field>`, whole
/// or a member of it.
fn reads_as_input(predicates: &[Predicate], field: &str) -> bool {
    predicates.iter().any(|predicate| {
        predicate.fact_paths().iter().any(|path| {
            let segments: Vec<&str> = path.segments().iter().map(String::as_str).collect();
            match segments.split_first() {
                Some((root, rest))
                    if *root == ess_domain::command::subject_fact::INPUT_NAMESPACE =>
                {
                    if ess_domain::command::input_path::is_path(field) {
                        ess_domain::command::input_path::reads_member(rest, field)
                    } else {
                        rest.first() == Some(&field)
                    }
                }
                _ => false,
            }
        })
    })
}

/// Whether one of `predicates` over the row sent through `via` reads that input itself as
/// `input.<field>`: the input names the row, so the predicate reads the identity the row was
/// created under, never a value chosen apart from it (`docs/design/text-split-part.md`).
fn reads_own_via(predicates: &[Predicate], via: &ResolvedRelatedVia) -> bool {
    match via {
        ResolvedRelatedVia::Input { field, .. } => reads_as_input(predicates, field),
        ResolvedRelatedVia::Subject { .. } => false,
    }
}

/// `input` with the field `via` reads holding the identity `row` was created under, as the send
/// naming `row` carries it (beyond10x/ess#693); unchanged where the target mints that identity.
fn on_row(
    ir: &EssIr,
    input: &mut BTreeMap<String, Node>,
    via: &ResolvedRelatedVia,
    row: &Arrangement,
) {
    if let Some(identity) = created_identity(ir, &row.steps, &row.instance) {
        super::set_at(input, via.field(), Some(identity));
    }
}

/// Every one of `guards` reading only the input field `via`, read over the identity of `entity`
/// instead: `kind == b` over the input becomes `kind == b` over the row, so a row search steered
/// by it tries rows on both sides of the guard (beyond10x/ess#693).
fn on_identity(
    ir: &EssIr,
    entity: &EntityHandle,
    guards: &[&Predicate],
    via: &ResolvedRelatedVia,
) -> Vec<Predicate> {
    onto_identity(ir, entity, guards, via.field())
}

/// [`on_identity`] for the input field `field` a row of `entity` is sent through, whatever names
/// it there: a related guard's `via`, or the subject a branch addresses
/// (story:an-identity-guard-below-unknown-instance-is-decided-on-the-row-sent).
pub(super) fn onto_identity(
    ir: &EssIr,
    entity: &EntityHandle,
    guards: &[&Predicate],
    field: &str,
) -> Vec<Predicate> {
    let identity = &ir.entity(entity).identity.name;
    let onto = |path: &FactPath| {
        let mut segments = vec![identity.clone()];
        segments.extend(path.segments()[1..].iter().cloned());
        FactPath::from_segments(segments)
    };
    reading_only(guards, field)
        .map(|guard| super::map_paths(guard, &onto))
        .collect()
}

/// The parts of `guards` reading only the input field `field`: a guard that reads nothing else
/// whole, else the parts of its `all:`, `any:` or `not:` that do, at any depth. A compound guard
/// such as `{all: [note_id == keep, 'not defined(why)']}` then steers a row search by its identity
/// part as the guard alone would; the search's goal still decides every guard on the row sent, so
/// a part only names the values tried
/// (story:an-identity-guard-below-unknown-instance-is-decided-on-the-row-sent).
pub(super) fn identity_parts<'g>(guards: &[&'g Predicate], field: &str) -> Vec<&'g Predicate> {
    fn parts<'g>(guard: &'g Predicate, field: &str, out: &mut Vec<&'g Predicate>) {
        let paths = guard.fact_paths();
        if !paths.is_empty() && paths.iter().all(|path| path.namespace() == field) {
            out.push(guard);
            return;
        }
        match guard {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    parts(child, field, out);
                }
            }
            Predicate::Not(child) => parts(child, field, out),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for guard in guards {
        parts(guard, field, &mut out);
    }
    out
}

/// Every one of `guards` whose facts are all of the input field `field`.
fn reading_only<'g>(
    guards: &'g [&'g Predicate],
    field: &'g str,
) -> impl Iterator<Item = &'g Predicate> + 'g {
    guards.iter().copied().filter(move |guard| {
        let paths = guard.fact_paths();
        !paths.is_empty() && paths.iter().all(|path| path.namespace() == field)
    })
}

/// The identity the row captured as `instance` was created under, where its creating step sent it
/// as a literal: the value the creating branch publishes as the new row's identity, read off the
/// arrangement's own steps through [`super::determined_payload`], scalar and struct alike
/// (beyond10x/ess#693). `None` where the target mints it, or no step of `steps` captured it.
pub(super) fn created_identity(
    ir: &EssIr,
    steps: &[super::ScenarioStep],
    instance: &crate::scenario::InstanceName,
) -> Option<Node> {
    use super::ScenarioStep;
    let at = steps.iter().position(|step| {
        matches!(step, ScenarioStep::CaptureInstance { instance: captured, .. } if captured == instance)
    })?;
    let ScenarioStep::CaptureInstance { event, field, .. } = &steps[at] else {
        return None;
    };
    let (input, sent) = steps[..at].iter().rev().find_map(|step| match step {
        ScenarioStep::ExecuteCommand { input, command, .. } => Some((input, command)),
        _ => None,
    })?;
    let taken = steps[..at].iter().rev().find_map(|step| match step {
        ScenarioStep::ExpectOutcome { outcome } => Some(outcome),
        _ => None,
    })?;
    let command = ir
        .commands()
        .values()
        .find(|command| super::CommandRef::new(command.name.clone()) == *sent)?;
    let branch = command
        .outcomes
        .iter()
        .find(|branch| branch.name == taken.outcome)?;
    super::determined_payload(ir, branch, event, input, &BTreeMap::new()).remove(field)
}

/// The search of [`with_row`] again, filed under an owner, after the plain one found no row:
/// under the owner a bound link input names, else under the row a search is advancing that owns
/// the entity; refused naming `cause` where that fails too.
fn retry_under<T>(
    ir: &EssIr,
    entity: &EntityHandle,
    (pins, known): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        &[super::ScenarioStep],
    ),
    cause: RefusalCause,
    run: impl Fn(subject_fact::Under<'_>) -> Result<T, RefusalCause>,
) -> Result<T, RefusalCause> {
    match (pins.values().next(), subject_fact::held_owner(ir, entity)) {
        (Some(pinned), _) => {
            run(Some((pinned, super::holds_none(ir, entity, known, pinned)))).map_err(|_| cause)
        }
        (None, Some(owner)) => run(Some((
            &owner.instance,
            super::holds_none(ir, entity, &owner.steps, &owner.instance),
        )))
        .map_err(|_| cause),
        (None, None) => Err(cause),
    }
}

fn entity_ref(entity: &EntityHandle) -> crate::scenario::EssSemanticRef {
    crate::scenario::EntityRef::from(entity).into()
}

/// A plain input for a command reading a related row, where a family other than this one chooses
/// the rest of the scenario — the existence family sending a creation twice for one identity. The
/// related row is arranged where the input is sent through [`drive`]; [`point_at_missing`] points
/// it at none instead.
pub(super) fn plain_input(
    ir: &EssIr,
    command: &ResolvedCommand,
    distinction: Distinction,
) -> Result<BTreeMap<String, Node>, RefusalCause> {
    candidates(ir, command, &[], distinction)
        .map_err(RefusalCause::NoWitness)?
        .into_iter()
        .next()
        .ok_or_else(unarranged)
}

/// `input` with the field the command's related guards read set to an identity no row carries.
///
/// The existence family's second call, for an identity a record already carries: the command's
/// own identity is checked before the related row is read, so a target that reads the missing row
/// first answers `exists: false` where `existing_instance:` is declared (beyond10x/ess#211).
pub(super) fn point_at_missing(
    ir: &EssIr,
    command: &ResolvedCommand,
    input: &mut BTreeMap<String, Node>,
) -> Result<(), RefusalCause> {
    let (via, _) = read(command).ok_or_else(unarranged)?;
    let fresh = fresh_identity(ir, command, via.field(), Some(&*input))?;
    super::set_at(input, via.field(), Some(fresh));
    Ok(())
}
