//! The specification itself, selected as the implementation under test.
//!
//! `examples/billing` and `examples/oracle-fixture` each have a committed suite and a hand-written
//! target, and both of those targets decided their command behaviour by hand. An interpreter runs
//! the same suite against the document the suite was synthesized from, which makes a specification
//! falsifiable before anybody has implemented it — see
//! `docs/design/ess-model-driven-interpretation-design-v0.1.md`.
//!
//! # Two ways to hold one
//!
//! [`Interpreted::for_model`] holds a compiled model and executes its commands through
//! [`execute`]: which outcome the input selects, the transition it takes and from which states, the
//! `sets:` writes, the events it emits with their payload mappings, whether a `wrong_state:` branch
//! refuses or accepts, and what `invariants:` require of an instance at rest. It projects declared
//! views, dispatches bindings, and observes explicit delivery facts and relative time. Facts it
//! cannot derive from the model or an explicit scenario control remain
//! [`Status::Unsupported`](crate::report::Status::Unsupported), so a scenario that needs one reports
//! an unsatisfied obligation and never a failure the interpreter caused by guessing.
//!
//! [`Interpreted::new`] holds no model. It is the seam `--target interpreted` was introduced as, and
//! it still derives nothing: every scenario comes back `unsupported`, refused at
//! [`begin_scenario`](ConformanceTarget::begin_scenario) because with no model there is no state to
//! open.
//!
//! **`Unsupported` rather than `Error`, and that distinction is what this module claims wherever it
//! refuses.** `report.rs` writes it down: `Failed` says the implementation contradicted the
//! specification, `Error` says nobody found out. A construct this interpreter does not execute yet
//! is a capability it does not have, not an execution that went wrong. It is equally not a skip: §28
//! makes an unsupported scenario fail conformance, so a refusal here never turns a scenario green.
//!
//! # Nothing is chosen here
//!
//! [`execute`] returns every outcome the model allows. The target answers only when that is exactly
//! one; where the model leaves the outcome open it refuses rather than picking, and a refusal the
//! model does not declare is answered as
//! [`SemanticCommandResult::undeclared`], never as a declared branch. An `external:` branch is taken
//! only when a scenario forced it with
//! [`configure_external_outcome`](ConformanceTarget::configure_external_outcome), and it lapses after
//! the next invocation of that command. The repeated control instead lasts for its explicit count
//! of matching invocations, including binding retries; unrelated commands do not consume it.
//!
//! # Where the current time comes from
//!
//! From nowhere, unless the caller hands the target a command clock
//! ([`Interpreted::with_command_clock`]). The target reads it once per command decision,
//! immediately before deciding against the store as it was before the command, and every guard of
//! that decision reading `now` reads that one instant. Without a clock such a guard is Unknown and
//! the command is refused as unsupported; a decision that never reaches one is answered as before.
//! [`execute_command_recorded`](ConformanceTarget::execute_command_recorded) answers the instant
//! with the result, for a recorded history (`ess-history/2`). `ess verify conform run --target
//! interpreted` hands it [`Runner::command_clock`](crate::Runner::command_clock): the instant of
//! the step being executed, which that step's `now_offset` values resolve against
//! (<https://github.com/beyond10x/ess/issues/510>).
//!
//! A view read whose filter orders a field against `now` (ess/30,
//! <https://github.com/beyond10x/ess/issues/560>) reads the same clock once, at the read, and
//! every row is filtered at that one instant. A read of any other view does not read it.
//!
//! # Where the identifiers come from
//!
//! A created instance's identity and every value the model leaves to the implementation are minted
//! from a counter the scenario's [`Store`] carries, reset by
//! [`begin_scenario`](ConformanceTarget::begin_scenario) — so two runs of one suite produce the
//! same ones, and the runner never compares one against an expected value.
//!
//! A consumer that must show the same values, or order rows it holds as a view read answers them,
//! calls [`values::mint`] and [`values::order_view_rows`]: the functions this target itself calls,
//! not a copy of them.

mod await_outcome;
mod bindings;
pub(crate) use bindings::refusal as binding_refusal;
mod command;
pub mod execute;
mod facts;
mod protected;
mod provided;
mod response;
mod setup;
pub mod steps;
pub mod values;
mod views;
pub(crate) use views::compare as rank_compare;

use std::cell::RefCell;

use ess_compiler::ir::{EssIr, ResolvedCondition};

use crate::occurrence_clock::{CommandClock, DecisionInstant};
use crate::scenario::OutcomeRef;
use crate::target::{
    ConformanceTarget, EventObservationRequest, ExternalOutcomeControl, ImplementationIdentity,
    InvocationObservationRequest, ObservedEvent, ObservedInvocation, RecordedCommandCompletion,
    RedeliveryRequest, ScenarioContext, SemanticCommandRequest, SemanticCommandResult,
    SemanticViewRequest, SemanticViewResult, TargetError,
};
use execute::{Externals, Store, Undetermined};

/// How a report names this target, and the value `--target` selects it by.
///
/// One string for both, so a reader holding a report can get back to the command that produced it.
/// That is this target's choice and not a convention of the family: `billing` reports
/// `billing-reference` and `oracle-fixture` reports `oracle-reference`, because those two name a
/// hand-written implementation while this one names nothing but the selection itself.
const IDENTITY: &str = "interpreted";

/// Why every observation is refused by the target that holds no model, in one sentence.
const NOTHING_DERIVED: &str =
    "the interpreted target derives no behaviour yet: it executes no part of the model";

/// The model, run as the implementation under test.
///
/// See the [module documentation](self) for what it derives, what it refuses and why a refusal is
/// `unsupported` rather than `error`.
#[derive(Debug, Default)]
pub struct Interpreted {
    model: Option<EssIr>,
    scenario: RefCell<Scenario>,
    clock: Option<Clock>,
    /// The rows a scenario's entity fixtures named, created before it begins
    /// ([`fixture_values`](ConformanceTarget::fixture_values)), with the scenario they are for.
    provided: RefCell<Option<(crate::scenario::ScenarioId, Store)>>,
}

/// The caller-owned command clock ([`Interpreted::with_command_clock`]).
struct Clock(Box<dyn CommandClock + Send>);

impl std::fmt::Debug for Clock {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Clock(..)")
    }
}

/// One scenario's isolated execution context (§8).
#[derive(Debug, Default)]
struct Scenario {
    store: Store,
    published: Vec<ObservedEvent>,
    sequence: u64,
    forced: Option<(OutcomeRef, std::num::NonZeroU32)>,
    issued: protected::Issued,
    projection_reads: u64,
    projection_versions: Vec<(u64, Store)>,
    /// Every attempt a binding made, with the scenario correlation it was made under: a cumulative,
    /// non-consuming history that `observe_invocations` reads without draining or filtering.
    invocations: Vec<(ess_primitives::ids::CorrelationId, ObservedInvocation)>,
    pending_bindings: std::collections::VecDeque<bindings::Delivery>,
    dispatching: bool,
    /// The instant of the scenario's first command decision, from which its time steps count
    /// periods ([`steps`]).
    step_origin: Option<ess_primitives::time::Rfc3339Instant>,
    /// How many periods each time step, by its index among the model's steps, has run.
    time_runs: std::collections::BTreeMap<usize, u64>,
    facts: facts::Facts,
    /// The answers a scenario scripted for its bindings' invocations of one command, consumed one
    /// per attempt ([`Interpreted::script_binding_port`]).
    port_script: Option<(
        crate::scenario::CommandRef,
        std::collections::VecDeque<PortAnswer>,
    )>,
}

/// One scripted answer of a command port to a binding's attempt: a test adapter control, as
/// [`configure_external_outcome`](ConformanceTarget::configure_external_outcome) is, never a
/// capability the specification claims.
///
/// The suite forces one outcome on the next invocations; a refusal-selected failure policy
/// (ess/22, beyond10x/ess#269) also owes behaviour for a sequence of different refusals within
/// one retry, and for a port failure that carries no declared outcome, which only a scripted port
/// can produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortAnswer {
    /// The invocation runs, forced to this declared `external:` outcome.
    Outcome(ess_domain::command::OutcomeName),
    /// The port fails the attempt with no declared outcome, as a transport or adapter failure
    /// does: the command does not run, and the attempt still counts.
    Untyped,
}

impl Scenario {
    fn tick(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }
}

impl Interpreted {
    /// The target `--target interpreted` selects with no model in hand: it derives nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The target that executes `model`'s commands.
    pub fn for_model(model: EssIr) -> Self {
        Self {
            model: Some(model),
            scenario: RefCell::default(),
            clock: None,
            provided: RefCell::default(),
        }
    }

    /// This target, deciding with `clock`: read exactly once per executed command decision, at
    /// its decision edge (beyond10x/ess#244, [`crate::occurrence_clock`]).
    ///
    /// Without one the target reads no clock at all, host or otherwise: a decision whose guard
    /// needs the current time is Unknown, reported as [`TargetError::Unsupported`], and every
    /// decision that does not reach such a guard is answered. A command a binding dispatches is a
    /// decision of its own, and reads the clock once too.
    #[must_use]
    pub fn with_command_clock(mut self, clock: impl CommandClock + Send + 'static) -> Self {
        self.clock = Some(Clock(Box::new(clock)));
        self
    }

    /// One command, with the instant its decision observed: the core both
    /// [`execute_command`](ConformanceTarget::execute_command) and
    /// [`execute_command_recorded`](ConformanceTarget::execute_command_recorded) run.
    ///
    /// The clock is read once, at the decision edge: after the grant, the caller and the external
    /// control are settled, immediately before the outcome is decided against the pre-outcome
    /// store. A refusal before that edge carries no instant; every answer after it, an error
    /// included, carries the one reading.
    fn command(&self, request: &SemanticCommandRequest) -> RecordedCommandCompletion {
        let mut decision_time = None;
        let answer = self.decide(request, &mut decision_time).and_then(|result| {
            self.run_steps(decision_time, &request.correlation)
                .map(|()| result)
        });
        RecordedCommandCompletion {
            answer,
            decision_time,
        }
    }

    fn decide(
        &self,
        request: &SemanticCommandRequest,
        decision_time: &mut Option<DecisionInstant>,
    ) -> Result<SemanticCommandResult, TargetError> {
        let observation = format!("invoking `{}`", request.command);
        let model = self.model(observation.clone())?;
        // The standard refusal for an actor no grant admits, before the command runs
        // (beyond10x/ess#265). A command sent as no actor is sent as the interpreter's own
        // authority: the suite sends a command no actor is granted that way.
        self.command_grant(&request.command, request.actor.as_ref())?;
        let caller =
            execute::caller::Caller::bind(model, request.actor.as_ref(), request.caller.as_ref())
                .map_err(|why| refusal(observation.clone(), &why))?;
        let mut scenario = self.scenario.borrow_mut();
        let externals = match scenario.forced.take() {
            Some((forced, remaining)) if forced.command == request.command => {
                if let Some(remaining) = std::num::NonZeroU32::new(remaining.get() - 1) {
                    scenario.forced = Some((forced.clone(), remaining));
                }
                Externals::Forced(forced.outcome.clone())
            }
            other => {
                scenario.forced = other;
                Externals::Withheld
            }
        };
        let mut responses = response::Authority::native(&scenario.issued);
        // The decision edge: one reading, immediately before the outcome is decided against the
        // store as it was before this command.
        *decision_time = self.clock.as_ref().and_then(|clock| clock.0.read());
        let mut steps = execute::responding(
            model,
            &scenario.store,
            request.command.name(),
            &execute::caller::Invocation {
                input: &request.input,
                caller: caller.as_ref(),
            },
            &externals,
            &execute::Generated::Counter,
            &mut responses,
            *decision_time,
        )
        .map_err(|why| refusal(observation.clone(), &why))?;
        if steps.len() != 1 {
            let open: Vec<String> = steps
                .iter()
                .map(|step| {
                    step.outcome
                        .as_ref()
                        .map_or_else(|| "no declared outcome".to_owned(), ToString::to_string)
                })
                .collect();
            return Err(TargetError::unsupported(
                observation,
                format!(
                    "the model leaves the outcome open between {} and the interpreter does not \
                     choose",
                    open.join(", ")
                ),
            ));
        }
        let step = steps.remove(0);
        let prepared = responses
            .finish(model, &step)
            .map_err(|why| refusal(observation, &why))?;
        drop(scenario);
        self.complete_command(&request.command, &request.correlation, step, prepared)
    }

    /// Scripts this scenario's command port for the bindings that invoke `command`: each attempt
    /// takes the next answer, and once they run out the model answers as it always does. Reset by
    /// [`begin_scenario`](ConformanceTarget::begin_scenario); a later script replaces an earlier one.
    pub fn script_binding_port(
        &self,
        command: &crate::scenario::CommandRef,
        answers: impl IntoIterator<Item = PortAnswer>,
    ) {
        self.scenario.borrow_mut().port_script =
            Some((command.clone(), answers.into_iter().collect()));
    }

    /// The model, or the refusal the seam has always answered with.
    fn model(&self, observation: impl Into<String>) -> Result<&EssIr, TargetError> {
        self.model
            .as_ref()
            .ok_or_else(|| TargetError::unsupported(observation, NOTHING_DERIVED))
    }

    /// One read of a view, sent as `reader` with the caller attributes the request carries
    /// (suite/66), or as no actor and no caller.
    fn read_view(
        &self,
        request: &SemanticViewRequest,
        reader: Option<&crate::scenario::ActorRef>,
    ) -> Result<SemanticViewResult, TargetError> {
        let observation = format!("reading `{}`", request.view);
        let model = self.model(observation.clone())?;
        let caller = execute::caller::Caller::bind(model, reader, request.caller.as_ref())
            .map_err(|why| refusal(observation.clone(), &why))?;
        let view = model
            .views()
            .get(request.view.name())
            .ok_or_else(|| TargetError::unavailable(&observation, "view is not declared"))?;
        // The read edge (ess/30, beyond10x/ess#560): one reading, for a filter that orders a field
        // against `now`, and none for any other view, so a read never moves a command's clock.
        let now = view
            .filter
            .as_ref()
            .filter(|filter| !crate::now_offset::now_compared(filter).is_empty())
            .and_then(|_| self.clock.as_ref().and_then(|clock| clock.0.read()))
            .map(DecisionInstant::instant);
        let mut scenario = self.scenario.borrow_mut();
        if view.consistency == ess_domain::view::Consistency::ReadYourWrites
            || request.consistency.token().is_some()
        {
            return views::query(model, &scenario.store, request, caller.as_ref(), now);
        }
        scenario.projection_reads = scenario.projection_reads.saturating_add(1);
        let store = scenario
            .projection_versions
            .iter()
            .rev()
            .find(|(after, _)| *after <= scenario.projection_reads)
            .map(|(_, store)| store)
            .cloned()
            .unwrap_or_default();
        views::query(model, &store, request, caller.as_ref(), now)
    }
}

/// How the target reports what [`execute`] could not determine.
fn refusal(observation: String, why: &Undetermined) -> TargetError {
    if why.is_capability_gap() {
        TargetError::unsupported(observation, why.to_string())
    } else {
        TargetError::unavailable(observation, why.to_string())
    }
}

impl ConformanceTarget for Interpreted {
    /// Taken, unless this target already decides by a clock its caller gave it: the interpreter
    /// reads it as [`with_command_clock`](Self::with_command_clock) hands it one.
    fn take_command_clock(&mut self, clock: Box<dyn CommandClock + Send>) -> bool {
        if self.clock.is_some() {
            return false;
        }
        self.clock = Some(Clock(clock));
        true
    }

    fn establish_entity(
        &self,
        request: crate::target::EntitySetupRequest,
    ) -> Result<(), TargetError> {
        self.setup_entity(request)
    }

    fn identity(&self) -> Result<ImplementationIdentity, TargetError> {
        // Answered rather than refused: §30 requires a report to name the implementation that
        // answered, whether or not it holds a model.
        Ok(ImplementationIdentity::new(
            IDENTITY,
            env!("CARGO_PKG_VERSION"),
        ))
    }

    fn begin_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.model(format!(
            "an isolated execution context for `{}`",
            scenario.scenario
        ))?;
        *self.scenario.borrow_mut() = Scenario::default();
        // The rows this scenario's entity fixtures named are held from its start, and every view
        // reads them, as upstream data an explicit setup establishes is.
        let pending = self.provided.borrow_mut().take();
        if let Some((_, store)) = pending.filter(|(id, _)| *id == scenario.scenario) {
            let mut held = self.scenario.borrow_mut();
            held.projection_versions.push((0, store.clone()));
            held.store = store;
        }
        self.scenario
            .borrow_mut()
            .facts
            .open(scenario.correlation.clone());
        Ok(())
    }

    fn fixture_values(
        &self,
        scenario: &ScenarioContext,
        contract: &crate::fixtures::Contract,
    ) -> Result<std::collections::BTreeMap<String, ess_primitives::node::Node>, TargetError> {
        self.provide_rows(scenario, contract)
    }

    fn deliver_event(
        &self,
        request: crate::target::EventDeliveryRequest,
    ) -> Result<(), TargetError> {
        self.facts_deliver(&request)
    }

    fn mark_instant(&self, request: crate::target::InstantMark) -> Result<(), TargetError> {
        self.facts_mark(request)
    }

    fn observe_elapsed(
        &self,
        request: crate::target::ElapsedObservationRequest,
    ) -> Result<crate::target::ElapsedObservation, TargetError> {
        self.facts_elapsed(&request)
    }

    fn execute_command(
        &self,
        request: SemanticCommandRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        self.command(&request).answer
    }

    fn execute_command_recorded(
        &self,
        request: SemanticCommandRequest,
    ) -> RecordedCommandCompletion {
        self.command(&request)
    }

    fn execute_command_without_input(
        &self,
        request: crate::target::AbsentInputRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        let observation = format!("invoking `{}` with no input", request.command);
        let model = self.model(&observation)?;
        self.command_grant(&request.command, request.actor.as_ref())?;
        let caller =
            execute::caller::Caller::bind(model, request.actor.as_ref(), request.caller.as_ref())
                .map_err(|why| refusal(observation.clone(), &why))?;
        let step = execute::without_input(
            model,
            &self.scenario.borrow().store,
            request.command.name(),
            caller.as_ref(),
        )
        .map_err(|why| refusal(observation, &why))?;
        self.complete_command(&request.command, &request.correlation, step, None)
    }

    fn query_view(&self, request: SemanticViewRequest) -> Result<SemanticViewResult, TargetError> {
        self.read_view(&request, None)
    }

    fn observe_events(
        &self,
        request: EventObservationRequest,
    ) -> Result<Vec<ObservedEvent>, TargetError> {
        let observation = format!("the occurrences of `{}`", request.event);
        self.model(observation)?;
        Ok(self
            .scenario
            .borrow()
            .published
            .iter()
            .filter(|event| event.event == request.event)
            .cloned()
            .collect())
    }

    fn configure_external_outcome(
        &self,
        request: ExternalOutcomeControl,
    ) -> Result<(), TargetError> {
        self.configure_external_outcome_repeatedly(request, std::num::NonZeroU32::MIN)
    }

    fn configure_external_outcome_repeatedly(
        &self,
        request: ExternalOutcomeControl,
        times: std::num::NonZeroU32,
    ) -> Result<(), TargetError> {
        let observation = format!("forcing `{}`", request.force);
        let model = self.model(observation.clone())?;
        let external = model
            .commands()
            .get(request.force.command.name())
            .and_then(|command| {
                command
                    .outcomes
                    .iter()
                    .find(|outcome| outcome.name == request.force.outcome)
            })
            .is_some_and(|outcome| {
                matches!(
                    outcome.condition,
                    ResolvedCondition::External { .. }
                        | ResolvedCondition::ExternalWhen { .. }
                        | ResolvedCondition::ExternalSubject { .. }
                )
            });
        if !external {
            return Err(TargetError::unavailable(
                observation,
                format!(
                    "`{}` is not an outcome the model declares external",
                    request.force
                ),
            ));
        }
        self.scenario.borrow_mut().forced = Some((request.force, times));
        Ok(())
    }

    fn redeliver_event(&self, request: RedeliveryRequest) -> Result<(), TargetError> {
        if self.facts_redeliver(&request)? {
            return Ok(());
        }
        let observation = format!("delivering `{}` again", request.event);
        self.model(observation.clone())?;
        let event = self
            .scenario
            .borrow()
            .published
            .iter()
            .rev()
            .find(|event| event.event == request.event)
            .cloned()
            .ok_or_else(|| {
                TargetError::unavailable(&observation, "event has not been published")
            })?;
        self.dispatch(&event, None)
    }

    fn observe_invocations(
        &self,
        request: InvocationObservationRequest,
    ) -> Result<Vec<ObservedInvocation>, TargetError> {
        let observation = format!(
            "the invocations `{}` made of `{}`",
            request.binding, request.command
        );
        self.model(observation.clone())?;
        // Every attempt under the requested correlation since it began, identical ones included:
        // the deadline bounds a wait and is no baseline, and no expected input selects here.
        Ok(self
            .scenario
            .borrow()
            .invocations
            .iter()
            .filter(|(correlation, invocation)| {
                *correlation == request.correlation
                    && invocation.binding == request.binding
                    && invocation.command == request.command
            })
            .map(|(_, invocation)| invocation.clone())
            .collect())
    }

    // A read-granted view is read only by an actor its grant names (beyond10x/ess#286).
    fn query_view_as(
        &self,
        request: SemanticViewRequest,
        reader: &crate::scenario::ActorRef,
    ) -> Result<SemanticViewResult, TargetError> {
        self.read_grant(&request.view, reader)?;
        self.read_view(&request, Some(reader))
    }

    // A read-granted view is refused to a read sent as no actor (beyond10x/ess#286).
    fn query_view_anonymous(
        &self,
        request: SemanticViewRequest,
    ) -> Result<SemanticViewResult, TargetError> {
        let model = self.model(format!("reading `{}`", request.view))?;
        if model.read_granted(request.view.name()) {
            return Err(TargetError::not_granted(None::<String>));
        }
        self.read_view(&request, None)
    }

    // Issued only when awaited: see [`await_outcome`] (beyond10x/ess#542).
    fn await_outcome(
        &self,
        request: crate::target::AwaitRequest,
    ) -> Result<crate::target::AwaitAnswer, TargetError> {
        self.await_system_outcome(&request)
    }

    fn end_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.model(format!(
            "closing the execution context of `{}`",
            scenario.scenario
        ))?;
        *self.scenario.borrow_mut() = Scenario::default();
        Ok(())
    }
}
