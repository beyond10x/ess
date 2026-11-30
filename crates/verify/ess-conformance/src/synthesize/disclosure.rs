//! Finite source-owned disclosure inventory, with named refusals for unarrangeable cells.
use super::caller::{InvocationModels, Readings};
use super::{
    exercise, granted_actors, has_subject_guards, purpose, related_guard, subject_fact, ActorRef,
    BTreeMap, BTreeSet, CommandRef, ConformanceScenario, Distinction, EssIr, EssSemanticRef,
    EventRef, OutcomeRef, QualifiedName, Refusal, RefusalCause, ResolvedCommand, ResolvedCondition,
    ResolvedOutcome, ScenarioId, ScenarioStep, ScenarioValue, Synthesis, ViewRef, WitnessGap,
};
use crate::one_time_response::{Aspect, Cell};

thread_local! {
    /// How many times a marked branch's own run was built for its follow-up cells on this thread
    /// ([`followup_origins_built`]).
    static ORIGINS_BUILT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `run` returns, and how many times a marked branch's own run was built for the follow-up
/// cells of its fields on this thread while it ran, rather than taken from the first cell's: the
/// work a test bounds where a wall-clock bound would depend on the machine. Not part of the suite.
#[doc(hidden)]
pub fn followup_origins_built<R>(run: impl FnOnce() -> R) -> (R, u64) {
    let before = ORIGINS_BUILT.with(std::cell::Cell::get);
    let out = run();
    (out, ORIGINS_BUILT.with(std::cell::Cell::get) - before)
}

/// The count of [`ORIGINS_BUILT`] on this thread.
pub(super) fn taken_origins_built() -> u64 {
    ORIGINS_BUILT.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`ORIGINS_BUILT`] on this thread.
pub(super) fn add_origins_built(more: u64) {
    ORIGINS_BUILT.with(|it| it.set(it.get() + more));
}

/// The marked branch's own run every follow-up cell of its fields starts with
/// ([`followups`]): `exercise` of the origin under the default actors, which reads the model, the
/// branch and those actors and nothing of the cell but its id, named by the refusals it writes.
/// Built for the first cell and, where every refusal it wrote is about that cell alone, handed to
/// every later cell with those refusals written again about it.
// One per marked branch, held for its cells only: the size of the kept run costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Default)]
enum SharedOrigin {
    /// Not built yet.
    #[default]
    Unbuilt,
    /// Built for the cell `id`, which every refusal in `refused` is about.
    Kept {
        id: ScenarioId,
        built: Option<(Vec<ScenarioStep>, BTreeSet<EssSemanticRef>, super::Run)>,
        refused: Vec<Refusal>,
    },
    /// Built once and wrote a refusal about something else: built again for each cell.
    PerCell,
}

impl SharedOrigin {
    /// The origin's run for the cell `id`, and its refusals about `id` in `refusals`, as
    /// `exercise(ir, origin, outcome, defaults, id, refusals)` gives them.
    fn exercise(
        &mut self,
        ir: &EssIr,
        (origin, outcome): (&ResolvedCommand, &ResolvedOutcome),
        defaults: &BTreeMap<QualifiedName, ActorRef>,
        id: &ScenarioId,
        refusals: &mut Vec<Refusal>,
    ) -> Option<(Vec<ScenarioStep>, BTreeSet<EssSemanticRef>, super::Run)> {
        if let Self::Kept {
            id: first,
            built,
            refused,
        } = self
        {
            let subject = super::subject_of(first);
            refusals.extend(refused.iter().map(|refusal| Refusal {
                subject: if refusal.subject == subject {
                    super::subject_of(id)
                } else {
                    refusal.subject.clone()
                },
                scenario: Some(id.clone()),
                ..refusal.clone()
            }));
            return built.clone();
        }
        ORIGINS_BUILT.with(|count| count.set(count.get() + 1));
        let before = refusals.len();
        let built = exercise(ir, origin, outcome, defaults, id, refusals);
        if matches!(self, Self::Unbuilt) {
            let refused = refusals[before..].to_vec();
            *self = if refused
                .iter()
                .all(|refusal| refusal.scenario.as_ref() == Some(id) && refusal.caused_by.is_none())
            {
                Self::Kept {
                    id: id.clone(),
                    built: built.clone(),
                    refused,
                }
            } else {
                Self::PerCell
            };
        }
        built
    }
}

pub(super) fn augment(ir: &EssIr, synthesis: &mut Synthesis) {
    if !crate::one_time_response::marked_model(ir) {
        return;
    }
    for (id, scenario) in &mut synthesis.suite.scenarios {
        if let Err(reason) = crate::one_time_response::produce::attach(ir, scenario) {
            synthesis.refusals.push(refusal(id, &reason));
        }
    }
    let defaults = granted_actors(ir);
    let readings = super::caller::Readings::of(ir);
    for command in ir.commands().values() {
        for outcome in &command.outcomes {
            if outcome.one_time_response.is_empty() {
                continue;
            }
            let origin =
                OutcomeRef::new(CommandRef::new(command.name.clone()), outcome.name.clone());
            for actor in originating_actors(ir, command) {
                let mut assigned = defaults.clone();
                if let Some(actor) = &actor {
                    assigned.insert(command.name.clone(), actor.clone());
                }
                for field in &outcome.one_time_response {
                    for aspect in [Aspect::Origin, Aspect::Retry, Aspect::Rotation] {
                        let id = ScenarioId::Disclosure {
                            cell: Box::new(Cell {
                                origin: origin.clone(),
                                field: field.clone(),
                                aspect: aspect.clone(),
                                actor: actor.clone(),
                            }),
                        };
                        let Some((steps, source, origin_run)) = exercise(
                            ir,
                            command,
                            outcome,
                            &assigned,
                            &id,
                            &mut synthesis.refusals,
                        ) else {
                            continue;
                        };
                        let mut scenario =
                            ConformanceScenario::new(purpose(command, outcome), steps, source);
                        if matches!(aspect, Aspect::Retry) && !stateless(command, outcome) {
                            let mut retry_refusals = Vec::new();
                            if let Some((steps, source, _)) = retry(
                                ir,
                                command,
                                outcome,
                                &origin_run,
                                &assigned,
                                &id,
                                &mut retry_refusals,
                            ) {
                                scenario.steps.extend(steps);
                                scenario.source.extend(source);
                                insert(ir, synthesis, id, scenario);
                            } else if supplied_identity(outcome, &origin_run).is_none()
                                && repeat_exact(ir, &mut scenario, &origin_run)
                            {
                                insert(ir, synthesis, id, scenario);
                            } else {
                                synthesis.refusals.extend(retry_refusals);
                            }
                            continue;
                        }
                        if matches!(aspect, Aspect::Retry) {
                            scenario.steps.extend(scenario.steps.clone());
                        } else if matches!(aspect, Aspect::Rotation) {
                            let repeated = scenario.clone();
                            if let Err(reason) =
                                super::caller::append_followup(ir, &mut scenario, &repeated)
                            {
                                synthesis.refusals.push(refusal(&id, &reason));
                                continue;
                            }
                        }
                        insert(ir, synthesis, id, scenario);
                    }
                }
            }
            let observers = Observers::of(ir, command, outcome);
            let mut shared = SharedOrigin::default();
            for field in &outcome.one_time_response {
                followups(
                    ir,
                    readings.as_ref(),
                    synthesis,
                    (command, outcome, field),
                    (&defaults, &observers),
                    &mut shared,
                );
            }
        }
    }
    link_causes(&mut synthesis.refusals);
    synthesis.suite.select_fresh_format_for(ir);
}

/// Links each refused disclosure cell to the refusal whose cause it repeats, so a reader can print
/// one block per cause rather than one per actor and follow-up. Every cell keeps its own refusal.
///
/// First to the ordinary outcome scenario refused for the same cause, one the cell sends: its
/// follow-up branch, then any branch of its follow-up or denied command, then its origin. A
/// missing creation then reads once, under the outcome that needs it. The cause must be equal,
/// not merely present.
///
/// Then, among the cells of one marked field still unlinked, to the first cell of the same aspect
/// refused for the same reason: the read cells of every actor not granted the origin, the retries
/// the model does not answer.
fn link_causes(refusals: &mut [Refusal]) {
    let ordinary: Vec<(OutcomeRef, ScenarioId, RefusalCause)> = refusals
        .iter()
        .filter(|refusal| !refusal.stands && refusal.caused_by.is_none())
        .filter_map(|refusal| match &refusal.scenario {
            Some(id @ ScenarioId::Outcome { outcome }) => {
                Some((outcome.clone(), id.clone(), refusal.cause.clone()))
            }
            _ => None,
        })
        .collect();
    for refusal in refusals.iter_mut() {
        let Some(ScenarioId::Disclosure { cell }) = &refusal.scenario else {
            continue;
        };
        let same = |entry: &&(OutcomeRef, ScenarioId, RefusalCause)| entry.2 == refusal.cause;
        let exact = match &cell.aspect {
            Aspect::Command(outcome) => ordinary
                .iter()
                .filter(same)
                .find(|(declared, _, _)| declared == outcome),
            _ => None,
        };
        let sent: Vec<&CommandRef> = match &cell.aspect {
            Aspect::Command(outcome) => vec![&outcome.command, &cell.origin.command],
            Aspect::Denied(command) => vec![command, &cell.origin.command],
            _ => vec![&cell.origin.command],
        };
        let found = exact.or_else(|| {
            sent.iter().find_map(|command| {
                ordinary
                    .iter()
                    .filter(same)
                    .find(|(declared, _, _)| &declared.command == *command)
            })
        });
        refusal.caused_by = found.map(|(_, id, _)| id.clone());
    }
    let mut first: Vec<(SameReason, ScenarioId)> = Vec::new();
    for refusal in refusals.iter_mut() {
        if refusal.caused_by.is_some() || refusal.stands {
            continue;
        }
        let Some(id @ ScenarioId::Disclosure { cell }) = &refusal.scenario else {
            continue;
        };
        let key = (
            cell.origin.clone(),
            cell.field.clone(),
            aspect_kind(&cell.aspect),
            reason(&refusal.cause),
        );
        match first.iter().find(|(seen, _)| *seen == key) {
            Some((_, cause)) => refusal.caused_by = Some(cause.clone()),
            None => first.push((key, id.clone())),
        }
    }
}

/// What two cells refused for one reason share: their origin, marked field and aspect keyword, and
/// the cause without the cell's own id.
type SameReason = (OutcomeRef, String, &'static str, RefusalCause);

/// The aspect's keyword, without the view, command or outcome it names.
fn aspect_kind(aspect: &Aspect) -> &'static str {
    match aspect {
        Aspect::Origin => "origin",
        Aspect::Retry => "retry",
        Aspect::Rotation => "rotation",
        Aspect::Read(_) => "read",
        Aspect::Command(_) => "command",
        Aspect::Denied(_) => "denied",
    }
}

/// A cell's cause without the cell's own id, which a disclosure cell's own reason carries in its
/// path: two cells refused for one reason then compare equal.
fn reason(cause: &RefusalCause) -> RefusalCause {
    match cause {
        RefusalCause::NoWitness(gap) if gap.type_ref == INVENTORY => {
            let mut gap = gap.clone();
            if let Some((_, detail)) = gap.path.split_once(": ") {
                gap.path = detail.to_owned();
            }
            RefusalCause::NoWitness(gap)
        }
        other => other.clone(),
    }
}

fn originating_actors(ir: &EssIr, command: &ResolvedCommand) -> Vec<Option<ActorRef>> {
    let actors: Vec<_> = ir
        .actors()
        .values()
        .filter(|actor| actor.may.iter().any(|grant| grant.name() == &command.name))
        .map(|actor| Some(ActorRef::new(actor.name.clone())))
        .collect();
    // An inaccessible origin is still an inventoried obligation, not an empty success.
    if actors.is_empty() {
        vec![None]
    } else {
        actors
    }
}

/// A creation may mint a new identity on an identical invocation. Reuse the composition
/// machinery to capture that identity, but refuse if it changed any invocation input or caller.
fn repeat_exact(ir: &EssIr, scenario: &mut ConformanceScenario, origin: &super::Run) -> bool {
    let Some(invocation) = origin
        .invoke
        .iter()
        .find(|step| matches!(step, ScenarioStep::ExecuteCommand { .. }))
    else {
        return false;
    };
    let ScenarioStep::ExecuteCommand { command, .. } = invocation else {
        return false;
    };
    let repeated = scenario.clone();
    let before = scenario.steps.len();
    if super::caller::append_independent(ir, scenario, &repeated).is_err() {
        return false;
    }
    scenario.steps[before..].iter().rev().find(|step| matches!(step, ScenarioStep::ExecuteCommand { command: named, .. } if named == command)) == Some(invocation)
}

/// Repeat the actual invocation over the state it left, with the ordinary assertions for the
/// branch that state selects. Replaying the origin's arrangement would silently reset its row.
fn retry(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    origin: &super::Run,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    id: &ScenarioId,
    refusals: &mut Vec<Refusal>,
) -> Option<(
    Vec<ScenarioStep>,
    std::collections::BTreeSet<super::EssSemanticRef>,
    super::Run,
)> {
    if let Some(field) = supplied_identity(outcome, origin) {
        return supplied_retry(ir, command, field, origin, actors, id, refusals);
    }
    let (Some(subject), Some(instance), Some(_)) = (
        command.selection_subject(outcome),
        origin.instance.as_ref(),
        origin.after.as_ref(),
    ) else {
        refusals.push(refusal(
            id,
            "the retry has no established surviving subject",
        ));
        return None;
    };
    let eligible: Vec<_> = command
        .outcomes
        .iter()
        .filter_map(|branch| {
            super::replay_eligibility(ir, command, branch, origin, subject, instance)
                .ok()
                .map(|observations| (branch, observations))
        })
        .collect();
    let [(branch, (observed, sources))] = eligible.as_slice() else {
        refusals.push(refusal(
            id,
            "the identical retry has no uniquely witnessed post-state branch",
        ));
        return None;
    };
    if branch
        .subject
        .as_ref()
        .is_some_and(|subject| matches!(subject.effect, super::ResolvedEffect::Creates))
    {
        refusals.push(refusal(
            id,
            "the retry creates another instance whose identity must be captured separately",
        ));
        return None;
    }
    let mut invocation = origin.invoke.iter().find(|step| matches!(step, ScenarioStep::ExecuteCommand { command: named, .. } if named.name() == &command.name))?.clone();
    let actor = actors.get(&command.name).cloned();
    if let ScenarioStep::ExecuteCommand { actor: caller, .. } = &mut invocation {
        caller.clone_from(&actor);
    }
    let selected = OutcomeRef::new(CommandRef::new(command.name.clone()), branch.name.clone());
    let mut invoke = Vec::new();
    if branch.test_strategy == ess_domain::command::TestStrategy::InjectFault {
        invoke.push(ScenarioStep::ConfigureExternalOutcome {
            force: selected.clone(),
            times: None,
        });
    }
    invoke.extend([
        invocation,
        ScenarioStep::ExpectOutcome { outcome: selected },
    ]);
    let after = match branch.subject.as_ref().map(|subject| &subject.effect) {
        Some(super::ResolvedEffect::Moves { transition }) => Some(transition.to.clone()),
        Some(super::ResolvedEffect::Deletes) => None,
        _ => origin.after.clone(),
    };
    let mut settled = origin.settled.clone();
    super::absorb(
        &mut settled,
        branch,
        super::settled(ir, branch, &origin.input, &origin.settled),
    );
    let mut source = origin.source.clone();
    source.extend(sources.iter().cloned());
    let run = super::Run {
        setup: observed.clone(),
        invoke,
        before: origin.after.clone(),
        after,
        instance: origin.instance.clone(),
        actor,
        input: origin.input.clone(),
        source,
        after_steps: Vec::new(),
        before_settled: origin.settled.clone(),
        settled,
        refused: Vec::new(),
        unclaimed: Vec::new(),
        unreached: Vec::new(),
        unobserved: std::collections::BTreeSet::new(),
    };
    super::exercise_run(ir, command, branch, actors, id, refusals, run)
}

/// The input field a creation takes its identity from where the origin's caller supplied it,
/// outside create-or-update, whose identical repeat updates the row instead. An identity the
/// origin left to be generated is minted afresh by the repeat, as for any minted identity.
fn supplied_identity<'a>(outcome: &'a ResolvedOutcome, origin: &super::Run) -> Option<&'a str> {
    super::existence::identity_input(outcome).filter(|field| {
        !super::existence::creates_unknown(outcome) && origin.input.contains_key(*field)
    })
}

/// The retry of a creation whose identity the caller supplies (beyond10x/ess#574). Sent again
/// unchanged, it names the row its origin created, so the command's `existing_instance:` refusal
/// answers it over the origin's post-state. Without one the model declares no answer, and the cell
/// is refused naming that declaration rather than redrawing the identity or inventing an outcome.
fn supplied_retry(
    ir: &EssIr,
    command: &ResolvedCommand,
    field: &str,
    origin: &super::Run,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    id: &ScenarioId,
    refusals: &mut Vec<Refusal>,
) -> Option<(
    Vec<ScenarioStep>,
    std::collections::BTreeSet<super::EssSemanticRef>,
    super::Run,
)> {
    let Some(branch) = command
        .outcomes
        .iter()
        .find(|branch| branch.condition == ResolvedCondition::ExistingInstance)
    else {
        refusals.push(refusal(
            id,
            &format!(
                "the identical retry sends again the caller-supplied identity `{field}` of the row \
                 the origin created, and `{}` declares no `existing_instance:` outcome to answer \
                 it; declare one to make this cell reachable",
                command.name
            ),
        ));
        return None;
    };
    let Some(mut invocation) = origin.invoke.iter().find(|step| matches!(step, ScenarioStep::ExecuteCommand { command: named, .. } if named.name() == &command.name)).cloned() else {
        refusals.push(refusal(id, "the origin has no typed command invocation to repeat"));
        return None;
    };
    let actor = actors.get(&command.name).cloned();
    if let ScenarioStep::ExecuteCommand { actor: caller, .. } = &mut invocation {
        caller.clone_from(&actor);
    }
    let selected = OutcomeRef::new(CommandRef::new(command.name.clone()), branch.name.clone());
    let run = super::Run {
        setup: Vec::new(),
        invoke: vec![
            invocation,
            ScenarioStep::ExpectOutcome { outcome: selected },
        ],
        before: origin.after.clone(),
        after: origin.after.clone(),
        instance: origin.instance.clone(),
        actor,
        input: origin.input.clone(),
        source: origin.source.clone(),
        after_steps: Vec::new(),
        before_settled: origin.settled.clone(),
        settled: origin.settled.clone(),
        refused: Vec::new(),
        unclaimed: Vec::new(),
        unreached: Vec::new(),
        unobserved: std::collections::BTreeSet::new(),
    };
    super::exercise_run(ir, command, branch, actors, id, refusals, run)
}

fn cell(
    origin: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    field: &str,
    aspect: Aspect,
    actor: Option<ActorRef>,
) -> ScenarioId {
    ScenarioId::Disclosure {
        cell: Box::new(Cell {
            origin: OutcomeRef::new(CommandRef::new(origin.name.clone()), outcome.name.clone()),
            field: field.into(),
            aspect,
            actor,
        }),
    }
}

fn prefix(
    ir: &EssIr,
    synthesis: &mut Synthesis,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    id: &ScenarioId,
) -> Option<ConformanceScenario> {
    exercise(ir, command, outcome, actors, id, &mut synthesis.refusals).map(|(steps, source, _)| {
        ConformanceScenario::new(purpose(command, outcome), steps, source)
    })
}

fn stateless(command: &ResolvedCommand, outcome: &ResolvedOutcome) -> bool {
    outcome.subject.is_none()
        && !has_subject_guards(command)
        && !related_guard::routes(command, outcome)
        && !subject_fact::uses(command)
}

/// The commands and views that can observe a value a marked branch originates
/// (`docs/design/one-time-response-values.md`, "Which follow-ups can observe a value"): only these
/// get a follow-up, denied or read cell.
///
/// A target that keeps the plaintext keeps it in what the origin writes, the rows of its subject,
/// of its `instances:` selection and of its `affects:` entries, or hands it on in the events the
/// origin emits. A command observes the value when it is the origin's own command, when a binding
/// reacting to an event the origin emits invokes it, or when its declaration names one of those
/// entities anywhere (a subject, a related row a guard or a source reads, a selection, an
/// affected row). A view observes it when it projects one of those entities or reads a row of one
/// through a reference. An origin that writes no row has nothing to narrow by: every command and
/// view observes it.
struct Observers {
    /// The entities the origin writes; empty for an origin that writes no row.
    written: BTreeSet<String>,
    /// The commands that observe the value through the origin's own command or its events.
    commands: BTreeSet<QualifiedName>,
}

impl Observers {
    fn of(ir: &EssIr, origin: &ResolvedCommand, outcome: &ResolvedOutcome) -> Self {
        let written: BTreeSet<String> = outcome
            .subject
            .iter()
            .map(|subject| subject.entity.to_string())
            .chain(
                outcome
                    .instances
                    .iter()
                    .map(|instances| instances.entity.to_string()),
            )
            .chain(
                outcome
                    .affects
                    .iter()
                    .map(|affect| affect.entity.to_string()),
            )
            .collect();
        let mut commands: BTreeSet<QualifiedName> = ir
            .bindings()
            .values()
            .filter(|binding| {
                binding
                    .cause
                    .event()
                    .is_some_and(|event| outcome.emits.contains(event))
            })
            .map(|binding| binding.command.name().clone())
            .collect();
        commands.insert(origin.name.clone());
        Self { written, commands }
    }

    /// Whether `command` can observe the value.
    fn command(&self, command: &ResolvedCommand) -> bool {
        self.written.is_empty()
            || self.commands.contains(&command.name)
            || serde_json::to_value(command).is_ok_and(|value| self.names_written(&value))
    }

    /// Whether `view` can observe the value.
    fn view(&self, view: &ess_compiler::ir::ResolvedView) -> bool {
        self.written.is_empty()
            || self.written.contains(&view.source.to_string())
            || view
                .references
                .iter()
                .any(|reference| self.written.contains(&reference.entity.to_string()))
    }

    /// Whether a serialized declaration holds the name of a written entity as one whole string,
    /// the form every entity handle it carries is written in. A type or a field spelled the same
    /// way would count too, which keeps a cell rather than drops one.
    fn names_written(&self, value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::String(text) => self.written.contains(text),
            serde_json::Value::Array(items) => items.iter().any(|item| self.names_written(item)),
            serde_json::Value::Object(members) => {
                members.values().any(|member| self.names_written(member))
            }
            _ => false,
        }
    }
}

#[allow(clippy::too_many_lines)] // One pass over the marked branches, each cell in order.
fn followups(
    ir: &EssIr,
    readings: Option<&Readings>,
    synthesis: &mut Synthesis,
    (origin, outcome, field): (&ResolvedCommand, &ResolvedOutcome, &str),
    (defaults, observers): (&BTreeMap<QualifiedName, ActorRef>, &Observers),
    shared: &mut SharedOrigin,
) {
    let observing: Vec<&ResolvedCommand> = ir
        .commands()
        .values()
        .filter(|command| observers.command(command))
        .collect();
    let actors: Vec<_> = if ir.actors().is_empty() {
        vec![None]
    } else {
        ir.actors()
            .values()
            .map(|actor| Some(ActorRef::new(actor.name.clone())))
            .collect()
    };
    for actor in actors {
        for &command in &observing {
            let granted = actor.as_ref().is_none_or(|actor| {
                ir.actors()[actor.name()]
                    .may
                    .iter()
                    .any(|granted| granted.name() == &command.name)
            });
            if !granted {
                denied_cell(
                    ir,
                    readings,
                    synthesis,
                    (origin, outcome, field),
                    command,
                    actor.clone(),
                    defaults,
                );
                continue;
            }
            for branch in &command.outcomes {
                let id = cell(
                    origin,
                    outcome,
                    field,
                    Aspect::Command(OutcomeRef::new(
                        CommandRef::new(command.name.clone()),
                        branch.name.clone(),
                    )),
                    actor.clone(),
                );
                let Some((steps, source, origin_run)) = shared.exercise(
                    ir,
                    (origin, outcome),
                    defaults,
                    &id,
                    &mut synthesis.refusals,
                ) else {
                    continue;
                };
                let mut scenario =
                    ConformanceScenario::new(purpose(origin, outcome), steps, source);
                let mut assigned = defaults.clone();
                if let Some(actor) = &actor {
                    assigned.insert(command.name.clone(), actor.clone());
                }
                if command.name == origin.name {
                    let mut probe_refusals = Vec::new();
                    if let Some((steps, source, post)) = retry(
                        ir,
                        command,
                        outcome,
                        &origin_run,
                        &assigned,
                        &id,
                        &mut probe_refusals,
                    ) {
                        if post.invoke.iter().any(|step| matches!(step, ScenarioStep::ExpectOutcome { outcome } if outcome.outcome == branch.name)) {
                            scenario.steps.extend(steps);
                            scenario.source.extend(source);
                            insert(ir, synthesis, id, scenario);
                            continue;
                        }
                    }
                }
                if let Some(followup) = reached(
                    ir,
                    (readings, &synthesis.suite),
                    (command, branch),
                    &assigned,
                    &id,
                    &mut synthesis.refusals,
                ) {
                    if let Err(reason) =
                        super::caller::append_followup(ir, &mut scenario, &followup)
                    {
                        synthesis.refusals.push(refusal(&id, &reason));
                        continue;
                    }
                    insert(ir, synthesis, id, scenario);
                }
            }
        }
        read_cells(
            ir,
            synthesis,
            origin,
            outcome,
            field,
            actor.as_ref(),
            (defaults, observers),
        );
    }
}

fn read_cells(
    ir: &EssIr,
    synthesis: &mut Synthesis,
    origin: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    field: &str,
    actor: Option<&ActorRef>,
    (defaults, observers): (&BTreeMap<QualifiedName, ActorRef>, &Observers),
) {
    for view in ir.views().values().filter(|view| observers.view(view)) {
        let id = cell(
            origin,
            outcome,
            field,
            Aspect::Read(ViewRef::new(view.name.clone())),
            actor.cloned(),
        );
        // The cell's actor is the reader (suite/56, beyond10x/ess#614). The value is issued by the
        // reader where its grant allows, else by the command's first granted actor, as the
        // follow-up and denied cells arrange their origin.
        let issues = actor.is_none_or(|actor| {
            ir.actors()[actor.name()]
                .may
                .iter()
                .any(|grant| grant.name() == &origin.name)
        });
        if actor.is_some() && !issues && !defaults.contains_key(&origin.name) {
            synthesis.refusals.push(refusal(
                &id,
                "no declared actor is granted the command that issues this value",
            ));
            continue;
        }
        if actor.is_some_and(|actor| {
            ir.read_granted(&view.name) && !ir.actors()[actor.name()].may_read(&view.name)
        }) {
            synthesis.refusals.push(refusal(
                &id,
                "the view's read grant does not name the reader, so the read is refused before \
                 anything is read",
            ));
            continue;
        }
        let mut assigned = defaults.clone();
        if let Some(actor) = actor.filter(|_| issues) {
            assigned.insert(origin.name.clone(), actor.clone());
        }
        let Some((steps, source, origin_run)) =
            exercise(ir, origin, outcome, &assigned, &id, &mut synthesis.refusals)
        else {
            continue;
        };
        let mut scenario = ConformanceScenario::new(purpose(origin, outcome), steps, source);
        let mut params: BTreeMap<_, _> =
            match crate::witness::fields(ir, &view.params, Distinction::PLAIN) {
                Ok(params) => params
                    .into_iter()
                    .map(|(name, value)| (name, ScenarioValue::literal(value)))
                    .collect(),
                Err(reason) => {
                    synthesis
                        .refusals
                        .push(Refusal::about(&id, RefusalCause::NoWitness(reason)));
                    continue;
                }
            };
        if outcome
            .subject
            .as_ref()
            .is_some_and(|subject| subject.entity == view.source)
        {
            let identity = origin_run.instance.clone().map(ScenarioValue::instance);
            params.extend(super::bound(
                ir,
                view,
                &origin_run.settled,
                identity.as_ref(),
            ));
        }
        let read = ScenarioStep::QueryView {
            view: ViewRef::new(view.name.clone()),
            params,
        };
        let rotation = scenario.clone();
        // Every later read is sent as the reader, through the seam a read-granted view is read
        // by. A model with no actor reads as no actor, as it always did, with no step saying so.
        if let Some(reader) = actor {
            scenario.steps.push(ScenarioStep::ReadAs {
                actor: Some(reader.clone()),
                caller: std::collections::BTreeMap::new(),
            });
            scenario.source.insert(reader.clone().into());
        }
        scenario.steps.push(read.clone());
        let rotated = scenario.steps.len();
        if let Err(reason) = super::caller::append_followup(ir, &mut scenario, &rotation) {
            synthesis.refusals.push(refusal(&id, &reason));
            continue;
        }
        if let Some(reader) = actor {
            read_rotation_as_granted(ir, &mut scenario, rotated, reader);
        }
        scenario.steps.push(read);
        scenario
            .source
            .insert(ViewRef::new(view.name.clone()).into());
        insert(ir, synthesis, id, scenario);
    }
}

/// The rotation a read cell appends from `from` on reads what its own outcome checks while the
/// cell's `reader` is in force. A read of a view whose grant does not name the reader is sent as
/// the view's lowest-named reader instead, as the ordinary suite sends it
/// ([`super::view_grant`]), and the cell's reader is put back for its closing read.
fn read_rotation_as_granted(
    ir: &EssIr,
    scenario: &mut ConformanceScenario,
    from: usize,
    reader: &ActorRef,
) {
    let tail = scenario.steps.split_off(from);
    let mut in_force = reader.clone();
    for step in tail {
        let read = match &step {
            ScenarioStep::QueryView { view, .. }
            | ScenarioStep::EventuallyView { view, .. }
            | ScenarioStep::ExpectHalt { view, .. }
            | ScenarioStep::EventuallyHalt { view, .. } => Some(view.name().clone()),
            _ => None,
        };
        if let Some(view) = read.filter(|view| ir.read_granted(view)) {
            let holds = ir
                .actors()
                .get(in_force.name())
                .is_some_and(|declared| declared.may_read(&view));
            if let Some(granted) = ir.readers(&view).next().filter(|_| !holds) {
                in_force = ActorRef::new(granted.name.clone());
                scenario.steps.push(ScenarioStep::ReadAs {
                    actor: Some(in_force.clone()),
                    caller: std::collections::BTreeMap::new(),
                });
                scenario.source.insert(in_force.clone().into());
            }
        }
        scenario.steps.push(step);
    }
    if &in_force != reader {
        scenario.steps.push(ScenarioStep::ReadAs {
            actor: Some(reader.clone()),
            caller: std::collections::BTreeMap::new(),
        });
    }
}

/// [`reached_as`], where it witnesses a set effect of `branch`; else the branch's own scenario in
/// `suite` where that one does ([`super::caller::witnessing_followup`]).
fn reached(
    ir: &EssIr,
    (readings, suite): (Option<&Readings>, &crate::ConformanceSuite),
    (command, branch): (&ResolvedCommand, &ResolvedOutcome),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    id: &ScenarioId,
    refusals: &mut Vec<Refusal>,
) -> Option<ConformanceScenario> {
    reached_as(ir, readings, (command, branch), actors, id, refusals)
        .map(|followup| super::caller::witnessing_followup(ir, suite, (command, branch), followup))
}

/// The follow-up `branch` of `command`, sent as `actors` assigns, built as the ordinary suite
/// reaches it ([`super::reached_branch`]): from the model itself, and else under each caller
/// reading of [`Readings`] in turn. Where none reaches it, the model's own refusals.
fn reached_as(
    ir: &EssIr,
    readings: Option<&Readings>,
    (command, branch): (&ResolvedCommand, &ResolvedOutcome),
    actors: &BTreeMap<QualifiedName, ActorRef>,
    id: &ScenarioId,
    refusals: &mut Vec<Refusal>,
) -> Option<ConformanceScenario> {
    let mut own = Vec::new();
    let plain = InvocationModels::plain(ir);
    if let Some(scenario) = super::reached_branch(&plain, command, branch, actors, id, &mut own) {
        refusals.extend(own);
        return Some(scenario);
    }
    for models in readings
        .map(|readings| readings.models(ir))
        .into_iter()
        .flatten()
    {
        let Some((command, branch)) = read_as(&models, command, branch) else {
            continue;
        };
        let _held = super::held(models.arrangement);
        let mut tried = Vec::new();
        if let Some(scenario) =
            super::reached_branch(&models, command, branch, actors, id, &mut tried)
        {
            refusals.extend(tried);
            return Some(scenario);
        }
    }
    refusals.extend(own);
    None
}

/// `command` and its `branch` as `models` act them: the reading writes the caller's values in.
fn read_as<'m>(
    models: &InvocationModels<'m>,
    command: &ResolvedCommand,
    branch: &ResolvedOutcome,
) -> Option<(&'m ResolvedCommand, &'m ResolvedOutcome)> {
    let command = models.acting.commands().get(&command.name)?;
    let branch = command
        .outcomes
        .iter()
        .find(|declared| declared.name == branch.name)?;
    Some((command, branch))
}

/// An invocation of `command` a granted caller would send, for a denied cell to send as one who is
/// not: the first branch, in declared order, with an arrangement and an input, from the model
/// itself and else under each caller reading. A branch only a family of its own reaches (an
/// identity no record carries, a state the moves leave out) has none, and the next is taken.
/// Where none has one, the first branch's refusal.
fn denied_run(
    ir: &EssIr,
    readings: Option<&Readings>,
    command: &ResolvedCommand,
    actors: &BTreeMap<QualifiedName, ActorRef>,
) -> Result<super::Run, RefusalCause> {
    let mut first = None;
    let plain = InvocationModels::plain(ir);
    let readings = readings.map(|readings| readings.models(ir));
    for models in std::iter::once(&plain).chain(readings.iter().flatten()) {
        let Some(command) = models.acting.commands().get(&command.name) else {
            continue;
        };
        // The model itself is held by the synthesis; a caller reading here, kept by [`Readings`].
        let _held =
            (!std::ptr::eq(models.arrangement, ir)).then(|| super::held(models.arrangement));
        for branch in &command.outcomes {
            match super::run_as(models, command, branch, actors, super::Witness::Full) {
                Ok(run) => return Ok(run),
                Err(cause) => {
                    first.get_or_insert(cause);
                }
            }
        }
    }
    Err(first.unwrap_or_else(|| {
        RefusalCause::NoWitness(WitnessGap {
            path: command.name.to_string(),
            type_ref: INVENTORY.into(),
            reason: "the denied command declares no branch to send",
        })
    }))
}

fn denied_cell(
    ir: &EssIr,
    readings: Option<&Readings>,
    synthesis: &mut Synthesis,
    origin: (&ResolvedCommand, &ResolvedOutcome, &str),
    command: &ResolvedCommand,
    actor: Option<ActorRef>,
    defaults: &BTreeMap<QualifiedName, ActorRef>,
) {
    let (origin, outcome, field) = origin;
    let id = cell(
        origin,
        outcome,
        field,
        Aspect::Denied(CommandRef::new(command.name.clone())),
        actor.clone(),
    );
    let Some(mut scenario) = prefix(ir, synthesis, origin, outcome, defaults, &id) else {
        return;
    };
    let Some(actor) = actor else {
        return;
    };
    if command.outcomes.is_empty() {
        return;
    }
    let run = match denied_run(ir, readings, command, defaults) {
        Ok(run) => run,
        Err(cause) => {
            synthesis.refusals.push(Refusal::about(&id, cause));
            return;
        }
    };
    let mut steps = run.setup;
    let Some(at) = run.invoke.iter().position(|step| matches!(step, ScenarioStep::ExecuteCommand { command: named, .. } if named.name() == &command.name)) else {
        synthesis.refusals.push(refusal(&id, "denied witness has no typed command invocation"));
        return;
    };
    let mut invoke = run.invoke[at].clone();
    // Sent as the denied actor: a caller a reading marked it with was the granted actor's.
    if let ScenarioStep::ExecuteCommand {
        actor: sender,
        caller,
        ..
    } = &mut invoke
    {
        *sender = Some(actor.clone());
        caller.clear();
    }
    steps.push(invoke);
    steps.push(ScenarioStep::ExpectNotGranted {
        actor: Some(actor.clone()),
        unpublished: ir
            .events()
            .values()
            .map(|event| EventRef::new(event.name.clone()))
            .collect(),
    });
    let after: Vec<_> = run.invoke[at + 1..]
        .iter()
        .chain(&run.after_steps)
        .cloned()
        .collect();
    let compared = read_back_comparisons(&steps, &after);
    steps.extend(compared);
    let mut denied = ConformanceScenario::new(purpose(origin, outcome), steps, run.source);
    denied.source.insert(actor.into());
    denied
        .source
        .insert(CommandRef::new(command.name.clone()).into());
    if let Err(reason) = super::caller::append_followup(ir, &mut scenario, &denied) {
        synthesis.refusals.push(refusal(&id, &reason));
        return;
    }
    insert(ir, synthesis, id, scenario);
}

/// The comparisons, each with the fresh query it reads, that answer a complete read-back `kept`
/// makes and leaves open, taken from what followed the send in the branch's own run (`after`).
///
/// A branch that refuses an existing row reads the row back before the send and compares it after
/// (ess/26, beyond10x/ess#587). The read-back is in the run's setup and the comparison in what
/// follows the send (its invoke and its after steps), so a denied cell that kept the setup and only
/// the send left a snapshot no comparison answers: a suite its own admission refuses. A denied
/// send changes nothing, so the comparison holds and is kept, as a grant-denied scenario keeps it
/// ([`super::grant`]). A model that makes no complete read-back keeps its bytes.
fn read_back_comparisons(kept: &[ScenarioStep], after: &[ScenarioStep]) -> Vec<ScenarioStep> {
    let mut open = std::collections::BTreeSet::new();
    for step in kept {
        match step {
            ScenarioStep::SnapshotCompleteSubject { view, .. } => {
                open.insert(view.clone());
            }
            ScenarioStep::ExpectCompleteSubjectUnchanged { view } => {
                open.remove(view);
            }
            _ => {}
        }
    }
    let compares = |step: &ScenarioStep, view: &ViewRef| matches!(step, ScenarioStep::ExpectCompleteSubjectUnchanged { view: other } if other == view);
    let mut answered = Vec::new();
    for (offset, step) in after.iter().enumerate() {
        match step {
            ScenarioStep::QueryView { view, .. }
                if open.contains(view)
                    && after[offset + 1..]
                        .iter()
                        .any(|later| compares(later, view)) =>
            {
                answered.push(step.clone());
            }
            ScenarioStep::ExpectCompleteSubjectUnchanged { view } if open.remove(view) => {
                answered.push(step.clone());
            }
            _ => {}
        }
    }
    answered
}

fn insert(
    ir: &EssIr,
    synthesis: &mut Synthesis,
    id: ScenarioId,
    mut scenario: ConformanceScenario,
) {
    // The cell is built from the model itself, outside the caller readings that mark every other
    // scenario: a command it sends is sent as the suite's caller, whose attributes the outcome
    // may read (`{caller: <attribute>}`, beyond10x/ess#550).
    super::caller::send_as_first(ir, &mut scenario);
    if let Err(reason) = crate::one_time_response::produce::attach(ir, &mut scenario) {
        synthesis.refusals.push(refusal(&id, &reason));
        return;
    }
    synthesis.suite.scenarios.insert(id, scenario);
}

/// The type a disclosure cell's own refusal names, which is what [`RefusalCause`] reads it by.
pub(super) const INVENTORY: &str = "one-time disclosure inventory";

fn refusal(id: &ScenarioId, detail: &str) -> Refusal {
    Refusal::about(
        id,
        RefusalCause::NoWitness(WitnessGap {
            path: format!("{id}: {detail}"),
            type_ref: INVENTORY.into(),
            reason: "the source-owned disclosure cell cannot be arranged or observed",
        }),
    )
}
