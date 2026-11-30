//! What an implementation offers so that a suite can be run against it.
//!
//! Design §7. A [`ConformanceTarget`] is the only thing a runner talks to, and the whole value of
//! the interface is what it refuses to contain. Every method below answers a question some ESS
//! construct asks; nothing below answers a question only a test would ask.
//!
//! # Every method traces to a declared ESS concept
//!
//! | method | the construct that obliges it | the step that reaches it |
//! |---|---|---|
//! | [`identity`](ConformanceTarget::identity) | none — it names the implementation under test, which a report needs (§30) and a specification never mentions | — |
//! | [`fixture_values`](ConformanceTarget::fixture_values) | explicit typed fixture declarations, independently resolved before scenario activity | [`ResolveFixtures`](crate::scenario::ScenarioStep::ResolveFixtures) |
//! | [`begin_scenario`](ConformanceTarget::begin_scenario) / [`end_scenario`](ConformanceTarget::end_scenario) | scenario isolation (§8): observations from one scenario may not satisfy another | every scenario |
//! | [`execute_command`](ConformanceTarget::execute_command) | `commands:`, their `outcomes:`, the `error:` a branch declares and what it `emits:` | [`ExecuteCommand`](crate::scenario::ScenarioStep::ExecuteCommand) |
//! | [`execute_command_recorded`](ConformanceTarget::execute_command_recorded) | a command guard reading `now`: the one instant its decision observed, which an `ess-history/2` operation records | a recorded concurrent history ([`crate::record`], [`crate::sessions`]) |
//! | [`query_view`](ConformanceTarget::query_view) | `views:` and their `consistency:` | [`QueryView`](crate::scenario::ScenarioStep::QueryView), [`EventuallyView`](crate::scenario::ScenarioStep::EventuallyView) |
//! | [`observe_events`](ConformanceTarget::observe_events) | `events:` a component `publishes:`, observed away from the command that caused them | [`EventuallyEvent`](crate::scenario::ScenarioStep::EventuallyEvent) |
//! | [`configure_external_outcome`](ConformanceTarget::configure_external_outcome) | an outcome declared `external:` (§12) | [`ConfigureExternalOutcome`](crate::scenario::ScenarioStep::ConfigureExternalOutcome) |
//! | [`redeliver_event`](ConformanceTarget::redeliver_event) | a binding's `delivery: at_least_once` (§17) — and *only* that word: an `at_most_once` binding synthesises no redelivery and reaches this method never | [`RedeliverEvent`](crate::scenario::ScenarioStep::RedeliverEvent) |
//! | [`deliver_event`](ConformanceTarget::deliver_event) | a binding's `when.context_fields` (ess/18): an event an external channel delivers, with the context that channel binds | [`DeliverEvent`](crate::scenario::ScenarioStep::DeliverEvent) |
//! | [`observe_invocations`](ConformanceTarget::observe_invocations) | a binding's `mapping:` (§16) | [`ExpectInvocation`](crate::scenario::ScenarioStep::ExpectInvocation), [`ExpectEveryInvocation`](crate::scenario::ScenarioStep::ExpectEveryInvocation) |
//! | [`mark_instant`](ConformanceTarget::mark_instant) | none — it names the instant a duration claim is measured from, which the suite may not invent | [`MarkInstant`](crate::scenario::ScenarioStep::MarkInstant) |
//! | [`observe_elapsed`](ConformanceTarget::observe_elapsed) | a timer, a wrap-up window, a TTL: a length of time the system's own behaviour turns on | [`ExpectNotBefore`](crate::scenario::ScenarioStep::ExpectNotBefore), [`ExpectWithin`](crate::scenario::ScenarioStep::ExpectWithin), [`ExpectQuiet`](crate::scenario::ScenarioStep::ExpectQuiet) |
//! | [`scan_view`](ConformanceTarget::scan_view) | a view's `order_by:` read one row at a time: whether a consumer can stop the producer | [`ExpectHalt`](crate::scenario::ScenarioStep::ExpectHalt), [`EventuallyHalt`](crate::scenario::ScenarioStep::EventuallyHalt) |
//! | [`await_outcome`](ConformanceTarget::await_outcome) | an actor declared `system: true`: a command the system issues itself, which no caller can invoke (ess/27, beyond10x/ess#542) | [`AwaitOutcome`](crate::scenario::ScenarioStep::AwaitOutcome), [`ExpectNotIssued`](crate::scenario::ScenarioStep::ExpectNotIssued) |
//!
//! Seven of these methods are §7's. The others were added because a step in the closed
//! vocabulary could not otherwise be executed at all, and each is argued on its own method. None is
//! a shortcut past a semantic: `redeliver_event` is the only way to perform the claim the word
//! `at_least_once` makes, `observe_invocations` is the one §16 explicitly refuses to require, the
//! two before `scan_view` are what a duration claim needs from a system that owns its own clock,
//! and `scan_view` is the only place an implementation's own iteration is observable at all. Those
//! optional capabilities have a default body that answers [`TargetError::Unsupported`], which is what
//! keeps a target written against the earlier interface compiling — and what stops it being read as
//! agreeing with a claim it never checked.
//!
//! # What is deliberately absent
//!
//! No clock, no seed, no id source — §7 says so and §37 says why: the runner owns every source of
//! variation and hands it to the target. A target that needs a correlation id or a deadline is
//! **given** one in the request.
//!
//! Explicit fixture values are the versioned exception for a deployed resource whose identity or
//! canonical input was assigned outside the runner. The source declares each key and its type;
//! [`fixture_values`](ConformanceTarget::fixture_values) supplies only pre-execution data, never a
//! result-dependent expectation or an outcome. The runner validates and copies the complete result
//! before opening the scenario. Provisioning and cleanup remain the provider's responsibility.
//!
//! [`observe_elapsed`](ConformanceTarget::observe_elapsed) does not put a clock here, and the
//! distinction is worth stating because it looks like one. The runner still reads no clock of the
//! target's and sets none: it hands over a *length* the specification stated and receives a
//! *measurement* the target stands behind. Which clock produced the measurement — a wall clock
//! waited on, a logical clock advanced — is the one thing the interface deliberately does not ask,
//! because requiring either would exclude half the systems that have a timer worth testing.
//!
//! [`scan_view`](ConformanceTarget::scan_view) does not put an assertion here either, and it is the
//! method most at risk of looking like one. It returns two numbers and a flag about the target's own
//! read — how many rows the ordered source produced, and whether the consumer's stop is what ended
//! the iteration — and decides nothing. Whether that is the halt the scenario claimed is compared
//! against `after` by the runner, which is the only party holding the suite.
//!
//! And no assertion. There is no `assert_the_binding_worked`, no `tell_me_whether_escalation_happened`
//! and no `reset_for_test` beyond the isolation §8 requires. A target reports what it observed; the
//! runner decides whether the specification is satisfied. The moment a method answers a *question the
//! suite is supposed to ask*, the suite has stopped checking the implementation and started asking it
//! for its own verdict.
//!
//! # Synchronous, and that is open decision D2 taken
//!
//! §27 writes the trait `async` and records that nothing in this workspace can drive one:
//! `aep_contract::testing::block_on` polls a future with a no-op waker and panics after a million
//! polls, which is right for a backend whose futures are ready immediately and wrong for a target
//! that really yields. The options were a synchronous runner, a new executor dependency, or pushing
//! the executor onto adopters. This takes the first, which §27 lists as the default: no new
//! dependency, and a transport target blocks internally — which §15 already asks of it, because
//! waiting is the target's job.

use std::collections::BTreeMap;
use std::fmt;

use ess_primitives::consistency::{ConsistencyToken, QueryConsistency};
use ess_primitives::ids::CorrelationId;
use ess_primitives::node::Node;
use ess_primitives::time::Timestamp;

use crate::scenario::{
    BindingRef, CommandRef, Elapsed, ErrorRef, EventRef, InstantName, OutcomeRef, ScenarioId,
    ViewRef,
};

// ---- the trait -------------------------------------------------------------------------------

/// An implementation a conformance suite can be run against.
///
/// See the [module documentation](self) for why it has exactly these methods and no assertion among
/// them.
///
/// Retained-result observations require a lossless adapter from actual handler values. In
/// particular, construct Integer nodes from the actual `i64` using
/// [`Number::from`](ess_primitives::facts::Number::from), without an intermediate `f64`.
/// A JSON adapter must establish exact Integer decoding or return
/// [`TargetError::Unsupported`]; generic JSON-to-Node parsing is not an exactness certificate.
pub trait ConformanceTarget {
    /// Supply independently provisioned values before `BeginScenario` or any command.
    ///
    /// The provider owns provisioning and cleanup. It returns values, never expectations read
    /// from the tested implementation's post-state. The runtime validates and freezes its answer.
    fn fixture_values(
        &self,
        _scenario: &ScenarioContext,
        _contract: &crate::fixtures::Contract,
    ) -> Result<BTreeMap<String, Node>, TargetError> {
        Err(TargetError::unsupported(
            "fixture values",
            "no pre-execution fixture provider",
        ))
    }
    /// Bind and re-admit the declared host authority, then activate the actual periodic loop.
    /// Named types, nested values and invariants must match this host's authoritative contract.
    fn open_periodic(
        &self,
        _request: crate::periodic::Open,
    ) -> Result<crate::periodic::Opened, TargetError> {
        Err(TargetError::unsupported(
            "PeriodicHostAuthority",
            "target has no bound typed periodic host fixture",
        ))
    }
    /// Hold and settle target time while capturing every actual cause-scoped invocation.
    fn observe_periodic(
        &self,
        _request: crate::periodic::Observe,
    ) -> Result<crate::periodic::Observation, TargetError> {
        Err(TargetError::unsupported(
            "PeriodicObservation",
            "target cannot establish complete timer causation in a held window",
        ))
    }
    /// Acknowledge actual poll-loop and in-flight-work quiescence before returning.
    fn close_periodic(
        &self,
        _scope: crate::periodic::Scope,
    ) -> Result<crate::periodic::Closed, TargetError> {
        Err(TargetError::unsupported(
            "PeriodicStopAcknowledgement",
            "target cannot acknowledge actual periodic quiescence",
        ))
    }

    /// Observe source/epoch/formatter facts for an existing occurrence after checking its actual
    /// declared reading contract. Return facts, never normalized values or the expected verdict.
    fn observe_clock_reading(
        &self,
        _request: crate::reading::ReadingObservationRequest,
    ) -> Result<ess_domain::reading::ReadingEvidence, TargetError> {
        Err(TargetError::unsupported(
            "clock reading",
            "occurrence-scoped clock evidence unavailable",
        ))
    }
    /// Validate and establish actual upstream-owned state in the current isolated scenario.
    ///
    /// Validate identity, fields, state and invariants against the declared model; standalone suite
    /// JSON is not a certificate. Success guarantees durable, read-visible state for subsequent
    /// queries. Do not invent commands, events or history. Inability to validate or establish the
    /// state is Unsupported, never an acknowledgement.
    fn establish_entity(&self, _request: EntitySetupRequest) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            "entity setup",
            "target cannot validate and establish fixture state",
        ))
    }
    /// Which implementation this is, for the report that becomes evidence (§30).
    fn identity(&self) -> Result<ImplementationIdentity, TargetError>;

    /// Opens an isolated execution context for one scenario (§8).
    ///
    /// *How* is the target's business — a fresh in-memory runtime, a transaction, a tenant, a
    /// temporary schema. The interface requires only that observations made in one scenario cannot
    /// satisfy another.
    fn begin_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError>;

    /// Invokes a command and reports what the specification says is observable of it (§9).
    fn execute_command(
        &self,
        request: SemanticCommandRequest,
    ) -> Result<SemanticCommandResult, TargetError>;

    /// [`execute_command`](Self::execute_command), with the decision instant the command edge
    /// observed: the typed receipt a recorder writes into an `ess-history/2` operation
    /// (beyond10x/ess#244, [`crate::occurrence_clock`]).
    ///
    /// The default calls [`execute_command`](Self::execute_command) exactly once and wraps its
    /// answer, errors included, with no time. A target that reads a command clock overrides this
    /// through the same command core its ordinary method runs, and never as execute-then-read-clock:
    /// the instant is the one the decision used. An error after the decision edge keeps that instant;
    /// an error before it, and a retained answer delivered again, carry none.
    fn execute_command_recorded(
        &self,
        request: SemanticCommandRequest,
    ) -> RecordedCommandCompletion {
        RecordedCommandCompletion {
            answer: self.execute_command(request),
            decision_time: None,
        }
    }

    /// Invokes a command with no input at all — an absent request body, not `{}` — and reports
    /// what is observable of it (suite/26, `input_absent:`; beyond10x/ess#170).
    ///
    /// A method of its own rather than [`execute_command`](Self::execute_command) with an empty
    /// input, because an implementation may answer the two differently and the scenario says which
    /// it sends. Its default body answers [`TargetError::Unsupported`]: a target that cannot send a
    /// request without input reports the one scenario that needs it `unsupported`, never passed.
    fn execute_command_without_input(
        &self,
        request: AbsentInputRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        Err(TargetError::unsupported(
            format!("invoking `{}` with no input", request.command),
            "this target cannot send a command without an input document",
        ))
    }

    /// Reads a view, no fresher than the request demands (§14).
    fn query_view(&self, request: SemanticViewRequest) -> Result<SemanticViewResult, TargetError>;

    /// Reads a view as `reader`, the actor a [`ReadAs`](crate::scenario::ScenarioStep::ReadAs)
    /// step named (beyond10x/ess#286).
    ///
    /// A view some actor's `may:` names is read-granted: a target answers it only to an actor the
    /// grant names, and answers anyone else [`TargetError::NotGranted`] naming `reader` before
    /// reading anything. A view no actor names is open, read as [`query_view`](Self::query_view)
    /// reads it. The runner calls this only after a `ReadAs` step; every other read stays
    /// [`query_view`](Self::query_view).
    ///
    /// The default body reads as [`query_view`](Self::query_view) does, whoever `reader` is: a
    /// target written before this method existed keeps compiling, and serves every read it is sent
    /// — so a suite's `<view>/grant/read/denied` scenario fails it, which is the finding.
    fn query_view_as(
        &self,
        request: SemanticViewRequest,
        reader: &crate::scenario::ActorRef,
    ) -> Result<SemanticViewResult, TargetError> {
        let _ = reader;
        self.query_view(request)
    }

    /// Reads a view as no actor at all, an unauthenticated request, after a
    /// [`ReadAs`](crate::scenario::ScenarioStep::ReadAs) step naming none (beyond10x/ess#286).
    ///
    /// A view some actor's `may:` names is refused to such a read with
    /// [`TargetError::NotGranted`] naming no actor; a view no actor names is open. Not
    /// [`query_view`](Self::query_view), which is the harness reading on its own authority to
    /// check what a command did. The default body reads as `query_view` does, so a target that
    /// cannot send a read unauthenticated serves it and fails the `<view>/grant/read/denied`
    /// scenario that requires its refusal.
    fn query_view_anonymous(
        &self,
        request: SemanticViewRequest,
    ) -> Result<SemanticViewResult, TargetError> {
        self.query_view(request)
    }

    /// Reports the occurrences of an event this context has published (§13).
    ///
    /// The request carries a deadline. §15 puts the waiting here, in the only layer that knows what
    /// it is waiting for: return when the answer is available or when the deadline has passed, and
    /// never make the caller sleep.
    fn observe_events(
        &self,
        request: EventObservationRequest,
    ) -> Result<Vec<ObservedEvent>, TargetError>;

    /// Forces the next answer of an outcome the input cannot decide (§12).
    ///
    /// A test adapter control, not a runtime capability the specification claims: no predicate over
    /// a recipient and a template says whether a provider will accept the mail, so the answer is
    /// injected rather than constructed. It applies to the **next** invocation of that command and
    /// then lapses, because that is what the step says.
    fn configure_external_outcome(
        &self,
        request: ExternalOutcomeControl,
    ) -> Result<(), TargetError>;

    /// Forces the answer of an outcome the input cannot decide on the next `times` invocations of
    /// its command (suite/26, [`crate::bounded_retry`]).
    ///
    /// What a bounded retry is witnessed by: every attempt it makes fails with a retried refusal,
    /// and the suite counts the attempts. Forcing only the first would let the second succeed.
    /// Like [`configure_external_outcome`](Self::configure_external_outcome), a test adapter
    /// control, and it lapses after `times` invocations.
    ///
    /// The default answers [`TargetError::Unsupported`], so a target written before the control
    /// existed reports that one scenario `unsupported` rather than passing it on one failure.
    fn configure_external_outcome_repeatedly(
        &self,
        request: ExternalOutcomeControl,
        times: std::num::NonZeroU32,
    ) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            format!(
                "forcing `{}` on the next {times} invocations",
                request.force
            ),
            "this target forces an external outcome on the next invocation only",
        ))
    }

    /// Delivers an event this context has already published to its bindings a second time (§17).
    ///
    /// The eighth method, and §7's seven cannot express it. `delivery: at_least_once` is precisely
    /// the claim that a transport may deliver one occurrence more than once and the handler
    /// survives it; a suite that never delivers twice never tests the only thing that word says.
    /// Re-running the upstream command instead would test something else — two commands are two
    /// occurrences, which every implementation handles by handling each once.
    ///
    /// **`delivery: at_most_once` obliges nothing here.** That word says the opposite — one
    /// attempt, and nothing delivers it again — so synthesis emits no
    /// [`RedeliverEvent`](crate::scenario::ScenarioStep::RedeliverEvent) for such a binding
    /// ([`BindingGap::DeliverySingleAttempt`](crate::synthesize::BindingGap::DeliverySingleAttempt))
    /// and this method is never reached for it. A system all of whose bindings deliver at most once
    /// therefore owes this method nothing at all, and it has no default body because a system with
    /// one `at_least_once` binding owes it everything.
    fn redeliver_event(&self, request: RedeliveryRequest) -> Result<(), TargetError>;

    /// Delivers one occurrence of an event from an external channel, with the delivery context
    /// that channel binds, to the bindings that react to it (ess/18, beyond10x/ess#195).
    ///
    /// What `when.context_fields` obliges. The event is one nothing in the specification publishes
    /// — a context is admitted only for such an event — so no command the suite runs can make it
    /// happen, and the suite delivers it itself: `payload` is the occurrence's fields and `context`
    /// the values the channel named by `authority` binds, each already checked against its
    /// declared type. Bind them exactly as a real channel would, and make the invocation read the
    /// context from here and never from the payload. A later
    /// [`redeliver_event`](Self::redeliver_event) of the event repeats the most recent occurrence
    /// delivered here, with **that** occurrence's context.
    ///
    /// Optional, and the default body says so: a target that has no external channel to deliver
    /// on answers [`TargetError::Unsupported`], and each scenario that needs it is recorded
    /// `unsupported` with the target's reason — never passed.
    fn deliver_event(&self, request: EventDeliveryRequest) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            format!(
                "delivering `{}` from the external channel `{}` with its context",
                request.event, request.authority
            ),
            "this target cannot deliver an event from an external channel with its delivery \
             context",
        ))
    }

    /// Reports the command invocations a binding made (§16).
    ///
    /// The ninth method, and the one §16 warns about: command tracing "may be additional evidence,
    /// but it should not become a requirement for every implementation". So it has a default body
    /// that answers [`TargetError::Unsupported`], and a target that cannot see its own bindings'
    /// invocations still compiles and reports `unsupported` for every scenario that asks — never a
    /// pass. A flow or a delivery whose suite asks only for effects is still proved without it.
    /// The mapping, an exact retry count, `drop`'s one attempt and no retry, and a conditional
    /// binding's zero invocations are claims about attempts, and nothing else observes an attempt:
    /// a refused one publishes no event (`docs/design/binding-arrangement-and-drop.md`).
    ///
    /// # What the answer is
    ///
    /// A cumulative, non-consuming snapshot of **every** attempt `binding` made of `command` under
    /// `correlation` since that correlation began — recorded at the dispatcher-to-command boundary,
    /// before the command answers, so a refused attempt is one. Repeated calls and later steps see
    /// earlier attempts again, identical repeated inputs included. The target does not filter by
    /// expected input or by success, deduplicate, drain its log, start a new history at a new
    /// `deadline` (which bounds a wait and is no baseline), or mix in another correlation's
    /// attempts. A target that cannot keep that promise answers [`TargetError::Unsupported`].
    ///
    /// The mapping check was the reason it exists: a swapped mapping is the one clause of a binding
    /// that is silently wrong — `recipient: event.contact` and `recipient: event.alternate_contact`
    /// are the same shape, the same types and two different systems.
    fn observe_invocations(
        &self,
        request: InvocationObservationRequest,
    ) -> Result<Vec<ObservedInvocation>, TargetError> {
        Err(TargetError::unsupported(
            format!(
                "the invocations `{}` made of `{}`",
                request.binding, request.command
            ),
            "this target does not expose the commands its bindings invoke",
        ))
    }

    /// Records the instant this scenario has reached, under a name a later claim measures from.
    ///
    /// The tenth method, and the first of the two an elapsed-time claim needs. It is not an
    /// assertion and cannot fail an implementation: marking is *arranging*, exactly as
    /// [`CaptureInstance`](crate::scenario::ScenarioStep::MarkInstant)'s sibling is, and a target
    /// that cannot mark reports the scenario `unsupported` rather than wrong.
    ///
    /// Its default body says so. A target implementing the nine that came before it keeps compiling
    /// and keeps meaning what it meant; what it cannot do is silently agree with a claim about time.
    fn mark_instant(&self, request: InstantMark) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            format!("marking the instant `{}`", request.instant),
            "this target keeps no clock a scenario can measure from",
        ))
    }

    /// Decides the **next** command this scenario executes, and only that one, at `request.instant`
    /// rather than at the target's own `now` (beyond10x/ess#586,
    /// `docs/design/current-time-guards.md`).
    ///
    /// The one way a suite can place a value *on* a `now` boundary: `expiry < now` and its `<=`
    /// mutant differ only when `expiry` equals the instant the command is decided at. Arranging,
    /// not asserting. The default body answers [`TargetError::Unsupported`] with the observation
    /// `hold_now`, so a target written before it keeps compiling and every scenario that needs it
    /// is reported `unsupported`. A synthesized held scenario so reported does not fail the run
    /// ([`ConformanceReport::verdict`](crate::ConformanceReport::verdict)). A target deciding by
    /// the runner's [command clock](crate::Runner::command_clock) is never asked: the runner holds
    /// that clock itself.
    fn hold_now(&self, _request: NowHold) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            "hold_now",
            "this target cannot decide a command at an instant the suite names",
        ))
    }

    /// Offers this target `clock`, the [command clock](crate::Runner::command_clock) of the runner
    /// about to run it, and answers whether it now decides by it.
    ///
    /// For a caller that makes the target and the runner apart, as the mutation audit does
    /// (`story:mutate-interpreted-synthesized-scenarios-run-on-the-scenario-clock`): a target that
    /// takes it is run on the scenario clock
    /// ([`scenario_clock_runner`](crate::now_offset::scenario_clock_runner)), as `ess verify
    /// conform run --target interpreted` runs one, and a target that declines on the runner it
    /// would have had. The default body declines, so a target with a clock of its own, or none,
    /// keeps it and runs as before.
    fn take_command_clock(
        &mut self,
        _clock: Box<dyn crate::occurrence_clock::CommandClock + Send>,
    ) -> bool {
        false
    }

    /// Lets a window close and reports what its clock read, and what it published on the way.
    ///
    /// The eleventh method, and the one the whole elapsed-time feature rests on. §7's rule holds
    /// here as everywhere: this reports an **observation**, never a verdict. The target says how
    /// much time passed and how many times the watched event appeared; whether that satisfies
    /// *within*, *not before* or *not within N of X* is the runner's decision, made against the
    /// suite.
    ///
    /// # The three clocks, and why the interface names none of them
    ///
    /// A duration claim can be checked three ways, and each is wrong as a *requirement*. Waiting on
    /// a wall clock is real and makes every suite slow and flaky. Advancing a logical clock is
    /// deterministic and most systems have none to advance. Reporting an elapsed measurement after
    /// the fact is honest and, on its own, cannot make the twenty seconds of an experiment
    /// actually happen.
    ///
    /// So the interface asks for the third and permits the first two to produce it. `hold` says how
    /// much of the window must have closed *before you answer*, and how the target gets there is its
    /// own business: an end-to-end target sleeps, an in-memory target advances a clock it owns and
    /// returns immediately, and both answer the same question truthfully. What no target may do is
    /// stay silent and be read as agreeing — the default body below is
    /// [`TargetError::Unsupported`], the runner records `unsupported`, and §28 makes an
    /// `unsupported` scenario fail conformance. A window nobody held is never a window that passed.
    fn observe_elapsed(
        &self,
        request: ElapsedObservationRequest,
    ) -> Result<ElapsedObservation, TargetError> {
        Err(TargetError::unsupported(
            format!(
                "letting {} pass since the instant `{}`",
                request.hold, request.instant
            ),
            "this target cannot make time pass or say how much has",
        ))
    }

    /// Reads a view in its declared order, one row at a time, and stops when told to.
    ///
    /// The twelfth method, and the only one that asks an implementation about its own iteration.
    /// Every other read in this interface answers *what does this view hold*; this one answers *what
    /// happened while you were producing it*, which is a different question and the only one that
    /// can distinguish two systems returning identical rows.
    ///
    /// # What the target does, and what it reports
    ///
    /// Read `view` in the order it declares, hand rows to a consumer that accepts
    /// [`stop_after`](OrderedScanRequest::stop_after) of them and then says stop, and report:
    ///
    /// * [`produced`](OrderedScan::produced) — how many rows the **ordered source** yielded. Not how
    ///   many the consumer accepted, which is `stop_after` by construction and would make every
    ///   target answer the claim correctly. An implementation whose ordered read materialises the
    ///   whole listing produced all of it, and saying so is the honest answer.
    /// * [`halted`](OrderedScan::halted) — whether the iteration ended because the consumer said
    ///   stop, rather than because the source ran out.
    ///
    /// Both are observations about the target's own control flow, and neither is a verdict. The
    /// runner decides, and it requires both: a source holding exactly `stop_after` rows produces
    /// `stop_after` and ends because it is empty, which is not a halt.
    ///
    /// # Why an adopter can supply this
    ///
    /// Because the callback shape is the ordinary one every ordered collection already has. A
    /// visitor that returns "keep going" or "stop" is what `ScanOrdered`, `try_for_each`,
    /// `ControlFlow` and a `for` loop with a `break` all are; the target counts its own invocations
    /// and records which branch ended the loop. Nothing here asks for instrumentation, a profiler or
    /// a hook into a query planner, and a target whose only ordered read is "give me a `Vec`"
    /// answers `produced = rows.len()` and `halted = false` truthfully — which is a red scenario,
    /// and it is the finding.
    ///
    /// # A target that cannot answer says so
    ///
    /// The default body is [`TargetError::Unsupported`], for the same reason
    /// [`observe_elapsed`](Self::observe_elapsed)'s is. A target written before this method existed
    /// keeps compiling and keeps meaning what it meant; what it cannot do is stay quiet and be read
    /// as agreeing. The runner records `unsupported`, and §28 makes an `unsupported` scenario fail
    /// conformance. A scan nobody stopped is never a scan that halted.
    fn scan_view(&self, request: OrderedScanRequest) -> Result<OrderedScan, TargetError> {
        Err(TargetError::unsupported(
            format!(
                "reading `{}` one row at a time and stopping after {}",
                request.view, request.stop_after
            ),
            "this target cannot read a view a row at a time, so it cannot say whether a consumer \
             stopped the producer or merely stopped looking",
        ))
    }

    /// [`scan_view`](Self::scan_view), read as `reader`, the actor a
    /// [`ReadAs`](crate::scenario::ScenarioStep::ReadAs) step named (beyond10x/ess#286), as
    /// [`query_view_as`](Self::query_view_as) reads. The default body scans as
    /// [`scan_view`](Self::scan_view) does, whoever `reader` is.
    fn scan_view_as(
        &self,
        request: OrderedScanRequest,
        reader: &crate::scenario::ActorRef,
    ) -> Result<OrderedScan, TargetError> {
        let _ = reader;
        self.scan_view(request)
    }

    /// [`scan_view`](Self::scan_view), read as no actor, as
    /// [`query_view_anonymous`](Self::query_view_anonymous) reads (beyond10x/ess#286).
    fn scan_view_anonymous(&self, request: OrderedScanRequest) -> Result<OrderedScan, TargetError> {
        self.scan_view(request)
    }

    /// Reports the outcome the system itself reached for a command it issues, on one instance,
    /// within a bound (ess/27, beyond10x/ess#542, `docs/design/system-issued-commands.md`).
    ///
    /// A command every grant of which is the system is never invoked by the runner: no caller can
    /// be the system. The target answers what its system did on
    /// [`instance`](AwaitRequest::instance) after the scenario's preceding steps — the outcome it
    /// reached, with the input it issued the command with and what it published; or that nothing
    /// was reached; or that it cannot say.
    ///
    /// # The hold
    ///
    /// A target that implements this does not let its system take the step on a scenario's records
    /// until the runner awaits it — a controlled scheduler or a tick the target drives. It is a test
    /// adapter control, as [`configure_external_outcome`](Self::configure_external_outcome) is. A
    /// target that cannot hold its system answers unsupported: a step taken early satisfies no
    /// await, and a state the system leaves on its own would be read after it had already left it.
    ///
    /// # The bound
    ///
    /// With [`within`](AwaitRequest::within), report the reading of the target's own clock, as
    /// [`observe_elapsed`](Self::observe_elapsed) does: a reached outcome no later than `within`,
    /// or nothing reached once at least `within` has passed. Without it, return when the step is
    /// taken or when [`deadline`](AwaitRequest::deadline) has passed; the runner asks again while
    /// its own deadline has not.
    ///
    /// The default answers [`TargetError::Unsupported`], so a target written before the capability
    /// keeps compiling and reports each await scenario unsupported, never passed.
    fn await_outcome(&self, request: AwaitRequest) -> Result<AwaitAnswer, TargetError> {
        Err(TargetError::unsupported(
            format!("awaiting `{}` on an instance", request.command),
            "this target cannot observe, or hold, a step its system takes itself",
        ))
    }

    /// Closes the scenario's execution context (§8).
    fn end_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError>;
}

// ---- identity and context --------------------------------------------------------------------

/// Which implementation was under test.
///
/// A conformance verdict is a claim about one implementation against one specification, and a report
/// that cannot name the implementation attests nothing. The specification's half of that identity is
/// [`SuiteProvenance`](crate::scenario::SuiteProvenance), which the suite already carries.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct ImplementationIdentity {
    /// What the implementation is called.
    pub name: String,
    /// Which build of it answered.
    pub version: String,
}

impl ImplementationIdentity {
    /// Names an implementation and the build that ran.
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
        }
    }
}

impl fmt::Display for ImplementationIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.version)
    }
}

/// Actual entity fixture state to validate and establish in the isolated target.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EntitySetupRequest {
    /// Declared entity contract the adapter must enforce.
    pub entity: crate::scenario::EntityRef,
    /// Literal identity value.
    pub identity: Node,
    /// Complete typed fields, preserving absent Optional fields and present nulls.
    pub fields: std::collections::BTreeMap<String, Node>,
    /// Declared lifecycle state, without invented history.
    pub state: ess_domain::entity::StateName,
    /// Current isolated scenario correlation.
    pub correlation: CorrelationId,
}

/// The isolated execution context one scenario runs in (§8).
///
/// Both fields come from the runner. The correlation id is minted by the runner's id source rather
/// than by the target, which is §37's rule and the reason two runs of one suite can be compared: an
/// id the target invented would differ between runs for no semantic reason.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScenarioContext {
    /// Which scenario.
    pub scenario: ScenarioId,
    /// The activity every request in this scenario belongs to.
    pub correlation: CorrelationId,
}

impl ScenarioContext {
    /// A context for one scenario.
    pub fn new(scenario: ScenarioId, correlation: CorrelationId) -> Self {
        Self {
            scenario,
            correlation,
        }
    }
}

/// The instant after which a bounded observation may give up.
///
/// Minted by the runner from its clock and its configured budget, and handed to the target so that
/// the *waiting* happens where §15 puts it. It is not a duration to sleep for: a target that can
/// answer immediately answers immediately, and one that cannot returns what it has when this instant
/// has passed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct Deadline(Timestamp);

impl Deadline {
    /// A deadline at `at`.
    pub fn at(at: Timestamp) -> Self {
        Self(at)
    }

    /// The instant it expires.
    pub fn instant(self) -> Timestamp {
        self.0
    }

    /// `true` when `now` is at or past it.
    pub fn has_passed(self, now: Timestamp) -> bool {
        now >= self.0
    }
}

impl fmt::Display for Deadline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

// ---- commands --------------------------------------------------------------------------------

/// A command to invoke, as the specification names it (§9).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SemanticCommandRequest {
    /// Which command.
    pub command: CommandRef,
    /// As whom, where the specification grants commands to actors.
    pub actor: Option<crate::scenario::ActorRef>,
    /// The attributes of the caller to send it as, where its actor declares any (suite/26,
    /// ess/16, [`crate::caller_values`]); `None` otherwise.
    ///
    /// The target sends the command authenticated as a caller carrying exactly these values —
    /// the account, the agent — because the command reads them from the credential and not from
    /// the input. A target that cannot authenticate as the caller named here answers
    /// [`TargetError::unsupported`], never the command sent as someone else.
    pub caller: Option<BTreeMap<String, Node>>,
    /// The input, by declared field name, with every reference already resolved by the runner.
    pub input: BTreeMap<String, Node>,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

/// One command's answer and the instant its decision observed, from the command edge to the
/// recorder (beyond10x/ess#244, [`ConformanceTarget::execute_command_recorded`]).
///
/// An in-process value, not a serialized result envelope: only an `ess-history/2` operation's
/// `decision_time` persists the instant. `decision_time` is `None` where no decision was observed —
/// a command refused before its decision edge, a retained answer delivered again, a target with no
/// clock — and never an inferred epoch. An `Err` answer may carry `Some`: the command decided, and
/// its answer was lost after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCommandCompletion {
    /// What the command answered, or why it did not.
    pub answer: Result<SemanticCommandResult, TargetError>,
    /// The instant the decision used, where one was observed.
    pub decision_time: Option<crate::occurrence_clock::DecisionInstant>,
}

/// A command to invoke with no input document at all (suite/26, `input_absent:`).
///
/// [`SemanticCommandRequest`] without its `input`, rather than that type with an empty map: an
/// empty map is `{}`, which is the other request.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AbsentInputRequest {
    /// Which command.
    pub command: CommandRef,
    /// As whom, where the specification grants commands to actors.
    pub actor: Option<crate::scenario::ActorRef>,
    /// The attributes of the caller to send it as, as [`SemanticCommandRequest::caller`].
    pub caller: Option<BTreeMap<String, Node>>,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

/// What a command invocation is observable as (§9).
///
/// Not implementation internals: a branch, the declared error it carries, a consistency token and
/// the events the command itself published.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SemanticCommandResult {
    /// The declared branch the command took.
    ///
    /// # `None` is a finding about the specification, not an escape hatch
    ///
    /// §19 makes the *absence* of a transition semantics: `CancelInvoice` must not move a `Paid`
    /// invoice. It then says "the exact rejection mechanism must come from the declared
    /// command/error semantics", and the model can now supply one: a command declares a
    /// [`wrong_state:`](ess_domain::command::OutcomeCondition::WrongState) branch naming the error
    /// it reports when its subject is somewhere none of its moves start from. Both examples do, so
    /// a target answers that branch rather than nothing, and the illegal-move scenarios require it
    /// by name.
    ///
    /// `None` remains, for the refusals **no** declared branch covers — a command issued against an
    /// instance the target has never seen, which is a different question the specification does not
    /// ask. A target that refuses for a reason its specification does not model answers `None`, and
    /// the scenarios assert only what the specification does say. `None` is not a way past an
    /// assertion — [`ExpectOutcome`](crate::scenario::ScenarioStep::ExpectOutcome) fails against it,
    /// naming that no declared outcome was reached — and it is not a [`TargetError`], because a
    /// lifecycle refusal is correct behaviour rather than an adapter failure.
    pub outcome: Option<OutcomeRef>,
    /// The declared error the branch carries, where it declares one.
    pub error: Option<DeclaredErrorValue>,
    /// The token a later read may demand a view no older than (§14).
    pub consistency: Option<ConsistencyToken>,
    /// The events this invocation itself published.
    ///
    /// What every assertion after an [`ExecuteCommand`](crate::scenario::ScenarioStep::ExecuteCommand) reads.
    /// Consequences that reach the system by a binding are not here: they are observed through
    /// [`observe_events`](ConformanceTarget::observe_events), because they are the other
    /// component's, and requiring them of the caller's result would be a transport assumption (§41).
    pub direct_events: Vec<ObservedEvent>,
    /// Actual returned response, admitted against the command's closed declared fields before use.
    ///
    /// Retained results compare the complete actual typed value. The adapter must preserve every
    /// Integer exactly before constructing this map: use `Number::from(actual_i64)` for native
    /// integers. JSON adapters need proven lossless decoding or must report Unsupported. A value
    /// rounded before observation cannot be recovered by the retained-result comparison.
    ///
    /// A `Decimal` is compared by the exact value of the number token reported, as the Go and
    /// TypeScript runners compare it. Decode a JSON response with
    /// [`Node::from_json_exact`](ess_primitives::node::Node::from_json_exact): `serde`'s
    /// `Deserialize` reads a non-integer through binary64 before ESS sees its digits.
    pub response: Option<BTreeMap<String, Node>>,
}

impl SemanticCommandResult {
    /// A command that took `outcome` and published nothing.
    pub fn took(outcome: OutcomeRef) -> Self {
        Self {
            outcome: Some(outcome),
            error: None,
            consistency: None,
            direct_events: Vec::new(),
            response: None,
        }
    }

    /// A command that reached no declared outcome — see [`SemanticCommandResult::outcome`].
    pub fn undeclared() -> Self {
        Self {
            outcome: None,
            error: None,
            consistency: None,
            direct_events: Vec::new(),
            response: None,
        }
    }

    /// The same result, carrying a declared error.
    #[must_use]
    pub fn with_error(mut self, error: DeclaredErrorValue) -> Self {
        self.error = Some(error);
        self
    }

    /// The same result, carrying a consistency token.
    #[must_use]
    pub fn with_consistency(mut self, token: ConsistencyToken) -> Self {
        self.consistency = Some(token);
        self
    }

    /// The same result, carrying an event the invocation published.
    #[must_use]
    pub fn emitting(mut self, event: ObservedEvent) -> Self {
        self.direct_events.push(event);
        self
    }
}

/// A declared error, and what it carried.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DeclaredErrorValue {
    /// Which declared error.
    pub error: ErrorRef,
    /// Its payload, by declared field name.
    pub fields: BTreeMap<String, Node>,
}

impl DeclaredErrorValue {
    /// A declared error with no payload.
    pub fn new(error: ErrorRef) -> Self {
        Self {
            error,
            fields: BTreeMap::new(),
        }
    }

    /// The same error, carrying one field.
    #[must_use]
    pub fn with(mut self, field: impl Into<String>, value: Node) -> Self {
        self.fields.insert(field.into(), value);
        self
    }
}

// ---- events ----------------------------------------------------------------------------------

/// One occurrence of a declared event (§13).
///
/// Where the target read it from — an in-memory sink, a test consumer, an event table, a callback —
/// is the adapter's business. Transport headers are not modelled here, because the specification
/// does not model them (§41).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ObservedEvent {
    /// Which event.
    pub event: EventRef,
    /// Its payload, by declared field name.
    pub payload: BTreeMap<String, Node>,
    /// The activity it belongs to, where the target propagates one.
    pub correlation: Option<CorrelationId>,
    /// Where it sits in the target's own publication order, where the target has one.
    pub sequence: Option<u64>,
}

impl ObservedEvent {
    /// An occurrence of `event` with no payload.
    pub fn new(event: EventRef) -> Self {
        Self {
            event,
            payload: BTreeMap::new(),
            correlation: None,
            sequence: None,
        }
    }

    /// The same occurrence, carrying one payload field.
    #[must_use]
    pub fn with(mut self, field: impl Into<String>, value: Node) -> Self {
        self.payload.insert(field.into(), value);
        self
    }

    /// The same occurrence, attributed to an activity.
    #[must_use]
    pub fn in_activity(mut self, correlation: CorrelationId) -> Self {
        self.correlation = Some(correlation);
        self
    }

    /// The same occurrence, at a position in the target's publication order.
    #[must_use]
    pub fn at(mut self, sequence: u64) -> Self {
        self.sequence = Some(sequence);
        self
    }
}

/// A request to observe the occurrences of one event (§13).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EventObservationRequest {
    /// Which event the caller is waiting for.
    ///
    /// Named, rather than "everything you have", because §15 makes the target responsible for
    /// waiting and a target cannot wait for something it has not been told about.
    pub event: EventRef,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
    /// When the target may stop waiting.
    pub deadline: Deadline,
}

// ---- elapsed time ------------------------------------------------------------------------------

/// Naming the instant the scenario has reached, so a later claim can be measured from it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InstantMark {
    /// What later claims call it.
    pub instant: InstantName,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

/// The instant the next command of a scenario is decided at ([`ConformanceTarget::hold_now`]).
///
/// Serialized as `{instant, correlation}` with the instant as RFC 3339 text in UTC
/// ([`Rfc3339Instant::to_rfc3339`](ess_primitives::time::Rfc3339Instant::to_rfc3339)), the spelling
/// `ess-conformance-target/1` sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowHold {
    /// The instant to read as `now`, at whole-second precision.
    pub instant: ess_primitives::time::Rfc3339Instant,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct NowHoldText {
    instant: String,
    correlation: CorrelationId,
}

impl serde::Serialize for NowHold {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        NowHoldText {
            instant: self.instant.to_rfc3339(),
            correlation: self.correlation.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NowHold {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = NowHoldText::deserialize(deserializer)?;
        let instant = ess_primitives::time::Rfc3339Instant::parse_rfc3339(&text.instant)
            .ok_or_else(|| serde::de::Error::custom("`instant` is not an RFC 3339 date-time"))?;
        Ok(Self {
            instant,
            correlation: text.correlation,
        })
    }
}

/// A request for what a target's clock reads, and for what happened while it got there.
///
/// # Why `hold` and the reading are one request
///
/// Because splitting them would be a race the runner could not see. "Let twenty seconds pass" and
/// "tell me how long has passed" as two calls admits a target that returns immediately from the
/// first and truthfully answers `20000` from the second, having done nothing in between; the point
/// of the hold is what runs *during* it. One request means the target that answers is the target
/// that waited, and the answer is about the wait.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ElapsedObservationRequest {
    /// The instant the window opens at, named by an earlier [`InstantMark`].
    pub instant: InstantName,
    /// How much of the window to let close before answering.
    ///
    /// Zero asks for the reading as it stands, which is what a *within* claim wants: it measures
    /// what already happened rather than making anything happen.
    pub hold: Elapsed,
    /// The event whose publication inside the window the runner is asking about, where there is one.
    ///
    /// A question, not an assertion — the target says what it saw and the runner decides what that
    /// means, which is the line §7 draws through this whole interface. It is here rather than on
    /// [`observe_events`](ConformanceTarget::observe_events) because that method answers *what has
    /// this activity published*, with no notion of when, and the whole claim here is *when*.
    pub watching: Option<EventRef>,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

/// What a target's clock read, and what it published while the window was open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ElapsedObservation {
    /// How much has passed since the marked instant, in milliseconds.
    ///
    /// The target's own measurement on its own clock, of whichever kind it keeps: a wall clock it
    /// waited on, or one it advanced. Milliseconds because a measurement rounded towards the claim
    /// is how a window that did not close gets reported as one that did.
    pub elapsed_ms: u64,
    /// How many times the watched event was published inside the window.
    ///
    /// Zero when nothing was watched, which is not the same fact and is never read as one: the
    /// runner only asks the question when a claim needs it.
    pub published: usize,
}

/// A request to deliver an already-published event to its bindings again (§17).
///
/// For an event delivered from an external channel ([`EventDeliveryRequest`]), the occurrence
/// repeated is the most recent one delivered, and it carries the context that occurrence arrived
/// with — not the context of any earlier delivery.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RedeliveryRequest {
    /// Which event to deliver again.
    ///
    /// It does not say which binding: an event reaches everything that reacts to it, and naming one
    /// would be a delivery the transport does not have.
    pub event: EventRef,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

/// A request to deliver one occurrence of an event from an external channel, with its delivery
/// context (ess/18, beyond10x/ess#195).
///
/// A redelivery of the event afterwards ([`RedeliveryRequest`]) repeats the most recent occurrence
/// delivered this way, and carries that occurrence's context.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EventDeliveryRequest {
    /// Which event.
    pub event: EventRef,
    /// The binding-local name of the external channel the occurrence arrives on.
    pub authority: String,
    /// The occurrence's fields, by declared name.
    pub payload: BTreeMap<String, Node>,
    /// The delivery context the channel binds, by declared field name.
    pub context: BTreeMap<String, Node>,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

// ---- views -----------------------------------------------------------------------------------

/// A request to read a view (§14).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SemanticViewRequest {
    /// Which view.
    pub view: ViewRef,
    /// The value bound to each parameter the view declares, resolved.
    ///
    /// Empty for a view with no `params:`, which is most of them. Complete for one that has them:
    /// `ess-domain` checks that the filter reads every declared parameter, and the runner refuses
    /// to send a request with one it could not resolve — a query with a made-up parameter reads a
    /// different set of rows, and every assertion after it is about the wrong thing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Node>,
    /// The attributes of the caller the read is sent as, where a
    /// [`ReadAs`](crate::scenario::ScenarioStep::ReadAs) step names any (suite/66,
    /// [`crate::view_caller`]); `None` otherwise.
    ///
    /// From `ess/39` a view's filter may select rows by a caller attribute
    /// (`account_id == caller.account_id`), so which rows it holds depends on who reads it. The
    /// target sends the read authenticated as a caller carrying exactly these values. A read of
    /// such a view without them is answered [`TargetError::unsupported`] naming the view and the
    /// attribute, never the rows of some other caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<BTreeMap<String, Node>>,
    /// How fresh the read has to be.
    ///
    /// `ess_primitives::consistency::QueryConsistency`, not a second pair of consistency types: §14
    /// records that both already ship, and a parallel pair would buy nothing but a translation table
    /// for the two to drift across.
    pub consistency: QueryConsistency,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
    /// When the target may stop waiting for the freshness it was asked for.
    pub deadline: Deadline,
}

/// What a view holds (§14).
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct SemanticViewResult {
    /// The rows, each a value per projected field name.
    pub rows: Vec<ViewRow>,
    /// The number of rows the view's filter admits, where the answer carried one: a view that
    /// declares `paging: {total: true}` (ess/16, [`crate::view_paging`]) answers it beside a page.
    ///
    /// `None` for every other answer. The page and the size a read asks for travel as the view's
    /// declared parameters, under their declared names, in
    /// [`SemanticViewRequest::params`]; only the total needs a field of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

impl SemanticViewResult {
    /// A view holding these rows.
    pub fn of(rows: impl IntoIterator<Item = ViewRow>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
            total: None,
        }
    }

    /// The same answer, carrying the number of rows the view's filter admits beside them.
    #[must_use]
    pub fn with_total(mut self, total: u64) -> Self {
        self.total = Some(total);
        self
    }
}

/// One row of a view: a value per projected field name.
pub type ViewRow = BTreeMap<String, Node>;

// ---- ordered scans -----------------------------------------------------------------------------

/// A request to read a view in its declared order and stop part way through.
///
/// # Why the stop is in the request rather than a callback the runner supplies
///
/// Because a callback would put the runner inside the target's iteration, and this trait is
/// synchronous, object-unsafe-free and crosses a process boundary in the emitted Go runner. A number
/// says the same thing in one direction: *a consumer takes this many and then says stop*. What comes
/// back is what the target's own loop did with that, which is the only fact worth having.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderedScanRequest {
    /// Which view to read, in the order it declares.
    pub view: ViewRef,
    /// The value bound to each parameter the view declares, resolved.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Node>,
    /// How many rows the consumer accepts before it says stop.
    ///
    /// Never zero: a consumer that takes no row never sees one and so never says stop, and the
    /// authored format refuses to write it (`ESS-AUTHOR-034`).
    pub stop_after: usize,
    /// How fresh the read has to be, exactly as [`SemanticViewRequest`] means it.
    pub consistency: QueryConsistency,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
    /// When the target may stop waiting for the freshness it was asked for.
    pub deadline: Deadline,
}

/// What one ordered read did, as the target that performed it saw it.
///
/// Two facts and no verdict, which is §7's rule applied to iteration. The runner compares them with
/// the claim; nothing here knows what was claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderedScan {
    /// How many rows the ordered source produced before the read ended.
    ///
    /// The source's count, not the consumer's. A target that hands back only what was accepted
    /// answers [`OrderedScanRequest::stop_after`] whatever it did, which would make every
    /// implementation halt and the claim mean nothing.
    pub produced: usize,
    /// Whether the read ended because the consumer said stop.
    ///
    /// `false` when the source ran out first, which is the other way an iteration ends and is not a
    /// halt. Required beside the count because a source holding exactly `stop_after` rows produces
    /// `stop_after` either way, and reading that as a halt is the silent pass this step exists to
    /// rule out.
    pub halted: bool,
}

// ---- invocations -----------------------------------------------------------------------------

/// A request for the invocations one binding made (§16).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InvocationObservationRequest {
    /// Whose invocations.
    pub binding: BindingRef,
    /// The command it invokes.
    pub command: CommandRef,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
    /// When the target may stop waiting.
    pub deadline: Deadline,
}

/// One command a binding invoked, and what it passed (§16).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ObservedInvocation {
    /// Which binding invoked it.
    pub binding: BindingRef,
    /// Which command.
    pub command: CommandRef,
    /// What each input received, by declared field name.
    pub input: BTreeMap<String, Node>,
}

impl ObservedInvocation {
    /// An invocation of `command` by `binding` with no input.
    pub fn new(binding: BindingRef, command: CommandRef) -> Self {
        Self {
            binding,
            command,
            input: BTreeMap::new(),
        }
    }

    /// The same invocation, carrying one input field.
    #[must_use]
    pub fn with(mut self, field: impl Into<String>, value: Node) -> Self {
        self.input.insert(field.into(), value);
        self
    }
}

// ---- system-issued commands ------------------------------------------------------------------

/// A request for the outcome the system itself reached for a command it issues
/// ([`ConformanceTarget::await_outcome`], beyond10x/ess#542).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AwaitRequest {
    /// The system-issued command.
    pub command: CommandRef,
    /// The identity of the record the outcome addresses, resolved by the runner.
    pub instance: Node,
    /// The declared bound, where the command declares one (`await_within:`).
    pub within: Option<Elapsed>,
    /// When the target may stop waiting, where there is no declared bound: the runner's own.
    pub deadline: Deadline,
    /// Each input field the scenario will compare, with the value it states, resolved by the
    /// runner (story:a-system-issued-awaited-step-honours-its-outcomes-input-guard).
    ///
    /// Synthesis states the value a guard that selects the claimed branch admits, for an input
    /// the system decides; an authored scenario states what its author arranged. A test adapter
    /// that steers its system's choice issues the command with these values, as the interpreted
    /// model does; a target that does not is held to them all the same, because the runner
    /// compares each with the input the answer carries.
    pub compared: BTreeMap<String, Node>,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

/// What the system did about an awaited command ([`ConformanceTarget::await_outcome`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum AwaitAnswer {
    /// The system issued the command and reached this result.
    Reached {
        /// The branch, its error, and what the command published, as an invoked command's.
        result: SemanticCommandResult,
        /// The input the system issued the command with, by declared field name.
        input: BTreeMap<String, Node>,
        /// The target's clock reading since the await began, in milliseconds, where it keeps one.
        elapsed_ms: Option<u64>,
    },
    /// The system reached no outcome of the command on the instance.
    NotIssued {
        /// The target's clock reading since the await began, in milliseconds, where it keeps one.
        elapsed_ms: Option<u64>,
    },
}

// ---- external outcomes -----------------------------------------------------------------------

/// A request to force an outcome the input cannot decide (§12).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExternalOutcomeControl {
    /// The outcome the adapter must produce next. The command is part of the reference.
    pub force: OutcomeRef,
    /// The scenario this belongs to.
    pub correlation: CorrelationId,
}

// ---- failure ---------------------------------------------------------------------------------

/// Why a target could not answer.
///
/// Two cases, because §28 gives them two different verdicts and collapsing them loses the one that
/// matters: an [`Unsupported`](Self::Unsupported) observation is a permanent property of the target
/// and makes conformance **fail** rather than quietly skip, while
/// [`Unavailable`](Self::Unavailable) is the runner or the adapter failing to execute a check at all
/// and is reported as `error`.
///
/// Neither is a declared domain rejection. §9 is explicit: an implementation that surfaces
/// `CreateInvoice(amount = -1)` as an untyped infrastructure error rather than as
/// `rejected` + `InvalidAmount` is non-conformant, and returning a `TargetError` for it is exactly
/// that defect. A refusal the specification declares is a
/// [`SemanticCommandResult`], never an error here.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TargetError {
    /// The target cannot expose this observation at all.
    Unsupported {
        /// What was asked for.
        observation: String,
        /// Why the target cannot answer it.
        why: String,
    },
    /// The target could not carry out the request this time.
    Unavailable {
        /// What was attempted.
        operation: String,
        /// What went wrong, in the target's own vocabulary.
        detail: String,
    },
    /// The command was refused before it ran, with the standard refusal for an actor no grant
    /// admits (beyond10x/ess#265) — on a served surface, `403` `{refused: "not granted", actor}`.
    ///
    /// Not an adapter failure, and the runner does not read it as one: it is the command's answer.
    /// A command step may answer it; the runner records it as that command's result, which
    /// [`ExpectNotGranted`](crate::scenario::ScenarioStep::ExpectNotGranted) requires and in which
    /// every other assertion finds no declared outcome. A target that checks no grant never answers
    /// it, and fails every `…/grant/denied` scenario, which is the point of them.
    NotGranted {
        /// The qualified name of the actor the refusal names; `None` where the command was sent as
        /// no actor.
        actor: Option<String>,
    },
}

impl TargetError {
    /// An observation this target cannot expose.
    pub fn unsupported(observation: impl Into<String>, why: impl Into<String>) -> Self {
        Self::Unsupported {
            observation: observation.into(),
            why: why.into(),
        }
    }

    /// A request this target could not carry out.
    pub fn unavailable(operation: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::Unavailable {
            operation: operation.into(),
            detail: detail.into(),
        }
    }

    /// The standard refusal for an actor no grant admits, naming `actor` (beyond10x/ess#265).
    pub fn not_granted(actor: Option<impl Into<String>>) -> Self {
        Self::NotGranted {
            actor: actor.map(Into::into),
        }
    }

    /// `true` for the case §28 calls `unsupported`.
    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported { .. })
    }
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { observation, why } => {
                write!(f, "cannot expose {observation}: {why}")
            }
            Self::Unavailable { operation, detail } => write!(f, "{operation} failed: {detail}"),
            Self::NotGranted { actor: Some(actor) } => {
                write!(f, "refused as not granted to `{actor}`")
            }
            Self::NotGranted { actor: None } => f.write_str("refused as not granted to no actor"),
        }
    }
}

impl std::error::Error for TargetError {}
