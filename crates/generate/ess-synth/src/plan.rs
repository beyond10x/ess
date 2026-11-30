//! The synthesis plan: every semantic capability of a specification, with exactly one disposition.
//!
//! # The hinge
//!
//! Code generation here is not `EssIr → files`. It is `EssIr → SynthesisPlan → files`, and the plan
//! is the product that matters: before a line of code exists, an implementor can read what will be
//! generated, what is theirs to write (**obligation** — the contract is declared, the behaviour is
//! not), and what this synthesis refuses to pretend it can represent (**refused**, with the
//! reason). A generator without the plan reports what it could not do as an absence, and an absence
//! is the one thing a reader cannot review.
//!
//! # The plan is language-neutral
//!
//! Rust is the *first* emission target, not the only intended one. So nothing in this module names
//! a language: a capability is a fact about the model (`billing.invoice.CreateInvoice` has a
//! contract and a behaviour), an obligation's contract is phrased in the specification's own
//! spellings, and a refusal is about what this synthesis *stage* covers. Everything
//! language-shaped — file layout, identifier derivation, representation choices — lives behind the
//! emitter seam ([`crate::rust`]), which consumes a finished plan and the IR. A refusal that only
//! one target has to make is marked [`RefusalStage::Target`] so a reader can tell a fact about the
//! model's coverage from a fact about one language; every refusal this planner writes is
//! [`RefusalStage::Planning`].
//!
//! # The scope owns ports and one transport
//!
//! The first slice planned semantic types only, and refused every binding and every component port
//! as "needs the interaction layer". This scope holds that layer: a component's outer surface —
//! command handlers and view queries — is generated, a binding's transformation is generated
//! exactly where every mapped input is determined, and its delivery is generated as the one
//! transport the specification's own words require (one in-process delivery per occurrence, which
//! is what `at_most_once` requires and what `at_least_once` permits). What the interaction layer
//! still cannot determine — how an escalation
//! event's fields are filled, how a value crosses a declared conversion that is not mechanical —
//! becomes an obligation with its contract, never a hole.
//!
//! # No guessing
//!
//! Nothing becomes [`Generated`](SynthesisDisposition::Generated) unless the specification fully
//! determines it. The billing example's `SendEmail` is the worked case: its input, outcomes, error
//! and event types are generated, and the behaviour — whether a provider accepts an address — is an
//! obligation carrying the specification's own words for why (`external: the provider rejects the
//! recipient address`). Generated business logic that *looks* plausible is the failure mode design
//! §5 names, and it is unrepresentable here: there is no disposition for "generated, roughly".
//!
//! # One disposition, exactly
//!
//! [`SynthesisPlan::of`] enumerates every construct of the IR — a command contributes two
//! capabilities, its contract and its behaviour, because those genuinely have different
//! dispositions — and refuses to finish if any capability would carry two. The billing plan's
//! numbers are pinned by tests: a construct that silently gains or loses a disposition is a
//! failing test, not a thinner document.
//!
//! # Determinism
//!
//! Same IR, same bytes. Every sweep below iterates the IR's own ordered collections, nothing reads
//! a clock, and `tests/synthesis.rs` plans twice and compares — beside a scan that keeps unordered
//! maps and clocks out of this crate's sources at all.

use ess_domain::QualifiedName;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ess_compiler::ir::{
    EssIr, PrecedencePlan, ResolvedAffect, ResolvedBinding, ResolvedBody, ResolvedCommand,
    ResolvedComponent, ResolvedCondition, ResolvedConversion, ResolvedEffect, ResolvedFailure,
    ResolvedField, ResolvedMappingValue, ResolvedPayloadField, ResolvedRelatedTest,
    ResolvedSetSubject, ResolvedTypeRef, ResolvedView, TypeHandle,
};
use ess_domain::command::precedence::{reads_one_rule, Phase};
use ess_domain::component::Reach;
use ess_domain::system::FormatVersion;
use ess_gen::Provenance;

/// The command that rewrites what this plan describes, named in every rendering of it.
pub const REGENERATE: &str = "ess synthesize";

/// What one specification determines, capability by capability.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SynthesisPlan {
    /// The specification this plan is a projection of, and the build that resolved it.
    pub provenance: Provenance,
    /// What slice of the specification this synthesis covers, and the build that planned it.
    pub scope: SynthesisScope,
    /// Every semantic capability, each with exactly one disposition, in planning order:
    /// declarations first, behaviour beside its contract, the interaction layer last.
    pub capabilities: Vec<PlannedCapability>,
}

/// The scope a plan was computed for.
///
/// A disposition is a fact about a *pair* — this specification against this scope — not about the
/// specification alone: the same binding that is refused by the semantic-types scope is generated
/// by the scope that owns ports. Naming the scope in the plan is what stops a refusal from reading
/// as a verdict on the specification. Deliberately not a *language*: one plan serves every
/// emission target, and anything a single target cannot do is that target's refusal to report,
/// marked [`RefusalStage::Target`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SynthesisScope {
    /// Which slice of the specification's capabilities this synthesis owns.
    ///
    /// The scope, and not the build that applied it: `story:generator-version-stamp`. A profile
    /// names what the plan covers, which is a fact about the plan; a planner version names the
    /// release tag, which rewrites every synthesised tree whenever the tag moves and the trees do
    /// not.
    pub profile: String,
    /// The output layout, when it is not the default workspace: `crate` for the Rust target's
    /// single crate (`--layout crate`).
    ///
    /// Absent for the default, so a tree laid out as a workspace keeps the bytes it always had. It
    /// says nothing about any disposition — every layout carries the same capabilities — and is
    /// here so the plan's regenerate command rewrites the tree it sits in, not a differently
    /// shaped one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// The crate's package name, when the consumer named it (`--package`, the crate layout only).
    ///
    /// Absent when the crate is named for the system, as [`Self::layout`] is absent for the
    /// default, so a tree generated without the option keeps its bytes. Here, like the layout, so
    /// the regenerate command rewrites the crate under the name it was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// `true` when the crate's manifest leaves out its `[workspace]` table, so the crate is a
    /// member of the consumer's workspace (`--no-workspace-table`, the crate layout only).
    ///
    /// Absent when `false`, for the reason [`Self::package`] is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_workspace_table: bool,
}

impl SynthesisScope {
    /// This wave's scope: semantic types, component skeletons, and the one transport the
    /// specification's bindings require — no topology, no runtime beyond in-process delivery.
    fn component_skeletons() -> Self {
        Self {
            profile: "component-skeletons".to_owned(),
            layout: None,
            package: None,
            no_workspace_table: false,
        }
    }
}

/// One capability and the single disposition it received.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PlannedCapability {
    /// What the specification requires.
    #[serde(flatten)]
    pub capability: Capability,
    /// What this synthesis does about it.
    pub disposition: SynthesisDisposition,
}

/// One semantic capability a specification requires of an implementation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Capability {
    /// Which kind of requirement it is.
    pub kind: CapabilityKind,
    /// The construct that requires it, in the specification's own spelling.
    pub source: String,
}

/// The kinds of capability this planner enumerates.
///
/// A construct can require more than one — a command requires both a contract and a behaviour, a
/// view both a row type and a query — and splitting them is what lets each half carry the honest
/// disposition instead of the average of two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityKind {
    /// A declared (or lifecycle-synthesised) named type.
    DomainType,
    /// An entity's data, its typed lifecycle, and the boundary between them.
    EntityLifecycle,
    /// A command's input and its set of declared outcomes, as types.
    CommandContract,
    /// The behaviour that decides which outcome a command takes and enacts it.
    CommandBehavior,
    /// An event's payload type.
    EventType,
    /// A declared error's payload type.
    ErrorType,
    /// A view's row type.
    ViewType,
    /// The query that serves a view at its declared consistency.
    ViewQuery,
    /// A declared crossing between two types.
    Conversion,
    /// An actor's grants.
    ActorGrants,
    /// A binding's transformation: the triggering event, read as the invoked command's input.
    BindingTransformation,
    /// A binding's delivery: invoking the command on the component that accepts it, with the
    /// declared guarantee and failure policy.
    BindingDelivery,
    /// A binding's escalation: the declared event that records a delivery being given up on.
    ///
    /// A capability only where the binding's failure policy is `escalate` — `retry` and `drop`
    /// declare nothing to construct.
    BindingEscalation,
    /// A component's port surface.
    ComponentPort,
    /// The transport a component's surface is served over.
    ///
    /// A capability only where the specification says the surface leaves the process — `reached_by:
    /// network`. A component whose callers are deployed with it is reached by calling its port, and
    /// there is nothing to serve.
    ComponentTransport,
    /// A value a served surface's generated behaviour asks its context to assign, which the
    /// specification leaves to the implementation and the generated server's context does not
    /// assign: anything but a UUID, a timestamp or an optional value.
    ///
    /// A capability only where a component reached by network serves the command, keyed by the
    /// place that leaves the value open (`<command>/<outcome>/sets.<field>`,
    /// `<command>/<outcome>/payload[<event or error>].<field>`), so the plan counts what the
    /// generated server would otherwise refuse to start over.
    AssignedValue,
    /// A caller attribute a served surface's generated behaviour reads, as a value or in a guard:
    /// it comes with the caller's credential, and the generated server authenticates none.
    ///
    /// A capability only where a component reached by network serves the command, keyed
    /// `<command>/caller.<attribute>`.
    CallerAttribute,
    /// An external branch of a command a served surface's generated behaviour asks its context
    /// about: decided outside the system, and the generated server's context decides none.
    ///
    /// A capability only where a component reached by network serves the command, keyed
    /// `<command>/<outcome>`.
    ExternalAnswer,
    /// A component's runtime requirements.
    Workload,
    /// A step a component starts itself (ess/38): a command run per row a view answers, or every
    /// period.
    ComponentStep,
}

impl CapabilityKind {
    /// The kind as it reads in a sentence or a table cell.
    pub fn describes(self) -> &'static str {
        match self {
            Self::DomainType => "domain type",
            Self::EntityLifecycle => "entity lifecycle",
            Self::CommandContract => "command contract",
            Self::CommandBehavior => "command behaviour",
            Self::EventType => "event type",
            Self::ErrorType => "error type",
            Self::ViewType => "view type",
            Self::ViewQuery => "view query",
            Self::Conversion => "conversion",
            Self::ActorGrants => "actor grants",
            Self::BindingTransformation => "binding transformation",
            Self::BindingDelivery => "binding delivery",
            Self::BindingEscalation => "binding escalation",
            Self::ComponentPort => "component port",
            Self::ComponentTransport => "component transport",
            Self::AssignedValue => "assigned value",
            Self::CallerAttribute => "caller attribute",
            Self::ExternalAnswer => "external branch answer",
            Self::Workload => "workload",
            Self::ComponentStep => "component step",
        }
    }

    /// Whether this kind is an answer a served surface's generated behaviour asks its context for
    /// that the generated server's context does not give, so the server refuses to start without it.
    pub fn is_context(self) -> bool {
        matches!(
            self,
            Self::AssignedValue | Self::CallerAttribute | Self::ExternalAnswer
        )
    }
}

/// What the planner decided for one capability. Three cases, no fourth: generated in full, owed in
/// full, or refused out loud.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "disposition", rename_all = "snake_case")]
pub enum SynthesisDisposition {
    /// The specification fully determines it, and every emitter emits it.
    Generated,
    /// The contract is declared; the behaviour is the implementor's. Never a hole in a generated
    /// file — a typed entry in this document, with the reason it cannot be generated.
    Obligation(ImplementationObligation),
    /// This synthesis does not represent it, and says so rather than approximating.
    Refused(SynthesisRefusal),
}

/// A capability the implementor owes, with the contract they owe it against.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ImplementationObligation {
    /// Why it cannot be generated.
    pub reason: ObligationReason,
    /// What satisfying it looks like, in the specification's own spellings.
    pub contract: String,
}

/// Why an obligation is one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "class", rename_all = "snake_case")]
pub enum ObligationReason {
    /// An outcome is decided outside the system, and the specification says by what.
    External {
        /// The cause, in the specification author's words.
        cause: String,
    },
    /// The contract is fully declared; the algorithm that satisfies it is not.
    UnspecifiedAlgorithm,
    /// Keeping a projection current at its declared consistency is a storage decision the
    /// specification deliberately does not take.
    ProjectionMaintenance,
    /// A command whose outcomes, or a view whose rows, the specification does not fully determine:
    /// the construct named is the first one generated code cannot express, and it keeps the whole
    /// behaviour or query owed.
    Undetermined {
        /// The construct, and the branch it sits on.
        construct: String,
    },
    /// The specification leaves a value to the implementation, and the generated server's context
    /// assigns only UUIDs and timestamps.
    Assigned {
        /// The required type asked for, in the specification's spelling.
        type_ref: String,
    },
    /// A caller attribute comes with the caller's credential, and the generated server
    /// authenticates none.
    Caller {
        /// The attribute read.
        attribute: String,
        /// Its type, as the actor declares it.
        type_ref: String,
    },
}

impl ObligationReason {
    /// The reason as it reads in a sentence.
    pub fn describes(&self) -> String {
        match self {
            Self::External { cause } => format!("decided outside the system: {cause}"),
            Self::UnspecifiedAlgorithm => {
                "the contract is declared; the algorithm is not".to_owned()
            }
            Self::ProjectionMaintenance => {
                "how the projection is kept current is a storage decision".to_owned()
            }
            Self::Undetermined { construct } => format!("kept an obligation by {construct}"),
            Self::Assigned { type_ref } => format!(
                "the specification leaves the `{type_ref}` to the implementation, and the \
                 generated server's context assigns only UUIDs and timestamps"
            ),
            Self::Caller {
                attribute,
                type_ref,
            } => format!(
                "the caller's `{attribute}` (`{type_ref}`) comes with its credential, and the \
                 generated server authenticates no attribute"
            ),
        }
    }
}

/// A capability this synthesis refuses to represent, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SynthesisRefusal {
    /// The reason class.
    pub reason: RefusalReason,
    /// Which stage refused: the plan, or one emission target.
    pub stage: RefusalStage,
    /// The refusal in full, naming the construct's own facts.
    pub detail: String,
}

/// Which stage a refusal came from.
///
/// The distinction a reader needs before acting on one: a [`Planning`](Self::Planning) refusal
/// holds for every emission target and changes only when the scope grows; a
/// [`Target`](Self::Target) refusal is one language's limitation, and switching targets can
/// dissolve it. Every refusal the planner writes today is `Planning` — the Rust emitter has none —
/// but the marking exists so the first target-stage refusal cannot masquerade as a fact about the
/// model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalStage {
    /// Refused by the planner: outside this synthesis scope, for every target.
    Planning,
    /// Refused by one emission target: the capability is plannable, but that target cannot
    /// represent it.
    Target,
}

/// Why a refusal is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalReason {
    /// The capability is about who may call, and types carry no caller identity. What is refused
    /// is *enforcement*: the declared grants themselves are generated as data (0.46,
    /// `story:actor-grants-as-data`), so the caller that knows who is calling enforces a generated
    /// table rather than a hand-copied one. Deliberately not an obligation: a stub the implementor
    /// fills with grant checks would be a second grant path beside that table. Only where the
    /// specification serves no component: a served surface is handed the authenticated caller and
    /// enforces the grant (beyond10x/ess#265).
    NeedsCallerIdentity,
    /// Delivery lands on the component that accepts the command, and the specification does not
    /// declare exactly one. Deliberately not an obligation and never a choice: picking an acceptor
    /// among zero or several is the selection the D-2 rule forbids the machinery to make.
    AcceptorUndetermined,
    /// Topology synthesis is deferred with its design (§35).
    TopologyDeferred,
    /// Periodic execution requires the declared authenticated host and controlled-time seam.
    PeriodicHostRequired,
    /// A component's step needs a loop that runs it, which no emitter generates yet.
    StepLoopDeferred,
}

impl RefusalReason {
    /// The reason as it reads in a sentence.
    pub fn describes(self) -> &'static str {
        match self {
            Self::NeedsCallerIdentity => {
                "a grant is checked against a caller identity, which types do not carry"
            }
            Self::AcceptorUndetermined => {
                "delivery lands on the component that accepts the command, and the specification \
                 does not declare exactly one"
            }
            Self::PeriodicHostRequired => {
                "periodic execution requires the declared host authority and lifetime integration"
            }
            Self::TopologyDeferred => "topology synthesis is deferred with its design",
            Self::StepLoopDeferred => {
                "a component step needs a loop that runs it, which this synthesis does not emit"
            }
        }
    }
}

/// How many capabilities took each disposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct DispositionCounts {
    /// Fully determined and emitted.
    pub generated: usize,
    /// Owed by the implementor, each with a contract.
    pub obligations: usize,
    /// Not represented by this synthesis, each with a reason.
    pub refused: usize,
}

impl SynthesisPlan {
    /// Plans the synthesis of a resolved specification for the semantic-types scope.
    ///
    /// # Panics
    ///
    /// If the planner would give one capability two dispositions — which is a defect in this crate,
    /// not in any specification, and papering over it would make the plan's central promise false.
    pub fn of(ir: &EssIr) -> Self {
        let mut capabilities = Vec::new();
        plan_types(ir, &mut capabilities);
        plan_entities(ir, &mut capabilities);
        plan_commands(ir, &mut capabilities);
        plan_events(ir, &mut capabilities);
        plan_errors(ir, &mut capabilities);
        plan_views(ir, &mut capabilities);
        plan_conversions(ir, &mut capabilities);
        plan_actors(ir, &mut capabilities);
        plan_bindings(ir, &mut capabilities);
        plan_components(ir, &mut capabilities);
        plan_context_answers(ir, &mut capabilities);
        plan_workloads(ir, &mut capabilities);
        plan_component_steps(ir, &mut capabilities);

        let mut seen = BTreeSet::new();
        for planned in &capabilities {
            assert!(
                seen.insert(planned.capability.clone()),
                "the planner gave `{}` ({}) two dispositions; a capability gets exactly one",
                planned.capability.source,
                planned.capability.kind.describes()
            );
        }

        Self {
            provenance: Provenance::of(ir),
            scope: SynthesisScope::component_skeletons(),
            capabilities,
        }
    }

    /// How many capabilities took each disposition.
    pub fn counts(&self) -> DispositionCounts {
        let mut counts = DispositionCounts {
            generated: 0,
            obligations: 0,
            refused: 0,
        };
        for planned in &self.capabilities {
            match &planned.disposition {
                SynthesisDisposition::Generated => counts.generated += 1,
                SynthesisDisposition::Obligation(_) => counts.obligations += 1,
                SynthesisDisposition::Refused(_) => counts.refused += 1,
            }
        }
        counts
    }

    /// The disposition one capability received.
    pub fn disposition_of(
        &self,
        kind: CapabilityKind,
        source: &str,
    ) -> Option<&SynthesisDisposition> {
        self.capabilities
            .iter()
            .find(|planned| planned.capability.kind == kind && planned.capability.source == source)
            .map(|planned| &planned.disposition)
    }

    /// `true` when the plan marks this capability generated — the question every emitter asks
    /// before writing a line, because emitting something the plan does not claim is how a
    /// generator's output and its document come to disagree.
    pub fn is_generated(&self, kind: CapabilityKind, source: &str) -> bool {
        matches!(
            self.disposition_of(kind, source),
            Some(SynthesisDisposition::Generated)
        )
    }

    /// Every capability the plan marks generated, in planning order.
    pub fn generated(&self) -> impl Iterator<Item = &Capability> {
        self.capabilities.iter().filter_map(|planned| {
            matches!(planned.disposition, SynthesisDisposition::Generated)
                .then_some(&planned.capability)
        })
    }

    /// What one capability owes, when the plan marks it an obligation — the question an emitter
    /// asks before writing a stub, because a stub the plan does not owe is a hole wearing a
    /// refusal's clothes.
    pub fn obligation_of(
        &self,
        kind: CapabilityKind,
        source: &str,
    ) -> Option<&ImplementationObligation> {
        match self.disposition_of(kind, source) {
            Some(SynthesisDisposition::Obligation(obligation)) => Some(obligation),
            _ => None,
        }
    }

    /// Every capability the plan marks an obligation, with what is owed, in planning order.
    pub fn obligations(&self) -> impl Iterator<Item = (&Capability, &ImplementationObligation)> {
        self.capabilities
            .iter()
            .filter_map(|planned| match &planned.disposition {
                SynthesisDisposition::Obligation(obligation) => {
                    Some((&planned.capability, obligation))
                }
                _ => None,
            })
    }

    /// The plan as canonical JSON: stable key order, two-space indentation, trailing newline — the
    /// same convention as `EssIr::to_canonical_json`, for the same reason: the committed copy is
    /// compared byte for byte.
    pub fn to_canonical_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self)
            .unwrap_or_else(|error| panic!("the plan serialises: {error}"));
        json.push('\n');
        json
    }

    /// The command that rewrites the tree this plan sits in: [`REGENERATE`], plus the layout when
    /// it is not the default and the crate's manifest options when they were given.
    pub fn regenerate(&self) -> String {
        let mut command = REGENERATE.to_owned();
        if let Some(layout) = &self.scope.layout {
            let _ = write!(command, " --layout {layout}");
        }
        if let Some(package) = &self.scope.package {
            let _ = write!(command, " --package {package}");
        }
        if self.scope.no_workspace_table {
            command.push_str(" --no-workspace-table");
        }
        command
    }

    /// The plan as Markdown, for the person deciding whether to trust the generated half.
    ///
    /// Language-neutral, like everything else in the plan: which files a target writes and how it
    /// spells an identifier are that target's facts, recorded in that target's output.
    pub fn to_markdown(&self) -> String {
        let regenerate = self.regenerate();
        let mut out = self.provenance.html_comment_for(&regenerate);
        let counts = self.counts();
        let layout = self
            .scope
            .layout
            .as_ref()
            .map(|layout| format!(", laid out as `{layout}`"))
            .unwrap_or_default();
        let _ = write!(
            out,
            "# Synthesis plan — {} {}\n\nScope: `{}`{layout}, planned by `ess-synth`. Regenerate \
             with `{regenerate}`.\n\n{} capabilities: **{} generated**, **{} obligations**, **{} \
             refused**. An obligation is yours to implement against its contract; a refusal is a \
             fact about this synthesis scope, not about the specification.\n",
            self.provenance.system,
            self.provenance.specification_version,
            self.scope.profile,
            self.capabilities.len(),
            counts.generated,
            counts.obligations,
            counts.refused,
        );
        self.markdown_generated(&mut out);
        self.markdown_ports(&mut out);
        self.markdown_obligations(&mut out);
        self.markdown_refusals(&mut out);
        out
    }

    /// The generated table: what every emitter of this plan emits.
    fn markdown_generated(&self, out: &mut String) {
        out.push_str("\n## Generated\n\n| capability | source |\n| --- | --- |\n");
        for planned in &self.capabilities {
            if planned.disposition == SynthesisDisposition::Generated {
                let _ = writeln!(
                    out,
                    "| {} | `{}` |",
                    planned.capability.kind.describes(),
                    planned.capability.source,
                );
            }
        }
    }

    /// The ports a generated command behaviour or view query reads and writes through, named as
    /// the implementor's to provide — present only where the plan generates one of them, so a plan
    /// that generates neither reads as it did before behaviour was generated.
    fn markdown_ports(&self, out: &mut String) {
        let reads_ports = self.generated().any(|capability| {
            matches!(
                capability.kind,
                CapabilityKind::CommandBehavior | CapabilityKind::ViewQuery
            )
        });
        if !reads_ports {
            return;
        }
        out.push_str(
            "\n## Ports — yours to provide\n\nWhat the specification fully determines is generated; \
             what it cannot determine is an obligation. A generated command behaviour or view query \
             reads and writes through the ports below, and they are yours to provide: synthesis \
             generates each port's contract and never an implementation of one, so where instances \
             live stays your decision.\n\n| port | what it answers |\n| --- | --- |\n| storage | one \
             per entity a generated behaviour or query reads or writes: the instance stored under an \
             identity; storing, replacing and removing one; and every stored instance, in the order \
             the store keeps them |\n| context | where a generated behaviour asks it: the caller's \
             attributes, every identity and value the specification says the implementation \
             assigns, and whether each `external:` branch is taken |\n",
        );
    }

    /// The obligations table: the typed list of exactly what remains.
    fn markdown_obligations(&self, out: &mut String) {
        out.push_str(
            "\n## Obligations — yours to implement\n\n| capability | source | why not generated | \
             contract |\n| --- | --- | --- | --- |\n",
        );
        for planned in &self.capabilities {
            if let SynthesisDisposition::Obligation(obligation) = &planned.disposition {
                let _ = writeln!(
                    out,
                    "| {} | `{}` | {} | {} |",
                    planned.capability.kind.describes(),
                    planned.capability.source,
                    obligation.reason.describes(),
                    obligation.contract
                );
            }
        }
    }

    /// The refusals table: what this synthesis does not represent, said out loud.
    fn markdown_refusals(&self, out: &mut String) {
        out.push_str(
            "\n## Refused — not represented by this synthesis\n\n| capability | source | stage | \
             why |\n| --- | --- | --- | --- |\n",
        );
        for planned in &self.capabilities {
            if let SynthesisDisposition::Refused(refusal) = &planned.disposition {
                let _ = writeln!(
                    out,
                    "| {} | `{}` | {} | {} |",
                    planned.capability.kind.describes(),
                    planned.capability.source,
                    match refusal.stage {
                        RefusalStage::Planning => "planning",
                        RefusalStage::Target => "target",
                    },
                    refusal.detail
                );
            }
        }
    }
}

/// Every declared type is fully determined, the lifecycle-synthesised state enums included.
fn plan_types(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for declared in ir.types().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::DomainType,
                source: declared.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
    }
}

/// An entity's data and lifecycle are fully determined — including that its illegal transitions
/// are unexpressable in the generated state surface, which is this synthesis's rendering of "a
/// move nobody declared is a move nobody may make".
fn plan_entities(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for entity in ir.entities().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::EntityLifecycle,
                source: entity.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
    }
}

/// A command's contract is generated. Its behaviour is generated where every outcome is one the
/// specification fully determines ([`crate::determined`]); otherwise the whole behaviour is owed,
/// naming the construct that kept it an obligation.
fn plan_commands(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for command in ir.commands().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::CommandContract,
                source: command.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::CommandBehavior,
                source: command.name.to_string(),
            },
            disposition: match crate::determined::command(ir, command) {
                Ok(()) => SynthesisDisposition::Generated,
                Err(construct) => SynthesisDisposition::Obligation(ImplementationObligation {
                    reason: ObligationReason::Undetermined { construct },
                    contract: behavior_contract(ir, command),
                }),
            },
        });
    }
}

/// The behaviour's contract, phrased against the model: the input, and every declared outcome with
/// what taking it entails.
pub(crate) fn behavior_contract(ir: &EssIr, command: &ResolvedCommand) -> String {
    let unknown = ess_gen::unknown_instance::unknown_instance_answer(ir, command);
    let mut branches = Vec::new();
    for outcome in &command.outcomes {
        let mut branch = format!(
            "`{}` {}",
            outcome.name,
            condition_phrase(&outcome.condition)
        );
        if let Some(subject) = &outcome.subject {
            let _ = write!(
                branch,
                ", {} `{}`",
                effect_phrase(&subject.effect),
                subject.entity
            );
        }
        if let Some(set) = &outcome.instances {
            branch.push_str(&set_subject_clause(ir, set, &outcome.sets));
        }
        for affect in &outcome.affects {
            branch.push_str(&affect_clause(ir, affect));
        }
        if let Some(replay) = &outcome.replays {
            let _ = write!(branch, ", returns the exact retained result of `{}` without errors, events, or subject changes", replay.origin);
        }
        branch.push_str(&one_time_clause(&outcome.one_time_response));
        for event in &outcome.emits {
            let _ = write!(branch, ", emits `{event}`");
        }
        if let Some(error) = &outcome.error {
            let _ = write!(branch, ", error `{error}`");
        }
        if unknown.is_some_and(|declared| declared.name == outcome.name) {
            branch.push_str(", and for an instance no record carries, without the error's fields");
        }
        branches.push(branch);
    }
    let precedence = related_precedence(ir, command);
    format!(
        "given `{}` input, decide and enact exactly one outcome.{precedence} Declared outcomes (declaration order, not selection precedence): {}",
        command.name,
        branches.join("; ")
    )
}

/// The one-time disclosure duty of an outcome that declares `one_time_response:`
/// (`docs/design/one-time-response-values.md`), written into that outcome's branch of the
/// behaviour's contract; empty for an outcome without the key, so its contract keeps its bytes.
///
/// A generated behaviour cannot hold the duty: the command's typed `response:` keeps it owed
/// ([`crate::determined::command`]), and the clause is how its implementor learns what it owes.
fn one_time_clause(fields: &[String]) -> String {
    if fields.is_empty() {
        return String::new();
    }
    let fields = fields
        .iter()
        .map(|field| format!("`{field}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        ", discloses {fields} once (one_time_response): the implementation owns atomic durable \
         consumption of each disclosure, fresh issuance of a value never originated before, and no \
         replay of it in a retry, another response, an event, an error, a view or a stored field"
    )
}

/// The selection precedence a command reading a related row is owed against, as the interpreter
/// applies it (`docs/design/cross-record-and-stored-field-guards.md#the-precedence-order`); empty
/// for a command reading none.
fn related_precedence(ir: &EssIr, command: &ResolvedCommand) -> String {
    // The inventory below retains source order. For related guards the implementation is owed,
    // so its reader also needs the conditional order from the binding design:
    // docs/design/cross-record-and-stored-field-guards.md#the-precedence-order.
    let has_related = command
        .outcomes
        .iter()
        .any(|outcome| matches!(outcome.condition, ResolvedCondition::Related { .. }));
    // Several rows read through the input (ess/22, beyond10x/ess#283): missing rows in the declaration
    // order of their `exists: false` branches, and the present-related refusals before acceptance
    // whether or not `wrong_state:` is declared.
    let several = crate::determined::several_rows(command);
    // The present-related refusals the command's precedence plan answers at step 5, before every
    // accepting branch (`docs/design/selection-plan.md`).
    let refusals_first = PrecedencePlan::new(command, ir.format())
        .branches(Phase::PresentRelated)
        .iter()
        .any(|outcome| {
            outcome.error.is_some()
                && matches!(
                    outcome.condition,
                    ResolvedCondition::Related {
                        test: ResolvedRelatedTest::Holds { .. },
                        ..
                    }
                )
        });
    // A related row named by a stored field of the addressed subject (ess/22, beyond10x/ess#304) is
    // read at its own step, after that row's existence and held state.
    let stored = command
        .outcomes
        .iter()
        .find_map(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                via: ess_compiler::ir::ResolvedRelatedVia::Subject { field, .. },
                ..
            } => Some(field),
            _ => None,
        });
    if has_related && reads_one_rule(ir.format()) {
        one_rule_precedence(ir.format(), stored, several)
    } else if let Some(field) = stored {
        format!(
            " Selection precedence: on commands with `when_related:` reading the stored reference \
             `{field}` of the addressed subject, choose the first declared input refusal whose \
             guard holds; then check addressed-row existence (`unknown_instance`, else the declared \
             not-found answer); then the held state, with `wrong_state` only if the selected branch \
             moves from a state the row does not hold; then read the stored reference as the \
             subject held it before the branch: absent, it selects no `when_related:` branch; \
             naming an identity no row carries, `exists: false`; naming a row, the present \
             `when_related:` predicate refusal whose predicate and optional input guard hold; then \
             accepting and external branches in declaration order. An accepting branch that moves \
             nothing answers in every state."
        )
    } else if has_related {
        let present_related = if several {
            "then choose the first declared present `when_related:` predicate refusal whose \
             predicate and optional input guard hold, across rows; "
        } else if refusals_first {
            "then choose the present `when_related:` predicate refusal whose predicate and \
             optional input guard hold; "
        } else {
            ""
        };
        let missing = if several {
            " (read the related rows in the declaration order of their `exists: false` branches, \
             and the first missing one answers)"
        } else {
            ""
        };
        format!(
            " Selection precedence: on commands with `when_related:`, check `existing_instance` then \
         `exists: false`{missing} before input-guarded refusals; choose the first declared input refusal \
         whose guard holds; then check addressed-row existence (`unknown_instance`, and \
         `existing_instance` on commands without `when_related:`); then the held state \
         (`when_subject_state` and `when_subject`), with `wrong_state` only if the selected branch \
         moves from a state the row does not hold; {present_related}then \
         accepting and external branches in declaration order. An accepting branch that moves \
         nothing answers in every state. Related-presence predicates do not precede input-guarded \
         refusals."
        )
    } else {
        String::new()
    }
}

/// The selection precedence of a command reading a related row from `ess/27`, the one rule
/// (beyond10x/ess#798): one clause per phase, in the order [`Phase::step_in`] gives `format`, so
/// the sentence and the plan the interpreter reads name one order.
fn one_rule_precedence(format: FormatVersion, stored: Option<&String>, several: bool) -> String {
    let mut phases: Vec<(u8, Phase)> = Phase::PRECEDENCE
        .iter()
        .filter_map(|phase| phase.step_in(format).map(|step| (step, *phase)))
        .collect();
    phases.sort_by_key(|(step, _)| *step);
    let missing = if several {
        " (read the related rows in the declaration order of their `exists: false` branches, and \
         the first missing one answers)"
    } else {
        ""
    };
    let clauses: Vec<String> = phases
        .into_iter()
        .map(|(_, phase)| match phase {
            Phase::InputAbsent => {
                "answer a request with no input document (`input_absent:`)".to_owned()
            }
            Phase::RelatedRow => "check `existing_instance` then `exists: false`".to_owned(),
            Phase::InputRefusal => "choose the first declared input refusal whose guard holds, \
                 or `external:` refusal marked `before_row: true`, among them in declaration \
                 order"
                .to_owned(),
            Phase::Existence => {
                "check addressed-row existence (`existing_instance`, then `unknown_instance`)"
                    .to_owned()
            }
            Phase::HeldState => "the held state (`when_subject_state` and `when_subject`), with \
                 `wrong_state` only if the selected branch moves from a state the row does not \
                 hold"
                .to_owned(),
            Phase::PresentRelated => match stored {
                Some(field) => format!(
                    "read the stored reference `{field}` as the subject held it before the \
                     branch (absent, it selects no `when_related:` branch; naming an identity no \
                     row carries, `exists: false`; naming a row, the present `when_related:` \
                     predicate refusal whose predicate and optional input guard hold)"
                ),
                None => format!(
                    "`exists: false`{missing}, then the first declared present `when_related:` \
                     predicate refusal whose predicate and optional input guard hold"
                ),
            },
            Phase::Accepting => {
                "accepting and remaining external branches in declaration order".to_owned()
            }
            Phase::Default => "the default, where no branch answered".to_owned(),
        })
        .collect();
    format!(
        " Selection precedence: on commands with `when_related:`, {}. An accepting branch that \
         moves nothing answers in every state.",
        clauses.join("; then ")
    )
}

/// A condition as a contract phrase.
///
/// `pub(crate)` because the Rust emitter's doc comments quote the same phrasing: one sentence per
/// condition, however many documents carry it, or the plan and the code drift apart in wording
/// over the one fact they must agree on.
#[allow(
    clippy::too_many_lines,
    reason = "one phrase per condition, in one match with no wildcard arm"
)]
pub(crate) fn condition_phrase(condition: &ResolvedCondition) -> String {
    match condition {
        ResolvedCondition::When { predicate } => format!("when `{predicate}`"),
        ResolvedCondition::RelatedSet {
            selection,
            test,
            input,
        } => format!(
            "when, of the `{}` rows satisfying `{}`, {test}{}",
            selection.entity.name(),
            selection.filter,
            input
                .as_ref()
                .map_or(String::new(), |guard| format!(" and `{guard}`")),
        ),
        ResolvedCondition::SubjectPredicate { predicate, input } => format!(
            "when the existing subject's stored fields satisfy `{predicate}`{}",
            input
                .as_ref()
                .map_or(String::new(), |guard| format!(" and `{guard}`")),
        ),
        ResolvedCondition::Related {
            via,
            entity,
            test,
            input,
            also,
        } => match test {
            ess_compiler::ir::ResolvedRelatedTest::Absent => format!(
                "when no `{}` carries the identity `{via}` names{}",
                entity.name(),
                input
                    .as_ref()
                    .map_or(String::new(), |guard| format!(" and `{guard}`")),
            ),
            ess_compiler::ir::ResolvedRelatedTest::Holds { predicate } => format!(
                "when the `{}` that `{via}` names satisfies `{predicate}`{}{}",
                entity.name(),
                also.iter().fold(String::new(), |mut rows, row| {
                    let _ = write!(
                        rows,
                        ", the `{}` that `{}` names satisfies `{}`",
                        row.entity.name(),
                        row.via,
                        row.predicate
                    );
                    rows
                }),
                input
                    .as_ref()
                    .map_or(String::new(), |guard| format!(" and `{guard}`")),
            ),
        },
        ResolvedCondition::SubjectState { state, predicate } => format!(
            "when the existing subject is in {state}{}",
            predicate
                .as_ref()
                .map_or(String::new(), |guard| format!(" and `{guard}`")),
        ),
        // The states rather than the answer the author wrote: a plan line is read beside the
        // scenario it produced, and the scenario establishes one of these states before it sends
        // anything. Which ones is the IR's already-resolved partition of the move's `from` set.
        ResolvedCondition::StateChange {
            changes,
            states,
            predicate,
        } => format!(
            "when the existing subject is in {}{}{}",
            states
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            if *changes {
                ", which this branch's move changes rather than restates"
            } else {
                ", the state this branch's move arrives at and therefore restates"
            },
            predicate
                .as_ref()
                .map_or(String::new(), |guard| format!(" and `{guard}`")),
        ),
        ResolvedCondition::SubjectField {
            field,
            equals,
            predicate,
        } => format!("subject {field} == {equals}; input {predicate:?}"),
        ResolvedCondition::Otherwise => "otherwise".to_owned(),
        ResolvedCondition::ExternalWhen { cause, predicate } => {
            format!("externally decided ({cause}) when eligible ({predicate})")
        }
        ResolvedCondition::External { cause } => format!("externally decided ({cause})"),
        ResolvedCondition::ExternalSubject {
            cause,
            predicate,
            input,
        } => format!(
            "externally decided ({cause}) when the existing subject's stored fields satisfy \
             `{predicate}`{}",
            input
                .as_ref()
                .map_or(String::new(), |guard| format!(" and `{guard}`")),
        ),
        ResolvedCondition::WrongState => "from a state no declared move starts in".to_owned(),
        ResolvedCondition::UnknownInstance => "for an identity no record carries".to_owned(),
        ResolvedCondition::InputAbsent => "for a request with no input at all".to_owned(),
        ResolvedCondition::ExistingInstance => {
            "for an identity a record already carries".to_owned()
        }
    }
}

/// An effect as a contract verb.
/// The rows an `instances:` changes (ess/16), as a contract clause: the entity, the filter, the move
/// or removal, and the fields every changed row comes to hold
/// (`docs/design/set-effect-identity-filters.md`, D4).
fn set_subject_clause(
    ir: &EssIr,
    set: &ResolvedSetSubject,
    sets: &[ResolvedPayloadField],
) -> String {
    let entity = &ir.entity(&set.entity).name;
    let filter = &set.filter;
    match &set.effect {
        ResolvedEffect::Deletes => format!(", removes every `{entity}` where `{filter}`"),
        ResolvedEffect::Moves { transition } => format!(
            ", changes every `{entity}` where `{filter}`{}{}",
            moving_phrase(&transition.name),
            setting_phrase(sets)
        ),
        _ => format!(
            ", changes every `{entity}` where `{filter}`{}",
            setting_phrase(sets)
        ),
    }
}

/// The rows one `affects:` entry changes beside the subject (ess/16, ess/22, ess/23), as a contract
/// clause (`docs/design/set-effect-identity-filters.md`, D4).
fn affect_clause(ir: &EssIr, affect: &ResolvedAffect) -> String {
    let entity = &ir.entity(&affect.entity).name;
    if let Some(each) = &affect.each {
        let mut written: Vec<&str> = affect.sets.iter().map(|set| set.target.as_str()).collect();
        written.extend(each.reads.iter().map(|read| read.target.as_str()));
        let setting = if written.is_empty() {
            String::new()
        } else {
            format!(", setting `{}`", written.join("`, `"))
        };
        // From ess/27 (beyond10x/ess#596): only the elements the filter selects, and a held row
        // moved or removed rather than written.
        let mut selected = each
            .filter
            .as_ref()
            .map_or_else(String::new, |filter| format!(" where `{filter}`"));
        // From ess/35 (beyond10x/ess#748): a list that may name one row more than once.
        if each.repeated.is_some() {
            selected.push_str(
                ", applied in list order, each to the row as the earlier ones left it \
                 (`repeated: last_wins`)",
            );
        }
        if affect.deletes {
            return format!(
                ", removes, beside its subject, for each element of `input.{}`{selected}, the held \
                 `{entity}` `{}.{}` names; an element naming no row is skipped",
                each.list, each.binder, each.member
            );
        }
        if let Some(transition) = &affect.moves {
            return format!(
                ", changes, beside its subject, for each element of `input.{}`{selected}, the held \
                 `{entity}` `{}.{}` names{}{setting}; an element naming no row is skipped",
                each.list,
                each.binder,
                each.member,
                moving_phrase(&transition.name)
            );
        }
        return format!(
            ", writes, beside its subject, one `{entity}` per element of `input.{}`{selected}: the \
             row `{}.{}` names, updated if held and created if not{setting}",
            each.list, each.binder, each.member
        );
    }
    let filter = affect
        .filter
        .as_ref()
        .map_or_else(String::new, ToString::to_string);
    if affect.deletes {
        return format!(", removes, beside its subject, every `{entity}` where `{filter}`");
    }
    let moving = affect
        .moves
        .as_ref()
        .map_or_else(String::new, |transition| moving_phrase(&transition.name));
    format!(
        ", changes, beside its subject, every `{entity}` where `{filter}`{moving}{}",
        setting_phrase(&affect.sets)
    )
}

/// A selected row's move, and that a row outside the move's `from` states is skipped.
fn moving_phrase(transition: &str) -> String {
    format!(
        ", moving it along `{transition}` (a row resting outside its `from` states is left as it \
         is)"
    )
}

/// The fields a set effect writes on every row it changes; empty for none.
fn setting_phrase(sets: &[ResolvedPayloadField]) -> String {
    if sets.is_empty() {
        return String::new();
    }
    let fields: Vec<&str> = sets.iter().map(|set| set.target.as_str()).collect();
    format!(", setting `{}`", fields.join("`, `"))
}

fn effect_phrase(effect: &ResolvedEffect) -> String {
    match effect {
        ResolvedEffect::Creates => "creates".to_owned(),
        ResolvedEffect::Moves { transition } => format!("takes `{}` of", transition.name),
        ResolvedEffect::Updates => "updates".to_owned(),
        ResolvedEffect::Preserves => "preserves".to_owned(),
        ResolvedEffect::Deletes => "deletes".to_owned(),
    }
}

/// An event's payload is fully determined.
fn plan_events(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for event in ir.events().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::EventType,
                source: event.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
    }
}

/// An error's payload is fully determined.
fn plan_errors(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for error in ir.errors().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::ErrorType,
                source: error.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
    }
}

/// A view's row type is generated. Its query is generated where the specification fully
/// determines every row it answers ([`crate::view_query`]); otherwise serving it is owed, naming the
/// construct that kept it an obligation.
fn plan_views(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for view in ir.views().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::ViewType,
                source: view.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::ViewQuery,
                source: view.name.to_string(),
            },
            disposition: match crate::view_query::view(ir, view) {
                Ok(()) => SynthesisDisposition::Generated,
                Err(construct) => SynthesisDisposition::Obligation(ImplementationObligation {
                    reason: ObligationReason::Undetermined { construct },
                    contract: view_contract(view),
                }),
            },
        });
    }
}

/// The query's contract: what rows, of what, how fresh.
pub(crate) fn view_contract(view: &ResolvedView) -> String {
    let mut contract = format!(
        "a query answering `{}` with rows projected from `{}` at `{}` consistency",
        view.name,
        view.source,
        view.consistency.as_str()
    );
    if let Some(filter) = &view.filter {
        let _ = write!(contract, ", containing instances where `{filter}`");
    }
    if let Some(aggregation) = &view.aggregation {
        let computing: Vec<String> = aggregation
            .functions
            .iter()
            .map(|(field, aggregate)| format!("`{field} = {aggregate}`"))
            .collect();
        let _ = write!(
            contract,
            ", {}, computing {}",
            aggregation.grouping_clause(),
            computing.join(", ")
        );
    }
    contract
}

/// A mechanical crossing ([`mechanical_conversion`]) is generated; any other declared crossing has
/// a declared *permission* but no declared *computation*, so it is owed.
fn plan_conversions(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for conversion in ir.conversions() {
        let disposition = if mechanical_conversion(ir, conversion).is_some() {
            SynthesisDisposition::Generated
        } else {
            SynthesisDisposition::Obligation(ImplementationObligation {
                reason: ObligationReason::UnspecifiedAlgorithm,
                contract: format!(
                    "a function from `{}` to `{}` — the crossing is permitted ({}), the \
                     computation is not declared",
                    conversion.from, conversion.to, conversion.because
                ),
            })
        };
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::Conversion,
                source: conversion_source(conversion),
            },
            disposition,
        });
    }
}

/// The spelling a conversion capability is filed under: both ends, in the specification's own
/// names.
pub fn conversion_source(conversion: &ResolvedConversion) -> String {
    format!("{} -> {}", conversion.from, conversion.to)
}

/// A declared crossing any emitter can write without a choice: the value of a newtype re-wrapped
/// into another newtype over the same representation, or unwrapped to that representation, and
/// filled present where the target is `Optional`. Every value of the source is a value of the
/// target, as the interpreter reads it: the representation crosses unchanged.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MechanicalConversion<'a> {
    /// The newtype the value has.
    pub from: &'a TypeHandle,
    /// The newtype the representation is wrapped into; `None` where the target is the
    /// representation itself.
    pub into: Option<&'a TypeHandle>,
    /// Whether the target is `Optional`, filled present.
    pub present: bool,
}

impl<'a> MechanicalConversion<'a> {
    /// The declaration the generated crossing is filed beside: the newtype it produces, or, where
    /// it produces a representation that nothing declares, the newtype it reads.
    pub fn owner(&self) -> &'a TypeHandle {
        self.into.unwrap_or(self.from)
    }
}

/// How a conversion crosses, where it is mechanical ([`MechanicalConversion`]). A model-level
/// fact, which is why it is decided here and reused by emitters, rather than decided per target
/// and eventually decided twice.
pub(crate) fn mechanical_conversion<'a>(
    ir: &'a EssIr,
    conversion: &'a ResolvedConversion,
) -> Option<MechanicalConversion<'a>> {
    let ResolvedTypeRef::Declared { name: from } = &conversion.from else {
        return None;
    };
    let ResolvedBody::Newtype {
        of: representation, ..
    } = &ir.named_type(from).body
    else {
        return None;
    };
    let (target, present) = match &conversion.to {
        ResolvedTypeRef::Optional { of } => (of.as_ref(), true),
        target => (target, false),
    };
    if target == representation {
        return Some(MechanicalConversion {
            from,
            into: None,
            present,
        });
    }
    let ResolvedTypeRef::Declared { name: into } = target else {
        return None;
    };
    let ResolvedBody::Newtype { of, .. } = &ir.named_type(into).body else {
        return None;
    };
    (of == representation).then_some(MechanicalConversion {
        from,
        into: Some(into),
        present,
    })
}

/// The declared conversion a value of `from` fills a field of `to` by, and how it crosses, where
/// it is mechanical.
pub(crate) fn mechanical_crossing<'a>(
    ir: &'a EssIr,
    from: &ResolvedTypeRef,
    to: &ResolvedTypeRef,
) -> Option<(&'a ResolvedConversion, MechanicalConversion<'a>)> {
    let conversion = ir
        .conversions()
        .iter()
        .find(|conversion| conversion.from == *from && conversion.to == *to)?;
    mechanical_conversion(ir, conversion).map(|mechanical| (conversion, mechanical))
}

/// A grant is enforced where the specification serves a component, and refused, not owed, where it
/// serves none; the grant itself is generated as data either way.
///
/// Served (beyond10x/ess#265): the generated server is handed the caller the realization
/// authenticated a request as, and checks it against the grant table before the command runs,
/// answering the standard refusal otherwise. How a request proves who sent it is the
/// realization's, and nothing is read from the request itself. Served by nothing: no generated code checks who is calling,
/// because types carry no caller identity; the row says in the same breath that the grant is
/// available as data, so the caller enforces a generated table.
fn plan_actors(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    let served = ir
        .components()
        .values()
        .any(|component| component.reached_by == Reach::Network);
    for actor in ir.actors().values() {
        if served {
            capabilities.push(PlannedCapability {
                capability: Capability {
                    kind: CapabilityKind::ActorGrants,
                    source: actor.name.to_string(),
                },
                disposition: SynthesisDisposition::Generated,
            });
            continue;
        }
        let grants = if actor.may.is_empty() {
            "observes only; it may invoke no command".to_owned()
        } else {
            format!(
                "may invoke {}",
                actor
                    .may
                    .iter()
                    .map(|command| format!("`{command}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::ActorGrants,
                source: actor.name.to_string(),
            },
            disposition: SynthesisDisposition::Refused(SynthesisRefusal {
                reason: RefusalReason::NeedsCallerIdentity,
                stage: RefusalStage::Planning,
                detail: format!(
                    "{grants}; generated as data, not enforced: the grant is available as the \
                     declared actors and the qualified commands each may invoke, and enforcement \
                     stays with the caller, because {}",
                    RefusalReason::NeedsCallerIdentity.describes()
                ),
            }),
        });
    }
}

/// A binding is three capabilities with three honest dispositions: the transformation is
/// generated exactly where every mapped input is determined, the delivery is generated onto the
/// one component that accepts the command, and an escalation — the one failure policy that
/// declares an event — is owed, because nothing declares how that event's fields are filled.
fn plan_bindings(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for binding in ir.bindings().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::BindingTransformation,
                source: binding.name.to_string(),
            },
            disposition: transformation_disposition(ir, binding),
        });
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::BindingDelivery,
                source: binding.name.to_string(),
            },
            disposition: delivery_disposition(ir, binding),
        });
        // A policy selected per refusal (ess/22) owes the same builder where any refusal, or its
        // fallback, escalates.
        let escalates = match binding.on_failure() {
            ResolvedFailure::Escalate { emits } => Some(emits),
            ResolvedFailure::ByRefusal { policy } => policy.escalation(),
            ResolvedFailure::Retry
            | ResolvedFailure::Drop
            | ResolvedFailure::BoundedRetry { .. } => None,
        };
        if let Some(emits) = escalates {
            capabilities.push(PlannedCapability {
                capability: Capability {
                    kind: CapabilityKind::BindingEscalation,
                    source: binding.name.to_string(),
                },
                disposition: SynthesisDisposition::Obligation(ImplementationObligation {
                    reason: ObligationReason::UnspecifiedAlgorithm,
                    contract: format!(
                        "the declared `{emits}`, recording that delivering `{}` for `{}` was \
                         given up on — the event is declared; how its fields are filled from the \
                         failed invocation is not",
                        binding.command, binding.name
                    ),
                }),
            });
        }
    }
}

/// The transformation: generated when every input of the invoked command is filled by a
/// determined mapping, owed otherwise — with the undetermined entries named, because "write the
/// transformation" without them sends the implementor back to diff the plan against the source.
fn periodic_host_refusal(binding: &ResolvedBinding) -> Option<SynthesisDisposition> {
    binding.cause.periodic().map(|periodic| SynthesisDisposition::Refused(SynthesisRefusal {
        reason: RefusalReason::PeriodicHostRequired,
        stage: RefusalStage::Planning,
        detail: format!("periodic binding `{}` requires host authority `{}` on `{}` for lifetime context, fresh reads, fixed-rate {} dispatch and acknowledged stop; native event transport does not implement this host seam", binding.name, periodic.contract.host.authority, periodic.contract.host.owner, periodic.contract.every),
    }))
}
fn transformation_disposition(ir: &EssIr, binding: &ResolvedBinding) -> SynthesisDisposition {
    if let Some(refusal) = periodic_host_refusal(binding) {
        return refusal;
    }
    let undetermined = undetermined_mappings(ir, binding);
    if undetermined.is_empty() {
        SynthesisDisposition::Generated
    } else {
        SynthesisDisposition::Obligation(ImplementationObligation {
            reason: ObligationReason::UnspecifiedAlgorithm,
            contract: format!(
                "a transformation from `{}` to `{}` input — {}",
                binding.cause,
                binding.command,
                undetermined.join("; ")
            ),
        })
    }
}

/// Whether any binding in this model declares `delivery: at_most_once`.
///
/// The question the emitted transport's *description* turns on, and the one that decides whether
/// the caller's `redeliver` needs a dispatch of its own. The generated pump gives each reacting
/// binding one attempt at each logged occurrence — which is what `at_most_once` requires and what
/// `at_least_once` permits — and attempts an occurrence again only for the one binding that asked,
/// out of that binding's own held-back list: `on_failure: retry` after a declared refusal, or an
/// `at_least_once` binding whose attempt an unmet obligation stopped (`attempts_again`). No
/// other binding receives the occurrence twice. The `redeliver` entry point a caller invokes runs
/// every `at_least_once` binding again and no `at_most_once` one, so a model that declares the
/// second word gets a redelivery dispatch that leaves those bindings out. What changes besides is
/// a package doc calling `at_least_once` "the only delivery guarantee the model declares", which
/// is false about a model that declares the other word.
pub fn declares_single_attempt(ir: &EssIr) -> bool {
    ir.bindings()
        .values()
        .any(|binding| matches!(binding.delivery, ess_domain::binding::Delivery::AtMostOnce))
}

/// Whether the pump attempts an occurrence again for this binding when an unmet obligation stopped
/// its attempt.
///
/// `at_least_once` permits a second run, so the occurrence is held back for this binding alone and
/// the next pump attempts it again. `at_most_once` promised one attempt and no redelivery
/// (`ess_domain::binding::Delivery::AtMostOnce`), so its stopped attempt is reported and not
/// repeated; what losing it costs is its `on_failure`'s to say.
pub(crate) fn attempts_again(binding: &ResolvedBinding) -> bool {
    matches!(binding.delivery, ess_domain::binding::Delivery::AtLeastOnce)
}

/// The failure policy in the words a plan's obligation quotes: the word an author wrote, or, for a
/// policy selected per refusal (ess/22), that it is selected — never the fallback's word alone.
fn failure_text(binding: &ResolvedBinding) -> &'static str {
    if binding.refusal_policy.is_some() {
        "selected per refusal"
    } else {
        binding.failure.as_str()
    }
}

/// Whether the generated system keeps a held-back list for this binding: it attempts again after
/// an unmet obligation ([`attempts_again`]), or a declared refusal may be answered with `retry` —
/// universal, bounded (ess/16), or selected per refusal (ess/22).
pub(crate) fn holds_back(binding: &ResolvedBinding) -> bool {
    attempts_again(binding)
        || match binding.on_failure() {
            ResolvedFailure::Retry | ResolvedFailure::BoundedRetry { .. } => true,
            ResolvedFailure::ByRefusal { policy } => policy.actions().any(|action| {
                matches!(
                    action,
                    ess_compiler::ir::ResolvedRefusalAction::Retry { .. }
                )
            }),
            ResolvedFailure::Drop | ResolvedFailure::Escalate { .. } => false,
        }
}

/// The delivery: the one transport this scope holds, generated onto the one declared acceptor.
///
/// The transport is derived, not chosen: the model's delivery words say how many times the command
/// may run and the component surfaces say who invokes whom — so what is generated is an in-process
/// dispatch from the publisher's events to the acceptor's port, delivering each occurrence once,
/// and nothing else, because no other transport is declared anywhere to derive from. One delivery
/// per occurrence satisfies `at_most_once` and is permitted by `at_least_once`, so neither word
/// selects a different transport here; [`declares_single_attempt`] exists only for the emitters'
/// own description of what the model said.
fn delivery_disposition(ir: &EssIr, binding: &ResolvedBinding) -> SynthesisDisposition {
    if let Some(refusal) = periodic_host_refusal(binding) {
        return refusal;
    }
    // An event from an external channel arrives on no in-process pump: nothing in the model
    // publishes it, and its context is bound by the channel (ess/18, beyond10x/ess#195).
    if let Some(context) = &binding.context {
        let fields: Vec<String> = context
            .fields
            .iter()
            .map(|field| format!("`{}: {}`", field.name, field.type_ref))
            .collect();
        return SynthesisDisposition::Obligation(ImplementationObligation {
            reason: ObligationReason::External {
                cause: format!(
                    "the external channel `{}` delivers `{}`",
                    context.authority, binding.cause
                ),
            },
            contract: format!(
                "deliver each occurrence of `{}` arriving on `{}` to `{}` with its delivery \
                 context ({}) bound from that channel and validated against the declared types; \
                 a redelivery carries the context of the occurrence it repeats",
                binding.cause,
                context.authority,
                binding.name,
                fields.join(", ")
            ),
        });
    }
    let acceptors = accepting_components(ir, binding);
    if acceptors.len() == 1 {
        return SynthesisDisposition::Generated;
    }
    let detail = if acceptors.is_empty() {
        format!(
            "reacts to `{}` by invoking `{}` ({}, on failure {}); no declared component accepts \
             `{}`, so there is no surface to deliver to",
            binding.cause,
            binding.command,
            ess_gen::graph::delivery_word(binding.delivery),
            failure_text(binding),
            binding.command,
        )
    } else {
        format!(
            "reacts to `{}` by invoking `{}` ({}, on failure {}); {} components accept `{}` ({}), \
             and choosing among them is not this synthesis's decision",
            binding.cause,
            binding.command,
            ess_gen::graph::delivery_word(binding.delivery),
            failure_text(binding),
            acceptors.len(),
            binding.command,
            acceptors
                .iter()
                .map(|component| format!("`{}`", component.name))
                .collect::<Vec<_>>()
                .join(", "),
        )
    };
    SynthesisDisposition::Refused(SynthesisRefusal {
        reason: RefusalReason::AcceptorUndetermined,
        stage: RefusalStage::Planning,
        detail,
    })
}

/// The components that accept a binding's command, in name order.
///
/// A model-level fact decided here and reused by emitters — the delivery's target is the same
/// answer whether the plan is judging it or a transport is being written from it.
pub(crate) fn accepting_components<'a>(
    ir: &'a EssIr,
    binding: &ResolvedBinding,
) -> Vec<&'a ResolvedComponent> {
    ir.components()
        .values()
        .filter(|component| component.accepts.contains(&binding.command))
        .collect()
}

/// How one command input is filled, where the specification fully determines it.
///
/// Model-level, like [`mechanical_conversion`]: the plan uses it to judge a transformation and an
/// emitter uses it to write one, and a decision made twice is a decision made two ways.
pub(crate) enum DeterminedInput<'a> {
    /// Projection from a preflighted binding-local occurrence.
    Selection {
        /// Shared selection table and nominal handles.
        selection: &'a ess_compiler::ir::ResolvedSelectionPlan,
        /// Selector table entry.
        selector: usize,
        /// Item projection.
        projection: &'a ess_domain::accessor::ProjectionPlan,
        /// Target assignment type.
        target: &'a ResolvedTypeRef,
    },
    /// A typed bounded DAG with identity-first target assignment.
    Accessor {
        /// Resolved source traversal.
        plan: &'a ess_domain::accessor::AccessorPlan,
        /// Compiler-minted nominal references.
        types: &'a BTreeMap<QualifiedName, TypeHandle>,
        /// Admitted command member type.
        target: &'a ResolvedTypeRef,
        /// Existing mechanically declared nominal crossing, when present.
        conversion: Option<&'a TypeHandle>,
    },
    /// The event field's value already has the target type.
    Copy {
        /// The event field.
        field: &'a str,
    },
    /// The event field's value crosses by the declared mechanical conversion.
    Convert {
        /// The event field.
        field: &'a str,
        /// The declared type it is wrapped into.
        to: &'a TypeHandle,
    },
    /// The literal, wrapped outside-in by this chain of newtypes over text, or over a `Boolean`,
    /// `Integer` or `Decimal` constant (beyond10x/ess#445).
    Literal {
        /// The value, as the binding wrote it: the text, or the constant's canonical spelling.
        value: &'a str,
        /// The newtypes around it, outermost first; empty when the target is the primitive itself.
        wraps: Vec<&'a TypeHandle>,
        /// What the value is: `String` for text, or the primitive a constant is a value of.
        primitive: ess_domain::types::Primitive,
    },
    /// The literal names a declared variant of the target enum.
    Variant {
        /// The target enum.
        of: &'a TypeHandle,
        /// The variant, as the binding wrote it.
        value: &'a str,
    },
    /// The input is optional and the binding deliberately leaves it absent — "a decision, not an
    /// omission", in the compiler's own words.
    Omitted,
}

/// What determines one command input under a binding, or `None` where nothing does.
///
/// The determined shapes are the ones the model itself closes. `ess-domain` refuses an unmapped
/// *required* input and a literal into anything but text or an enum's variants, and the compiler
/// verifies event fields and requires a declared crossing where types differ — so what is left
/// undetermined here is exactly one reachable case: a declared crossing other than a re-wrap
/// between two newtypes over one representation. Its computation is the conversion obligation's
/// to satisfy where it is not mechanical; a mapping does not yet call the generated crossing that
/// unwraps a newtype or fills an `Optional`. The other `None` branches are defensive:
/// unrepresentable after validation, but this function does not get to assume that.
pub(crate) fn determined_input<'a>(
    ir: &'a EssIr,
    binding: &'a ResolvedBinding,
    input: &'a ResolvedField,
) -> Option<DeterminedInput<'a>> {
    if binding.selection.as_ref().is_some_and(|selection| {
        selection
            .plan
            .inputs
            .iter()
            .any(|input| input.conversion.is_some())
    }) {
        return None;
    }
    determined_prepared_input(ir, binding, input)
}

/// Determines mapping after the host has supplied every declared prepared selection input.
pub(crate) fn determined_prepared_input<'a>(
    ir: &'a EssIr,
    binding: &'a ResolvedBinding,
    input: &'a ResolvedField,
) -> Option<DeterminedInput<'a>> {
    let Some(mapping) = binding
        .mapping
        .iter()
        .find(|mapping| mapping.target == input.name)
    else {
        return matches!(input.type_ref, ResolvedTypeRef::Optional { .. })
            .then_some(DeterminedInput::Omitted);
    };
    match &mapping.value {
        ResolvedMappingValue::DeliveryContext { .. }
        | ResolvedMappingValue::HostContext { .. }
        | ResolvedMappingValue::HostRead { .. } => None,
        ResolvedMappingValue::Selection {
            selector,
            projection,
            ..
        } => {
            let selection = binding.selection.as_ref()?;
            if mapping.conversion.is_some() {
                return None;
            }
            Some(DeterminedInput::Selection {
                selection,
                selector: *selector,
                projection,
                target: &mapping.target_type,
            })
        }
        ResolvedMappingValue::EventField { field, type_ref } => {
            if mapping.conversion.is_none() {
                return Some(DeterminedInput::Copy { field });
            }
            let (ResolvedTypeRef::Declared { name: from }, ResolvedTypeRef::Declared { name: to }) =
                (type_ref, &mapping.target_type)
            else {
                return None;
            };
            let (
                ResolvedBody::Newtype { of: from_inner, .. },
                ResolvedBody::Newtype { of: to_inner, .. },
            ) = (&ir.named_type(from).body, &ir.named_type(to).body)
            else {
                return None;
            };
            (from_inner == to_inner).then_some(DeterminedInput::Convert { field, to })
        }
        ResolvedMappingValue::EventAccessor {
            plan,
            types,
            type_ref,
        } => {
            let conversion = if mapping.conversion.is_none() {
                None
            } else {
                let (
                    ResolvedTypeRef::Declared { name: from },
                    ResolvedTypeRef::Declared { name: to },
                ) = (type_ref, &mapping.target_type)
                else {
                    return None;
                };
                let (
                    ResolvedBody::Newtype { of: left, .. },
                    ResolvedBody::Newtype { of: right, .. },
                ) = (&ir.named_type(from).body, &ir.named_type(to).body)
                else {
                    return None;
                };
                if left != right {
                    return None;
                }
                Some(to)
            };
            Some(DeterminedInput::Accessor {
                plan,
                types,
                target: &mapping.target_type,
                conversion,
            })
        }
        ResolvedMappingValue::Literal { value } => {
            if let ResolvedTypeRef::Declared { name } = &mapping.target_type {
                if matches!(&ir.named_type(name).body, ResolvedBody::Enum { .. }) {
                    return Some(DeterminedInput::Variant { of: name, value });
                }
            }
            let mut wraps = Vec::new();
            literal_primitive(ir, &mapping.target_type, &mut wraps).map(|primitive| {
                DeterminedInput::Literal {
                    value,
                    wraps,
                    primitive,
                }
            })
        }
    }
}

/// The primitive a literal fills under however many newtype wrappers — text, or a `Boolean`,
/// `Integer` or `Decimal` constant (beyond10x/ess#445) — collecting the wrappers outermost-first on
/// the way down. `None` for anything else, which stays an obligation.
fn literal_primitive<'a>(
    ir: &'a EssIr,
    target: &'a ResolvedTypeRef,
    wraps: &mut Vec<&'a TypeHandle>,
) -> Option<ess_domain::types::Primitive> {
    use ess_domain::types::Primitive;
    match target {
        ResolvedTypeRef::Primitive {
            name:
                name
                @ (Primitive::String | Primitive::Boolean | Primitive::Integer | Primitive::Decimal),
        } => Some(*name),
        ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
            ResolvedBody::Newtype { of, .. } => {
                wraps.push(name);
                literal_primitive(ir, of, wraps)
            }
            ResolvedBody::Struct { .. }
            | ResolvedBody::Enum { .. }
            | ResolvedBody::Union { .. } => None,
        },
        ResolvedTypeRef::Primitive { .. }
        | ResolvedTypeRef::Optional { .. }
        | ResolvedTypeRef::List { .. }
        | ResolvedTypeRef::Map { .. } => None,
    }
}

/// The undetermined entries of a binding's mapping, each as a phrase naming its own facts.
fn undetermined_mappings(ir: &EssIr, binding: &ResolvedBinding) -> Vec<String> {
    let command = ir.command(&binding.command);
    let mut undetermined = Vec::new();
    for input in &command.input {
        if determined_input(ir, binding, input).is_some() {
            continue;
        }
        let Some(mapping) = binding
            .mapping
            .iter()
            .find(|mapping| mapping.target == input.name)
        else {
            undetermined.push(format!("`{}` has no mapping", input.name));
            continue;
        };
        undetermined.push(match &mapping.value {
            ResolvedMappingValue::DeliveryContext { field, .. } => format!(
                "`{}` requires delivery context field `{field}`, which the external channel \
                 supplies with each occurrence",
                mapping.target
            ),
            ResolvedMappingValue::HostContext { field, .. }
            | ResolvedMappingValue::HostRead { field, .. } => {
                format!("`{}` requires host field `{field}`", mapping.target)
            }
            ResolvedMappingValue::EventField { field, .. } => format!(
                "`{}` is filled from event field `{field}` through the declared crossing to `{}`, \
                 whose computation is owed",
                mapping.target, mapping.target_type
            ),
            ResolvedMappingValue::EventAccessor { plan, .. } => format!(
                "`{}` from `{}` requires the declared host conversion to `{}`",
                mapping.target,
                plan.path(),
                mapping.target_type
            ),
            ResolvedMappingValue::Selection { selector, .. } => format!("selection-input-conversion: `{}` uses selector {selector}; its exact input preparation or result conversion remains host owned", mapping.target),
            ResolvedMappingValue::Literal { value } => format!(
                "`{}` is filled from the literal `{value}`, and no reading of it as `{}` is \
                 declared",
                mapping.target, mapping.target_type
            ),
        });
    }
    undetermined
}

/// A component's port surface is fully determined: which commands it accepts, which events it
/// publishes and which views its domains declare are all validated declarations, and the handlers
/// behind the surface are the behaviour obligations the plan already carries.
fn plan_components(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for component in ir.components().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::ComponentPort,
                source: component.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
        // The second transport this scope holds, and the second one derived rather than chosen. A
        // binding's delivery word determines an in-process log; a component's `reached_by:
        // network` determines that the surface exists on a wire, and the only wire contract this
        // repository projects for a command surface is the `OpenAPI` document — so the transport is
        // HTTP, serving exactly the routes that document declares. A specification that says
        // nothing about reach contributes no capability here at all, which is why the normative
        // example's plan is the same document it was before this word existed.
        if component.reached_by != Reach::Network {
            continue;
        }
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::ComponentTransport,
                source: component.name.to_string(),
            },
            disposition: SynthesisDisposition::Generated,
        });
    }
}

/// Every answer a served surface's generated behaviour asks its context for and the generated
/// server's context does not give: a value it leaves to the implementation and cannot assign, a
/// caller attribute it reads, an external branch it asks about. An obligation each, named by the
/// command and where the command asks, so the plan counts what the served entry would refuse to
/// start over and the entry's refusal names the same source. A command whose behaviour is itself
/// owed contributes none: its behaviour obligation already covers everything it would ask for.
fn plan_context_answers(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    let generated: BTreeSet<&str> = capabilities
        .iter()
        .filter(|planned| {
            planned.capability.kind == CapabilityKind::CommandBehavior
                && planned.disposition == SynthesisDisposition::Generated
        })
        .map(|planned| planned.capability.source.as_str())
        .collect();
    let mut served = BTreeSet::new();
    for component in ir.components().values() {
        if component.reached_by == Reach::Network {
            served.extend(crate::served::Reachable::of(ir, component).commands);
        }
    }
    let mut assigned = BTreeMap::new();
    let mut callers = BTreeMap::new();
    let mut externals = BTreeMap::new();
    for name in &served {
        if !generated.contains(name.to_string().as_str()) {
            continue;
        }
        let command = &ir.commands()[name];
        for (source, asked) in crate::served::assigned(ir, command) {
            if crate::served::answered(ir, &asked.type_ref) {
                continue;
            }
            let obligation = ImplementationObligation {
                contract: format!(
                    "answer the context's request for a `{}` each time `{}` takes `{}`, through \
                     a context implementation linked into the served entry",
                    asked.type_ref, command.name, asked.outcome.name
                ),
                reason: ObligationReason::Assigned {
                    type_ref: asked.type_ref.to_string(),
                },
            };
            assigned.insert(source, obligation);
        }
        for (source, (attribute, type_ref)) in crate::served::callers(ir, command) {
            let obligation = ImplementationObligation {
                contract: format!(
                    "answer the authenticated caller's `{attribute}` each time `{}` reads it, \
                     through a context implementation linked into the served entry",
                    command.name
                ),
                reason: ObligationReason::Caller {
                    attribute,
                    type_ref: type_ref.to_string(),
                },
            };
            callers.insert(source, obligation);
        }
        for (source, (outcome, cause)) in crate::served::externals(command) {
            let obligation = ImplementationObligation {
                contract: format!(
                    "answer whether `{}` takes `{}` each time it asks, through a context \
                     implementation linked into the served entry",
                    command.name, outcome.name
                ),
                reason: ObligationReason::External {
                    cause: cause.to_owned(),
                },
            };
            externals.insert(source, obligation);
        }
    }
    for (kind, owed) in [
        (CapabilityKind::AssignedValue, assigned),
        (CapabilityKind::CallerAttribute, callers),
        (CapabilityKind::ExternalAnswer, externals),
    ] {
        capabilities.extend(
            owed.into_iter()
                .map(|(source, obligation)| PlannedCapability {
                    capability: Capability { kind, source },
                    disposition: SynthesisDisposition::Obligation(obligation),
                }),
        );
    }
}

/// A component's step (ess/38) is run by a loop, and this synthesis emits none: each step is
/// refused by name, for every target.
fn plan_component_steps(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for component in ir.components().values() {
        for (index, step) in component.steps.iter().enumerate() {
            capabilities.push(PlannedCapability {
                capability: Capability {
                    kind: CapabilityKind::ComponentStep,
                    source: format!("{}.steps[{index}]", component.name),
                },
                disposition: SynthesisDisposition::Refused(SynthesisRefusal {
                    reason: RefusalReason::StepLoopDeferred,
                    stage: RefusalStage::Planning,
                    detail: format!(
                        "the {} step of `{}` runs `{}` as `{}`; {}",
                        step.form.as_str(),
                        component.name,
                        step.command.name(),
                        step.actor.name(),
                        RefusalReason::StepLoopDeferred.describes()
                    ),
                }),
            });
        }
    }
}

/// A workload is a runtime requirement, and this synthesis emits no runtime.
fn plan_workloads(ir: &EssIr, capabilities: &mut Vec<PlannedCapability>) {
    for workload in ir.workloads().values() {
        capabilities.push(PlannedCapability {
            capability: Capability {
                kind: CapabilityKind::Workload,
                source: workload.component.to_string(),
            },
            disposition: SynthesisDisposition::Refused(SynthesisRefusal {
                reason: RefusalReason::TopologyDeferred,
                stage: RefusalStage::Planning,
                detail: format!(
                    "requires at least {} replica(s); {}",
                    workload.replicas.min,
                    RefusalReason::TopologyDeferred.describes()
                ),
            }),
        });
    }
}

/// Recover typed compiler references from the admitted accessor's handle table.
pub(crate) fn accessor_type(
    source: &ess_domain::TypeRef,
    types: &BTreeMap<QualifiedName, TypeHandle>,
) -> ResolvedTypeRef {
    use ess_domain::TypeRef;
    match source {
        TypeRef::Primitive(name) => ResolvedTypeRef::Primitive { name: *name },
        TypeRef::Named(name) => ResolvedTypeRef::Declared {
            name: types[name].clone(),
        },
        TypeRef::Optional(of) => ResolvedTypeRef::Optional {
            of: Box::new(accessor_type(of, types)),
        },
        TypeRef::List(of) => ResolvedTypeRef::List {
            of: Box::new(accessor_type(of, types)),
        },
        TypeRef::Map(key, value) => ResolvedTypeRef::Map {
            key: *key,
            value: Box::new(accessor_type(value, types)),
        },
    }
}
