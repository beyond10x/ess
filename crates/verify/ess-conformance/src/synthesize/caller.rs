//! Synthesis for a model whose commands depend on who sends them (source format `ess/16`,
//! beyond10x/ess#168, `docs/design/caller-values.md`).
//!
//! An actor declares `attributes:` its credential carries; a command reads one as a value
//! (`{caller: account_id}`) or compares one in a guard (`caller.agent_id`). Nothing else in
//! synthesis knows what a caller is, and nothing has to: under a fixed **assignment** — which of two
//! callers sends each command — every caller read is a constant, and the model it leaves is one the
//! rest of this module already synthesizes. So:
//!
//! 1. Two callers are chosen, `first` and `second`: one value per attribute each, from the
//!    attribute's type by the witness builder, far from every witness an input is given.
//! 2. The model is read under an assignment by writing the assigned caller's values in place of
//!    every read — a value source becomes the literal, a guard's `caller.<attribute>` operand the
//!    literal — and synthesized as any other.
//! 3. Every command step of the result is marked with the caller its assignment sends it as, so the
//!    target sends it authenticated as that caller (suite/26, [`crate::caller_values`]).
//!
//! The suite is the one synthesized with **every** command sent by `first`. A branch that assignment
//! cannot reach — the refusal for a caller who is not the record's agent, where the record was made
//! by `first` — is taken from the assignment that sends the command under test as `second` and
//! everything that arranges it as `first`, so the refusal is witnessed with two callers.
//!
//! Then every scenario that sends a command reading the caller runs a second time, in the same
//! scenario, with the two callers' roles swapped (its instances renamed): created by `second` and
//! carrying `second`'s account; refused to `first` on `second`'s note. An implementation that
//! answers one caller by name — records one fixed account, refuses everyone but one caller — fails
//! the half in which that caller's role is the other one. A scenario whose steps cannot be run twice
//! in one scenario (a fixture prelude, a retained replay, a periodic check) keeps its first run only.

mod arranged;
mod readings;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{
    EntityHandle, EssIr, ResolvedActor, ResolvedCommand, ResolvedCondition, ResolvedField,
    ResolvedInstance, ResolvedOutcome, ResolvedPayloadField, ResolvedPayloadValue,
    ResolvedRelatedTest, ResolvedRelatedVia, ResolvedRowSetTest, ResolvedSubject, ResolvedView,
};
use ess_domain::command::caller_value::CALLER_NAMESPACE;
use ess_domain::command::subject_fact::INPUT_NAMESPACE;
use ess_domain::name::QualifiedName;
use ess_primitives::facts::{FactPath, FactValue};
use ess_primitives::node::Node;
use ess_primitives::predicate::{CompareOp, Operand, Predicate};

use super::{grant, synthesize_plain, Focus, Note, SeedAdmissionError, Synthesis};
use crate::scenario::{
    ConformanceScenario, EntityRef, EventRef, InstanceName, InstantName, ScenarioId, ScenarioStep,
    ScenarioValue, ViewExpectation,
};
use crate::value_invariant::{Selector, Witness};
use crate::witness::{candidates, Distinction, MAX_CANDIDATES};

/// How far the two callers' values sit from the plain witness: past every further instance an
/// arrangement numbers, and short of [`Distinction::UNKNOWN`], so no input witness shares one.
const FIRST: usize = 1 << 18;

/// The suffix a swapped run's instances are renamed with, so they bind apart from the first run's.
const SWAPPED: &str = "swapped";

/// The first witness a swapped run's caller-supplied identities are drawn from: between the
/// callers' own values and [`Distinction::UNKNOWN`], past every further instance an arrangement
/// numbers (beyond10x/ess#275).
const SWAPPED_IDENTITY: usize = 1 << 19;

/// How many further witnesses one swapped identity may try before the scenario keeps its first run
/// only: a type with fewer values than the suite sends identities runs out.
const SWAPPED_TRIES: usize = 64;

/// Whether any actor of the model declares an attribute its credential carries.
pub(super) fn uses(ir: &EssIr) -> bool {
    ir.actors()
        .values()
        .any(|actor| !actor.attributes.is_empty())
}

/// Marks every command step of a scenario built after the caller readings, from the model itself,
/// with the caller the suite sends every command as, `first`: a one-time outcome's disclosure
/// scenarios (beyond10x/ess#550). A step already sent as a caller keeps it, and a model no command
/// of which reads its caller is left alone, so its suite keeps its bytes.
pub(super) fn send_as_first(ir: &EssIr, scenario: &mut ConformanceScenario) {
    if !uses(ir) {
        return;
    }
    let Some(callers) = Callers::of(ir) else {
        return;
    };
    if reading(ir, &callers).is_empty() {
        return;
    }
    for step in &mut scenario.steps {
        if matches!(step, ScenarioStep::ExecuteCommand { caller, .. } | ScenarioStep::ExecuteCommandWithoutInput { caller, .. } if !caller.is_empty())
        {
            continue;
        }
        mark(ir, &callers, &|_| Who::First, step);
    }
}

/// Sends every read of a view that selects its rows by a caller attribute (ess/39) and carries no
/// caller yet as `first`, the caller the suite sends every command as: the reads of the scenarios
/// built after the caller readings (read grants, disclosure cells). A read the caller readings
/// sent keeps its caller, and a model with no such view is left alone, so its suite keeps its
/// bytes.
pub(super) fn send_reads_as_first(
    ir: &EssIr,
    seeds: &super::AdmittedSeeds,
    suite: &mut crate::scenario::ConformanceSuite,
) {
    if !uses(ir) {
        return;
    }
    let Some(callers) = Callers::seeded(ir, seeds) else {
        return;
    };
    let viewing = viewing(ir, &callers);
    if viewing.is_empty() {
        return;
    }
    for scenario in suite.scenarios.values_mut() {
        send_reads_as_callers(
            ir,
            &viewing,
            &|_, actor| reader_values(&callers, Who::First, actor),
            scenario,
        );
    }
    suite.select_fresh_format_for(ir);
}

/// The model read under the two assignments a scenario built after the caller readings may send
/// a command under: a one-time outcome's follow-up cells. `None` for a model no command of which
/// reads its caller, whose cells keep being built from the model itself.
///
/// A follow-up branch selected by its caller (`owner != caller.user_id`) has no input the plain
/// model can choose for it: the caller is no value there. The ordinary suite reaches it under an
/// assignment ([`synthesize`]), and so does a cell, sending every command as `first`, and then
/// arranging as `first` and acting as `second`, the refusal for a caller who is not the row's.
///
/// The two models keep what their searches find for as long as the readings live, and each use
/// holds that memory ([`super::held`]): every cell asks them again. Held by none, a model with one
/// caller-reading command searched and arranged every row again for every cell, where the same
/// model without the read answered from the memory of the model itself.
pub(super) struct Readings {
    callers: Callers,
    first: std::sync::Arc<EssIr>,
    second: std::sync::Arc<EssIr>,
    /// The memory of `first` and `second` between two of their uses. Not `Send`: it pops the stack
    /// of the thread that opened it.
    _kept: readings::Kept,
}

impl Readings {
    pub(super) fn of(ir: &EssIr) -> Option<Self> {
        if !uses(ir) {
            return None;
        }
        let callers = Callers::of(ir)?;
        if reading(ir, &callers).is_empty() && viewing(ir, &callers).is_empty() {
            return None;
        }
        // Every read is sent as `first` ([`send_reads_as_callers`]), so both models read each view
        // as `first` does.
        let read_as = |who: Who| {
            let commands = ir.with_commands_rewritten(|command| {
                written(ir, command, &callers.for_command(ir, who, &command.name))
            });
            views_read_as(ir, &callers, &|_| Who::First, commands)
        };
        let first = std::sync::Arc::new(read_as(Who::First));
        let second = std::sync::Arc::new(read_as(Who::Second));
        let kept = readings::Kept::open(&[&first, &second]);
        Some(Self {
            callers,
            first,
            second,
            _kept: kept,
        })
    }

    /// Every command sent as `first`, its steps left for [`send_as_first`] to mark; then the
    /// arrangement sent as `first` and the command under test as `second`, marked as they are
    /// planned.
    pub(super) fn models<'a>(&'a self, ir: &'a EssIr) -> [InvocationModels<'a>; 2] {
        [
            InvocationModels::plain(&self.first),
            InvocationModels {
                arrangement: &self.first,
                acting: &self.second,
                credentials: Some((ir, &self.callers, Who::First)),
                seeds: &super::seeds::EMPTY,
            },
        ]
    }
}

/// Which of the two callers sends a command.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Who {
    First,
    Second,
}

impl Who {
    fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

/// The interpretation that supplied an invocation's guards, inputs and effects.
#[derive(Clone, Copy)]
pub(super) enum InvocationPhase {
    Arrange,
    Act,
}

/// Arrangements and acting commands may read the same source under different credentials.
/// Keep both whole commands: a creator must satisfy its own competing guards.
pub(super) struct InvocationModels<'a> {
    pub arrangement: &'a EssIr,
    pub acting: &'a EssIr,
    credentials: Option<(&'a EssIr, &'a Callers, Who)>,
    /// The explicitly admitted synthesis seeds (beyond10x/ess#413): empty but for a seeded request.
    pub seeds: &'a super::AdmittedSeeds,
}

impl<'a> InvocationModels<'a> {
    pub fn plain(ir: &'a EssIr) -> Self {
        Self::seeded(ir, &super::seeds::EMPTY)
    }

    /// [`plain`](Self::plain), offering `seeds` where ordinary arrangement leaves a row unmet.
    pub fn seeded(ir: &'a EssIr, seeds: &'a super::AdmittedSeeds) -> Self {
        Self {
            arrangement: ir,
            acting: ir,
            credentials: None,
            seeds,
        }
    }

    /// Stamp a block while the planner still knows its role. Previously stamped nested blocks
    /// keep their role; in particular a stored-field boundary contains both phases.
    pub fn mark(&self, phase: InvocationPhase, steps: &mut [ScenarioStep]) {
        let Some((ir, callers, first)) = self.credentials else {
            return;
        };
        let who = match phase {
            InvocationPhase::Arrange => first,
            InvocationPhase::Act => first.other(),
        };
        for step in steps {
            if matches!(step, ScenarioStep::ExecuteCommand { caller, .. } | ScenarioStep::ExecuteCommandWithoutInput { caller, .. } if !caller.is_empty())
            {
                continue;
            }
            mark(ir, callers, &|_| who, step);
        }
    }

    pub fn mark_run(&self, run: &mut super::Run) {
        self.mark(InvocationPhase::Arrange, &mut run.setup);
        self.mark(InvocationPhase::Act, &mut run.invoke);
    }
}

/// The two callers: for each actor that declares attributes, one value per attribute, each.
///
/// Held per actor, because two actors may declare one attribute name at different types for
/// commands of their own (the domain refuses that only where one command's actors disagree); each
/// is sent a value of its own type.
struct Callers {
    first: BTreeMap<String, BTreeMap<String, Node>>,
    second: BTreeMap<String, BTreeMap<String, Node>>,
}

impl Callers {
    /// Values of every attribute each actor declares, at that actor's type, far from every input
    /// witness and different between the two callers; `None` where the witness builder has no value
    /// for one.
    fn of(ir: &EssIr) -> Option<Self> {
        // The witness builder values a command's input; each actor's attributes are given one to
        // value. A value is a function of the attribute's name and type, so two actors declaring
        // one name at one type hold one value.
        let mut probe = ir.commands().values().next()?.clone();
        probe.outcomes.clear();
        probe.examples.clear();
        probe.fixture_inputs.clear();
        probe.response.clear();
        let mut callers = Self {
            first: BTreeMap::new(),
            second: BTreeMap::new(),
        };
        for actor in ir.actors().values() {
            if actor.attributes.is_empty() {
                continue;
            }
            probe.input.clone_from(&actor.attributes);
            let value = |distance: usize| {
                candidates(ir, &probe, &[], Distinction::further(distance))
                    .ok()?
                    .into_iter()
                    .next()
            };
            let name = actor.name.to_string();
            callers.first.insert(name.clone(), value(FIRST)?);
            callers.second.insert(name, value(FIRST + 1)?);
        }
        Some(callers)
    }

    /// The values `actor` carries as `who`.
    fn of_actor(&self, who: Who, actor: &str) -> Option<&BTreeMap<String, Node>> {
        match who {
            Who::First => self.first.get(actor),
            Who::Second => self.second.get(actor),
        }
    }

    /// The values a caller of `command` carries as `who`: those of the actors that may invoke it,
    /// which agree on the type of every attribute the command reads.
    fn for_command(&self, ir: &EssIr, who: Who, command: &QualifiedName) -> BTreeMap<String, Node> {
        let mut values = BTreeMap::new();
        for actor in ir.actors().values() {
            if !actor.may.iter().any(|granted| granted.name() == command) {
                continue;
            }
            for (name, value) in self
                .of_actor(who, &actor.name.to_string())
                .into_iter()
                .flatten()
            {
                values.entry(name.clone()).or_insert_with(|| value.clone());
            }
        }
        values
    }

    /// The values a caller of `view` carries as `who`: those of the actors whose `may:` names it,
    /// which agree on the type of every attribute its filter reads (ess/39).
    fn for_view(&self, ir: &EssIr, who: Who, view: &QualifiedName) -> BTreeMap<String, Node> {
        let mut values = BTreeMap::new();
        for actor in ir.readers(view) {
            for (name, value) in self
                .of_actor(who, &actor.name.to_string())
                .into_iter()
                .flatten()
            {
                values.entry(name.clone()).or_insert_with(|| value.clone());
            }
        }
        values
    }

    /// [`of`](Self::of), with `first` carrying every value the admitted seed rows imply
    /// ([`implied`]). Where one is `second`'s, `second` carries the value `first` was drawn, so
    /// the two callers still differ.
    ///
    /// Two actors declaring one attribute at one type are drawn one value, so the value a seed
    /// implies for one is carried by every other actor drawn the same, unless the seed implies
    /// another for it: the actor sending the seeded scenario's command need not be the one that
    /// may write the field.
    fn seeded(ir: &EssIr, seeds: &super::AdmittedSeeds) -> Option<Self> {
        let mut callers = Self::of(ir)?;
        let drawn = callers.first.clone();
        // A contradiction is refused before synthesis (`AdmittedSeeds::bound_to`).
        let implied = implied(ir, seeds).unwrap_or_default();
        let mut carried: BTreeMap<(String, String), Node> = BTreeMap::new();
        for ((actor, attribute), (value, _)) in &implied {
            let Some(was) = drawn.get(actor).and_then(|values| values.get(attribute)) else {
                continue;
            };
            for (other, values) in &drawn {
                if values.get(attribute) == Some(was)
                    && !implied.contains_key(&(other.clone(), attribute.clone()))
                {
                    carried
                        .entry((other.clone(), attribute.clone()))
                        .or_insert_with(|| value.clone());
                }
            }
            carried.insert((actor.clone(), attribute.clone()), value.clone());
        }
        for ((actor, attribute), value) in carried {
            let Some(first) = callers.first.get_mut(&actor) else {
                continue;
            };
            let drawn = first.insert(attribute.clone(), value.clone());
            if let (Some(second), Some(drawn)) = (callers.second.get_mut(&actor), drawn) {
                if second.get(&attribute) == Some(&value) {
                    second.insert(attribute, drawn);
                }
            }
        }
        Some(callers)
    }
}

/// The model read under each assignment asked so far, one model per distinct reading.
///
/// [`synthesize`] reads the model whole as each caller, and twice more per command its two callers
/// send differently, focused on that command (`about_command`, `cross_single_command`). A command
/// that reads no caller is the same under either caller, so most of those readings are the model
/// read wholly as `first` or wholly as `second`. Rewritten afresh each time, each was a model at a
/// new address whose syntheses asked every search the whole reading had answered again. Here an
/// assignment is told apart only by who sends the commands it rewrites, those two models are made
/// once, and what each synthesis of one makes is kept for the next ([`super::made::Keeping`],
/// [`crate::witness_memo::Keeping`]).
struct Assigned<'a> {
    ir: &'a EssIr,
    callers: &'a Callers,
    /// The commands whose reading depends on who sends them, in name order, then the views whose
    /// rows depend on who reads them ([`viewing`]).
    rewritten: Vec<QualifiedName>,
    /// The views whose filter reads the caller (ess/39), in name order.
    viewing: BTreeSet<QualifiedName>,
    /// The models in which every rewritten command is sent by one caller, by assignment key: two
    /// models, or one where `rewritten` is empty and both callers read the model the same.
    uniform: BTreeMap<Vec<Who>, std::sync::Arc<EssIr>>,
}

impl<'a> Assigned<'a> {
    fn new(ir: &'a EssIr, callers: &'a Callers) -> Self {
        let viewing = viewing(ir, callers);
        let mut rewritten: Vec<QualifiedName> = ir
            .commands()
            .values()
            .filter(|command| {
                [Who::First, Who::Second].into_iter().any(|who| {
                    written(ir, command, &callers.for_command(ir, who, &command.name)) != **command
                })
            })
            .map(|command| command.name.clone())
            .collect();
        rewritten.extend(viewing.iter().cloned());
        let mut uniform = BTreeMap::new();
        for who in [Who::First, Who::Second] {
            let key: Vec<Who> = rewritten.iter().map(|_| who).collect();
            uniform
                .entry(key)
                .or_insert_with(|| std::sync::Arc::new(read_as(ir, callers, &|_| who)));
        }
        Self {
            ir,
            callers,
            rewritten,
            viewing,
            uniform,
        }
    }

    /// The commands' assignment key: who sends each rewritten command.
    fn key(&self, who: Assignment<'_>) -> Vec<Who> {
        self.rewritten.iter().map(who).collect()
    }

    /// The uniform models, in key order.
    fn uniform_models(&self) -> Vec<&std::sync::Arc<EssIr>> {
        self.uniform.values().collect()
    }

    /// The model with every caller read written as `who` sends each command.
    ///
    /// Only the two readings sending every rewritten command as one caller are kept: every
    /// focused run of a command that reads no caller is one of them. A reading sending one such
    /// command as the other caller serves that command's few runs, and keeping it would hold
    /// another model and its memory per caller-reading command for the whole synthesis.
    fn model(&self, who: Assignment<'_>) -> std::sync::Arc<EssIr> {
        if let Some(model) = self.uniform.get(&self.key(who)) {
            return std::sync::Arc::clone(model);
        }
        std::sync::Arc::new(read_as(self.ir, self.callers, who))
    }
}

/// The model with every caller read written as `who` sends each command and reads each view.
fn read_as(ir: &EssIr, callers: &Callers, who: Assignment<'_>) -> EssIr {
    let commands = ir.with_commands_rewritten(|command| {
        written(
            ir,
            command,
            &callers.for_command(ir, who(&command.name), &command.name),
        )
    });
    views_read_as(ir, callers, who, commands)
}

/// The caller values seed rows imply, by actor and attribute: each value with the selection, as
/// `source#instance`, that implies it.
type Implied = BTreeMap<(String, String), (Node, String)>;

/// What the admitted seed rows say about the caller the seeded reading sends every command as.
///
/// A row holding a field an outcome sets from a caller attribute (`account: {caller: account_id}`)
/// reads as one that caller made, so each actor that may send that command carries the row's value
/// of the attribute: where no other branch writes the field from anything but a literal, and the
/// row holds none of those literals ([`caller_sourced`]). Empty without seeds or caller
/// attributes.
///
/// # Errors
///
/// [`SeedAdmissionError::CallerContradiction`] for a row whose such field holds no value a caller
/// carries (absent, null or not a scalar), or a value another row or field implies differently:
/// one reading is sent as one caller.
pub(super) fn implied(
    ir: &EssIr,
    seeds: &super::AdmittedSeeds,
) -> Result<Implied, SeedAdmissionError> {
    let mut implied = Implied::new();
    if seeds.is_empty() || !uses(ir) {
        return Ok(implied);
    }
    let sourced = caller_sourced(ir);
    let shown = |value: &Node| serde_json::to_string(value).unwrap_or_default();
    for row in seeds.rows() {
        let selection = format!("{}#{}", row.source.as_str(), row.instance);
        let entity = row.entity.to_string();
        for ((of, field), sourced) in &sourced {
            if *of != entity {
                continue;
            }
            // A value another branch writes as a literal is one a row holds whoever made it.
            if row
                .fields
                .get(field)
                .and_then(literal_text)
                .is_some_and(|text| sourced.literals.contains(&text))
            {
                continue;
            }
            for (attribute, actor) in &sourced.readers {
                let refused = |detail: String| SeedAdmissionError::CallerContradiction {
                    selection: selection.clone(),
                    entity: entity.clone(),
                    field: field.clone(),
                    attribute: attribute.clone(),
                    detail,
                };
                let value = match row.fields.get(field) {
                    Some(value) if caller_fact(value).is_some() => value,
                    Some(value) => {
                        return Err(refused(format!(
                            "it holds `{}`, which no caller carries",
                            shown(value)
                        )))
                    }
                    None => return Err(refused("it holds no value a caller carries".to_owned())),
                };
                match implied.get(&(actor.clone(), attribute.clone())) {
                    Some((held, by)) if held != value => {
                        return Err(refused(format!(
                            "it holds `{}` where `{by}` gives that caller `{}`",
                            shown(value),
                            shown(held)
                        )))
                    }
                    Some(_) => {}
                    None => {
                        implied.insert(
                            (actor.clone(), attribute.clone()),
                            (value.clone(), selection.clone()),
                        );
                    }
                }
            }
        }
    }
    Ok(implied)
}

/// A stored field an outcome sets from a caller attribute ([`caller_sourced`]).
#[derive(Default)]
struct Sourced {
    /// Each attribute it is set from, with each actor that declares it and may send that command.
    readers: BTreeSet<(String, String)>,
    /// The literals other branches write into it: a row holding one implies no caller.
    literals: BTreeSet<String>,
}

/// What a branch writing a stored field leaves in it, where it is not a caller attribute.
enum OtherWrite {
    /// One literal.
    Literal(String),
    /// Any value: an input, a generated value, another field, a computation.
    Any,
}

/// Every stored field only a caller-writing branch gives a value no other branch can, by entity
/// and field: each field an outcome sets from a caller attribute that no branch writes from
/// anything but a caller attribute or a literal.
/// A field a creator also writes from its input holds values any caller can create, so a row
/// holding one implies no caller and contradicts none.
fn caller_sourced(ir: &EssIr) -> BTreeMap<(String, String), Sourced> {
    let mut sourced: BTreeMap<(String, String), Sourced> = BTreeMap::new();
    let others = other_writes(ir);
    for command in ir.commands().values() {
        for outcome in &command.outcomes {
            let Some(subject) = &outcome.subject else {
                continue;
            };
            let entity = EntityRef::from(&subject.entity).to_string();
            for field in &outcome.sets {
                let ResolvedPayloadValue::CallerAttribute { attribute, .. } = &field.value else {
                    continue;
                };
                let written =
                    others.get(&(entity.clone(), first_segment(&field.target).to_owned()));
                if written.is_some_and(|written| {
                    written.iter().any(|write| matches!(write, OtherWrite::Any))
                }) {
                    continue;
                }
                for actor in ir.actors().values() {
                    if actor
                        .may
                        .iter()
                        .any(|granted| granted.name() == &command.name)
                        && actor
                            .attributes
                            .iter()
                            .any(|declared| declared.name == *attribute)
                    {
                        let entry = sourced
                            .entry((entity.clone(), field.target.clone()))
                            .or_default();
                        entry
                            .readers
                            .insert((attribute.clone(), actor.name.to_string()));
                        entry
                            .literals
                            .extend(written.into_iter().flatten().filter_map(
                                |write| match write {
                                    OtherWrite::Literal(text) => Some(text.clone()),
                                    OtherWrite::Any => None,
                                },
                            ));
                    }
                }
            }
        }
    }
    sourced
}

/// Every write of a stored field that is not from a caller attribute, by entity and field (its
/// first segment): an outcome's `sets:` on its subject or on the rows of its set effect, an
/// `affects:` entry's `sets:` and its `each:` reads. A branch keeping the field as it was is no
/// write.
fn other_writes(ir: &EssIr) -> BTreeMap<(String, String), Vec<OtherWrite>> {
    fn written(field: &ResolvedPayloadField) -> Option<OtherWrite> {
        match &field.value {
            ResolvedPayloadValue::CallerAttribute { .. } => None,
            ResolvedPayloadValue::SubjectField { field: kept, .. }
                if kept == first_segment(&field.target) =>
            {
                None
            }
            ResolvedPayloadValue::Literal { value } => Some(OtherWrite::Literal(value.clone())),
            _ => Some(OtherWrite::Any),
        }
    }
    let mut others: BTreeMap<(String, String), Vec<OtherWrite>> = BTreeMap::new();
    let mut note = |entity: &str, target: &str, write: OtherWrite| {
        others
            .entry((entity.to_owned(), first_segment(target).to_owned()))
            .or_default()
            .push(write);
    };
    for command in ir.commands().values() {
        for outcome in &command.outcomes {
            let entity = outcome
                .subject
                .as_ref()
                .map(|subject| &subject.entity)
                .or_else(|| outcome.instances.as_ref().map(|set| &set.entity));
            if let Some(entity) = entity {
                let entity = EntityRef::from(entity).to_string();
                for field in &outcome.sets {
                    if let Some(write) = written(field) {
                        note(&entity, &field.target, write);
                    }
                }
            }
            for affect in &outcome.affects {
                let entity = EntityRef::from(&affect.entity).to_string();
                for field in &affect.sets {
                    if let Some(write) = written(field) {
                        note(&entity, &field.target, write);
                    }
                }
                for read in affect.each.iter().flat_map(|each| &each.reads) {
                    note(&entity, &read.target, OtherWrite::Any);
                }
            }
        }
    }
    others
}

/// The field a `sets:` target names: its first segment.
fn first_segment(target: &str) -> &str {
    target.split('.').next().unwrap_or(target)
}

/// A scalar row value as the literal a branch writes it with ([`write_value`]).
fn literal_text(node: &Node) -> Option<String> {
    match node {
        Node::Text(text) => Some(text.clone()),
        Node::Number(number) => Some(number.to_string()),
        Node::Bool(flag) => Some(flag.to_string()),
        Node::Null | Node::Seq(_) | Node::Map(_) => None,
    }
}

/// The suite for a model whose actors carry attributes (see the module documentation).
///
/// Admitted seeds are offered in the reading that sends every command as `first`, whose values are
/// the ones the seed rows imply ([`implied`]), and in the mixed readings whose scenarios replace
/// that reading's, so a seeded row is not lost to one; the runs appended to a scenario (swapped,
/// reversed) and the arranged-callers reading are seed-free, and a scenario establishing a row by
/// setup is never run again for the swapped callers.
pub(super) fn synthesize(ir: &EssIr, seeds: &super::AdmittedSeeds) -> Synthesis {
    let Some(callers) = Callers::seeded(ir, seeds) else {
        return super::synthesize_invocations(&InvocationModels::seeded(ir, seeds), Focus::Whole);
    };
    let reads = Reads {
        commands: reading(ir, &callers),
        views: viewing(ir, &callers),
    };
    let rotated = grant::rotated(ir);
    let assigned = Assigned::new(ir, &callers);
    // Above one job the lanes own that memory, and the readings that run inline at merge time
    // (`one_row_acted_on`, the rotation re-run) start from none.
    let _kept =
        (super::jobs().get() == 1).then(|| readings::Kept::open(&assigned.uniform_models()));
    let mixed_commands = mixed(ir, &callers);
    #[cfg(test)]
    let unfocused = tests::UNFOCUSED.get();
    #[cfg(not(test))]
    let unfocused = false;
    let plan = readings::plan(&mixed_commands, unfocused);
    let mut results = readings::read_all(
        &plan,
        |reading| assigned.lane(reading),
        |reading| readings::read(&assigned, seeds, reading),
    )
    .into_iter();
    let mut next = || results.next().expect("one result per planned reading");
    let mut whole = next();
    let swapped = next();
    let abouts: Vec<(Synthesis, Synthesis)> =
        mixed_commands.iter().map(|_| (next(), next())).collect();
    let crosses: Vec<(&QualifiedName, Synthesis, Synthesis)> = mixed_commands
        .iter()
        .map(|command| (command, next(), next()))
        .collect();
    let mut identities = Identities::of(ir, whole.suite.scenarios.values());
    // The model read with one command sent as `second` and every other as `first`, by command:
    // read only for a scenario acting on the one row of a singleton entity.
    let mut acted_on_as_second: BTreeMap<String, Synthesis> = BTreeMap::new();
    for (id, scenario) in &mut whole.suite.scenarios {
        if !reads.by(scenario) {
            continue;
        }
        let Some(again) = swapped.suite.scenarios.get(id) else {
            continue;
        };
        let Err(exhausted) = append(ir, (Some(id), scenario), again, &mut identities) else {
            continue;
        };
        match one_row_acted_on(
            &assigned,
            id,
            &exhausted,
            &identities,
            &mut acted_on_as_second,
        ) {
            Some(steps) => scenario.steps = steps,
            None => whole.notes.push(unswapped(id, scenario, exhausted)),
        }
    }
    for (command, (other, back_run)) in mixed_commands.iter().zip(abouts) {
        let (other, back) = if !unfocused && turned(command, &other, &back_run, &rotated) {
            readings::read_about_whole(&assigned, seeds, command)
        } else {
            (other, back_run)
        };
        for (id, mut scenario) in other.suite.scenarios {
            if !about(&id, command) {
                continue;
            }
            // Preserve an existing single-caller witness unless the mixed plan actually sends
            // another command as a different caller. Merely renaming a principal proves nothing.
            if whole.suite.scenarios.contains_key(&id) && !crosses_callers(&scenario) {
                continue;
            }
            if let Some(again) = back.suite.scenarios.get(&id) {
                identities.take(&scenario.steps);
                if let Err(exhausted) =
                    append(ir, (Some(&id), &mut scenario), again, &mut identities)
                {
                    whole.notes.push(unswapped(&id, &scenario, exhausted));
                }
            }
            whole
                .refusals
                .retain(|refusal| refusal.scenario.as_ref() != Some(&id));
            whole.suite.scenarios.insert(id, scenario);
        }
    }
    merge_cross(ir, crosses, &mut whole);
    arranged_by_callers(ir, &callers, &reads, &mut identities, &mut whole);
    seeded_unswapped(ir, seeds, &reads, &mut whole);
    // Every reading above is synthesized from a rewritten copy of the model, whose digests are not
    // the model's; the suite names the model it came from, the one a target and an adapter digest
    // (beyond10x/ess#216).
    let model = crate::SuiteProvenance::of(ir);
    whole.suite.provenance.spec_digest = model.spec_digest;
    whole.suite.provenance.contract_digest = model.contract_digest;
    whole.suite.select_fresh_format_for(ir);
    whole
}

/// A note naming every seeded scenario left without the run its unseeded twin gets with the callers
/// swapped or reversed, and the seed rows it establishes.
///
/// Such a scenario sends a caller-reading command or two callers, so a scenario arranged without a
/// seed gets that second run. A seeded one does not: the row it establishes by setup carries its
/// literal identity, which cannot be established again, and the swapped and reversed readings are
/// seed-free. Every path above leaves it out, some without a note, so the note is written here,
/// once per scenario, in place of one naming the setup alone.
fn seeded_unswapped(
    ir: &EssIr,
    seeds: &super::AdmittedSeeds,
    reads: &Reads,
    whole: &mut Synthesis,
) {
    if seeds.is_empty() {
        return;
    }
    let shown = |source: &str, instance: &dyn std::fmt::Display| format!("`{source}#{instance}`");
    let listed = |rows: &BTreeSet<String>| rows.iter().cloned().collect::<Vec<_>>().join(", ");
    let fixing: BTreeSet<String> = implied(ir, seeds)
        .unwrap_or_default()
        .into_values()
        .map(|(_, selection)| format!("`{selection}`"))
        .collect();
    let caller = if fixing.is_empty() {
        String::new()
    } else {
        format!(
            ", and the caller of its seeded run is the one {} fixes",
            listed(&fixing)
        )
    };
    let mut rows: BTreeMap<ScenarioId, BTreeSet<String>> = BTreeMap::new();
    for application in crate::synthesis_seeds::applications(&whole.suite, seeds.rows()) {
        let Some(scenario) = whole.suite.scenarios.get(&application.scenario) else {
            continue;
        };
        if !reads.by(scenario) && !crosses_callers(scenario) {
            continue;
        }
        rows.entry(application.scenario)
            .or_default()
            .insert(shown(application.source.as_str(), &application.instance));
    }
    for (id, established) in rows {
        whole.notes.retain(|note| {
            !matches!(note,
                Note::UnswappedCallers { scenario, .. }
                | Note::CrossCallerUnswapped { scenario, .. } if scenario == &id)
        });
        let noun = if established.len() == 1 {
            "row"
        } else {
            "rows"
        };
        let reason = format!(
            "the seed {noun} {} it establishes by setup cannot be established again for the \
             swapped callers{caller}",
            listed(&established)
        );
        // A seeded scenario sent as one caller is no mixed-caller witness, and its note says so.
        let mixed = whole.suite.scenarios.get(&id).is_some_and(crosses_callers);
        whole.notes.push(Note::CrossCallerUnswapped {
            scenario: id,
            mixed,
            reason,
        });
    }
}

/// The commands whose two callers differ, in name order.
fn mixed(ir: &EssIr, callers: &Callers) -> BTreeSet<QualifiedName> {
    // A command need not read a credential to depend on shared state. In particular, a
    // related-row guard must observe the row arranged by the other principal (#312).
    ir.commands()
        .keys()
        .filter(|command| {
            callers.for_command(ir, Who::First, command)
                != callers.for_command(ir, Who::Second, command)
        })
        .cloned()
        .collect()
}

/// Upserts and duplicate-identity controls arrange and act with the same command name: merges the
/// crossed readings of each mixed command (`readings::Reading::Cross`), in name order.
fn merge_cross(
    ir: &EssIr,
    crosses: Vec<(&QualifiedName, Synthesis, Synthesis)>,
    whole: &mut Synthesis,
) {
    for (command, mixed, reversed) in crosses {
        for refusal in &mixed.refusals {
            let Some(id) = &refusal.scenario else {
                continue;
            };
            if about(id, command)
                && whole.suite.scenarios.contains_key(id)
                && !mixed.suite.scenarios.get(id).is_some_and(crosses_callers)
            {
                whole.notes.push(Note::CrossCallerUnwitnessed {
                    scenario: id.clone(),
                    reason: format!(
                        "the mixed invocation planner retained the ordinary outcome: {}",
                        refusal.cause
                    ),
                });
            }
        }
        for (id, mut scenario) in mixed.suite.scenarios {
            if !about(&id, command) || !crosses_callers(&scenario) {
                continue;
            }
            whole.notes.retain(|note| {
                !matches!(note,
                    Note::UnswappedCallers { scenario, .. }
                    | Note::CrossCallerUnswapped { scenario, .. }
                    | Note::CrossCallerUnwitnessed { scenario, .. } if scenario == &id
                )
            });
            if let Some(again) = reversed.suite.scenarios.get(&id) {
                if let Err(reason) = append_independent_about(ir, (Some(&id), &mut scenario), again)
                {
                    whole.notes.push(Note::CrossCallerUnswapped {
                        scenario: id.clone(),
                        mixed: true,
                        reason: reason.into_owned(),
                    });
                }
            } else {
                whole.notes.push(Note::CrossCallerUnswapped { scenario: id.clone(), mixed: true, reason: "the reversed caller interpretation cannot arrange this source-selected outcome".to_owned() });
            }
            whole
                .refusals
                .retain(|refusal| refusal.scenario.as_ref() != Some(&id));
            whole.refusals.extend(
                mixed
                    .refusals
                    .iter()
                    .filter(|refusal| refusal.scenario.as_ref() == Some(&id))
                    .cloned(),
            );
            whole.suite.scenarios.insert(id, scenario);
        }
    }
}

/// Whether a scenario actually invokes commands under two distinct declared credentials.
fn crosses_callers(scenario: &ConformanceScenario) -> bool {
    let mut first = None;
    for step in &scenario.steps {
        let (ScenarioStep::ExecuteCommand { caller, .. }
        | ScenarioStep::ExecuteCommandWithoutInput { caller, .. }) = step
        else {
            continue;
        };
        if caller.is_empty() {
            continue;
        }
        if let Some(first) = first {
            if first != caller {
                return true;
            }
        } else {
            first = Some(caller);
        }
    }
    false
}

/// Which caller each command is sent as.
type Assignment<'a> = &'a dyn Fn(&QualifiedName) -> Who;

/// The two runs one caller-reading command is read under — sent as the second caller with
/// everything else sent as the first, and the reverse — of which only the scenarios [`about`] the
/// command are kept.
///
/// Each is synthesized for that command's scenarios alone (beyond10x/ess#301): a whole synthesis
/// per caller-reading command made a model with a hundred of them a hundred times slower than one
/// with none. Every family files a command's scenarios from its own loop over that command, so
/// those are the scenarios the whole run writes, but for one exception: a command sent in turn as
/// each actor granted it ([`grant::rotated`]) is sent by turn across every scenario sending it. A
/// kept scenario sending one is read from the whole runs, as before. Whether a pair of runs sends
/// one is this.
fn turned(
    command: &QualifiedName,
    other: &Synthesis,
    back_run: &Synthesis,
    rotated: &BTreeSet<QualifiedName>,
) -> bool {
    [other, back_run].iter().any(|synthesis| {
        synthesis
            .suite
            .scenarios
            .iter()
            .any(|(id, scenario)| about(id, command) && sends_any(scenario, rotated))
    })
}

/// The model read under one assignment, synthesized, with every command step marked with the
/// caller it is sent as.
fn run(assigned: &Assigned<'_>, who: Assignment<'_>, focus: Focus<'_>) -> Synthesis {
    run_seeded(assigned, who, focus, &super::seeds::EMPTY)
}

/// [`run`], offering `seeds` where ordinary arrangement leaves a row unmet.
fn run_seeded(
    assigned: &Assigned<'_>,
    who: Assignment<'_>,
    focus: Focus<'_>,
    seeds: &super::AdmittedSeeds,
) -> Synthesis {
    #[cfg(test)]
    if focus.is_whole() {
        tests::WHOLE.set(tests::WHOLE.get() + 1);
    }
    let (ir, callers) = (assigned.ir, assigned.callers);
    let written = assigned.model(who);
    let mut synthesis =
        super::synthesize_invocations(&InvocationModels::seeded(&written, seeds), focus);
    for scenario in synthesis.suite.scenarios.values_mut() {
        for step in &mut scenario.steps {
            mark(ir, callers, who, step);
        }
        send_reads_as_callers(
            ir,
            &assigned.viewing,
            &|view, actor| reader_values(callers, who(view), actor),
            scenario,
        );
    }
    synthesis
}

/// The values `actor` carries as `who` when it reads a view: every attribute it declares, as a
/// command is sent ([`mark`]).
fn reader_values(callers: &Callers, who: Who, actor: &ResolvedActor) -> BTreeMap<String, Node> {
    callers
        .of_actor(who, &actor.name.to_string())
        .cloned()
        .unwrap_or_default()
}

/// Every scenario the readings above left refused, synthesized from the model whose arranging
/// commands are sent as callers chosen for the rows they arrange ([`arranged`]), with its run under
/// the swapped callers appended as for any other scenario. Last, so a scenario another reading
/// witnesses keeps that witness and its bytes.
fn arranged_by_callers(
    ir: &EssIr,
    callers: &Callers,
    reads: &Reads,
    identities: &mut Identities<'_>,
    whole: &mut Synthesis,
) {
    let mut any = false;
    let commands: Vec<QualifiedName> = arranged::refused_commands(ir, whole).into_iter().collect();
    let firsts = readings::read_all(
        &commands,
        |_| None,
        |command| {
            arranged::lifted_model(ir, callers, &|_| Who::First, command)
                .map(|(model, lifted)| (synthesize_plain(&model, Focus::About(command)), lifted))
        },
    );
    // Every adoption, in command order, with the notes it wrote set aside.
    let mut kept = Vec::new();
    for (command, first) in commands.iter().zip(firsts) {
        let Some((first, lifted)) = first else {
            continue;
        };
        let held: BTreeSet<ScenarioId> = whole.suite.scenarios.keys().cloned().collect();
        let mark_len = whole.notes.len();
        any |= arranged::adopt(whole, first, command, &lifted, &|step| {
            mark(ir, callers, &|_| Who::First, step);
        });
        let adopted_notes = whole.notes.split_off(mark_len);
        let adopted: Vec<ScenarioId> = whole
            .suite
            .scenarios
            .keys()
            .filter(|id| !held.contains(*id))
            .cloned()
            .collect();
        if adopted.is_empty() {
            continue;
        }
        kept.push((command, adopted, adopted_notes));
    }
    let swapped = readings::read_all(
        &kept,
        |_| None,
        |(command, ..)| {
            arranged::lifted_model(ir, callers, &|_| Who::Second, command).map(|(model, lifted)| {
                let mut again = synthesize_plain(&model, Focus::About(command));
                arranged::finish(&mut again, &lifted, &|step| {
                    mark(ir, callers, &|_| Who::Second, step);
                });
                for scenario in again.suite.scenarios.values_mut() {
                    send_reads_as_callers(
                        ir,
                        &reads.views,
                        &|_, actor| reader_values(callers, Who::Second, actor),
                        scenario,
                    );
                }
                again
            })
        },
    );
    for ((_, adopted, adopted_notes), swapped) in kept.into_iter().zip(swapped) {
        whole.notes.extend(adopted_notes);
        for id in adopted {
            let scenario = whole.suite.scenarios.get_mut(&id).expect("adopted above");
            identities.take(&scenario.steps);
            if !reads.by(scenario) {
                continue;
            }
            let Some(again) = swapped
                .as_ref()
                .and_then(|swapped| swapped.suite.scenarios.get(&id))
            else {
                continue;
            };
            if let Err(exhausted) = append(ir, (Some(&id), scenario), again, identities) {
                whole.notes.push(unswapped(&id, scenario, exhausted));
            }
        }
    }
    // A refusal of the grant withheld for want of an accepting send may have one now.
    if any {
        super::grant::denied_since(
            ir,
            &mut whole.suite,
            &mut whole.refusals,
            &mut whole.notes,
            &|step| mark(ir, callers, &|_| Who::First, step),
        );
    }
}

/// The caller a command step is sent as: the assigned caller's value of every attribute the
/// actor that sends it declares, and nothing where it declares none.
fn mark(
    ir: &EssIr,
    callers: &Callers,
    who: &dyn Fn(&QualifiedName) -> Who,
    step: &mut ScenarioStep,
) {
    let (ScenarioStep::ExecuteCommand {
        command,
        actor,
        caller,
        ..
    }
    | ScenarioStep::ExecuteCommandWithoutInput {
        command,
        actor,
        caller,
    }) = step
    else {
        return;
    };
    let name = QualifiedName::new(command.to_string()).expect("a command reference is a name");
    let declared = actor
        .as_ref()
        .and_then(|actor| {
            ir.actors()
                .values()
                .find(|declared| declared.name.to_string() == actor.to_string())
        })
        .or_else(|| {
            ir.actors()
                .values()
                .find(|declared| declared.may.iter().any(|granted| granted.name() == &name))
        });
    let Some(declared) = declared else {
        return;
    };
    let Some(values) = callers.of_actor(who(&name), &declared.name.to_string()) else {
        return;
    };
    *caller = declared
        .attributes
        .iter()
        .filter_map(|field| {
            values
                .get(&field.name)
                .map(|value| (field.name.clone(), value.clone()))
        })
        .collect();
}

/// Every command that reads the caller, in a value or in a guard: the ones writing a caller's values
/// in changes.
fn reading(ir: &EssIr, callers: &Callers) -> BTreeSet<QualifiedName> {
    ir.commands()
        .values()
        .filter(|command| {
            written(
                ir,
                command,
                &callers.for_command(ir, Who::First, &command.name),
            ) != **command
        })
        .map(|command| command.name.clone())
        .collect()
}

/// The attributes of its caller `command` reads, in a value or in a guard, by name: each one
/// [`written`] replaces when it is given a value for it alone. An authored act states these
/// (`caller:`, ess-scenario/5).
pub(crate) fn reads(ir: &EssIr, command: &QualifiedName) -> BTreeSet<String> {
    let Some(resolved) = ir.commands().get(command) else {
        return BTreeSet::new();
    };
    let declared: BTreeSet<&String> = ir
        .actors()
        .values()
        .flat_map(|actor| actor.attributes.iter().map(|attribute| &attribute.name))
        .collect();
    declared
        .into_iter()
        .filter(|attribute| {
            let probe = BTreeMap::from([((*attribute).clone(), Node::Text(String::new()))]);
            written(ir, resolved, &probe) != *resolved
        })
        .cloned()
        .collect()
}

/// `command` with every caller read replaced by `values`: a value source by the literal it holds,
/// and a guard operand by the literal fact. A read `values` has nothing for is left as it is.
fn written(
    ir: &EssIr,
    command: &ResolvedCommand,
    values: &BTreeMap<String, Node>,
) -> ResolvedCommand {
    let mut command = command.clone();
    let stored_roots: Vec<Vec<ResolvedField>> = command
        .outcomes
        .iter()
        .map(|outcome| {
            command
                .selection_subject(outcome)
                .map(|subject| ir.entity(&subject.entity).fields.clone())
                .unwrap_or_default()
        })
        .collect();
    let on_input = caller_operand(values, &command.input);
    for (outcome, stored) in command.outcomes.iter_mut().zip(&stored_roots) {
        for field in outcome
            .payload
            .iter_mut()
            .flat_map(|payload| payload.fields.iter_mut())
            .chain(outcome.sets.iter_mut())
            .chain(outcome.error_payload.iter_mut())
        {
            write_value(field, values);
        }
        write_row_reads(ir, outcome, values);
        let on_stored = caller_operand(values, stored);
        match &mut outcome.condition {
            ResolvedCondition::When { predicate }
            | ResolvedCondition::ExternalWhen { predicate, .. } => {
                *predicate = write_predicate(predicate, &on_input);
            }
            ResolvedCondition::SubjectField { predicate, .. }
            | ResolvedCondition::SubjectState { predicate, .. }
            | ResolvedCondition::StateChange { predicate, .. } => {
                if let Some(predicate) = predicate {
                    *predicate = write_predicate(predicate, &on_input);
                }
            }
            ResolvedCondition::SubjectPredicate { predicate, input }
            | ResolvedCondition::ExternalSubject {
                predicate, input, ..
            } => {
                *predicate = write_predicate(predicate, &on_stored);
                if let Some(input) = input {
                    *input = write_predicate(input, &on_input);
                }
            }
            // The related rows are written by `write_row_reads`; the input guard beside them here.
            ResolvedCondition::Related { input, .. }
            | ResolvedCondition::RelatedSet { input, .. } => {
                if let Some(input) = input {
                    *input = write_predicate(input, &on_input);
                }
            }
            ResolvedCondition::Otherwise
            | ResolvedCondition::External { .. }
            | ResolvedCondition::WrongState
            | ResolvedCondition::UnknownInstance
            | ResolvedCondition::InputAbsent
            | ResolvedCondition::ExistingInstance => {}
        }
    }
    command
}

/// `view` with every caller read of its filter replaced by `values` (ess/39): the rows one caller
/// reads. A read `values` has nothing for is left as it is.
fn written_view(ir: &EssIr, view: &ResolvedView, values: &BTreeMap<String, Node>) -> ResolvedView {
    let mut view = view.clone();
    if let Some(filter) = &mut view.filter {
        *filter = write_predicate(
            filter,
            &caller_operand(values, &ir.entity(&view.source).fields),
        );
    }
    view
}

/// Every view whose filter reads the caller (`account_id == caller.account_id`, ess/39), in name
/// order: the ones writing a caller's values changes.
fn viewing(ir: &EssIr, callers: &Callers) -> BTreeSet<QualifiedName> {
    ir.views()
        .values()
        .filter(|view| {
            written_view(ir, view, &callers.for_view(ir, Who::First, &view.name)) != **view
        })
        .map(|view| view.name.clone())
        .collect()
}

/// `model` with every view that reads the caller read as `who` reads it, the caller of each view
/// being `who` of its name: the uniform readings read every view as their one caller, and every
/// other reading as `first`. A model with no such view is returned as it is.
fn views_read_as(ir: &EssIr, callers: &Callers, who: Assignment<'_>, model: EssIr) -> EssIr {
    if viewing(ir, callers).is_empty() {
        return model;
    }
    model.with_views_rewritten(|view| {
        written_view(ir, view, &callers.for_view(ir, who(&view.name), &view.name))
    })
}

/// Sends every read of a view in `views`, those whose filter reads the caller, as a caller: the
/// reader in force, a [`ScenarioStep::ReadAs`] step naming an actor that may read the view, is
/// given `values_of` that actor where it carries none yet, and a read with no reader in force is
/// preceded by one naming the view's lowest-named reader. A reader in force that may not read the
/// view, or that is no actor, is left as it is: a read the scenario expects refused.
fn send_reads_as_callers(
    ir: &EssIr,
    views: &BTreeSet<QualifiedName>,
    values_of: &dyn Fn(&QualifiedName, &ResolvedActor) -> BTreeMap<String, Node>,
    scenario: &mut ConformanceScenario,
) {
    let mut steps = Vec::with_capacity(scenario.steps.len());
    let mut reader: Option<usize> = None;
    let mut readers = BTreeSet::new();
    for step in std::mem::take(&mut scenario.steps) {
        if matches!(step, ScenarioStep::ReadAs { .. }) {
            reader = Some(steps.len());
        }
        let read = super::view_grant::read_of(&step)
            .map(|view| view.name().clone())
            .filter(|view| views.contains(view));
        if let Some(view) = read {
            match reader.map(|at| &mut steps[at]) {
                Some(ScenarioStep::ReadAs {
                    actor: Some(actor),
                    caller,
                }) => {
                    if caller.is_empty() {
                        if let Some(declared) = ir
                            .actors()
                            .get(actor.name())
                            .filter(|declared| declared.may_read(&view))
                        {
                            *caller = values_of(&view, declared);
                        }
                    }
                }
                Some(_) => {}
                None => {
                    if let Some(declared) = ir.readers(&view).next() {
                        let actor = crate::scenario::ActorRef::new(declared.name.clone());
                        reader = Some(steps.len());
                        steps.push(ScenarioStep::ReadAs {
                            actor: Some(actor.clone()),
                            caller: values_of(&view, declared),
                        });
                        readers.insert(actor);
                    }
                }
            }
        }
        steps.push(step);
    }
    scenario.steps = steps;
    for actor in readers {
        scenario.source.insert(actor.into());
    }
}

/// What a guard over `roots` reads as `caller.<attribute>`: the literal fact `values` hold for the
/// attribute, and nothing for any other path, or where a root named `caller` is read instead.
fn caller_operand<'v>(
    values: &'v BTreeMap<String, Node>,
    roots: &[ResolvedField],
) -> impl Fn(&FactPath) -> Option<FactValue> + 'v {
    let shadowed = roots.iter().any(|field| field.name == CALLER_NAMESPACE);
    move |path: &FactPath| {
        (!shadowed && path.namespace() == CALLER_NAMESPACE && path.segments().len() == 2)
            .then(|| values.get(&path.segments()[1]))
            .flatten()
            .and_then(caller_fact)
    }
}

/// `outcome` with every caller read over the rows it reads written as `values` hold, each over
/// its own entity's fields (ess/39, beyond10x/ess#636): a `when_related:` predicate and each
/// `all:` row, a row set's `where:` and `forall:`, and a set effect's `where:`.
fn write_row_reads(ir: &EssIr, outcome: &mut ResolvedOutcome, values: &BTreeMap<String, Node>) {
    let over = |entity: &EntityHandle| caller_operand(values, &ir.entity(entity).fields);
    if let Some(set) = &mut outcome.instances {
        set.filter = write_predicate(&set.filter, &over(&set.entity));
    }
    for affect in &mut outcome.affects {
        if let Some(filter) = &mut affect.filter {
            *filter = write_predicate(filter, &over(&affect.entity));
        }
    }
    match &mut outcome.condition {
        ResolvedCondition::Related {
            entity, test, also, ..
        } => {
            if let ResolvedRelatedTest::Holds { predicate } = test {
                *predicate = write_predicate(predicate, &over(entity));
            }
            for row in also {
                row.predicate = write_predicate(&row.predicate, &over(&row.entity));
            }
        }
        ResolvedCondition::RelatedSet {
            selection, test, ..
        } => {
            let on_row = over(&selection.entity);
            selection.filter = write_predicate(&selection.filter, &on_row);
            if let ResolvedRowSetTest::Forall(predicate) = test {
                *predicate = write_predicate(predicate, &on_row);
            }
        }
        _ => {}
    }
}

/// A caller's value as the fact a guard compares, at the attribute's own type: a `Boolean` is a
/// Boolean fact and a number a number, as the stored field or input it is compared with is. The
/// witness builder values each attribute at its declared type, so the node's shape is that type's.
fn caller_fact(node: &Node) -> Option<FactValue> {
    match node {
        Node::Text(text) => Some(FactValue::text(text.clone())),
        Node::Bool(flag) => Some(FactValue::bool(*flag)),
        Node::Number(number) => Some(FactValue::Number(*number)),
        Node::Null | Node::Seq(_) | Node::Map(_) => None,
    }
}

/// One determined field, with a caller read replaced by the literal the caller holds.
fn write_value(field: &mut ResolvedPayloadField, values: &BTreeMap<String, Node>) {
    match &mut field.value {
        ResolvedPayloadValue::CallerAttribute { attribute, .. } => {
            let literal = match values.get(attribute.as_str()) {
                Some(Node::Text(text)) => text.clone(),
                Some(Node::Number(number)) => number.to_string(),
                Some(Node::Bool(flag)) => flag.to_string(),
                _ => return,
            };
            field.value = ResolvedPayloadValue::Literal { value: literal };
        }
        ResolvedPayloadValue::Struct { fields } => {
            for leaf in fields {
                write_value(leaf, values);
            }
        }
        _ => {}
    }
}

/// `predicate` with every operand `fact` answers replaced by that literal.
fn write_predicate(
    predicate: &Predicate,
    fact: &dyn Fn(&FactPath) -> Option<FactValue>,
) -> Predicate {
    let operand = |it: &Operand| match it {
        Operand::Fact(path) => fact(path).map_or_else(|| it.clone(), Operand::Literal),
        Operand::Offset(offset) => fact(&offset.base)
            .and_then(|base| offset.value_at(&base))
            .map_or_else(|| it.clone(), Operand::Literal),
        Operand::Derived(derived) => derived
            .value_with(fact)
            .map_or_else(|| it.clone(), Operand::Literal),
        Operand::Literal(_) => it.clone(),
    };
    match predicate {
        Predicate::All(children) => Predicate::All(
            children
                .iter()
                .map(|child| write_predicate(child, fact))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .iter()
                .map(|child| write_predicate(child, fact))
                .collect(),
        ),
        Predicate::Not(child) => Predicate::Not(Box::new(write_predicate(child, fact))),
        Predicate::Compare {
            left,
            op,
            right,
            kind,
        } => Predicate::Compare {
            kind: *kind,
            left: operand(left),
            op: *op,
            right: operand(right),
        },
        other => other.clone(),
    }
}

/// `guard` as a step decides it that sends each input of `minted` as an identity the target mints
/// while the scenario runs and is sent as `caller`; `None` where the guard compares no such input
/// with an attribute `caller` carries.
///
/// A step's caller values are literals the suite writes (`docs/design/caller-values.md`,
/// "Authored scenarios"), and a minted identity is never one of them, so such an input is unequal
/// to every caller attribute: `==` is false and `!=` true. Every other caller read takes the
/// caller's literal, as the reading the step was synthesized under wrote it.
pub(super) fn minted_against_caller(
    guard: &Predicate,
    minted: &BTreeSet<&str>,
    caller: &BTreeMap<String, Node>,
) -> Option<Predicate> {
    fn decide(
        guard: &Predicate,
        minted: &BTreeSet<&str>,
        caller: &BTreeMap<String, Node>,
        changed: &mut bool,
    ) -> Predicate {
        let pair = |input: &Operand, read: &Operand| match (input, read) {
            (Operand::Fact(input), Operand::Fact(read)) => {
                input.segments().len() == 1
                    && minted.contains(input.segments()[0].as_str())
                    && read.namespace() == CALLER_NAMESPACE
                    && read.segments().len() == 2
                    && caller.contains_key(&read.segments()[1])
            }
            _ => false,
        };
        match guard {
            Predicate::All(children) => Predicate::All(
                children
                    .iter()
                    .map(|child| decide(child, minted, caller, changed))
                    .collect(),
            ),
            Predicate::Any(children) => Predicate::Any(
                children
                    .iter()
                    .map(|child| decide(child, minted, caller, changed))
                    .collect(),
            ),
            Predicate::Not(child) => {
                Predicate::Not(Box::new(decide(child, minted, caller, changed)))
            }
            Predicate::Compare {
                left, op, right, ..
            } if pair(left, right) || pair(right, left) => match op {
                CompareOp::Eq => {
                    *changed = true;
                    Predicate::Never
                }
                CompareOp::Ne => {
                    *changed = true;
                    Predicate::Always
                }
                _ => guard.clone(),
            },
            other => other.clone(),
        }
    }
    if minted.is_empty() || caller.is_empty() {
        return None;
    }
    let mut changed = false;
    let decided = decide(guard, minted, caller, &mut changed);
    if !changed {
        return None;
    }
    let fact = |path: &FactPath| {
        (path.namespace() == CALLER_NAMESPACE && path.segments().len() == 2)
            .then(|| caller.get(&path.segments()[1]))
            .flatten()
            .and_then(caller_fact)
    };
    Some(write_predicate(&decided, &fact))
}

/// What of the model reads its caller: the commands ([`reading`]) and the views ([`viewing`]).
struct Reads {
    commands: BTreeSet<QualifiedName>,
    views: BTreeSet<QualifiedName>,
}

impl Reads {
    /// Whether the scenario sends a command or reads a view that reads its caller: one whose run
    /// depends on who the caller is, and so is run again with the callers swapped.
    fn by(&self, scenario: &ConformanceScenario) -> bool {
        sends_any(scenario, &self.commands)
            || scenario.steps.iter().any(|step| {
                super::view_grant::read_of(step)
                    .is_some_and(|view| self.views.contains(view.name()))
            })
    }
}

/// Whether the scenario sends any of `commands`.
fn sends_any(scenario: &ConformanceScenario, commands: &BTreeSet<QualifiedName>) -> bool {
    scenario.steps.iter().any(|step| match step {
        ScenarioStep::ExecuteCommand { command, .. }
        | ScenarioStep::ExecuteCommandWithoutInput { command, .. } => commands
            .iter()
            .any(|name| name.to_string() == command.to_string()),
        _ => false,
    })
}

/// Whether the scenario `id` names is about a branch of `command`.
fn about(id: &ScenarioId, command: &QualifiedName) -> bool {
    let of = match id {
        ScenarioId::Outcome { outcome } | ScenarioId::HeldOutcome { outcome, .. } => {
            &outcome.command
        }
        ScenarioId::Transition { by, .. } => &by.command,
        ScenarioId::Refusal { command, .. } => command,
        ScenarioId::Invariant { after, .. } => &after.command,
        _ => return false,
    };
    of.to_string() == command.to_string()
}

/// Compose an independent public arrangement, preserving the first run's observations and
/// identities. Unlike the optional caller variant, a required disclosure cell must name any
/// arrangement that cannot be appended, including globally incompatible view assertions.
pub(super) fn append_independent(
    ir: &EssIr,
    scenario: &mut ConformanceScenario,
    again: &ConformanceScenario,
) -> Result<(), &'static str> {
    append_independent_about(ir, (None, scenario), again).map_err(|reason| match reason {
        Cow::Borrowed(reason) => reason,
        Cow::Owned(_) => EXHAUSTED,
    })
}

/// The detail that refuses to compose a run no fresh identity could be drawn for.
const EXHAUSTED: &str = "the follow-up arrangement exhausted its fresh identity witnesses";

/// [`append_independent`] for a disclosure cell: where a set effect of `again` would select a row
/// the origin's run left ([`shared_selection`]), the refusal names its filter, not the origin
/// state.
pub(super) fn append_followup(
    ir: &EssIr,
    scenario: &mut ConformanceScenario,
    again: &ConformanceScenario,
) -> Result<(), String> {
    let appended = append_independent(ir, scenario, again);
    appended.map_err(|reason| match reason {
        UNCOMPOSED => {
            shared_selection(ir, &scenario.steps, &again.steps).unwrap_or_else(|| reason.to_owned())
        }
        _ => reason.to_owned(),
    })
}

/// [`append_independent`] for the scenario `id` names, where given: the fresh values must keep its
/// command under test on the branch the first run took (beyond10x/ess#672). A run left out because
/// an input is bound to the caller says so ([`Exhausted::bound`], beyond10x/ess#805).
fn append_independent_about(
    ir: &EssIr,
    (id, scenario): (Option<&ScenarioId>, &mut ConformanceScenario),
    again: &ConformanceScenario,
) -> Result<(), Cow<'static, str>> {
    // A row established by setup carries its literal identity, which is never renamed or drawn
    // afresh (beyond10x/ess#413): a second run would establish the same row twice.
    if established(&scenario.steps) || established(&again.steps) {
        return Err(Cow::Borrowed(
            "a row established by setup cannot be established again for the reversed callers",
        ));
    }
    let mut identities = Identities::of(ir, [&*scenario, again]);
    let before = scenario.steps.len();
    append(ir, (id, scenario), again, &mut identities)
        .map_err(|exhausted| exhausted.bound.map_or(Cow::Borrowed(EXHAUSTED), Cow::Owned))?;
    if scenario.steps.len() == before {
        return Err(Cow::Borrowed(UNCOMPOSED));
    }
    scenario.source.extend(again.source.iter().cloned());
    Ok(())
}

/// `again`'s steps after `scenario`'s own, with every instance and instant it binds renamed apart
/// from the first run's and every caller-supplied identity it sends drawn afresh, where both runs
/// can share one scenario. A swapped run left out because no fresh identity could be drawn for it
/// is answered as [`Exhausted`], which the caller names in a note or answers otherwise. `id`, where
/// given, names the scenario, whose command under test the fresh values must keep on its branch.
fn append(
    ir: &EssIr,
    (id, scenario): (Option<&ScenarioId>, &mut ConformanceScenario),
    again: &ConformanceScenario,
    identities: &mut Identities<'_>,
) -> Result<(), Exhausted> {
    let once = |steps: &[ScenarioStep]| {
        established(steps)
            || steps.iter().any(|step| {
                matches!(
                    step,
                    ScenarioStep::ResolveFixtures { .. }
                        | ScenarioStep::CaptureCommandResult { .. }
                        | ScenarioStep::ExpectReplayResult { .. }
                        | ScenarioStep::CheckPeriodic { .. }
                )
            })
    };
    // A set effect selecting only rows `again` arranges reads none of the first run's rows.
    if once(&scenario.steps)
        || once(&again.steps)
        || observes_every_row(ir, &again.steps)
        || shared_selection(ir, &scenario.steps, &again.steps).is_some()
    {
        return Ok(());
    }
    // The branches selection tries up to the one under test, which it reaches only past every
    // earlier one; a later branch's guard decides nothing where that one is selected.
    let tested = id.and_then(under_test).and_then(|name| {
        let command = ir
            .commands()
            .values()
            .find(|command| command.name.to_string() == name)?;
        let reached = match id {
            Some(ScenarioId::Outcome { outcome } | ScenarioId::HeldOutcome { outcome, .. }) => {
                command
                    .outcomes
                    .iter()
                    .position(|branch| branch.name == outcome.outcome)
                    .map_or(command.outcomes.len(), |at| at + 1)
            }
            _ => command.outcomes.len(),
        };
        Some((command, &command.outcomes[..reached]))
    });
    let (drawn, kept) = identities.drawn(&scenario.steps, &again.steps, tested)?;
    let mut renamed = again.steps.clone();
    rename(&mut renamed);
    let Ok(mut value) = serde_json::to_value(&renamed) else {
        return Ok(());
    };
    redraw(&mut value, &identities.keys, &drawn);
    let Ok(steps) = serde_json::from_value::<Vec<ScenarioStep>>(value) else {
        return Ok(());
    };
    let Some(mut steps) = recaptured(ir, steps) else {
        return Ok(());
    };
    if let Some((Kept { input, type_ref }, filter)) =
        kept_selects_first_rows(ir, &scenario.steps, &steps, &kept)
    {
        return Err(Exhausted {
            bound: Some(format!(
                "`{input}` is sent as the caller's attribute, which an input guard compares it \
                 with, so no fresh value keeps the branch, and the caller's own value would let \
                 the selector `{filter}` find the rows the first run left"
            )),
            input: input.clone(),
            type_ref: type_ref.clone(),
            one_value: false,
        });
    }
    cumulative(&scenario.steps, &mut steps);
    let steps = hidden_from_the_other_caller(ir, &scenario.steps, steps);
    scenario.steps.extend(steps);
    Ok(())
}

/// A run's steps, appended after the `first` run's, with each row a read of a view pinned to its
/// caller ([`pinned_to_the_caller`]) showed one caller in the first run required absent from the
/// next read of that view the run sends as the other caller: each caller sees only its own rows.
///
/// A target that answers every caller every row passes both runs' `contains` alone; the first
/// run's rows, still stored, are the ones it shows the other caller.
fn hidden_from_the_other_caller(
    ir: &EssIr,
    first: &[ScenarioStep],
    steps: Vec<ScenarioStep>,
) -> Vec<ScenarioStep> {
    let pinned = pinned_to_the_caller(ir);
    if pinned.is_empty() {
        return steps;
    }
    // The rows each caller was shown, by view, in the order the first run expects them.
    let mut shown: Vec<Shown<'_>> = Vec::new();
    let mut caller = None;
    for step in first {
        match step {
            ScenarioStep::ReadAs {
                caller: carried, ..
            } => caller = Some(carried),
            ScenarioStep::ExpectView {
                view,
                expectation: ViewExpectation::Contains { fields },
            }
            | ScenarioStep::EventuallyView {
                view,
                expectation: ViewExpectation::Contains { fields },
                ..
            } if pinned.contains(view.name()) => {
                if let Some(caller) = caller.filter(|caller| !caller.is_empty()) {
                    let row = Shown {
                        by: caller,
                        view: view.to_string(),
                        fields,
                    };
                    if !shown.contains(&row) {
                        shown.push(row);
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(steps.len());
    let mut reader = caller.cloned();
    let mut hidden: BTreeSet<String> = BTreeSet::new();
    for step in steps {
        if let ScenarioStep::ReadAs { caller, .. } = &step {
            reader = Some(caller.clone());
        }
        let excludes: Vec<ScenarioStep> =
            match (&step, reader.as_ref().filter(|caller| !caller.is_empty())) {
                (
                    ScenarioStep::ExpectView {
                        view,
                        expectation: ViewExpectation::Contains { .. },
                    }
                    | ScenarioStep::EventuallyView {
                        view,
                        expectation: ViewExpectation::Contains { .. },
                        ..
                    },
                    Some(reader),
                ) if pinned.contains(view.name()) && hidden.insert(view.to_string()) => shown
                    .iter()
                    .filter(|shown| shown.view == view.to_string() && shown.by != reader)
                    .map(|shown| excluding(&step, shown.fields))
                    .collect(),
                _ => Vec::new(),
            };
        out.push(step);
        out.extend(excludes);
    }
    out
}

/// A row a read in the first run showed the caller `by` of `view`.
#[derive(PartialEq)]
struct Shown<'a> {
    by: &'a BTreeMap<String, Node>,
    view: String,
    fields: &'a BTreeMap<String, ScenarioValue>,
}

/// `read`, an expectation that the view it reads holds a row, turned into one that it holds no row
/// with `fields`.
fn excluding(read: &ScenarioStep, fields: &BTreeMap<String, ScenarioValue>) -> ScenarioStep {
    let expectation = ViewExpectation::Excludes {
        fields: fields.clone(),
    };
    match read {
        ScenarioStep::EventuallyView { view, params, .. } => ScenarioStep::EventuallyView {
            view: view.clone(),
            params: params.clone(),
            expectation,
        },
        ScenarioStep::ExpectView { view, .. } => ScenarioStep::ExpectView {
            view: view.clone(),
            expectation,
        },
        other => other.clone(),
    }
}

/// Every view whose filter pins a field of the row to a caller attribute, in name order: an
/// `<field> == caller.<attribute>` comparison alone or as an element of its `all:` (ess/39). Such a
/// view shows one caller none of the rows it shows the other, whose attribute differs.
fn pinned_to_the_caller(ir: &EssIr) -> BTreeSet<QualifiedName> {
    fn caller_side(operand: &Operand) -> bool {
        matches!(operand, Operand::Fact(path)
            if path.namespace() == CALLER_NAMESPACE && path.segments().len() == 2)
    }
    fn pins(predicate: &Predicate) -> bool {
        match predicate {
            Predicate::Compare {
                left,
                op: CompareOp::Eq,
                right,
                ..
            } => caller_side(left) != caller_side(right),
            Predicate::All(children) => children.iter().any(pins),
            _ => false,
        }
    }
    ir.views()
        .values()
        .filter(|view| {
            !ir.entity(&view.source)
                .fields
                .iter()
                .any(|field| field.name == CALLER_NAMESPACE)
                && view.filter.as_ref().is_some_and(pins)
        })
        .map(|view| view.name.clone())
        .collect()
}

/// A run's exact counts, appended after the `first` run's steps, counted over both runs.
///
/// An invocation count (`expect_invocation` with `count:`) and a publication count are read over
/// every invocation or publication under the scenario's correlation, the first run's included: a
/// second run expecting its own one invocation observes two. Each count is raised by the last one
/// the first run expects of the same binding, command and input filter, or of the same event,
/// which that run observed for its whole window.
fn cumulative(first: &[ScenarioStep], steps: &mut [ScenarioStep]) {
    for step in steps {
        let earlier = match &*step {
            ScenarioStep::ExpectInvocation {
                binding,
                command,
                input,
                count: Some(_),
            } => first.iter().rev().find_map(|prior| match prior {
                ScenarioStep::ExpectInvocation {
                    binding: by,
                    command: invoked,
                    input: with,
                    count: Some(count),
                } if by == binding && invoked == command && with == input => Some(*count),
                _ => None,
            }),
            ScenarioStep::ExpectPublicationCount { event, .. } => {
                first.iter().rev().find_map(|prior| match prior {
                    ScenarioStep::ExpectPublicationCount {
                        event: published,
                        count,
                    } if published == event => Some(*count),
                    _ => None,
                })
            }
            _ => None,
        };
        let Some(earlier) = earlier else {
            continue;
        };
        if let ScenarioStep::ExpectInvocation {
            count: Some(count), ..
        }
        | ScenarioStep::ExpectPublicationCount { count, .. } = step
        {
            *count = count.saturating_add(earlier.get());
        }
    }
}

/// Whether `steps` establish a row by setup: its literal identity can be established only once in a
/// scenario, so a second run of them cannot be appended.
fn established(steps: &[ScenarioStep]) -> bool {
    steps
        .iter()
        .any(|step| matches!(step, ScenarioStep::EstablishEntity { .. }))
}

/// The note for a swapped run left out of `scenario`, named `id`.
///
/// Where an input is bound to the caller ([`Exhausted::bound`], beyond10x/ess#805), the existing
/// note naming its reason (`CrossCallerUnswapped`), which says the scenario runs once without the
/// appended run and why; `UnswappedCallers` would say the input's type has too few values.
fn unswapped(id: &ScenarioId, scenario: &ConformanceScenario, exhausted: Exhausted) -> Note {
    let Exhausted {
        input,
        type_ref,
        bound,
        ..
    } = exhausted;
    match bound {
        Some(reason) => Note::CrossCallerUnswapped {
            scenario: id.clone(),
            mixed: crosses_callers(scenario),
            reason,
        },
        None => Note::UnswappedCallers {
            scenario: id.clone(),
            input,
            type_ref,
        },
    }
}

/// The run that stands for both caller orders of a scenario acting on the one row of a singleton
/// entity it did not create (beyond10x/ess#287): every step sent as `first` but the command under
/// test's, sent as `second` — the row arranged by one caller and acted on by the other — read from
/// the model under that assignment, `acted_on_as_second` caching it by command.
///
/// A swapped run would arrange the row a second time, which the one row cannot be, and draws no
/// other identity; with it left out, a target keeping one row per caller passed every scenario.
/// Two runs in one scenario cannot both start from no row, so this one replaces the first, and
/// still sends both callers. `None` — the note — where the identity is the one the command under
/// test creates, which has no row to act on, or where that assignment has no such scenario.
fn one_row_acted_on(
    assigned: &Assigned<'_>,
    id: &ScenarioId,
    exhausted: &Exhausted,
    identities: &Identities<'_>,
    acted_on_as_second: &mut BTreeMap<String, Synthesis>,
) -> Option<Vec<ScenarioStep>> {
    if !exhausted.one_value {
        return None;
    }
    let command = under_test(id)?;
    let creates_it = identities
        .creating
        .get(&command)
        .is_some_and(|(_, fields)| fields.contains(&exhausted.input));
    if creates_it {
        return None;
    }
    let mixed = acted_on_as_second
        .entry(command.clone())
        .or_insert_with(|| {
            run(
                assigned,
                &|name| {
                    if name.to_string() == command {
                        Who::Second
                    } else {
                        Who::First
                    }
                },
                Focus::Whole,
            )
        });
    mixed
        .suite
        .scenarios
        .get(id)
        .map(|scenario| scenario.steps.clone())
}

/// The command the scenario `id` names is about.
pub(super) fn under_test(id: &ScenarioId) -> Option<String> {
    match id {
        ScenarioId::Outcome { outcome } | ScenarioId::HeldOutcome { outcome, .. } => {
            Some(outcome.command.to_string())
        }
        ScenarioId::Transition { by, .. } => Some(by.command.to_string()),
        ScenarioId::Refusal { command, .. } => Some(command.to_string()),
        ScenarioId::Invariant { after, .. } => Some(after.command.to_string()),
        _ => None,
    }
}

/// Whether a run observes all matching rows: a set effect, an aggregate view (a count or sum per
/// group), or a view expectation that counts, ranks or positions rows. Appended after the first run, such an expectation would be
/// read over both runs' rows and its absolute figures would be the first run's plus its own.
pub(super) fn reads_every_row(ir: &EssIr, steps: &[ScenarioStep]) -> bool {
    steps.iter().any(|step| set_effect(ir, step).is_some()) || observes_every_row(ir, steps)
}

/// The detail that refuses to compose a disclosure cell whose follow-up assertions were not
/// appended for a reason no other refusal names.
const UNCOMPOSED: &str = "the follow-up assertions cannot compose with the retained origin state";

/// The command and the branch with a set effect, `instances:` or `affects:`, that `step` expects.
fn set_effect<'a>(
    ir: &'a EssIr,
    step: &ScenarioStep,
) -> Option<(&'a ResolvedCommand, &'a ResolvedOutcome)> {
    let ScenarioStep::ExpectOutcome { outcome } = step else {
        return None;
    };
    ir.commands()
        .values()
        .filter(|command| command.name.to_string() == outcome.command.to_string())
        .find_map(|command| {
            command
                .outcomes
                .iter()
                .find(|branch| {
                    branch.name == outcome.outcome
                        && (branch.instances.is_some() || !branch.affects.is_empty())
                })
                .map(|branch| (command, branch))
        })
}

/// The set effect `again` takes whose filter may select a row `first` left, as a refusal names
/// it; `None` where every set effect `again` takes selects only rows `again` arranges.
///
/// An `instances:` filter selects only the rows of the run that sends it where it pins a stored
/// field to an input (`owner == input.owner`, alone or as one conjunct of an `and`) and every send
/// of its command in `again` carries, for one such input, a literal that `first` carries nowhere:
/// no row `first` left can hold that value. An `affects:` filter, and an `instances:` filter that
/// pins nothing so, reads every row of its entity.
fn shared_selection(ir: &EssIr, first: &[ScenarioStep], again: &[ScenarioStep]) -> Option<String> {
    let first = serde_json::to_value(first).ok();
    again.iter().find_map(|step| {
        let (command, branch) = set_effect(ir, step)?;
        let named = format!("{}/{}", command.name, branch.name);
        let Some(subject) = branch
            .instances
            .as_ref()
            .filter(|_| branch.affects.is_empty())
        else {
            return Some(format!(
                "the set effect of `{named}` selects rows by `affects:`, which reads every row \
                 of its entity, so it would also select the rows the origin's run left"
            ));
        };
        let pinned = pinned_inputs(&subject.filter);
        let own = !pinned.is_empty()
            && again.iter().all(|send| match send {
                ScenarioStep::ExecuteCommand {
                    command: sent,
                    input,
                    ..
                } if sent.to_string() == command.name.to_string() => pinned.iter().any(|name| {
                    matches!(
                        input.get(*name),
                        Some(ScenarioValue::Literal { value })
                            if serde_json::to_value(value)
                                .is_ok_and(|value| {
                                    first.as_ref().is_some_and(|first| !carries(first, &value))
                                })
                    )
                }),
                ScenarioStep::ExecuteCommandWithoutInput { command: sent, .. } => {
                    sent.to_string() != command.name.to_string()
                }
                _ => true,
            });
        if !own {
            return Some(format!(
                "the set effect of `{named}` selects `instances: {{where: {}}}`, which pins no \
                 stored field to a value only the follow-up's run sends, so it would also select \
                 the rows the origin's run left",
                subject.filter
            ));
        }
        (!changes_rows(ir, again, command, branch)).then(|| {
            format!(
                "the set effect of `{named}` selects `instances: {{where: {}}}`, and the \
                 follow-up's run arranges no row it selects, so the run would witness no row it \
                 changes",
                subject.filter
            )
        })
    })
}

/// Whether the run `steps` witnesses the set effect (`instances:`) of `branch`: a send of
/// `command` expecting `branch` finds a row its filter selects among the rows the steps before it
/// leave ([`super::row_set::changed_states`]), and every send after which an event it publishes
/// once per changed row is expected finds one resting where that event is published. A run that
/// selects no row publishes no per-row event, so a run expecting one would fail every target
/// honouring the specification.
fn changes_rows(
    ir: &EssIr,
    steps: &[ScenarioStep],
    command: &ResolvedCommand,
    branch: &ResolvedOutcome,
) -> bool {
    let Some(set) = &branch.instances else {
        return false;
    };
    let mut witnessed = false;
    for (at, step) in steps.iter().enumerate() {
        let ScenarioStep::ExecuteCommand {
            command: named,
            input,
            ..
        } = step
        else {
            continue;
        };
        let expected = matches!(
            steps.get(at + 1),
            Some(ScenarioStep::ExpectOutcome { outcome }) if outcome.outcome == branch.name
        );
        if named.to_string() != command.name.to_string() || !expected {
            continue;
        }
        // Rows an earlier step changed unfollowed, such as an earlier set effect, are none known.
        let states = super::row_set::changed_states(ir, &steps[..at], command, branch, input)
            .unwrap_or_default();
        witnessed |= !states.is_empty();
        let answered = steps[at + 1..].iter().take_while(|step| {
            !matches!(
                step,
                ScenarioStep::ExecuteCommand { .. }
                    | ScenarioStep::ExecuteCommandWithoutInput { .. }
            )
        });
        for step in answered {
            let (ScenarioStep::ExpectEvent { event, .. }
            | ScenarioStep::ExpectEventValues { event, .. }
            | ScenarioStep::EventuallyEvent { event, .. }) = step
            else {
                continue;
            };
            let Some(per_row) = set
                .events
                .iter()
                .find(|entry| EventRef::from(&entry.event) == *event)
            else {
                continue;
            };
            let published = states.iter().any(|state| {
                per_row.when_state.is_empty()
                    || per_row.when_state.iter().any(|held| held == state.as_str())
            });
            if !published {
                return false;
            }
        }
    }
    witnessed
}

/// `followup`, the run a disclosure cell appends for `branch` of `command`, where it witnesses the
/// branch's set effect ([`changes_rows`]); else the branch's own scenario in `suite`, which arranges
/// the rows its filter selects before it sends the command, where that one does. A follow-up that
/// selects no row it arranged witnesses nothing the effect does (a downstream adopter's report of
/// 2026-10-26). A branch with no set effect keeps its follow-up.
pub(super) fn witnessing_followup(
    ir: &EssIr,
    suite: &crate::ConformanceSuite,
    (command, branch): (&ResolvedCommand, &ResolvedOutcome),
    followup: ConformanceScenario,
) -> ConformanceScenario {
    if branch.instances.is_none() || changes_rows(ir, &followup.steps, command, branch) {
        return followup;
    }
    let id = ScenarioId::Outcome {
        outcome: crate::scenario::OutcomeRef::new(
            crate::scenario::CommandRef::new(command.name.clone()),
            branch.name.clone(),
        ),
    };
    suite
        .scenario(&id)
        .filter(|own| changes_rows(ir, &own.steps, command, branch))
        .cloned()
        .unwrap_or(followup)
}

/// The inputs `filter` pins a stored field to: each `<field> == input.<name>`, either way round,
/// that is the filter or one conjunct of it.
fn pinned_inputs(filter: &Predicate) -> Vec<&str> {
    fn input(operand: &Operand) -> Option<&str> {
        match operand {
            Operand::Fact(path) => match path.segments() {
                [root, name] if root == INPUT_NAMESPACE => Some(name.as_str()),
                _ => None,
            },
            _ => None,
        }
    }
    let conjuncts = match filter {
        Predicate::All(children) => children.as_slice(),
        other => std::slice::from_ref(other),
    };
    let stored =
        |operand: &Operand| matches!(operand, Operand::Fact(path) if path.segments().len() == 1);
    conjuncts
        .iter()
        .filter_map(|conjunct| match conjunct {
            Predicate::Compare {
                left,
                op: CompareOp::Eq,
                right,
                ..
            } if stored(left) => input(right),
            Predicate::Compare {
                left,
                op: CompareOp::Eq,
                right,
                ..
            } if stored(right) => input(left),
            _ => None,
        })
        .collect()
}

/// The caller attribute `value` is sent as, by name, where a step of `sending` sends it as its own
/// caller's attribute and an input guard of the step's command reads both the input and that
/// attribute (`writer != caller.principal`, either way round, under any connective): the value the
/// guard binds to the caller (beyond10x/ess#805).
fn caller_bound(sending: &[&Sent<'_, '_>], value: &Node) -> Option<String> {
    sending.iter().find_map(|sent| {
        let input = sent.field;
        sent.caller
            .iter()
            .filter(|(_, held)| *held == value)
            .find(|(attribute, _)| {
                super::input_guards(sent.command).iter().any(|guard| {
                    let paths = guard.fact_paths();
                    let reads_input = paths.iter().any(|path| match path.segments() {
                        [name] => name == input,
                        [root, name] => root == INPUT_NAMESPACE && name == input,
                        _ => false,
                    });
                    let reads_attribute = paths.iter().any(|path| {
                        matches!(path.segments(), [root, name]
                            if root == CALLER_NAMESPACE && name == *attribute)
                    });
                    reads_input && reads_attribute
                })
            })
            .map(|(attribute, _)| attribute.clone())
    })
}

/// Whether `value` standing for `field` leaves every input guard of `command` that the step's
/// literal inputs decide deciding as before, where the step also sends an input only the run binds
/// (a captured instance): [`super::keeps_branch`] cannot flatten such a step and decides nothing,
/// so a guard reading `field` and the caller written into `command` (`writer != caller.principal`)
/// would go unread (beyond10x/ess#805, adversary pass 2). Bound leaf by leaf
/// ([`crate::input::flatten_partial`]), a guard reading the unbound input stays undecided both
/// times, as before. A step [`super::keeps_branch`] flattens is left to it.
fn keeps_literal_guards(
    ir: &EssIr,
    command: &ResolvedCommand,
    input: &BTreeMap<String, Node>,
    field: &str,
    value: &Node,
) -> bool {
    if crate::input::flatten(ir, command, input).is_ok() {
        return true;
    }
    let mut moved = input.clone();
    moved.insert(field.to_owned(), value.clone());
    let Ok(before) = crate::input::flatten_partial(ir, command, input) else {
        return true;
    };
    let Ok(after) = crate::input::flatten_partial(ir, command, &moved) else {
        return false;
    };
    super::input_guards(command).into_iter().all(|guard| {
        std::mem::discriminant(&before.decide(guard))
            == std::mem::discriminant(&after.decide(guard))
    })
}

/// The declared type of `command`'s input `field`, by name; empty where none is declared.
fn input_type_name(command: &ResolvedCommand, field: &str) -> String {
    command
        .input
        .iter()
        .find(|input| input.name == field)
        .map(|input| input.type_ref.to_string())
        .unwrap_or_default()
}

/// Every input of `command` a `when_related:` guard names its row by or reads in its test: a value
/// kept as it was there names, or is compared with, the row the first run left.
fn related_inputs(command: &ResolvedCommand) -> BTreeSet<String> {
    let mut inputs = BTreeSet::new();
    for outcome in &command.outcomes {
        if let ResolvedCondition::Related { via, also, .. } = &outcome.condition {
            for via in std::iter::once(via).chain(also.iter().map(|row| &row.via)) {
                if let ResolvedRelatedVia::Input { field, .. } = via {
                    inputs.insert(field.clone());
                }
            }
        }
        for (_, _, predicate) in outcome.condition.related_predicates() {
            inputs.extend(super::row_set::input_reads(predicate).map(str::to_owned));
        }
    }
    inputs
}

/// The input of `kept` and the selector that would find a row `first` left, where a step of the
/// swapped run `steps` sends a command whose row-set selector or `forall:` test reads a kept input,
/// and the selector pins no stored field to an input whose value there `first` carries nowhere
/// ([`pinned_inputs`], as [`shared_selection`] reads a set effect): a value drawn afresh keeps the
/// rows apart, a kept one does not (beyond10x/ess#805). `None` where every such selector does.
fn kept_selects_first_rows<'k>(
    ir: &EssIr,
    first: &[ScenarioStep],
    steps: &[ScenarioStep],
    kept: &'k [Kept],
) -> Option<(&'k Kept, String)> {
    let first = serde_json::to_value(first).ok();
    steps.iter().find_map(|step| {
        let ScenarioStep::ExecuteCommand {
            command: sent,
            input,
            ..
        } = step
        else {
            return None;
        };
        let command = ir
            .commands()
            .values()
            .find(|command| command.name.to_string() == sent.to_string())?;
        command.outcomes.iter().find_map(|outcome| {
            let ResolvedCondition::RelatedSet {
                selection, test, ..
            } = &outcome.condition
            else {
                return None;
            };
            let forall = match test {
                ResolvedRowSetTest::Forall(predicate) => Some(predicate),
                _ => None,
            };
            let reads: BTreeSet<&str> = std::iter::once(&selection.filter)
                .chain(forall)
                .flat_map(super::row_set::input_reads)
                .collect();
            let held = kept.iter().find(|kept| {
                reads.contains(kept.input.as_str()) && input.contains_key(&kept.input)
            })?;
            let own = pinned_inputs(&selection.filter).iter().any(|name| {
                matches!(
                    input.get(*name),
                    Some(ScenarioValue::Literal { value })
                        if serde_json::to_value(value).is_ok_and(|value| {
                            first.as_ref().is_some_and(|first| !carries(first, &value))
                        })
                )
            });
            (!own).then(|| (held, selection.filter.to_string()))
        })
    })
}

/// Whether `value` is `within` or any value nested in it.
fn carries(within: &serde_json::Value, value: &serde_json::Value) -> bool {
    within == value
        || match within {
            serde_json::Value::Array(items) => items.iter().any(|item| carries(item, value)),
            serde_json::Value::Object(fields) => fields.values().any(|field| carries(field, value)),
            _ => false,
        }
}

/// Whether a run's view expectations observe all matching rows: an aggregate view, or an
/// expectation that counts, ranks or positions rows ([`reads_every_row`] without set effects).
fn observes_every_row(ir: &EssIr, steps: &[ScenarioStep]) -> bool {
    steps.iter().any(|step| {
        let (ScenarioStep::ExpectView {
            view, expectation, ..
        }
        | ScenarioStep::EventuallyView {
            view, expectation, ..
        }) = step
        else {
            return false;
        };
        let Some(declared) = ir
            .views()
            .iter()
            .find(|(name, _)| name.to_string() == view.to_string())
            .map(|(_, declared)| declared)
        else {
            return false;
        };
        let identity = &ir.entity(&declared.source).identity.name;
        declared.is_aggregate()
            || match expectation {
                ViewExpectation::Counts { .. }
                | ViewExpectation::Ranked { .. }
                | ViewExpectation::At { .. } => true,
                ViewExpectation::Excludes { fields } => !names_a_row(fields, identity),
                _ => false,
            }
    })
}

/// Whether an `excludes` names one row: by the identity field, or by a value a step bound to an
/// instance. Without either — "no row with this text" — it is read over every row the view holds,
/// and the first run's rows answer it.
fn names_a_row(fields: &BTreeMap<String, ScenarioValue>, identity: &str) -> bool {
    fields.iter().any(|(name, value)| {
        name == identity
            || matches!(
                value,
                ScenarioValue::Instance { .. } | ScenarioValue::Observed { .. }
            )
    })
}

/// A serialized run with every `observed` reference turned into an instance it captures itself.
///
/// The runner reads `{kind: observed, event, field}` from the **first** occurrence of the event in
/// the scenario, which in a second run is the first run's. So the second run captures the field
/// right after the step that first expects the event of its own command, and reads that instead.
/// `None` where a reference comes before any such step, or the field names no entity to capture.
fn recaptured(ir: &EssIr, mut steps: Vec<ScenarioStep>) -> Option<Vec<ScenarioStep>> {
    let mut wanted: BTreeSet<(String, String)> = BTreeSet::new();
    for step in &mut steps {
        observed(step, &mut wanted);
    }
    let mut captured: BTreeMap<(String, String), InstanceName> = BTreeMap::new();
    let mut out = Vec::with_capacity(steps.len());
    for mut step in steps {
        let mut used = BTreeSet::new();
        observed(&mut step, &mut used);
        if used.iter().any(|pair| !captured.contains_key(pair)) {
            return None;
        }
        replace_observed(&mut step, &captured);
        // Either expectation form: an event carrying a captured identity is expected through
        // `expect_event_values` (beyond10x/ess#273).
        let expected = match &step {
            ScenarioStep::ExpectEvent { event, .. }
            | ScenarioStep::ExpectEventValues { event, .. } => Some(event.to_string()),
            _ => None,
        };
        out.push(step);
        let Some(event) = expected else {
            continue;
        };
        for (seen, field) in &wanted {
            if *seen != event || captured.contains_key(&(seen.clone(), field.clone())) {
                continue;
            }
            let entity = ir
                .entities()
                .values()
                .find(|entity| entity.identity.name == *field)
                .or_else(|| {
                    ir.entities()
                        .values()
                        .find(|entity| entity.fields.iter().any(|held| held.name == *field))
                })?;
            let instance =
                InstanceName::new(format!("observed-{}-{SWAPPED}", captured.len() + 1)).ok()?;
            let capture = serde_json::json!({
                "step": "capture_instance",
                "instance": instance,
                "entity": entity.name.to_string(),
                "event": seen,
                "field": field,
            });
            out.push(serde_json::from_value(capture).ok()?);
            captured.insert((seen.clone(), field.clone()), instance);
        }
    }
    Some(out)
}

/// Every `(event, field)` an `observed` reference in `value` reads.
///
/// Read at the typed value positions of the step only: an authored value, a struct literal whose
/// own member `kind` holds the text `observed` included, is never a reference.
fn observed(step: &mut ScenarioStep, found: &mut BTreeSet<(String, String)>) {
    values_mut(step, &mut |value| {
        if let ScenarioValue::Observed { event, field } = value {
            found.insert((event.to_string(), field.clone()));
        }
    });
}

/// `step` with every `observed` reference `captured` holds read from its captured instance.
fn replace_observed(step: &mut ScenarioStep, captured: &BTreeMap<(String, String), InstanceName>) {
    values_mut(step, &mut |value| {
        if let ScenarioValue::Observed { event, field } = value {
            if let Some(instance) = captured.get(&(event.to_string(), field.clone())) {
                *value = ScenarioValue::instance(instance.clone());
            }
        }
    });
}

/// Every [`ScenarioValue`] a step holds, each element of a list or member of a struct included,
/// visited where the step's type puts it and nowhere else.
///
/// The match is exhaustive on purpose: a step that gains a field holding values does not compile
/// until it says here whether that field is walked. A walk over the serialized step could not
/// tell a value from authored data that happens to share a key (beyond10x/ess#766).
#[allow(clippy::too_many_lines)]
pub(super) fn values_mut(step: &mut ScenarioStep, visit: &mut dyn FnMut(&mut ScenarioValue)) {
    fn each(
        values: &mut BTreeMap<String, ScenarioValue>,
        visit: &mut dyn FnMut(&mut ScenarioValue),
    ) {
        for value in values.values_mut() {
            tree(value, visit);
        }
    }
    fn tree(value: &mut ScenarioValue, visit: &mut dyn FnMut(&mut ScenarioValue)) {
        visit(value);
        match value {
            ScenarioValue::List { items } => items.iter_mut().for_each(|item| tree(item, visit)),
            ScenarioValue::Members { members } => each(members, visit),
            ScenarioValue::Fixture { .. }
            | ScenarioValue::ObservedSelection { .. }
            | ScenarioValue::ObservedAccessor { .. }
            | ScenarioValue::Literal { .. }
            | ScenarioValue::Instance { .. }
            | ScenarioValue::Observed { .. }
            | ScenarioValue::NowOffset { .. }
            | ScenarioValue::Awaited { .. } => {}
        }
    }
    fn expectation(expected: &mut ViewExpectation, visit: &mut dyn FnMut(&mut ScenarioValue)) {
        match expected {
            ViewExpectation::Contains { fields }
            | ViewExpectation::Excludes { fields }
            | ViewExpectation::At { fields, .. } => {
                each(fields, visit);
            }
            ViewExpectation::Satisfies { .. }
            | ViewExpectation::Counts { .. }
            | ViewExpectation::Ranked { .. }
            | ViewExpectation::ChangedBy { .. }
            | ViewExpectation::Page { .. } => {}
            ViewExpectation::ValueInvariants(held) => match &mut held.witness {
                Witness::AnyObservedOccurrence => {}
                Witness::ArrangedRow { selector } => match selector {
                    Selector::ProjectedIdentity { expected, .. }
                    | Selector::IdentityQuery { expected, .. } => tree(expected, visit),
                },
            },
        }
    }
    use ScenarioStep as S;
    match step {
        S::ExpectEventValues {
            payload: values, ..
        }
        | S::SnapshotCompleteSubject {
            subject: values, ..
        }
        | S::SnapshotSubject {
            subject: values, ..
        }
        | S::ExpectSubjectAbsent {
            subject: values, ..
        }
        | S::ExecuteCommand { input: values, .. }
        | S::ExpectInvocation { input: values, .. }
        | S::QueryView { params: values, .. }
        | S::ExpectHalt { params: values, .. }
        | S::EventuallyHalt { params: values, .. } => each(values, visit),
        S::AwaitOutcome {
            instance, input, ..
        } => {
            tree(instance, visit);
            each(input, visit);
        }
        S::ExpectNotIssued { instance, .. } => tree(instance, visit),
        S::ExpectEveryInvocation {
            selecting, input, ..
        } => {
            each(selecting, visit);
            each(input, visit);
        }
        S::ExpectView {
            expectation: expected,
            ..
        } => expectation(expected, visit),
        S::EventuallyView {
            params,
            expectation: expected,
            ..
        } => {
            each(params, visit);
            expectation(expected, visit);
        }
        S::ResolveFixtures { .. }
        | S::ExpectCompleteSubjectUnchanged { .. }
        | S::ExpectNoEvents
        | S::CaptureCommandResult { .. }
        | S::ExpectReplayResult { .. }
        | S::ExpectResponsePayload { .. }
        | S::ExpectDirectResponse { .. }
        | S::CheckPeriodic { .. }
        | S::ExpectReadingOrder { .. }
        | S::EstablishEntity { .. }
        | S::ConfigureExternalOutcome { .. }
        | S::ExecuteCommandWithoutInput { .. }
        | S::ExpectOutcome { .. }
        | S::ExpectNotGranted { .. }
        | S::ReadAs { .. }
        | S::ExpectNoError
        | S::ExpectSubjectUnchanged { .. }
        | S::SnapshotView { .. }
        | S::ExpectViewUnchanged { .. }
        | S::ExpectError { .. }
        | S::ExpectEvent { .. }
        | S::ExpectNoEvent { .. }
        | S::CaptureInstance { .. }
        | S::RedeliverEvent { .. }
        | S::DeliverEvent { .. }
        | S::ExpectNoInvocation { .. }
        | S::ExpectNoPublication { .. }
        | S::ExpectPublicationCount { .. }
        | S::EventuallyEvent { .. }
        | S::MarkInstant { .. }
        | S::HoldNow { .. }
        | S::ExpectNotBefore { .. }
        | S::ExpectWithin { .. }
        | S::ExpectQuiet { .. } => {}
    }
}

/// Every instance name and every instant name a step binds or reads as a name, at the typed
/// position that holds it. A [`ScenarioValue::Instance`] is a name too, and is reached through
/// [`values_mut`].
///
/// Exhaustive for the reason [`values_mut`] is.
pub(super) fn names_mut(
    step: &mut ScenarioStep,
    instance: &mut dyn FnMut(&mut InstanceName),
    instant: &mut dyn FnMut(&mut InstantName),
) {
    use ScenarioStep as S;
    match step {
        S::EstablishEntity { instance: name, .. } | S::CaptureInstance { instance: name, .. } => {
            instance(name);
        }
        S::CaptureCommandResult { capture } | S::ExpectReplayResult { capture } => {
            instance(&mut capture.instance);
        }
        S::MarkInstant { instant: name }
        | S::ExpectNotBefore { instant: name, .. }
        | S::ExpectWithin { instant: name, .. }
        | S::ExpectQuiet { instant: name, .. } => instant(name),
        S::ResolveFixtures { .. }
        | S::ExpectEventValues { .. }
        | S::SnapshotCompleteSubject { .. }
        | S::ExpectCompleteSubjectUnchanged { .. }
        | S::ExpectNoEvents
        | S::ExpectResponsePayload { .. }
        | S::ExpectDirectResponse { .. }
        | S::CheckPeriodic { .. }
        | S::ExpectReadingOrder { .. }
        | S::ConfigureExternalOutcome { .. }
        | S::ExecuteCommand { .. }
        | S::ExecuteCommandWithoutInput { .. }
        | S::AwaitOutcome { .. }
        | S::ExpectNotIssued { .. }
        | S::ExpectOutcome { .. }
        | S::ExpectNotGranted { .. }
        | S::ReadAs { .. }
        | S::ExpectNoError
        | S::SnapshotSubject { .. }
        | S::ExpectSubjectUnchanged { .. }
        | S::ExpectSubjectAbsent { .. }
        | S::SnapshotView { .. }
        | S::ExpectViewUnchanged { .. }
        | S::ExpectError { .. }
        | S::ExpectEvent { .. }
        | S::ExpectNoEvent { .. }
        | S::RedeliverEvent { .. }
        | S::DeliverEvent { .. }
        | S::ExpectInvocation { .. }
        | S::ExpectEveryInvocation { .. }
        | S::ExpectNoInvocation { .. }
        | S::ExpectNoPublication { .. }
        | S::ExpectPublicationCount { .. }
        | S::QueryView { .. }
        | S::ExpectView { .. }
        | S::EventuallyEvent { .. }
        | S::EventuallyView { .. }
        | S::HoldNow { .. }
        | S::ExpectHalt { .. }
        | S::EventuallyHalt { .. } => {}
    }
}

/// The caller-supplied identities of the suite, and the fresh ones swapped runs are given
/// (beyond10x/ess#275).
///
/// A swapped run is synthesized from the same witnesses as the first run, so it sends the same
/// literal for an input that becomes a created identity; appended to the first run, it would send
/// that identity a second time and still expect the creation, which an `existing_instance:`
/// refusal answers instead. Each such literal is replaced, throughout the swapped run, by a value
/// no scenario sends and no other swapped run was given, so the run stays consistent with itself —
/// a refusal that sends its own run's stored identity again still sends it, an event field or a
/// stored field that copies it expects the copy — and apart from every other row a target the
/// scenarios share may hold.
///
/// An identity a command addresses without creating it is drawn afresh the same way
/// (beyond10x/ess#465): a target may arrange the addressed record itself — under an external
/// control, whose means it chooses — and the first run's literal would name a record the first run
/// already had arranged.
///
/// So is every input a guard compares with stored rows (beyond10x/ess#580): a row-set selector, a
/// `when_related:` row and its test read the rows the first run left, so a name unique across
/// callers, sent again, finds the first run's row and takes the refusal. One rule holds every
/// input a swapped run sends that a guard, a selector or an identity reads; the caller's own
/// attributes, which the swap already exchanges, are not inputs.
struct Identities<'a> {
    ir: &'a EssIr,
    /// Every command creating an identity from input, by name, with the inputs that become it.
    creating: BTreeMap<String, (&'a ResolvedCommand, BTreeSet<String>)>,
    /// Every command taking an identity from input, by name, with those inputs: the ones that
    /// become a created identity ([`Self::creating`]) and the ones a branch names as the instance
    /// it acts on ([`supplied_instances`]), and the ones a guard compares with stored rows
    /// ([`selected`]).
    inputs: BTreeMap<String, (&'a ResolvedCommand, BTreeSet<String>)>,
    /// The struct inputs of [`Self::inputs`] drawn afresh only in some members, by command and
    /// input, with those members' paths ([`selected`]); every other input is drawn whole.
    members: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// The inputs of [`Self::inputs`] drawn afresh only because a row-set selector or its
    /// `forall:` test reads them, or a branch writes them where one reads (`selected`), by
    /// command: neither an identity nor an input a `when_related:` row is named by or tested
    /// with. Only these may keep their caller's value in a swapped run ([`Kept`]).
    keepable: BTreeMap<String, BTreeSet<String>>,
    /// Every declared field, input, event field and view column of an identity input's type, and
    /// every name the model copies an identity under whatever its type ([`derived`]): where a
    /// serialized run may carry a copy of an identity that is not text (see [`redraw`]).
    keys: BTreeSet<String>,
    /// Every identity a scenario sends or a swapped run was given, serialized.
    taken: BTreeSet<String>,
    /// The next witness past [`SWAPPED_IDENTITY`] to try.
    next: usize,
}

/// Why a swapped run could not be given a fresh identity: the input and its type, and whether that
/// type has one value — the one row of a singleton entity (beyond10x/ess#287).
///
/// `bound` is the reason where the input is sent as its caller's attribute, which an input guard
/// compares it with (beyond10x/ess#805): no fresh value keeps that guard, and the caller's own
/// value could not be kept either. The note then says so, not that the type has too few values.
struct Exhausted {
    input: String,
    type_ref: String,
    one_value: bool,
    bound: Option<String>,
}

/// An input a swapped run sends as it was, its caller's attribute, because no fresh value keeps the
/// input guard comparing it with that attribute (beyond10x/ess#805): the input, by name, one entry
/// for every input any step of the run sends a kept value under.
struct Kept {
    input: String,
    type_ref: String,
}

impl<'a> Identities<'a> {
    fn of<'s>(ir: &'a EssIr, scenarios: impl IntoIterator<Item = &'s ConformanceScenario>) -> Self {
        let mut creating = BTreeMap::new();
        let mut inputs = BTreeMap::new();
        let mut types = BTreeSet::new();
        let selected_fields = row_fields_read(ir);
        let mut guarded_names = BTreeSet::new();
        let mut members: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
        let mut keepable: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for command in ir.commands().values() {
            let created: BTreeSet<String> = command
                .outcomes
                .iter()
                .filter_map(super::existence::identity_input)
                .map(str::to_owned)
                .collect();
            let mut fields = created.clone();
            fields.extend(supplied_instances(command));
            types.extend(
                command
                    .input
                    .iter()
                    .filter(|input| fields.contains(&input.name))
                    .map(|input| input.type_ref.to_string()),
            );
            // Every input a guard compares with the rows the first run left, and every input
            // written where such a guard reads (beyond10x/ess#580): drawn afresh like an identity,
            // and redrawn under its own name, not under every name its type is declared at.
            let compared = selected(command, &selected_fields);
            let related = related_inputs(command);
            let keep: BTreeSet<String> = compared
                .iter()
                .filter(|(name, read)| {
                    read.is_none() && !fields.contains(*name) && !related.contains(*name)
                })
                .map(|(name, _)| name.clone())
                .collect();
            if !keep.is_empty() {
                keepable.insert(command.name.to_string(), keep);
            }
            guarded_names.extend(compared.keys().cloned());
            for (name, read) in &compared {
                if let (Some(paths), false) = (read, fields.contains(name)) {
                    members
                        .entry(command.name.to_string())
                        .or_default()
                        .insert(name.clone(), paths.clone());
                }
            }
            fields.extend(compared.into_keys());
            if fields.is_empty() {
                continue;
            }
            if !created.is_empty() {
                creating.insert(command.name.to_string(), (command, created));
            }
            inputs.insert(command.name.to_string(), (command, fields));
        }
        let declared = ir
            .commands()
            .values()
            .flat_map(|command| &command.input)
            .chain(ir.events().values().flat_map(|event| &event.fields))
            .chain(
                ir.entities()
                    .values()
                    .flat_map(|entity| std::iter::once(&entity.identity).chain(&entity.fields)),
            )
            .chain(
                ir.views()
                    .values()
                    .flat_map(|view| view.fields.iter().chain(&view.params)),
            );
        let mut keys: BTreeSet<String> = declared
            .filter(|field| types.contains(&field.type_ref.to_string()))
            .map(|field| field.name.clone())
            .collect();
        keys.extend(guarded_names);
        keys.extend(derived(ir, &inputs));
        keys.extend(member_parameters(ir, &types));
        let mut identities = Self {
            ir,
            creating,
            inputs,
            members,
            keepable,
            keys,
            taken: BTreeSet::new(),
            next: 0,
        };
        for scenario in scenarios {
            identities.take(&scenario.steps);
        }
        identities
    }

    /// Every caller-supplied identity `steps` send as a literal, to a command that creates it or
    /// to one that addresses it.
    fn sent<'s>(&self, steps: &'s [ScenarioStep]) -> Vec<Sent<'a, 's>> {
        let mut sent = Vec::new();
        for step in steps {
            let ScenarioStep::ExecuteCommand {
                command,
                caller,
                input,
                ..
            } = step
            else {
                continue;
            };
            let Some((sending, fields)) = self.inputs.get(&command.to_string()) else {
                continue;
            };
            let literals: BTreeMap<String, Node> = input
                .iter()
                .filter_map(|(name, value)| match value {
                    ScenarioValue::Literal { value } => Some((name.clone(), value.clone())),
                    _ => None,
                })
                .collect();
            for (name, value) in input {
                if let ScenarioValue::Literal { value } = value {
                    if fields.contains(name) && !matches!(value, Node::Null) {
                        sent.push(Sent {
                            command: sending,
                            field: name,
                            value,
                            input: literals.clone(),
                            caller,
                        });
                    }
                }
            }
        }
        sent
    }

    /// Records every caller-supplied identity `steps` send as taken.
    fn take(&mut self, steps: &[ScenarioStep]) {
        let keys: Vec<String> = self
            .sent(steps)
            .into_iter()
            .map(|sent| key(sent.value))
            .collect();
        self.taken.extend(keys);
    }

    /// A fresh value for every caller-supplied identity `again` sends, by the serialized value it
    /// replaces; [`Exhausted`] where the type has too few values to keep one apart from every
    /// identity taken, in which case the scenario keeps its first run only.
    ///
    /// Beside them, every input sent as it was ([`Kept`]): its caller's attribute, which an input
    /// guard compares it with, where no fresh value keeps that guard (beyond10x/ess#805).
    ///
    /// Where the scenario is about a branch of `tested`, a fresh value must also leave every guard
    /// of `tested` reading a row the run writes it into, and that `tested` addresses in the run,
    /// deciding as before ([`keeps_stored_branch`], beyond10x/ess#672).
    fn drawn(
        &mut self,
        first: &[ScenarioStep],
        again: &[ScenarioStep],
        tested: Option<(&ResolvedCommand, &[ResolvedOutcome])>,
    ) -> Result<(BTreeMap<String, serde_json::Value>, Vec<Kept>), Exhausted> {
        let tested =
            tested.map(|(command, branches)| Tested::of(self.ir, command, branches, again));
        let tested = tested.as_ref();
        let runs = listed_runs(self.ir, again);
        let mut drawn = BTreeMap::new();
        let sent = self.sent(again);
        let mut avoid: BTreeSet<String> = self
            .sent(first)
            .iter()
            .chain(&sent)
            .map(|sent| key(sent.value))
            .collect();
        let mut kept_values = BTreeSet::new();
        let mut kept = Vec::new();
        for one in &sent {
            let old = key(one.value);
            if drawn.contains_key(&old) || kept_values.contains(&old) {
                continue;
            }
            let (command, field) = (one.command, one.field);
            let exhausted = || Exhausted {
                input: field.to_owned(),
                type_ref: input_type_name(command, field),
                one_value: super::singleton::names_the_one_row(self.ir, command, field),
                bound: None,
            };
            // Every step of the run sending this identity, each of which must take the branch it
            // took with the old one.
            let sending: Vec<&Sent<'_, '_>> = sent
                .iter()
                .filter(|other| key(other.value) == old)
                .collect();
            let members = self
                .members
                .get(&command.name.to_string())
                .and_then(|inputs| inputs.get(field))
                .cloned();
            let Some(fresh) = self.draw(
                (command, field, one.value),
                members.as_ref(),
                &avoid,
                &sending,
                (tested, &runs),
            ) else {
                // No fresh value keeps the branch. Where a step sends the value as its caller's
                // attribute, which an input guard compares the input with, the run keeps it: it is
                // already the attribute of the caller this run sends the step as, and kept as it
                // was it decides every guard as before (beyond10x/ess#805). Only an input drawn
                // afresh for a row-set selector may be kept; [`append`] then refuses the run where
                // a selector reading it would find the first run's rows.
                //
                // The value is kept for every input sending it or for none: every step of
                // `sending`, under whichever input, sends it unchanged, so each of those inputs
                // must be keepable and each is recorded, for [`append`] to check every selector
                // reading any of them (beyond10x/ess#805, adversary D1).
                let Some(attribute) = caller_bound(&sending, one.value) else {
                    return Err(exhausted());
                };
                let unkeepable = sending.iter().find(|sent| {
                    !self
                        .keepable
                        .get(&sent.command.name.to_string())
                        .is_some_and(|inputs| inputs.contains(sent.field))
                });
                if let Some(sent) = unkeepable {
                    return Err(Exhausted {
                        bound: Some(format!(
                            "`{field}` is sent as the caller's `{attribute}`, which an input guard \
                             of `{}` compares it with, so no fresh value keeps the branch, and the \
                             same value is sent as `{}` of `{}`, which names a row or is compared \
                             with one by a `when_related:` guard, so the caller's own value would \
                             name the first run's row",
                            command.name, sent.field, sent.command.name
                        )),
                        ..exhausted()
                    });
                }
                for sent in &sending {
                    if !kept.iter().any(|held: &Kept| held.input == sent.field) {
                        kept.push(Kept {
                            input: sent.field.to_owned(),
                            type_ref: input_type_name(sent.command, sent.field),
                        });
                    }
                }
                kept_values.insert(old);
                continue;
            };
            let new = key(&fresh);
            avoid.insert(new.clone());
            self.taken.insert(new);
            // A struct identity is replaced whole, and each member leaf by its fresh member too,
            // wherever a member is copied on its own — a view parameter compared with
            // `slot.shelf`, an event field set from it (beyond10x/ess#430). A member kept as it was
            // is no replacement (beyond10x/ess#672).
            for (from, to) in member_leaves(one.value, &fresh) {
                if from == to {
                    continue;
                }
                if let Ok(to) = serde_json::to_value(to) {
                    drawn.entry(key(from)).or_insert(to);
                }
            }
            drawn.insert(old, serde_json::to_value(&fresh).map_err(|_| exhausted())?);
        }
        Ok((drawn, kept))
    }

    /// The first value of `field` that no identity taken or in `avoid` carries and that every step
    /// in `sending` takes its branch with, read over its own caller ([`super::keeps_branch`],
    /// beyond10x/ess#805): far witnesses first, past every
    /// witness an arrangement numbers, then the near ones a bounded type's witnesses are spread
    /// over — the witness builder answers every far distance of a narrow range with one value —
    /// then the values inside the guards that read it ([`super::guided_values`]), where a far
    /// witness would take another branch.
    ///
    /// A struct is fresh only where every member differs from the member it replaces
    /// (beyond10x/ess#430): a member copied on its own must not name the first run's row. A struct
    /// drawn afresh only in `members` keeps every other member of `old`, and is fresh where those
    /// members are (beyond10x/ess#672).
    fn draw(
        &mut self,
        (command, field, old): (&ResolvedCommand, &str, &Node),
        members: Option<&BTreeSet<String>>,
        avoid: &BTreeSet<String>,
        sending: &[&Sent<'_, '_>],
        (tested, runs): (Option<&Tested<'_>>, &[ListedRun<'_>]),
    ) -> Option<Node> {
        let far: Vec<Distinction> = (0..SWAPPED_TRIES)
            .map(|offset| Distinction::further(SWAPPED_IDENTITY + self.next + offset))
            .collect();
        self.next += SWAPPED_TRIES;
        let near = (0..=MAX_CANDIDATES).map(Distinction::further);
        let witnesses = far.into_iter().chain(near).filter_map(|at| {
            candidates(self.ir, command, &[], at)
                .ok()
                .and_then(|inputs| inputs.into_iter().next())
                .and_then(|mut input| input.remove(field))
        });
        let guided = super::guided_values(self.ir, command, field);
        // Each step's command with the caller it is sent as written in (beyond10x/ess#805): a guard
        // comparing the input with a caller attribute (`writer != caller.principal`) is undecided
        // over the input alone, before and after alike, so a fresh value it answers otherwise
        // would pass for one keeping the branch. Read over the step's caller, it is decided.
        let guarded: Vec<ResolvedCommand> = sending
            .iter()
            .map(|sent| written(self.ir, sent.command, sent.caller))
            .collect();
        for value in witnesses.chain(guided) {
            let (value, fresh) = if let Some(paths) = members {
                let Some(value) = only_members(old, &value, paths) else {
                    continue;
                };
                let fresh = paths.iter().all(|path| {
                    match (at_member(old, path), at_member(&value, path)) {
                        (Some(before), Some(after)) => fresh_everywhere(before, after),
                        _ => true,
                    }
                });
                (value, fresh)
            } else {
                let fresh = fresh_everywhere(old, &value);
                (value, fresh)
            };
            let at = key(&value);
            if self.taken.contains(&at) || avoid.contains(&at) || !fresh {
                continue;
            }
            if sending.iter().zip(&guarded).all(|(sent, guarded)| {
                super::keeps_branch(self.ir, guarded, &sent.input, sent.field, &value)
                    && keeps_literal_guards(self.ir, guarded, &sent.input, sent.field, &value)
                    && tested
                        .is_none_or(|tested| keeps_stored_branch(self.ir, tested, sent, &value))
                    && keeps_listed_branch(self.ir, runs, sent, &value)
            }) {
                return Some(value);
            }
        }
        None
    }
}

/// One caller-supplied identity a step sends as a literal: the command, the input, the value, and
/// every literal input of the step and the caller it is sent as, against which a fresh value must
/// keep the branch.
struct Sent<'a, 's> {
    command: &'a ResolvedCommand,
    field: &'s str,
    value: &'s Node,
    input: BTreeMap<String, Node>,
    caller: &'s BTreeMap<String, Node>,
}

/// Every name the model copies a caller-supplied identity under, by where its value comes from
/// rather than by the type it lands at (beyond10x/ess#275): an event field or a stored field a
/// branch of a command taking it from input sets from that input, created or addressed
/// (beyond10x/ess#465) — through a declared conversion into a plain `Integer`, or into an
/// `Optional` of the identity's type — and, transitively, an event field or a stored field any
/// branch sets from such a stored field. A view shows a stored field under its own name, so the
/// stored names cover the view rows too.
fn derived(
    ir: &EssIr,
    inputs: &BTreeMap<String, (&ResolvedCommand, BTreeSet<String>)>,
) -> BTreeSet<String> {
    /// `path` is the dotted path of the struct `entry` is a member of, where it is one: a struct
    /// with a member the scenario does not determine is asserted member by member under that
    /// path (`data.id`), so the path is a name a serialized run carries the copy under too, at
    /// every depth. It goes to `dotted`, apart from `found`, which transitive readers match
    /// stored field names against.
    fn copies(
        entry: &ResolvedPayloadField,
        path: Option<&str>,
        from_input: &BTreeSet<String>,
        from_stored: &BTreeSet<String>,
        found: &mut BTreeSet<String>,
        dotted: &mut BTreeSet<String>,
    ) {
        let at = path.map_or_else(
            || entry.target.clone(),
            |parent| format!("{parent}.{}", entry.target),
        );
        match &entry.value {
            ResolvedPayloadValue::InputField { field, .. }
            | ResolvedPayloadValue::InputOrGenerated { field, .. }
                if from_input.contains(field)
                    // A member of the identity input, read by an input path (ess/22, A4): the
                    // field copies that member (beyond10x/ess#430).
                    || field
                        .split_once('.')
                        .is_some_and(|(root, _)| from_input.contains(root)) =>
            {
                found.insert(entry.target.clone());
                dotted.insert(at);
            }
            ResolvedPayloadValue::SubjectField { field, .. } if from_stored.contains(field) => {
                found.insert(entry.target.clone());
                dotted.insert(at);
            }
            ResolvedPayloadValue::Struct { fields } => {
                for leaf in fields {
                    copies(leaf, Some(&at), from_input, from_stored, found, dotted);
                }
            }
            _ => {}
        }
    }
    let entries = |command: &ResolvedCommand| -> Vec<ResolvedPayloadField> {
        command
            .outcomes
            .iter()
            .flat_map(|outcome| {
                outcome
                    .payload
                    .iter()
                    .flat_map(|payload| payload.fields.iter())
                    .chain(&outcome.sets)
            })
            .cloned()
            .collect()
    };
    let mut found = BTreeSet::new();
    let mut dotted = BTreeSet::new();
    // The fields of an error a branch reports copy an input identity under their own names too;
    // they are no stored field, so no transitive reader below looks them up.
    let mut errors = BTreeSet::new();
    for (command, fields) in inputs.values() {
        for entry in entries(command) {
            copies(
                &entry,
                None,
                fields,
                &BTreeSet::new(),
                &mut found,
                &mut dotted,
            );
        }
        for entry in command
            .outcomes
            .iter()
            .flat_map(|outcome| &outcome.error_payload)
        {
            copies(
                entry,
                None,
                fields,
                &BTreeSet::new(),
                &mut errors,
                &mut dotted,
            );
        }
    }
    let none = BTreeSet::new();
    loop {
        let before = found.len();
        let stored = found.clone();
        for command in ir.commands().values() {
            for entry in entries(command) {
                copies(&entry, None, &none, &stored, &mut found, &mut dotted);
            }
        }
        if found.len() == before {
            found.extend(dotted);
            found.extend(errors);
            return found;
        }
    }
}

/// Every input a branch of `command` names as the instance it acts on (`moves:`, `updates:`,
/// `deletes:` with `instance:` an input), whether or not another branch creates it: the identity
/// the command addresses (beyond10x/ess#465).
fn supplied_instances(command: &ResolvedCommand) -> impl Iterator<Item = String> + '_ {
    command
        .outcomes
        .iter()
        .filter_map(|outcome| match &outcome.subject.as_ref()?.instance {
            ResolvedInstance::Supplied { field } => Some(field.name.clone()),
            ResolvedInstance::Observed { .. } => None,
        })
}

/// Every stored field a row-set selector or its `forall:` test reads, by the selected entity's
/// name (beyond10x/ess#580): a value written there by the first run is one a swapped run's guard
/// may find.
fn row_fields_read(ir: &EssIr) -> BTreeMap<String, BTreeSet<String>> {
    let mut read: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for outcome in ir.commands().values().flat_map(|command| &command.outcomes) {
        let ResolvedCondition::RelatedSet {
            selection, test, ..
        } = &outcome.condition
        else {
            continue;
        };
        let forall = match test {
            ResolvedRowSetTest::Forall(predicate) => Some(predicate),
            _ => None,
        };
        let fields = std::iter::once(&selection.filter)
            .chain(forall)
            .flat_map(Predicate::fact_paths)
            .filter_map(|path| match path.segments() {
                [field] => Some(field.clone()),
                _ => None,
            });
        read.entry(selection.entity.name().to_string())
            .or_default()
            .extend(fields);
    }
    read
}

/// Every input of `command` a swapped run must draw afresh because a guard compares it with stored
/// rows that do not belong to the run (beyond10x/ess#580), whatever its type: the inputs a row-set
/// selector or its `forall:` test reads, the input a `when_related:` guard names its row by, and
/// every input a branch writes into a field a row-set selector reads (`selected`,
/// [`row_fields_read`]), so a row a run arranges is still the row its guard finds. A guard reading
/// the caller is not among them: its value is the swapped caller's already.
///
/// Each input maps to the members of it that are read, by path below the input: `None` where the
/// whole input is, and the member paths where only a member of a struct input is written into a
/// selected field — the rest of the struct is the arranged value and is kept (beyond10x/ess#672,
/// N24). The inputs a `when_related:` test reads are not among them (N25): the row they are
/// compared with is the one the guard names by its input, which the run draws or arranges itself,
/// so the value the first run tied to that row's stored field is still the tie. Unless that stored
/// field is one a row-set selector reads: a run writes it from a value drawn afresh, and the tied
/// input is drawn with it.
fn selected(
    command: &ResolvedCommand,
    selected: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, Option<BTreeSet<String>>> {
    fn whole(fields: &mut BTreeMap<String, Option<BTreeSet<String>>>, name: &str) {
        fields.insert(name.to_owned(), None);
    }
    fn member(fields: &mut BTreeMap<String, Option<BTreeSet<String>>>, root: &str, path: &str) {
        if let Some(paths) = fields
            .entry(root.to_owned())
            .or_insert_with(|| Some(BTreeSet::new()))
        {
            paths.insert(path.to_owned());
        }
    }
    let declared = |name: &str| command.input.iter().any(|input| input.name == name);
    let mut fields = BTreeMap::new();
    for outcome in &command.outcomes {
        match &outcome.condition {
            ResolvedCondition::RelatedSet {
                selection, test, ..
            } => {
                for read in super::row_set::input_reads(&selection.filter) {
                    whole(&mut fields, read);
                }
                if let ResolvedRowSetTest::Forall(predicate) = test {
                    for read in super::row_set::input_reads(predicate) {
                        whole(&mut fields, read);
                    }
                }
            }
            ResolvedCondition::Related { via, also, .. } => {
                // From ess/28 every row an `all:` branch lists.
                for via in std::iter::once(via).chain(also.iter().map(|row| &row.via)) {
                    if let ResolvedRelatedVia::Input { field, .. } = via {
                        whole(&mut fields, field);
                    }
                }
                // A test comparing an input with a stored field a row-set selector reads is the
                // exception to N25: a run writes that field from a value it draws afresh, so the
                // tied input is drawn with it, under the same old value.
                for (_, entity, predicate) in outcome.condition.related_predicates() {
                    let Some(read) = selected.get(&entity.name().to_string()) else {
                        continue;
                    };
                    let ties_selected = predicate
                        .fact_paths()
                        .iter()
                        .any(|path| matches!(path.segments(), [field] if read.contains(field)));
                    if ties_selected {
                        for read in super::row_set::input_reads(predicate) {
                            whole(&mut fields, read);
                        }
                    }
                }
            }
            _ => {}
        }
        let Some(subject) = &outcome.subject else {
            continue;
        };
        let Some(read) = selected.get(&subject.entity.name().to_string()) else {
            continue;
        };
        for entry in &outcome.sets {
            if !read.contains(&entry.target) {
                continue;
            }
            if let ResolvedPayloadValue::InputField { field, .. }
            | ResolvedPayloadValue::InputOrGenerated { field, .. } = &entry.value
            {
                match field.split_once('.') {
                    Some((root, path)) => member(&mut fields, root, path),
                    None => whole(&mut fields, field),
                }
            }
        }
    }
    fields.retain(|field, _| declared(field));
    fields
}

/// The value at the member `path` (dotted, below the struct) of `value`.
fn at_member<'n>(value: &'n Node, path: &str) -> Option<&'n Node> {
    path.split('.').try_fold(value, |node, name| match node {
        Node::Map(members) => members.get(name),
        _ => None,
    })
}

/// `old` with each member `paths` names, where `old` holds one, replaced by the member `drawn`
/// holds at the same path: a struct input redrawn only where a guard reads it, its other members
/// the arranged ones (beyond10x/ess#672). `None` where `drawn` lacks a member `old` holds.
fn only_members(old: &Node, drawn: &Node, paths: &BTreeSet<String>) -> Option<Node> {
    let mut merged = old.clone();
    for path in paths {
        if at_member(old, path).is_none() {
            continue;
        }
        let fresh = at_member(drawn, path)?.clone();
        let mut node = &mut merged;
        for name in path.split('.') {
            let Node::Map(members) = node else {
                return None;
            };
            node = members.get_mut(name)?;
        }
        *node = fresh;
    }
    Some(merged)
}

/// The command under test of the scenario a swapped run is appended to, the branches whose guards
/// decide the one under test, and the input of every step of that run sending it: what a
/// stored-row guard of it reads is the row those inputs address.
struct Tested<'t> {
    branches: &'t [ResolvedOutcome],
    /// Each step's input, every value the literal it is or names: an instance a step captured is
    /// the identity its creating step sent, where that step sent it as a literal. `None` where it
    /// is neither.
    inputs: Vec<BTreeMap<&'t str, Option<&'t Node>>>,
}

impl<'t> Tested<'t> {
    fn of(
        ir: &EssIr,
        command: &ResolvedCommand,
        branches: &'t [ResolvedOutcome],
        steps: &'t [ScenarioStep],
    ) -> Self {
        let mut captured: BTreeMap<&InstanceName, &Node> = BTreeMap::new();
        let mut last: Option<(&ResolvedCommand, &BTreeMap<String, ScenarioValue>)> = None;
        let mut inputs = Vec::new();
        for step in steps {
            match step {
                ScenarioStep::ExecuteCommand {
                    command: sent,
                    input,
                    ..
                } => {
                    last = ir
                        .commands()
                        .values()
                        .find(|known| known.name.to_string() == sent.to_string())
                        .map(|known| (known, input));
                    if sent.to_string() == command.name.to_string() {
                        inputs.push(
                            input
                                .iter()
                                .map(|(name, value)| {
                                    let value = match value {
                                        ScenarioValue::Literal { value } => Some(value),
                                        ScenarioValue::Instance { instance } => {
                                            captured.get(instance).copied()
                                        }
                                        _ => None,
                                    };
                                    (name.as_str(), value)
                                })
                                .collect(),
                        );
                    }
                }
                ScenarioStep::CaptureInstance {
                    instance,
                    event,
                    field,
                    ..
                } => {
                    let Some((creating, input)) = last else {
                        continue;
                    };
                    let from = creating.outcomes.iter().find_map(|outcome| {
                        let subject = outcome.subject.as_ref()?;
                        let ResolvedInstance::Observed {
                            event: published,
                            field: carried,
                        } = &subject.instance
                        else {
                            return None;
                        };
                        (EventRef::from(published) == *event && carried.name == *field)
                            .then(|| instance_input(outcome, subject))
                            .flatten()
                    });
                    if let Some(ScenarioValue::Literal { value }) =
                        from.and_then(|name| input.get(name))
                    {
                        captured.insert(instance, value);
                    }
                }
                _ => {}
            }
        }
        Tested { branches, inputs }
    }

    /// Whether a step of the run sending the command under test may address `row` in `by`: where
    /// either is unknown — the row's identity is not a literal, the guard reads a row through a
    /// stored field, or a step sends no literal there — it may.
    fn addresses(&self, row: Option<&Node>, by: Option<&str>) -> bool {
        let (Some(row), Some(by)) = (row, by) else {
            return true;
        };
        self.inputs.iter().any(|input| {
            input
                .get(by)
                .is_none_or(|value| value.is_none_or(|value| value == row))
        })
    }
}

/// The input field a branch takes the identity of the row it acts on from: named by `instance:`
/// directly, or carried by the created row's event field, which the payload fills from input.
fn instance_input<'o>(
    outcome: &'o ResolvedOutcome,
    subject: &'o ResolvedSubject,
) -> Option<&'o str> {
    match &subject.instance {
        ResolvedInstance::Supplied { field } => Some(&field.name),
        ResolvedInstance::Observed { event, field } => outcome
            .payload
            .iter()
            .filter(|payload| &payload.event == event)
            .flat_map(|payload| &payload.fields)
            .find(|filled| filled.target == field.name)
            .and_then(|filled| match &filled.value {
                ResolvedPayloadValue::InputField { field, .. }
                | ResolvedPayloadValue::InputOrGenerated { field, .. } => Some(field.as_str()),
                _ => None,
            }),
    }
}

/// `input` as the literals it sends, an instance and each list item naming one read as the
/// identity `captured` holds for it; a value that is neither, or a list holding one, left out.
fn resolved(
    input: &BTreeMap<String, ScenarioValue>,
    captured: &BTreeMap<&InstanceName, &Node>,
) -> BTreeMap<String, Node> {
    let one = |value: &ScenarioValue| match value {
        ScenarioValue::Literal { value } => Some(value.clone()),
        ScenarioValue::Instance { instance } => captured.get(instance).map(|held| (*held).clone()),
        _ => None,
    };
    input
        .iter()
        .filter_map(|(name, value)| {
            let value = match value {
                ScenarioValue::List { items } => {
                    Node::Seq(items.iter().map(one).collect::<Option<Vec<_>>>()?)
                }
                other => one(other)?,
            };
            Some((name.clone(), value))
        })
        .collect()
}

/// One step of a swapped run sending a command that guards on a list of references
/// ([`super::related_list::uses`]): the branches selection tries up to the one the step expects,
/// and the step's input as the literals it sends, a list's captured instances read as the
/// identities their creating steps sent ([`resolved`]).
struct ListedRun<'t> {
    command: &'t ResolvedCommand,
    branches: &'t [ResolvedOutcome],
    input: BTreeMap<String, Node>,
}

/// Every step of `steps` sending a command that guards on a list of references and expecting one
/// of its branches, arranging steps included: a redrawn identity an arranging step's list names
/// moves its branch as surely as the command under test's (beyond10x/ess#761).
fn listed_runs<'t>(ir: &'t EssIr, steps: &[ScenarioStep]) -> Vec<ListedRun<'t>> {
    let mut captured: BTreeMap<&InstanceName, &Node> = BTreeMap::new();
    let mut last: Option<(&ResolvedCommand, &BTreeMap<String, ScenarioValue>)> = None;
    let mut runs = Vec::new();
    for step in steps {
        match step {
            ScenarioStep::ExecuteCommand {
                command: sent,
                input,
                ..
            } => {
                last = ir
                    .commands()
                    .values()
                    .find(|known| known.name.to_string() == sent.to_string())
                    .map(|known| (known, input));
            }
            ScenarioStep::ExpectOutcome { outcome } => {
                let Some((command, input)) = last else {
                    continue;
                };
                if !super::related_list::uses(command)
                    || command.name.to_string() != outcome.command.to_string()
                {
                    continue;
                }
                let reached = command
                    .outcomes
                    .iter()
                    .position(|branch| branch.name == outcome.outcome)
                    .map_or(command.outcomes.len(), |at| at + 1);
                runs.push(ListedRun {
                    command,
                    branches: &command.outcomes[..reached],
                    input: resolved(input, &captured),
                });
            }
            ScenarioStep::CaptureInstance {
                instance,
                event,
                field,
                ..
            } => {
                let Some((creating, input)) = last else {
                    continue;
                };
                let from = creating.outcomes.iter().find_map(|outcome| {
                    let subject = outcome.subject.as_ref()?;
                    let ResolvedInstance::Observed {
                        event: published,
                        field: carried,
                    } = &subject.instance
                    else {
                        return None;
                    };
                    (EventRef::from(published) == *event && carried.name == *field)
                        .then(|| instance_input(outcome, subject))
                        .flatten()
                });
                if let Some(ScenarioValue::Literal { value }) =
                    from.and_then(|name| input.get(name))
                {
                    captured.insert(instance, value);
                }
            }
            _ => {}
        }
    }
    runs
}

/// Whether the redraw of `sent`'s value to `new` leaves every `when:` guard over a list holding
/// that identity deciding as it did, on every step of `runs` (beyond10x/ess#761): the list's
/// elements are the identities of the rows the run created, so a guard over them
/// (`exists p in permissions: p == "telephony"`) reads the value redrawn. Decided on the values
/// the step sends as literals alone, as [`keeps_stored_branch`] decides a stored row.
fn keeps_listed_branch(
    ir: &EssIr,
    runs: &[ListedRun<'_>],
    sent: &Sent<'_, '_>,
    new: &Node,
) -> bool {
    let old = sent.value;
    runs.iter().all(|run| {
        let decide = |predicate: &Predicate, input: &BTreeMap<String, Node>| {
            let facts = crate::input::bind(
                ir,
                &run.command.input,
                input,
                crate::input::Completeness::Partial,
            )
            .ok()?;
            Some(predicate.evaluate(&crate::input::TypedFacts::new(
                ir,
                &run.command.input,
                facts,
            )))
        };
        let mut moved = run.input.clone();
        let mut changed = false;
        for value in moved.values_mut() {
            if let Node::Seq(items) = value {
                for item in items.iter_mut().filter(|item| *item == old) {
                    *item = new.clone();
                    changed = true;
                }
            }
        }
        !changed
            || run
                .branches
                .iter()
                .filter_map(crate::decision::when)
                .all(|guard| decide(guard, &run.input) == decide(guard, &moved))
    })
}

/// Whether the redraw of `sent`'s value to `new` leaves every guard of the command under test
/// that reads a stored row deciding as it did (beyond10x/ess#672): a stored field `sent`'s command
/// writes from the value, or from a member of it, is read by a `when_related:` test or a
/// stored-subject guard of the command under test over the same entity, on the row a step sending
/// it addresses, and that guard decides the field's old value and its new one alike, read alone. A
/// guard the field alone leaves undecided both times is kept: it is the scenario's other values
/// that decide it. A row the command under test never addresses — another row of the same entity
/// the run arranges — decides nothing of its branch.
fn keeps_stored_branch(ir: &EssIr, tested: &Tested<'_>, sent: &Sent<'_, '_>, new: &Node) -> bool {
    let (field, old) = (sent.field, sent.value);
    for outcome in &sent.command.outcomes {
        let Some(subject) = &outcome.subject else {
            continue;
        };
        let written = subject.entity.name().to_string();
        let entity = ir.entity(&subject.entity);
        let row = instance_input(outcome, subject).and_then(|name| sent.input.get(name));
        for entry in &outcome.sets {
            let (ResolvedPayloadValue::InputField { field: from, .. }
            | ResolvedPayloadValue::InputOrGenerated { field: from, .. }) = &entry.value
            else {
                continue;
            };
            let (before, after) = match from.split_once('.') {
                Some((root, path)) if root == field => (at_member(old, path), at_member(new, path)),
                None if from == field => (Some(old), Some(new)),
                _ => continue,
            };
            if before == after {
                continue;
            }
            let decide = |predicate: &Predicate, value: Option<&Node>| {
                let mut row = BTreeMap::new();
                if let Some(value) = value {
                    row.insert(entry.target.clone(), value.clone());
                }
                let Ok(facts) = crate::input::bind(
                    ir,
                    &entity.fields,
                    &row,
                    crate::input::Completeness::Partial,
                ) else {
                    return None;
                };
                Some(predicate.evaluate(&crate::input::TypedFacts::new(ir, &entity.fields, facts)))
            };
            let guards = tested.branches.iter().flat_map(|guarded| {
                let related = guarded
                    .condition
                    .related_predicates()
                    .into_iter()
                    .filter(|(_, over, _)| over.name().to_string() == written)
                    .map(|(via, _, predicate)| {
                        let by = match via {
                            ResolvedRelatedVia::Input { field, .. } => Some(field.as_str()),
                            ResolvedRelatedVia::Subject { .. } => None,
                        };
                        (by, predicate)
                    });
                let stored = match (&guarded.condition, &guarded.subject) {
                    (ResolvedCondition::SubjectPredicate { predicate, .. }, Some(on))
                        if on.entity.name().to_string() == written =>
                    {
                        let by = match &on.instance {
                            ResolvedInstance::Supplied { field } => Some(field.name.as_str()),
                            ResolvedInstance::Observed { .. } => None,
                        };
                        Some((by, predicate))
                    }
                    _ => None,
                };
                related.chain(stored)
            });
            for (by, guard) in guards {
                let reads = guard
                    .fact_paths()
                    .iter()
                    .any(|path| path.segments().first() == Some(&entry.target));
                if reads
                    && tested.addresses(row, by)
                    && decide(guard, before) != decide(guard, after)
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Every view parameter the filter compares with a member of its row's identity, where that
/// identity is of a type a caller supplies (`types`): a parameter sent one member of a struct
/// identity (beyond10x/ess#428), which a swapped run sends the fresh member in (beyond10x/ess#430).
fn member_parameters(ir: &EssIr, types: &BTreeSet<String>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for view in ir.views().values() {
        let identity = &ir.entity(&view.source).identity;
        if !types.contains(&identity.type_ref.to_string()) {
            continue;
        }
        for param in &view.params {
            let member =
                super::identity::compared_with(ir, view, &param.name).is_some_and(|field| {
                    field
                        .split_once('.')
                        .is_some_and(|(root, _)| root == identity.name)
                });
            if member {
                names.insert(param.name.clone());
            }
        }
    }
    names
}

/// Whether `new` differs from `old` in every member leaf, where both are structs; any two values
/// otherwise (beyond10x/ess#430).
fn fresh_everywhere(old: &Node, new: &Node) -> bool {
    match (old, new) {
        (Node::Map(before), Node::Map(after)) => before.iter().all(|(name, held)| {
            after
                .get(name)
                .is_none_or(|replaced| fresh_everywhere(held, replaced))
        }),
        (Node::Map(_), _) | (_, Node::Map(_)) => true,
        (before, after) => before != after,
    }
}

/// Each scalar leaf of the struct `old` beside the leaf at the same path of `new`, where both are
/// structs; nothing otherwise (beyond10x/ess#430).
fn member_leaves<'n>(old: &'n Node, new: &'n Node) -> Vec<(&'n Node, &'n Node)> {
    let (Node::Map(before), Node::Map(after)) = (old, new) else {
        return Vec::new();
    };
    before
        .iter()
        .filter_map(|(name, held)| after.get(name).map(|replaced| (held, replaced)))
        .flat_map(|(held, replaced)| match (held, replaced) {
            (Node::Map(_), Node::Map(_)) => member_leaves(held, replaced),
            (Node::Text(_) | Node::Number(_) | Node::Bool(_), _) => vec![(held, replaced)],
            _ => Vec::new(),
        })
        .collect()
}

/// A value, serialized, as the set of taken identities holds it.
fn key(value: &Node) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// `value` with every identity `drawn` names replaced by its fresh value, wherever the serialized
/// run carries it: in an input, an event payload, a view row or an expectation.
///
/// Replace values only under names declared at an identity's type or derived from its source.
/// A String witness can equal a schema field name (`item_id`); rewriting that metadata would make
/// a capture read a nonexistent event field. Counts and unrelated scalar fields likewise stay put.
fn redraw(
    value: &mut serde_json::Value,
    keys: &BTreeSet<String>,
    drawn: &BTreeMap<String, serde_json::Value>,
) {
    if drawn.is_empty() {
        return;
    }
    redraw_under(value, false, keys, drawn);
}

/// [`redraw`] of `value`, which a name in `keys` holds where `typed`.
fn redraw_under(
    value: &mut serde_json::Value,
    typed: bool,
    keys: &BTreeSet<String>,
    drawn: &BTreeMap<String, serde_json::Value>,
) {
    // A drawn struct identity is replaced whole, before its members are read as anything else
    // (beyond10x/ess#430): `key` and `Value::to_string` serialize one struct identically
    // (`tests/caller_struct_identity.rs`).
    if typed && value.is_object() {
        if let Some(new) = drawn.get(&value.to_string()) {
            *value = new.clone();
            return;
        }
    }
    match value {
        serde_json::Value::Object(map) => {
            // A value-invariant observation names its root, its position, the declarations it
            // reaches and the selector's identity field: names a drawn identity sent as its own
            // field name (`"item_id"`) must not rewrite (adopter report N91). Only the selector's
            // `expected` is a value of the run.
            if map.get("expect").and_then(serde_json::Value::as_str) == Some("value_invariants") {
                if let Some(expected) = map
                    .get_mut("witness")
                    .and_then(|witness| witness.get_mut("selector"))
                    .and_then(|selector| selector.get_mut("expected"))
                {
                    redraw_under(expected, false, keys, drawn);
                }
                return;
            }
            // A literal scenario value is the value it wraps, under the name that holds it.
            let literal = map.get("kind").and_then(serde_json::Value::as_str) == Some("literal");
            for (name, inner) in map.iter_mut() {
                let typed = keys.contains(name) || (literal && typed && name == "value");
                redraw_under(inner, typed, keys, drawn);
            }
        }
        serde_json::Value::Array(items) => items
            .iter_mut()
            .for_each(|inner| redraw_under(inner, typed, keys, drawn)),
        serde_json::Value::String(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::Bool(_) => {
            if typed {
                if let Some(new) = drawn.get(&value.to_string()) {
                    *value = new.clone();
                }
            }
        }
        serde_json::Value::Null => {}
    }
}

/// Every instance and instant name a run binds or reads, suffixed, at the typed positions that
/// hold one. Authored data under a field named `instance` or `instant` is left as sent
/// (beyond10x/ess#766).
fn rename(steps: &mut [ScenarioStep]) {
    let suffixed = |name: &str| format!("{name}-{SWAPPED}");
    let instance = |name: &mut InstanceName| {
        if let Ok(new) = InstanceName::new(suffixed(name.as_str())) {
            *name = new;
        }
    };
    let instant = |name: &mut InstantName| {
        if let Ok(new) = InstantName::new(suffixed(name.as_str())) {
            *name = new;
        }
    };
    for step in steps {
        names_mut(step, &mut { instance }, &mut { instant });
        values_mut(step, &mut |value| {
            if let ScenarioValue::Instance { instance: name } = value {
                instance(name);
            }
        });
    }
}

/// The caller-synthesis work guards (beyond10x/ess#301): how many whole syntheses a model with
/// caller-reading commands costs, and that reading a command's scenarios from a run written for
/// that command alone gives the suite the whole runs gave.
#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use ess_compiler::resolve::compile;
    use ess_compiler::source::SourceMap;
    use ess_domain::spec::{RawSpecFile, Specification};
    use ess_domain::system::Source;

    use super::*;

    thread_local! {
        /// How many whole syntheses of an assignment ran.
        pub(super) static WHOLE: Cell<usize> = const { Cell::new(0) };
        /// Whether every per-command run is a whole synthesis, as before beyond10x/ess#301.
        pub(super) static UNFOCUSED: Cell<bool> = const { Cell::new(false) };
    }

    /// Two caller-reading commands, one of them sent in its scenarios only after a command its two
    /// unattributed holders are sent in turn as.
    const NOTES: &str = "format: ess/16
system: demo
version: v1
summary: Caller values beside a command sent in turn.
domain: demo.notes
types:
  - {name: demo.notes.NoteId, kind: newtype, of: Uuid}
  - {name: demo.notes.AccountId, kind: newtype, of: Uuid}
  - {name: demo.notes.AgentId, kind: newtype, of: Uuid}
entities:
  - name: demo.notes.Note
    identity: {name: note_id, type: demo.notes.NoteId}
    fields:
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
      - {name: text, type: String}
    lifecycle:
      initial: Open
      states: [Open, Tagged, Closed]
      terminal: [Closed]
      transitions:
        - {name: tag, from: [Open], to: Tagged}
        - {name: close, from: [Tagged], to: Closed}
actors:
  - name: demo.notes.AccountUser
    attributes:
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
    may: [demo.notes.CreateNote, demo.notes.CloseNote]
  - name: demo.notes.Clerk
    may: [demo.notes.AddTag]
  - name: demo.notes.Auditor
    may: [demo.notes.AddTag]
commands:
  - name: demo.notes.CreateNote
    input:
      - {name: text, type: String}
    outcomes:
      - name: created
        creates: demo.notes.Note
        instance: note_id
        sets: {account_id: {caller: account_id}, agent_id: {caller: agent_id}, text: input.text}
        emits: [demo.notes.NoteCreated]
        payload:
          demo.notes.NoteCreated: {note_id: {generated: true}, account_id: {caller: account_id}, text: input.text}
  - name: demo.notes.AddTag
    input:
      - {name: note_id, type: demo.notes.NoteId}
    outcomes:
      - name: tagged
        moves: demo.notes.Note.tag
        instance: note_id
        emits: [demo.notes.NoteTagged]
        payload:
          demo.notes.NoteTagged: {note_id: input.note_id}
  - name: demo.notes.CloseNote
    input:
      - {name: note_id, type: demo.notes.NoteId}
    outcomes:
      - name: forbidden
        when_subject: {predicate: agent_id != caller.agent_id}
        error: demo.notes.NotYourNote
      - name: closed
        moves: demo.notes.Note.close
        instance: note_id
        emits: [demo.notes.NoteClosed]
        payload:
          demo.notes.NoteClosed: {note_id: input.note_id}
errors:
  - name: demo.notes.NotYourNote
    summary: The caller is not the note's agent.
events:
  - name: demo.notes.NoteCreated
    fields:
      - {name: note_id, type: demo.notes.NoteId}
      - {name: account_id, type: demo.notes.AccountId}
      - {name: text, type: String}
  - name: demo.notes.NoteTagged
    fields:
      - {name: note_id, type: demo.notes.NoteId}
  - name: demo.notes.NoteClosed
    fields:
      - {name: note_id, type: demo.notes.NoteId}
views:
  - name: demo.notes.NoteDetails
    source: demo.notes.Note
    consistency: read_your_writes
    fields:
      - {name: note_id, type: demo.notes.NoteId}
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
      - {name: text, type: String}
      - {name: state, type: demo.notes.Note.State}
";

    /// Serves the commands, so `AddTag` is sent in turn as `Clerk` and `Auditor`.
    const SERVED: &str = "components:
  - component: notes-service
    owns: {domains: [demo.notes]}
    accepts: {commands: [demo.notes.CreateNote, demo.notes.AddTag, demo.notes.CloseNote]}
    publishes: {events: [demo.notes.NoteCreated, demo.notes.NoteTagged, demo.notes.NoteClosed]}
    reached_by: network
";

    fn compiled(text: &str) -> EssIr {
        let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
        let spec = Specification::assemble([(Source::new("notes.yaml"), raw)])
            .unwrap_or_else(|errors| panic!("{errors}"));
        compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
    }

    /// The synthesis, and how many whole syntheses of an assignment it ran.
    fn counted(ir: &EssIr, unfocused: bool) -> (Synthesis, usize) {
        WHOLE.set(0);
        UNFOCUSED.set(unfocused);
        // `WHOLE` counts on the thread that runs a whole reading.
        let synthesis =
            super::super::with_jobs(std::num::NonZeroUsize::MIN, || super::super::synthesize(ir));
        UNFOCUSED.set(false);
        (synthesis, WHOLE.get())
    }

    #[test]
    fn a_source_owned_outcome_keeps_its_mixed_arrangement_explanation() {
        let synthesis = super::super::synthesize(&compiled(NOTES));
        assert!(
            synthesis.notes.iter().any(|note| matches!(note,
                Note::CrossCallerUnwitnessed { scenario, reason }
                    if scenario.to_string() == "demo.notes.CloseNote/outcome/closed"
                        && reason.contains("mixed")
            )),
            "the source-owned accepting outcome must not silently claim a mixed witness"
        );
        assert!(
            synthesis
                .suite
                .scenarios
                .contains_key(&"demo.notes.CloseNote/outcome/forbidden".parse().unwrap()),
            "the other caller's source-selected refusal remains executable"
        );
    }

    #[test]
    fn a_caller_reading_command_costs_no_whole_synthesis_of_its_own() {
        let ir = compiled(NOTES);
        let callers = Callers::of(&ir).expect("the model reads callers");
        assert_eq!(
            reading(&ir, &callers).len(),
            2,
            "two commands read the caller"
        );
        assert!(grant::rotated(&ir).is_empty(), "nothing is served");

        let (synthesis, whole) = counted(&ir, false);
        assert!(!synthesis.suite.scenarios.is_empty());
        assert_eq!(
            whole, 2,
            "the model is synthesized whole under all-first and all-second only, not once more \
             per caller-reading command"
        );
    }

    #[test]
    fn a_command_sent_in_turn_reads_its_scenarios_from_the_whole_runs() {
        let ir = compiled(&format!("{NOTES}{SERVED}"));
        let rotated = grant::rotated(&ir);
        assert_eq!(
            rotated.iter().map(ToString::to_string).collect::<Vec<_>>(),
            ["demo.notes.AddTag"]
        );

        let (_, whole) = counted(&ir, false);
        // All-first, all-second, and the pair for `CloseNote`, whose scenarios send `AddTag`.
        assert_eq!(whole, 4);
    }

    #[test]
    fn a_run_written_for_one_command_gives_the_suite_the_whole_runs_gave() {
        for text in [NOTES.to_owned(), format!("{NOTES}{SERVED}")] {
            let ir = compiled(&text);
            let (focused, _) = counted(&ir, false);
            let (unfocused, whole) = counted(&ir, true);
            assert_eq!(
                whole,
                2 + 2 * 2,
                "the reference runs every assignment whole"
            );
            assert!(!focused.suite.scenarios.is_empty());
            assert_eq!(
                focused.suite.to_canonical_json(),
                unfocused.suite.to_canonical_json()
            );
            assert_eq!(focused, unfocused);
        }
    }

    fn rendered(reading: &readings::Reading<'_>) -> String {
        use readings::Reading;
        let short = |name: &QualifiedName| {
            let text = name.to_string();
            text.rsplit('.').next().unwrap_or_default().to_owned()
        };
        match reading {
            Reading::Whole(Who::First) => "Whole(First)".to_owned(),
            Reading::Whole(Who::Second) => "Whole(Second)".to_owned(),
            Reading::About { command, back, .. } => format!(
                "About({},{})",
                short(command),
                if *back { "back" } else { "first" }
            ),
            Reading::Cross { command, reversed } => format!(
                "Cross({},{})",
                short(command),
                if *reversed { "reversed" } else { "forward" }
            ),
        }
    }

    #[test]
    fn the_plan_lists_each_reading_once_in_the_order_the_merge_reads_them() {
        let ir = compiled(NOTES);
        let callers = Callers::of(&ir).expect("the model reads callers");
        let commands = mixed(&ir, &callers);
        let plan = readings::plan(&commands, false);
        let text: Vec<String> = plan.iter().map(rendered).collect();
        assert_eq!(
            text,
            [
                "Whole(First)",
                "Whole(Second)",
                "About(CloseNote,first)",
                "About(CloseNote,back)",
                "About(CreateNote,first)",
                "About(CreateNote,back)",
                "Cross(CloseNote,forward)",
                "Cross(CloseNote,reversed)",
                "Cross(CreateNote,forward)",
                "Cross(CreateNote,reversed)",
            ]
        );
    }

    #[test]
    fn a_reading_on_a_uniform_model_names_that_model_as_its_lane() {
        use readings::Reading;
        use std::sync::Arc;
        let ir = compiled(NOTES);
        let callers = Callers::of(&ir).expect("the model reads callers");
        let assigned = Assigned::new(&ir, &callers);
        let names: Vec<String> = assigned.rewritten.iter().map(ToString::to_string).collect();
        assert_eq!(names, ["demo.notes.CloseNote", "demo.notes.CreateNote"]);
        let lane = |reading: Reading<'_>| assigned.lane(&reading).cloned();
        let first = lane(Reading::Whole(Who::First)).expect("a uniform model");
        let second = lane(Reading::Whole(Who::Second)).expect("a uniform model");
        let cross = |reversed| {
            let command: QualifiedName = "demo.notes.CreateNote".parse().unwrap();
            lane(Reading::Cross {
                command: &command,
                reversed,
            })
            .expect("a uniform model")
        };
        assert!(Arc::ptr_eq(&first, &cross(false)));
        assert!(Arc::ptr_eq(&second, &cross(true)));
        assert!(!Arc::ptr_eq(&first, &second));
        let create: QualifiedName = "demo.notes.CreateNote".parse().unwrap();
        assert!(assigned
            .lane(&Reading::About {
                command: &create,
                back: false,
                whole: false,
            })
            .is_none());

        let widened = NOTES.replace(
            "may: [demo.notes.CreateNote, demo.notes.CloseNote]",
            "may: [demo.notes.CreateNote, demo.notes.CloseNote, demo.notes.AddTag]",
        );
        let ir = compiled(&widened);
        let callers = Callers::of(&ir).expect("the model reads callers");
        let tag: QualifiedName = "demo.notes.AddTag".parse().unwrap();
        assert!(mixed(&ir, &callers).contains(&tag));
        let assigned = Assigned::new(&ir, &callers);
        assert!(!assigned.rewritten.contains(&tag));
        let about = |back| {
            assigned
                .lane(&Reading::About {
                    command: &tag,
                    back,
                    whole: false,
                })
                .cloned()
                .expect("a command outside `rewritten` reads a uniform model")
        };
        let first = assigned.lane(&Reading::Whole(Who::First)).unwrap();
        let second = assigned.lane(&Reading::Whole(Who::Second)).unwrap();
        assert!(Arc::ptr_eq(&about(false), first));
        assert!(Arc::ptr_eq(&about(true), second));
    }

    fn steps(value: serde_json::Value) -> Vec<ScenarioStep> {
        serde_json::from_value(value).unwrap_or_else(|error| panic!("{error}"))
    }

    /// An authored value is never a name or a reference, whatever it is called or holds
    /// (beyond10x/ess#766).
    fn authored() -> serde_json::Value {
        serde_json::json!([
            {"step": "expect_event", "event": "demo.notes.Made", "shape": {},
             "payload": {"instance": "made", "instant": "mark"}},
            {"step": "execute_command", "command": "demo.notes.Make", "actor": null,
             "caller": {"instance": "made", "instant": "mark"},
             "input": {
                 "instance": {"kind": "literal", "value": "made"},
                 "pair": {"kind": "literal", "value": {"kind": "observed",
                     "event": "demo.notes.Made", "field": "id"}},
             }},
        ])
    }

    #[test]
    fn a_swap_renames_only_the_names_it_binds() {
        let mut run = steps(serde_json::json!([
            {"step": "mark_instant", "instant": "mark"},
            {"step": "capture_instance", "instance": "made", "entity": "demo.notes.Note",
             "event": "demo.notes.Made", "field": "id"},
            {"step": "execute_command", "command": "demo.notes.Make", "actor": null,
             "caller": {"instance": "made"},
             "input": {
                 "instance": {"kind": "literal", "value": "made"},
                 "note": {"kind": "instance", "instance": "made"},
             }},
        ]));
        rename(&mut run);
        let expected = steps(serde_json::json!([
            {"step": "mark_instant", "instant": "mark-swapped"},
            {"step": "capture_instance", "instance": "made-swapped", "entity": "demo.notes.Note",
             "event": "demo.notes.Made", "field": "id"},
            {"step": "execute_command", "command": "demo.notes.Make", "actor": null,
             "caller": {"instance": "made"},
             "input": {
                 "instance": {"kind": "literal", "value": "made"},
                 "note": {"kind": "instance", "instance": "made-swapped"},
             }},
        ]));
        assert_eq!(run, expected);
    }

    #[test]
    fn authored_data_is_left_as_sent() {
        let mut run = steps(authored());
        rename(&mut run);
        assert_eq!(run, steps(authored()));
        let mut found = BTreeSet::new();
        for step in &mut run {
            observed(step, &mut found);
        }
        assert!(
            found.is_empty(),
            "a struct literal holding `observed` is no reference"
        );
    }

    #[test]
    fn a_panic_in_a_reading_on_another_thread_is_the_panic_one_thread_raises() {
        let ir = compiled(NOTES);
        readings::PANIC_IN.with(|seam| *seam.borrow_mut() = Some("demo.notes.CloseNote".into()));
        let at = |jobs: usize| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                super::super::with_jobs(std::num::NonZeroUsize::new(jobs).unwrap(), || {
                    super::super::synthesize(&ir)
                })
            }))
        };
        let (one, four) = (at(1), at(4));
        readings::PANIC_IN.with(|seam| *seam.borrow_mut() = None);
        let message = |outcome: Result<Synthesis, Box<dyn std::any::Any + Send>>| {
            outcome
                .expect_err("the reading panics")
                .downcast_ref::<String>()
                .cloned()
        };
        let expected = "a test panic in the reading of `demo.notes.CloseNote`";
        assert_eq!(message(one).as_deref(), Some(expected));
        assert_eq!(message(four).as_deref(), Some(expected));
    }

    /// A chain of `n` item kinds, each made only beside the one before it, all sent by one actor
    /// that declares an attribute, beside a command whose response is disclosed once: so every
    /// branch of every command is a follow-up cell. Each `Close<i>` has a branch no row reaches;
    /// the first `k` also refuse a caller who is not the item's owner, reading the caller.
    fn chain(n: usize, k: usize) -> String {
        use std::fmt::Write as _;
        let mut text = String::from(
            "format: ess/21\nsystem: demo\nversion: v1\nsummary: A generated chain.\n\
             domain: demo.chain\ntypes:\n  - {name: demo.chain.AccountId, kind: newtype, of: Uuid}\n",
        );
        let (mut entities, mut commands, mut events, mut granted) =
            (String::new(), String::new(), String::new(), Vec::new());
        for i in 0..n {
            let _ = writeln!(
                text,
                "  - {{name: demo.chain.Item{i}Id, kind: newtype, of: Uuid}}"
            );
            let _ = write!(
                entities,
                "  - name: demo.chain.Item{i}\n    identity: {{name: item_id, type: demo.chain.Item{i}Id}}\n    fields:\n      - {{name: owner, type: demo.chain.AccountId}}\n      - {{name: note, type: Optional<String>}}\n    lifecycle:\n      initial: Open\n      states: [Open, Closed]\n      terminal: [Closed]\n      transitions:\n        - {{name: close, from: [Open], to: Closed}}\n"
            );
            let (parent, orphan) = if i == 0 {
                (String::new(), String::new())
            } else {
                (
                    format!("      - {{name: parent, type: demo.chain.Item{}Id}}\n", i - 1),
                    "      - name: orphan\n        when_related: {via: input.parent, exists: false}\n        error: demo.chain.Refused\n".to_owned(),
                )
            };
            let owner = if i < k {
                "      - name: forbidden\n        when_subject: {predicate: owner != caller.account_id}\n        error: demo.chain.Refused\n"
            } else {
                ""
            };
            let _ = write!(
                commands,
                "  - name: demo.chain.Create{i}\n    input:\n      - {{name: owner, type: demo.chain.AccountId}}\n{parent}    outcomes:\n{orphan}      - name: created\n        creates: demo.chain.Item{i}\n        instance: item_id\n        sets: {{owner: input.owner}}\n        emits: [demo.chain.Item{i}Created]\n        payload:\n          demo.chain.Item{i}Created: {{item_id: {{generated: true}}, owner: input.owner}}\n  - name: demo.chain.Close{i}\n    input:\n      - {{name: item_id, type: demo.chain.Item{i}Id}}\n    outcomes:\n      - name: noted\n        when_subject: {{predicate: defined(note)}}\n        error: demo.chain.Refused\n{owner}      - name: closed\n        moves: demo.chain.Item{i}.close\n        instance: item_id\n        emits: [demo.chain.Item{i}Closed]\n        payload:\n          demo.chain.Item{i}Closed: {{item_id: input.item_id}}\n"
            );
            let _ = write!(
                events,
                "  - name: demo.chain.Item{i}Created\n    fields:\n      - {{name: item_id, type: demo.chain.Item{i}Id}}\n      - {{name: owner, type: demo.chain.AccountId}}\n  - name: demo.chain.Item{i}Closed\n    fields:\n      - {{name: item_id, type: demo.chain.Item{i}Id}}\n"
            );
            granted.push(format!("demo.chain.Create{i}"));
            granted.push(format!("demo.chain.Close{i}"));
        }
        text.push_str("entities:\n");
        text.push_str(&entities);
        let _ = write!(
            text,
            "actors:\n  - name: demo.chain.User\n    attributes:\n      - {{name: account_id, type: demo.chain.AccountId}}\n    may: [demo.chain.Issue, {}]\n  - name: demo.chain.Viewer\n    may: [demo.chain.Issue]\n",
            granted.join(", ")
        );
        text.push_str(
            "commands:\n  - name: demo.chain.Issue\n    response: [{name: secret, type: String}]\n    outcomes: [{name: issued, returns: true, one_time_response: [secret]}]\n",
        );
        text.push_str(&commands);
        text.push_str("errors:\n  - name: demo.chain.Refused\n    summary: Refused.\nevents:\n");
        text.push_str(&events);
        text
    }

    /// The witness searches a synthesis of [`chain`] runs, on one thread, and how many of them asked
    /// a question already answered about the same model.
    fn searches(n: usize, k: usize) -> (usize, usize) {
        let ir = compiled(&chain(n, k));
        let (synthesis, executed, repeated) =
            crate::witness_memo::counted(|| super::super::synthesize(&ir));
        assert!(!synthesis.suite.scenarios.is_empty());
        (executed, repeated)
    }

    /// One command reading the caller turns the one-time follow-up cells to the two caller
    /// readings (`disclosure`), which every cell asks again. The work of the read is the questions
    /// it changes: none is asked twice, the whole stays a constant factor of the same model without
    /// the read, and each further read adds no more than the first did.
    #[test]
    fn one_command_that_reads_the_caller_costs_a_constant_factor_of_the_model_without_the_read() {
        let mut one = (0, 0);
        for n in [4, 8] {
            let (without, again) = searches(n, 0);
            assert_eq!(again, 0, "n = {n}, no read: no question asked twice");
            let (with, again) = searches(n, 1);
            assert_eq!(
                again, 0,
                "n = {n}, one read: {again} of {with} searches asked a question answered before \
                 ({without} without the read)"
            );
            assert!(
                with <= 2 * without,
                "n = {n}: one read runs {with} searches, the model without it {without}"
            );
            one = (with, with - without);
        }
        let (four, again) = searches(8, 4);
        assert_eq!(again, 0, "n = 8, four reads: no question asked twice");
        assert!(
            four - one.0 <= 3 * one.1,
            "three more reads add {} searches, the first added {}",
            four - one.0,
            one.1
        );
    }
}
