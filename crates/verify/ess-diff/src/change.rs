//! The typed change vocabulary: one variant per thing that can differ, and no untyped escape hatch.
//!
//! Design §10. A generic `path + before JSON + after JSON` change is easy to produce and impossible
//! to reason about: nothing downstream can ask "did an actor lose authority" without re-parsing a
//! path, and a new ESS construct appears in it silently, as one more path nobody decided about. A
//! closed vocabulary makes the opposite true — a construct added to the model does not compile until
//! someone has decided how it compares.
//!
//! # There is no `Modified` catch-all
//!
//! Design §11 sketches `ChangeKind { Added, Removed, Modified }` beside the typed detail. It is not
//! carried, because the detail already says which of the three a change is and a second field
//! saying the same thing is a second field that can disagree — the reasoning
//! [`ResolvedTypeRef::declared`](ess_compiler::ir::ResolvedTypeRef::declared) is derived by, one
//! level up. A consumer filtering for additions reads `kind` on the detail.
//!
//! # Every family is complete over the struct it compares
//!
//! The point of a closed vocabulary is lost if it is closed over the wrong set, so each family's
//! variants are checked against the `Resolved*` struct they describe, field by field:
//!
//! | family | fields covered |
//! |---|---|
//! | [`SystemChange`] | `EssIr::{version, summary}` — `system` is the refusal, and `naming` is a field no document can set |
//! | [`DomainChange`] | which keys `EssIr::domains` holds — a domain's member sets are each construct's own `domain`, compared by that construct's family; from `ess-diff/20` the `naming` of a domain both revisions declare, its `display` and `summary`, while its `wire` stays residual |
//! | [`TypeChange`] | `ResolvedType::{body, naming, reading}`, and `body` down to every arm of `ResolvedBody` |
//! | [`EntityChange`] | `ResolvedEntity::{domain, identity, fields, lifecycle, invariants, naming}` — `state_type` is derived from the name, and the lifecycle's *state set* is the synthesised `<Entity>.State` enum, which the type family already reports variant by variant |
//! | [`CommandChange`] | `ResolvedCommand::{domain, input, outcomes, naming, await_within}` — `system_issued` is a pure function of the grants and the actors' `system`, each compared on its own — and each outcome down to `ResolvedOutcome::{condition, subject, replays, complete_refusal, emits, payload, error, error_payload, refuses, accepts_nothing, returns, summary, sets, decided_by_caller, instances, affects}` — `test_strategy` is a pure function of the condition (`OutcomeCondition::test_strategy`) and `retains_result` of every outcome's `replays`, so comparing either would report one edit twice; `refs` stays residual |
//! | [`EventChange`] | `ResolvedEvent::{domain, fields, naming}` |
//! | [`ErrorChange`] | `ResolvedError::{domain, summary, fields, naming}` |
//! | [`ViewChange`] | `ResolvedView::{domain, source, fields, filter, consistency, naming}` — `assertion_style` is a pure function of the consistency (`Consistency::assertion_style`) |
//! | [`ActorChange`] | `ResolvedActor::{domain, may, naming, system}` |
//! | [`ComponentChange`] | `ResolvedComponent::{owns, accepts, publishes, naming}` |
//! | [`BindingChange`] | `ResolvedBinding::{cause, context, command, mapping, failure, escalation, naming}` — the context's channel and each field's name, type and wire name are part of the cause, a context field's display name and summary have kinds of their own; `delivery` has one inhabitant, so a change kind for it could never fire (see `a_binding_still_has_one_delivery_a_document_can_write` in `tests/canonical.rs`) |
//!
//! `name` is the map key in every case, so it is identity rather than a comparable field: a change
//! of name is an [`Added`](TypeChange::Added) and a [`Removed`](TypeChange::Removed), never a
//! rename. Design §6, and it is deliberate — see [`mod@crate::diff`].
//!
//! # A predicate can only ever be *changed*
//!
//! Gap register D-1, executed. Where a construct's sub-part is a predicate — an entity's or a
//! type's invariants, an outcome's `when`, a view's filter — the comparison is **conservative
//! canonical equality** over the parsed [`Predicate`](ess_primitives::predicate::Predicate), and the
//! only two outcomes are silence (canonically equal) and [`Changed`](SemanticRelation::Changed)
//! (canonically different). No direction is ever derived: implication between predicates is a proof
//! obligation, not a comparison, and it stays refused. That is structural, not remembered — every
//! predicate-bearing change kind's `relation` is a `const fn` returning
//! [`Changed`](SemanticRelation::Changed) without reading the predicates at all, so there is no
//! code path on which the content of a predicate could decide a direction.

use std::fmt;

use ess_conformance::scenario::{
    ActorRef, BindingRef, CommandRef, ComponentRef, DeclaredTypeRef, DomainRef, EntityRef,
    ErrorRef, EssSemanticRef, EventRef, ViewRef,
};
use ess_domain::name::{QualifiedName, Version};

/// The words an `outcome-sets-changed` entry ends with where it writes the identity of the row an
/// `updates:` re-keys (ess/23, beyond10x/ess#429, `docs/design/identity-changing-updates.md`):
/// `name <- input.new_name, re-keying the record`.
pub(crate) const REKEYING: &str = ", re-keying the record";

/// The clause an `outcome-sets-changed` line says: what the branch writes moved, and — where one
/// side writes the identity of the row an `updates:` re-keys (ess/23, beyond10x/ess#429) — that
/// the branch now, or no longer, re-keys the record by it.
fn sets_clause(outcome: &str, before: &[String], after: &[String]) -> String {
    let rekeyed = |entries: &[String]| {
        entries.iter().find_map(|entry| {
            entry
                .strip_suffix(REKEYING)
                .and_then(|written| written.split(" <- ").next())
                .map(str::to_owned)
        })
    };
    match (rekeyed(before), rekeyed(after)) {
        (None, Some(identity)) => format!(
            "outcome `{outcome}` determined subject fields changed; it now re-keys the record by \
             `{identity}`"
        ),
        (Some(identity), None) => format!(
            "outcome `{outcome}` determined subject fields changed; it no longer re-keys the \
             record by `{identity}`"
        ),
        _ => format!("outcome `{outcome}` determined subject fields changed"),
    }
}

/// Where a change sits in the canonical order.
///
/// Design §60 makes the category order a **format contract** rather than an accident of iteration,
/// and this enum is that contract: the declaration order below is the sort order, and it is design
/// §60's own list restricted to the eleven families this crate compares — wave 5's six, the four
/// W7.2 added, and `domain` (`ess-diff/15`, beyond10x/ess#469), each in the position §60 already
/// reserved for it. Alphabetical order would put `actor` before `system`, which no reader of the
/// document asked for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum ChangeCategory {
    /// The specification itself: its version, its naming, its summary.
    System,
    /// A domain entered in, or dropped from, the system's `domains:` list.
    Domain,
    /// A declared type.
    Type,
    /// An entity.
    Entity,
    /// A command.
    Command,
    /// An event.
    Event,
    /// A declared error.
    Error,
    /// A view.
    View,
    /// An actor.
    Actor,
    /// A component.
    Component,
    /// A binding.
    Binding,
}

impl ChangeCategory {
    /// How it is written, in an id and in the document.
    ///
    /// One spelling, produced once: the id segment and the serialised `category` field are the same
    /// string, so a reader who greps for a change id finds the change.
    pub const fn written(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Domain => "domain",
            Self::Type => "type",
            Self::Entity => "entity",
            Self::Command => "command",
            Self::Event => "event",
            Self::Error => "error",
            Self::View => "view",
            Self::Actor => "actor",
            Self::Component => "component",
            Self::Binding => "binding",
        }
    }
}

impl fmt::Display for ChangeCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.written())
    }
}

/// What one change is called, derived from the change's own content.
///
/// `type/catalog.pricing.Currency/variant-added/CHF`. Four parts, and they are design §60's four
/// ordering keys in design §60's order — semantic category, subject identity, change subtype, nested
/// member identity — so sorting a delta by id *is* putting it in canonical order, rather than being
/// a second rule that has to agree with the first.
///
/// # Why not a counter
///
/// Wave 4 answered this for [`ScenarioId`](ess_conformance::scenario::ScenarioId) and paid for the
/// answer: a monotonic counter renumbers every id after the one that was inserted, so anything
/// stored against those keys — a review comment, a suppression, an impact record — comes to name a
/// different thing without anything having been edited. An id derived from content moves only when
/// the thing it names moves.
///
/// # Why not a hash
///
/// A hashed id is stable too, and it is unreadable. `sha256(…)[..16]` in a review comment tells the
/// next reader nothing, and this repository's own digest documentation makes the same point from the
/// other side — a 64-character line nobody reads is worse than a short one someone checks. The four
/// parts are already the content; rendering them *is* the derivation.
///
/// # It is not parsed for meaning
///
/// Invariant 13's rule applied one level up. The id is for quoting and for ordering; the typed
/// change beside it is what code reads. Nothing in this crate parses an id back into its parts, and
/// [`RawEssDelta`](crate::RawEssDelta) compares a declared id against a derived one as text rather
/// than taking it apart.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChangeId {
    /// The semantic category — the first ordering key.
    category: ChangeCategory,
    /// Which construct, by its stable name.
    subject: String,
    /// Which kind of change.
    ///
    /// `&'static str` on purpose: the subtype word is a constant of the change variant and is never
    /// read out of a document, which is what keeps an id derivable rather than declarable. There is
    /// no way to build a `ChangeId` carrying a subtype no change produces.
    subtype: &'static str,
    /// The member inside the subject that moved, where there is one: a variant, a field, a granted
    /// command.
    member: Option<String>,
}

impl ChangeId {
    /// The category this change belongs to.
    pub fn category(&self) -> ChangeCategory {
        self.category
    }

    /// The construct the change is about.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Which kind of change it is, as one word.
    pub fn subtype(&self) -> &'static str {
        self.subtype
    }

    /// The member inside the subject that moved, where the change names one.
    pub fn member(&self) -> Option<&str> {
        self.member.as_deref()
    }
}

impl fmt::Display for ChangeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.category, self.subject, self.subtype)?;
        if let Some(member) = &self.member {
            write!(f, "/{member}")?;
        }
        Ok(())
    }
}

impl serde::Serialize for ChangeId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// How a change relates the two revisions, where that is mechanically decidable.
///
/// Three variants, not design §21's seven. `Equivalent`, `Strengthened`, `Weakened` and `Unknown`
/// each need a comparison this slice does not make — the first three need an ordering over
/// predicates or consistency levels, and `Unknown` only means something once there is a comparison
/// that can fail to decide. A variant nothing can produce is a refusal that cannot fire, which is
/// the defect class `docs/reviews/2026-08-20-guard-efficacy-review.md` was written about.
///
/// So: two ways to widen what the system permits, two ways to narrow it, and everything else is
/// [`Changed`](Self::Changed) — a real answer, not a shrug. It says the revisions differ here and
/// that no direction follows from the difference alone.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum SemanticRelation {
    /// The revision permits something it did not permit before.
    ///
    /// An actor gained a command it may invoke; an enum or a union gained a variant. Both are a
    /// larger set of accepted values, and both are decidable by set membership alone.
    Expanded,
    /// The revision no longer permits something it permitted before.
    ///
    /// The mirror of [`Expanded`](Self::Expanded), and the direction that breaks a deployed caller:
    /// a grant removed is an authorization that now fails, and a variant removed is a value that now
    /// does not parse.
    Narrowed,
    /// The revisions differ, and no direction follows from the difference.
    Changed,
}

impl SemanticRelation {
    /// How it is written.
    pub const fn written(self) -> &'static str {
        match self {
            Self::Expanded => "expanded",
            Self::Narrowed => "narrowed",
            Self::Changed => "changed",
        }
    }

    /// The word a text report uses for it — what it does, rather than what it is called.
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Expanded => "widens",
            Self::Narrowed => "narrows",
            Self::Changed => "changes",
        }
    }
}

impl fmt::Display for SemanticRelation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.written())
    }
}

/// One semantic change: which construct moved, and what happened to it.
///
/// The subject and the detail are paired by the variant rather than carried side by side, which is
/// what makes an impossible combination unrepresentable: there is no way to attach a
/// [`GrantAdded`](ActorChange::GrantAdded) to an event, because the only place an [`ActorChange`]
/// appears is beside an [`ActorRef`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "category", rename_all = "kebab-case")]
pub enum SemanticChange {
    /// The specification itself moved.
    System {
        /// Which system — the same name on both sides, because a pair that disagrees is refused.
        subject: QualifiedName,
        /// What moved.
        changed: SystemChange,
    },
    /// A domain arrived or went away (`ess-diff/15`).
    Domain {
        /// Which domain.
        subject: DomainRef,
        /// What moved.
        changed: DomainChange,
    },
    /// A declared type moved.
    Type {
        /// Which type.
        subject: DeclaredTypeRef,
        /// What moved.
        changed: TypeChange,
    },
    /// An entity moved.
    Entity {
        /// Which entity.
        subject: EntityRef,
        /// What moved.
        changed: EntityChange,
    },
    /// A command moved.
    Command {
        /// Which command.
        subject: CommandRef,
        /// What moved.
        changed: CommandChange,
    },
    /// An event moved.
    Event {
        /// Which event.
        subject: EventRef,
        /// What moved.
        changed: EventChange,
    },
    /// A declared error moved.
    Error {
        /// Which error.
        subject: ErrorRef,
        /// What moved.
        changed: ErrorChange,
    },
    /// A view moved.
    View {
        /// Which view.
        subject: ViewRef,
        /// What moved.
        changed: ViewChange,
    },
    /// An actor moved.
    Actor {
        /// Which actor.
        subject: ActorRef,
        /// What moved.
        changed: ActorChange,
    },
    /// A component moved.
    Component {
        /// Which component.
        subject: ComponentRef,
        /// What moved.
        changed: ComponentChange,
    },
    /// A binding moved.
    Binding {
        /// Which binding.
        subject: BindingRef,
        /// What moved.
        changed: BindingChange,
    },
}

/// How two declared alphabets relate, by set membership alone
/// (`docs/design/string-alphabet-and-length.md`, section 6). No alphabet admits every character.
fn alphabet_relation(before: Option<&str>, after: Option<&str>) -> SemanticRelation {
    let set = |alphabet: &str| {
        alphabet
            .chars()
            .collect::<std::collections::BTreeSet<char>>()
    };
    match (before, after) {
        (None, Some(_)) => SemanticRelation::Narrowed,
        (Some(_), None) => SemanticRelation::Expanded,
        (Some(was), Some(is)) => {
            let (was, is) = (set(was), set(is));
            if was != is && is.is_superset(&was) {
                SemanticRelation::Expanded
            } else if was != is && is.is_subset(&was) {
                SemanticRelation::Narrowed
            } else {
                SemanticRelation::Changed
            }
        }
        (None, None) => SemanticRelation::Changed,
    }
}

/// How two declared prefixes relate (beyond10x/ess#219). Declaring one narrows and dropping one
/// widens; a replacement that extends the old prefix narrows, one the old prefix extends widens,
/// and any other replacement is `Changed`.
fn prefix_relation(before: Option<&String>, after: Option<&String>) -> SemanticRelation {
    match (before, after) {
        (None, Some(_)) => SemanticRelation::Narrowed,
        (Some(_), None) => SemanticRelation::Expanded,
        (Some(was), Some(is)) if was != is && is.starts_with(was.as_str()) => {
            SemanticRelation::Narrowed
        }
        (Some(was), Some(is)) if was != is && was.starts_with(is.as_str()) => {
            SemanticRelation::Expanded
        }
        _ => SemanticRelation::Changed,
    }
}

impl SemanticChange {
    /// The first document version that can represent this change without losing meaning.
    ///
    /// Not `const`: a cause change is `ess-diff/10` vocabulary when either side is an `external`
    /// cause (ess/18, beyond10x/ess#195), and that is read through the boxed cause.
    #[allow(clippy::too_many_lines)]
    pub fn minimum_format(&self) -> u32 {
        match self {
            Self::Type {
                changed:
                    TypeChange::RepresentationChanged {
                        admits: Some(_), ..
                    },
                ..
            } => crate::admits::ADMITS_DELTA_FORMAT,
            Self::Type {
                changed: TypeChange::UndeclaredFieldsChanged { .. },
                ..
            }
            | Self::Command {
                changed: CommandChange::ResponseUndeclaredFieldsChanged { .. },
                ..
            } => UNDECLARED_FIELDS_DELTA_FORMAT,
            Self::Type {
                changed: TypeChange::ShorthandChanged { .. },
                ..
            } => SHORTHAND_DELTA_FORMAT,
            Self::Type {
                changed: TypeChange::OrderedChanged { .. },
                ..
            } => ORDERED_DELTA_FORMAT,
            Self::Component {
                changed:
                    ComponentChange::StepAdded { .. }
                    | ComponentChange::StepRemoved { .. }
                    | ComponentChange::StepChanged { .. },
                ..
            } => STEPS_DELTA_FORMAT,
            Self::View {
                changed: ViewChange::AbsentChanged { .. },
                ..
            } => ABSENT_DELTA_FORMAT,
            Self::View {
                changed: ViewChange::FieldSourceChanged { .. },
                ..
            } => FIELD_SOURCE_DELTA_FORMAT,
            Self::Entity {
                changed: EntityChange::TransitionSummaryChanged { .. },
                ..
            } => TRANSITION_SUMMARY_DELTA_FORMAT,
            Self::Actor {
                changed: ActorChange::SystemChanged { .. },
                ..
            }
            | Self::Command {
                changed: CommandChange::AwaitWithinChanged { .. },
                ..
            } => SYSTEM_ISSUED_DELTA_FORMAT,
            Self::Domain { changed, .. } if changed.is_naming() => DOMAIN_NAMING_DELTA_FORMAT,
            Self::Domain { .. } => DOMAIN_DELTA_FORMAT,
            Self::Command { changed, .. } if changed.is_compensation() => 14,
            Self::Binding { changed, .. } if changed.is_refusal_policy() => 14,
            Self::Binding {
                changed: BindingChange::PredicateChanged { .. },
                ..
            } => crate::compatibility::CLASSIFIED_DELTA_FORMAT,
            Self::Binding {
                changed: BindingChange::CauseChanged { before, after },
                ..
            } if matches!(**before, ess_domain::binding::BindingCause::External(_))
                || matches!(**after, ess_domain::binding::BindingCause::External(_)) =>
            {
                10
            }
            Self::Binding {
                changed:
                    BindingChange::ContextFieldDisplayChanged { .. }
                    | BindingChange::ContextFieldSummaryChanged { .. },
                ..
            } => 10,
            Self::Command { changed, .. } if changed.is_one_time_response() => 13,
            Self::Command { changed, .. } if changed.is_diff_12() => 12,
            Self::Type { changed, .. } if changed.is_prefix() => 11,
            Self::View {
                changed: ViewChange::PagingChanged { .. },
                ..
            }
            | Self::Command {
                changed: CommandChange::OutcomeSetEffectChanged { .. },
                ..
            } => 9,
            Self::Type {
                changed: TypeChange::AlphabetChanged { .. },
                ..
            }
            | Self::Command {
                changed: CommandChange::InputExampleChanged { .. },
                ..
            } => 8,
            Self::View {
                changed:
                    ViewChange::GroupingChanged { .. } | ViewChange::FieldAggregateChanged { .. },
                ..
            } => 7,
            Self::Command {
                changed:
                    CommandChange::OutcomeReplayChanged { .. }
                    | CommandChange::OutcomeObservationChanged { .. },
                ..
            } => 6,
            Self::Type {
                changed:
                    TypeChange::VariantWireNameChanged { .. }
                    | TypeChange::VariantDisplayNameChanged { .. }
                    | TypeChange::VariantSummaryChanged { .. },
                ..
            } => 5,
            Self::Error {
                changed:
                    ErrorChange::WireNameChanged { .. }
                    | ErrorChange::DisplayNameChanged { .. }
                    | ErrorChange::NamingSummaryChanged { .. },
                ..
            }
            | Self::Command {
                changed:
                    CommandChange::ResponseChanged { .. }
                    | CommandChange::OutcomeResponsePayloadChanged { .. },
                ..
            } => 4,
            Self::Binding {
                changed:
                    BindingChange::CauseChanged { .. } | BindingChange::SelectionPlanChanged { .. },
                ..
            }
            | Self::Type {
                changed: TypeChange::ReadingContractChanged { .. },
                ..
            } => 3,
            Self::System {
                changed: SystemChange::UnclassifiedChanged,
                ..
            }
            | Self::Entity {
                changed: EntityChange::RelationsChanged { .. },
                ..
            }
            | Self::Component {
                changed: ComponentChange::ReachChanged { .. } | ComponentChange::CliChanged { .. },
                ..
            }
            | Self::Command {
                changed:
                    CommandChange::OutcomeSetsChanged { .. }
                    | CommandChange::OutcomeRefusesChanged { .. },
                ..
            }
            | Self::View {
                changed: ViewChange::ParamsChanged { .. } | ViewChange::RankingChanged { .. },
                ..
            } => 2,
            _ => 1,
        }
    }

    /// Which category it belongs to.
    pub fn category(&self) -> ChangeCategory {
        match self {
            Self::System { .. } => ChangeCategory::System,
            Self::Domain { .. } => ChangeCategory::Domain,
            Self::Type { .. } => ChangeCategory::Type,
            Self::Entity { .. } => ChangeCategory::Entity,
            Self::Command { .. } => ChangeCategory::Command,
            Self::Event { .. } => ChangeCategory::Event,
            Self::Error { .. } => ChangeCategory::Error,
            Self::View { .. } => ChangeCategory::View,
            Self::Actor { .. } => ChangeCategory::Actor,
            Self::Component { .. } => ChangeCategory::Component,
            Self::Binding { .. } => ChangeCategory::Binding,
        }
    }

    /// The construct this change is about, as a stable ESS semantic name.
    ///
    /// `None` for a [`System`](Self::System) change, and that is not an oversight: the system is not
    /// a construct declared *inside* the specification, so [`EssSemanticRef`] has no name for one —
    /// and inventing a twelfth variant here would be a name no other tool in this workspace resolves.
    /// [`Self::subject_name`] is what an id and a report use, and it answers for all six.
    pub fn subject(&self) -> Option<EssSemanticRef> {
        match self {
            Self::System { .. } => None,
            Self::Domain { subject, .. } => Some(subject.clone().into()),
            Self::Type { subject, .. } => Some(subject.clone().into()),
            Self::Entity { subject, .. } => Some(subject.clone().into()),
            Self::Command { subject, .. } => Some(subject.clone().into()),
            Self::Event { subject, .. } => Some(subject.clone().into()),
            Self::Error { subject, .. } => Some(subject.clone().into()),
            Self::View { subject, .. } => Some(subject.clone().into()),
            Self::Actor { subject, .. } => Some(subject.clone().into()),
            Self::Component { subject, .. } => Some(subject.clone().into()),
            Self::Binding { subject, .. } => Some(subject.clone().into()),
        }
    }

    /// The construct's name, as it is written.
    pub fn subject_name(&self) -> String {
        match self {
            Self::System { subject, .. } => subject.to_string(),
            Self::Domain { subject, .. } => subject.to_string(),
            Self::Type { subject, .. } => subject.to_string(),
            Self::Entity { subject, .. } => subject.to_string(),
            Self::Command { subject, .. } => subject.to_string(),
            Self::Event { subject, .. } => subject.to_string(),
            Self::Error { subject, .. } => subject.to_string(),
            Self::View { subject, .. } => subject.to_string(),
            Self::Actor { subject, .. } => subject.to_string(),
            Self::Component { subject, .. } => subject.to_string(),
            Self::Binding { subject, .. } => subject.to_string(),
        }
    }

    /// Which kind of change it is, as one word — the same word the document carries as `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::System { changed, .. } => changed.kind(),
            Self::Domain { changed, .. } => changed.kind(),
            Self::Type { changed, .. } => changed.kind(),
            Self::Entity { changed, .. } => changed.kind(),
            Self::Command { changed, .. } => changed.kind(),
            Self::Event { changed, .. } => changed.kind(),
            Self::Error { changed, .. } => changed.kind(),
            Self::View { changed, .. } => changed.kind(),
            Self::Actor { changed, .. } => changed.kind(),
            Self::Component { changed, .. } => changed.kind(),
            Self::Binding { changed, .. } => changed.kind(),
        }
    }

    /// The member inside the subject that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::System { changed, .. } => changed.member(),
            Self::Domain { changed, .. } => changed.member(),
            Self::Type { changed, .. } => changed.member(),
            Self::Entity { changed, .. } => changed.member(),
            Self::Command { changed, .. } => changed.member(),
            Self::Event { changed, .. } => changed.member(),
            Self::Error { changed, .. } => changed.member(),
            Self::View { changed, .. } => changed.member(),
            Self::Actor { changed, .. } => changed.member(),
            Self::Component { changed, .. } => changed.member(),
            Self::Binding { changed, .. } => changed.member(),
        }
    }

    /// How this change relates the two revisions.
    ///
    /// Derived from the detail, never stored beside it. The document carries the answer so that a
    /// consumer in another language does not have to reimplement the classification, and
    /// [`RawEssDelta`](crate::RawEssDelta) checks the declared answer against this one when a delta
    /// is read back.
    pub fn relation(&self) -> SemanticRelation {
        match self {
            Self::System { changed, .. } => changed.relation(),
            Self::Domain { changed, .. } => changed.relation(),
            Self::Type { changed, .. } => changed.relation(),
            Self::Entity { changed, .. } => changed.relation(),
            Self::Command { changed, .. } => changed.relation(),
            Self::Event { changed, .. } => changed.relation(),
            Self::Error { changed, .. } => changed.relation(),
            Self::View { changed, .. } => changed.relation(),
            Self::Actor { changed, .. } => changed.relation(),
            Self::Component { changed, .. } => changed.relation(),
            Self::Binding { changed, .. } => changed.relation(),
        }
    }

    /// What this change is called: category, subject, subtype, member.
    pub fn id(&self) -> ChangeId {
        ChangeId {
            category: self.category(),
            subject: self.subject_name(),
            subtype: self.kind(),
            member: self.member(),
        }
    }

    /// One clause saying what moved, for a person reading a report.
    ///
    /// Reads after `<category> <subject>`, so a renderer writes
    /// `actor catalog.pricing.Auditor: may no longer invoke …`.
    pub fn describe(&self) -> String {
        match self {
            Self::System { changed, .. } => changed.describe(),
            Self::Domain { changed, .. } => changed.describe(),
            Self::Type { changed, .. } => changed.describe(),
            Self::Entity { changed, .. } => changed.describe(),
            Self::Command { changed, .. } => changed.describe(),
            Self::Event { changed, .. } => changed.describe(),
            Self::Error { changed, .. } => changed.describe(),
            Self::View { changed, .. } => changed.describe(),
            Self::Actor { changed, .. } => changed.describe(),
            Self::Component { changed, .. } => changed.describe(),
            Self::Binding { changed, .. } => changed.describe(),
        }
    }
}

/// Renders `Option<String>` for a report, so an absent summary reads as something rather than as a
/// gap in the sentence.
fn optional(value: Option<&String>) -> String {
    value.map_or_else(|| "(none)".to_owned(), |text| format!("`{text}`"))
}

/// Which occurrences a binding with this event-payload condition invokes for (ess/22).
fn occurrences(condition: Option<&ess_primitives::predicate::Predicate>) -> String {
    condition.map_or_else(
        || "for every occurrence".to_owned(),
        |predicate| format!("where `{predicate}` holds"),
    )
}

/// What moved about the specification itself.
///
/// Two variants, and the second one is why: [`EssIr`](ess_compiler::ir::EssIr) has four fields that
/// are not a construct — `system`, `version`, `naming` and `summary` — and only two of them can
/// differ between two revisions a person can write.
///
/// * `system` is not compared. A pair that disagrees about it is
///   [refused](crate::DiffRefusal::DifferentSystem), which is the one refusal this slice has.
/// * `naming` is not compared, because **no shipped document shape can set it.** `SystemSpec`
///   carries a [`Naming`](ess_domain::name::Naming), and the reader that populates one —
///   `RawSystemSpec` in `ess-domain` — is `#[cfg(test)]`; the shape an author actually writes builds
///   the header with `Naming::default()`, so a system's wire name is its own last segment in every
///   specification that exists. Change kinds for it would be three refusals that cannot fire, which
///   is the defect class `docs/reviews/2026-08-20-guard-efficacy-review.md` was written about — so
///   they are not declared, and
///   `a_system_still_has_no_naming_a_document_can_set` asserts the gap is still there rather than
///   leaving the omission to be rediscovered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SystemChange {
    /// The specification's major version moved.
    ///
    /// A label, not the identity: [`Version`] is major-only on purpose, so two revisions of one
    /// system usually share it. What tells two resolutions apart is
    /// [`EssRevisionRef::spec_digest`](crate::EssRevisionRef::spec_digest).
    VersionChanged {
        /// What it was.
        before: Version,
        /// What it is.
        after: Version,
    },
    /// The paragraph saying what the system is moved.
    SummaryChanged {
        /// What it was.
        before: Option<String>,
        /// What it is.
        after: Option<String>,
    },
    /// Semantic coverage added in `ess-diff/2`: unclassified-changed.
    UnclassifiedChanged,
}

impl SystemChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::UnclassifiedChanged => "unclassified-changed",
            Self::VersionChanged { .. } => "version-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// Nothing: a system change is about the whole specification, not a member of it.
    #[allow(clippy::unused_self)]
    fn member(&self) -> Option<String> {
        None
    }

    /// How it relates the revisions. None of the four is a widening or a narrowing.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::UnclassifiedChanged => {
                "unclassified model content changed; whole obligations apply".to_owned()
            }
            Self::VersionChanged { before, after } => format!("version {before} → {after}"),
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// The first delta format whose vocabulary has the `domain` category (beyond10x/ess#469).
///
/// It is above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT), so a
/// delta that carries a domain change is classified even when nobody asked.
pub const DOMAIN_DELTA_FORMAT: u32 = 15;

/// The first delta format whose vocabulary has `undeclared-fields-changed` on a type and
/// `response-undeclared-fields-changed` on a command (`ess/24`, beyond10x/ess#500).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const UNDECLARED_FIELDS_DELTA_FORMAT: u32 = 18;

/// The first delta format whose vocabulary has `absent-changed` on a view: its answer for an identity
/// no row carries (`absent:`, `ess/25`, beyond10x/ess#533).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const ABSENT_DELTA_FORMAT: u32 = 19;
/// The first delta format whose vocabulary has `system-changed` on an actor and
/// `await-within-changed` on a command (`ess/27`, beyond10x/ess#542,
/// `docs/design/system-issued-commands.md`).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked. A command becoming system-issued is a
/// pure function of its grants and its actors' `system:`, so it is reported through those and never
/// as a change of its own.
pub const SYSTEM_ISSUED_DELTA_FORMAT: u32 = 20;

/// The first delta format whose vocabulary has `shorthand-changed` on a type: a struct's
/// `shorthand:` declared, dropped or moved (`ess/27`, beyond10x/ess#594).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const SHORTHAND_DELTA_FORMAT: u32 = 20;

/// The first delta format whose vocabulary has `display-name-changed` and `summary-changed` on a
/// domain both revisions declare (downstream report, 2026-10-19, finding 18).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const DOMAIN_NAMING_DELTA_FORMAT: u32 = 20;

/// The first delta format whose vocabulary has `field-source-changed` on a view: a view field
/// comes to read the row a reference of its source names, or another one (`ess/28`,
/// beyond10x/ess#564).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const FIELD_SOURCE_DELTA_FORMAT: u32 = 21;

/// The first delta format whose vocabulary has `transition-summary-changed` on an entity: a
/// lifecycle transition's `summary:` added, dropped or edited (`ess/33`,
/// `story:a-transition-and-a-state-may-carry-a-summary`).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const TRANSITION_SUMMARY_DELTA_FORMAT: u32 = 22;

/// The first delta format whose vocabulary has `ordered-changed` on a type: an enum's
/// `ordered: true` declared or dropped (`ess/36`, beyond10x/ess#566).
///
/// Above [`CLASSIFIED_DELTA_FORMAT`](crate::compatibility::CLASSIFIED_DELTA_FORMAT) too, so a delta
/// that carries one is classified even when nobody asked.
pub const ORDERED_DELTA_FORMAT: u32 = 23;

/// The first delta format whose vocabulary has `step-added`, `step-removed` and `step-changed` on a
/// component: a level or time step declared, dropped, or run as another actor or at another period
/// (`ess/38`, `docs/design/component-steps.md`).
pub const STEPS_DELTA_FORMAT: u32 = 24;

/// A domain entered in, or dropped from, the system's `domains:` list.
///
/// Only the arrival and the departure. A domain's member sets are derived from each construct's
/// own `domain`, so every construct a new domain declares is already `<family>/<name>/added`; but a
/// domain may declare nothing, and then nothing else says it arrived. Before `ess-diff/15` the
/// entry fell to the residual as `system/<name>/unclassified-changed`, `unknown`, and a purely
/// additive revision failed `--fail-on breaking-or-unknown`. From `ess-diff/20` a domain both revisions
/// declare is compared for its display name and its summary, which are documentation; its wire name
/// stays residual, as it was, because it reaches every path addressed through the domain.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DomainChange {
    /// The domain is declared in the later revision and not in the earlier one.
    Added,
    /// The domain was declared in the earlier revision and is not in the later one.
    Removed,
    /// The name the domain is shown as moved, a domain both revisions declare (`ess-diff/20`,
    /// downstream report 2026-10-19). Each side falls back to the domain's last segment.
    DisplayNameChanged {
        /// Previous value.
        before: String,
        /// Current value.
        after: String,
    },
    /// The domain's summary moved, a domain both revisions declare (`ess-diff/20`, downstream
    /// report 2026-10-19).
    SummaryChanged {
        /// Previous value.
        before: Option<String>,
        /// Current value.
        after: Option<String>,
    },
}

impl DomainChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// Whether the change is a domain's naming: `ess-diff/20` vocabulary.
    pub const fn is_naming(&self) -> bool {
        matches!(
            self,
            Self::DisplayNameChanged { .. } | Self::SummaryChanged { .. }
        )
    }

    /// Nothing: the change is about the whole domain.
    #[allow(clippy::unused_self)]
    fn member(&self) -> Option<String> {
        None
    }

    /// How it relates the revisions: neither is a widening or a narrowing of a set of values.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// What a unit variant carries, as [`TypeChange::VariantTypeChanged`] writes it (ess/22,
/// beyond10x/ess#418).
///
/// Not a type spelling: no declared or primitive type is called `unit`, so it cannot be read as one.
pub const UNIT_PAYLOAD: &str = "unit";

/// What moved about a declared type.
///
/// Complete over [`ResolvedType`](ess_compiler::ir::ResolvedType): its `naming`, its `reading`, and
/// its `body` down to every arm of [`ResolvedBody`](ess_compiler::ir::ResolvedBody) — a newtype's
/// representation, alphabet, prefix and invariants, a struct's fields and invariants, an enum's
/// variants and their order, a union's tag and its variants' payloads. There is no `BodyChanged`
/// catch-all: a catch-all carrying two rendered strings is the untyped change design §10 refuses,
/// wearing a typed name.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TypeChange {
    /// A nominal reading's encoding/origin requirements changed, independently of scalar shape.
    ReadingContractChanged {
        /// Earlier attachment, absent for an ordinary scalar wrapper.
        before: Option<ess_domain::reading::ReadingContract>,
        /// Later attachment; observed runtime facts are never authored here.
        after: Option<ess_domain::reading::ReadingContract>,
    },
    /// The type is declared in the later revision and not in the earlier one.
    Added,
    /// The type was declared in the earlier revision and is not in the later one.
    Removed,
    /// The type is made of a different kind of thing: a newtype became a struct, an enum a union.
    KindChanged {
        /// What it was — `newtype`, `struct`, `enum`, `union`.
        before: String,
        /// What it is.
        after: String,
    },
    /// A newtype wraps something else now.
    ///
    /// Where both revisions' newtype chains end at the same type and no type along either declares
    /// a `reading:`, it records what each revision admits (`ess-diff/25`) and is related by those
    /// values, as the same constraints written on the type itself are ([`crate::admits`]).
    /// Anywhere else it is `Changed`.
    RepresentationChanged {
        /// The type it wrapped.
        before: String,
        /// The type it wraps.
        after: String,
        /// What each revision admits, read through every newtype it wraps.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        admits: Option<Box<crate::admits::Admits>>,
    },
    /// A struct gained a field.
    FieldAdded {
        /// Which field.
        field: String,
        /// Its type.
        type_ref: String,
    },
    /// A struct lost a field.
    FieldRemoved {
        /// Which field.
        field: String,
    },
    /// A struct field's type moved.
    FieldTypeChanged {
        /// Which field.
        field: String,
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// A struct field's wire name moved.
    FieldWireNameChanged {
        /// Which field.
        field: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// A struct field's display name moved.
    FieldDisplayNameChanged {
        /// Which field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// A struct field's one-line summary moved. Documentation only.
    FieldSummaryChanged {
        /// Which field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// A struct's fields are declared in a different order.
    ///
    /// The model keeps declaration order, and every projection emits properties in it, so this is a
    /// real difference between two revisions rather than source noise. It is
    /// [`Changed`](SemanticRelation::Changed): reordering fields neither widens nor narrows what the
    /// type accepts.
    FieldOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// An enum or a union gained a variant. The first of the two widenings.
    VariantAdded {
        /// Which variant.
        variant: String,
    },
    /// An enum or a union lost a variant. The first of the two narrowings.
    VariantRemoved {
        /// Which variant.
        variant: String,
    },
    /// An enum's variants are declared in a different order, with the same set of variants.
    VariantOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// An enum variant is called something else on the wire.
    ///
    /// Consumer-visible and breaking: the text a producer writes and a consumer matches on moved,
    /// while the variant's own name — and therefore the variant list — did not. Only an `ess/5`
    /// specification can declare one, so only an `ess-diff/5` delta can report one.
    VariantWireNameChanged {
        /// Which variant.
        variant: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// An enum variant's display name moved. Presentation only.
    VariantDisplayNameChanged {
        /// Which variant.
        variant: String,
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// An enum variant's one-line summary moved. Documentation only.
    VariantSummaryChanged {
        /// Which variant.
        variant: String,
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// A union variant carries a different payload type.
    ///
    /// A unit variant (ess/22) carries [`UNIT_PAYLOAD`]: a unit variant that gains a payload, or a
    /// payload variant that loses one, is written with it on that side, and is breaking wherever the
    /// union is used ([`crate::compatibility`]).
    VariantTypeChanged {
        /// Which variant.
        variant: String,
        /// What it carried: a type, or [`UNIT_PAYLOAD`].
        before: String,
        /// What it carries: a type, or [`UNIT_PAYLOAD`].
        after: String,
    },
    /// A union's tag field is spelt differently.
    UnionTagChanged {
        /// The field that carried the variant name.
        before: String,
        /// The field that carries it.
        after: String,
    },
    /// A newtype's or a struct's own invariants differ.
    ///
    /// **That they differ, never which is stronger.** A type invariant is a
    /// [`Predicate`](ess_primitives::predicate::Predicate), and deciding whether one implies another is
    /// a proof obligation rather than a comparison — the same rule every predicate-bearing kind in
    /// every family follows since W7.2 (gap register D-1).
    InvariantsChanged {
        /// The conditions it stated, as the author wrote them.
        before: Vec<String>,
        /// The conditions it states.
        after: Vec<String>,
    },
    /// The type's wire name moved — the name deployed consumers use.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The type's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The type's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// A newtype's declared alphabet moved (ess/11). Only an `ess-diff/8` delta carries it.
    ///
    /// Related by set membership alone, as a variant added or removed is: declaring one narrows,
    /// dropping one widens, a strict superset widens, a strict subset narrows, and anything else —
    /// a reorder included — is `Changed`.
    AlphabetChanged {
        /// The alphabet it declared, if any.
        before: Option<String>,
        /// The alphabet it declares, if any.
        after: Option<String>,
    },
    /// A newtype declares a `prefix:` (ess/15) it did not declare before. Every value now starts
    /// with it, so it narrows. Only an `ess-diff/11` delta carries it (beyond10x/ess#219).
    PrefixAdded {
        /// The prefix it declares.
        after: String,
    },
    /// A newtype no longer declares the `prefix:` it declared, so it widens. `ess-diff/11`.
    PrefixRemoved {
        /// The prefix it declared.
        before: String,
    },
    /// A newtype declares a different `prefix:`. `ess-diff/11`.
    ///
    /// Related by comparison alone, as an alphabet is: a prefix that extends the old one narrows,
    /// one the old one extends widens, and any other replacement is `Changed`.
    PrefixChanged {
        /// The prefix it declared.
        before: String,
        /// The prefix it declares.
        after: String,
    },
    /// A struct's `undeclared_fields:` moved between `refused` and `ignored` (`ess/24`,
    /// beyond10x/ess#500). Only an `ess-diff/18` delta carries it.
    ///
    /// Related by set membership, as a variant is: a record that ignores the fields it does not
    /// declare admits every value the closed record admitted and more, so opening it widens and
    /// closing it narrows.
    UndeclaredFieldsChanged {
        /// What it did with a field it does not declare.
        before: ess_domain::types::UndeclaredFields,
        /// What it does.
        after: ess_domain::types::UndeclaredFields,
    },
    /// A struct's `shorthand:` declared, dropped or moved to another field (`ess/27`,
    /// beyond10x/ess#594), each side the field's declared name. Only an `ess-diff/20` delta
    /// carries it.
    ///
    /// Declaring one widens what the struct admits: every long form, and now the field's scalar
    /// alone. Dropping one, or moving it to another field, narrows: a short form written against
    /// the earlier revision is refused, or read as another field.
    ShorthandChanged {
        /// The field it could be written as, if any.
        before: Option<String>,
        /// The field it can be written as, if any.
        after: Option<String>,
    },
    /// An enum came to declare `ordered: true`, or stopped (`ess/36`, beyond10x/ess#566). Only an
    /// `ess-diff/23` delta carries it.
    ///
    /// What `min` and `max` over a field of the enum answer moves with it, and a measure over an
    /// enum without an order is refused, so it is a change with no direction.
    OrderedChanged {
        /// Whether the declaration order was the order of its values.
        before: bool,
        /// Whether it is.
        after: bool,
    },
}

/// How a record's `undeclared_fields:` moving relates the revisions: opening it widens what it
/// admits, closing it narrows it.
fn undeclared_fields_relation(after: ess_domain::types::UndeclaredFields) -> SemanticRelation {
    if after.is_ignored() {
        SemanticRelation::Expanded
    } else {
        SemanticRelation::Narrowed
    }
}

/// What an `each:` entry's line in [`CommandChange::OutcomeSetEffectChanged`] carries where the
/// entry declares `repeated: last_wins` (ess/35, beyond10x/ess#748).
pub(crate) const REPEATED_CLAUSE: &str =
    ", applied in list order, each to the row as the earlier ones left it (`repeated: last_wins`)";

/// How a branch's set-effect lines moving relates the revisions: where the only difference is
/// [`REPEATED_CLAUSE`] gained by some `each:` lines, the entries admit every list they admitted and
/// lists naming one row more than once, a widening; where it is only that clause lost, a narrowing;
/// anything else has no direction.
fn repeated_relation(before: &[String], after: &[String]) -> SemanticRelation {
    if before.len() != after.len() {
        return SemanticRelation::Changed;
    }
    let gained = |from: &String, to: &String| {
        !from.contains(REPEATED_CLAUSE) && to.replacen(REPEATED_CLAUSE, "", 1) == *from
    };
    let moved: Vec<(&String, &String)> = before
        .iter()
        .zip(after)
        .filter(|(from, to)| from != to)
        .collect();
    if moved.is_empty() {
        SemanticRelation::Changed
    } else if moved.iter().all(|(from, to)| gained(from, to)) {
        SemanticRelation::Expanded
    } else if moved.iter().all(|(from, to)| gained(to, from)) {
        SemanticRelation::Narrowed
    } else {
        SemanticRelation::Changed
    }
}

impl TypeChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::ReadingContractChanged { .. } => "reading-contract-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::KindChanged { .. } => "kind-changed",
            Self::RepresentationChanged { .. } => "representation-changed",
            Self::FieldAdded { .. } => "field-added",
            Self::FieldRemoved { .. } => "field-removed",
            Self::FieldTypeChanged { .. } => "field-type-changed",
            Self::FieldWireNameChanged { .. } => "field-wire-name-changed",
            Self::FieldDisplayNameChanged { .. } => "field-display-name-changed",
            Self::FieldSummaryChanged { .. } => "field-summary-changed",
            Self::FieldOrderChanged { .. } => "field-order-changed",
            Self::VariantAdded { .. } => "variant-added",
            Self::VariantRemoved { .. } => "variant-removed",
            Self::VariantOrderChanged { .. } => "variant-order-changed",
            Self::VariantWireNameChanged { .. } => "variant-wire-name-changed",
            Self::VariantDisplayNameChanged { .. } => "variant-display-name-changed",
            Self::VariantSummaryChanged { .. } => "variant-summary-changed",
            Self::VariantTypeChanged { .. } => "variant-type-changed",
            Self::UnionTagChanged { .. } => "union-tag-changed",
            Self::InvariantsChanged { .. } => "invariants-changed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
            Self::AlphabetChanged { .. } => "alphabet-changed",
            Self::PrefixAdded { .. } => "prefix-added",
            Self::PrefixRemoved { .. } => "prefix-removed",
            Self::PrefixChanged { .. } => "prefix-changed",
            Self::UndeclaredFieldsChanged { .. } => "undeclared-fields-changed",
            Self::ShorthandChanged { .. } => "shorthand-changed",
            Self::OrderedChanged { .. } => "ordered-changed",
        }
    }

    /// Whether this is a `prefix:` change, which is `ess-diff/11` vocabulary:
    /// `ess-diff/10` shipped in 0.41.0 without it.
    const fn is_prefix(&self) -> bool {
        matches!(
            self,
            Self::PrefixAdded { .. } | Self::PrefixRemoved { .. } | Self::PrefixChanged { .. }
        )
    }

    /// [`Self::describe`] for a representation change: what it wraps, and what the values it
    /// admits do where they were compared.
    fn rewrap_clause(&self) -> String {
        let Self::RepresentationChanged {
            before,
            after,
            admits,
        } = self
        else {
            unreachable!("only a representation change is described here");
        };
        match admits {
            Some(admits) => format!(
                "wraps `{after}` instead of `{before}`; {}",
                admits.describe()
            ),
            None => format!("wraps `{after}` instead of `{before}`"),
        }
    }

    /// The member inside the type that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::FieldAdded { field, .. }
            | Self::FieldRemoved { field }
            | Self::FieldTypeChanged { field, .. }
            | Self::FieldWireNameChanged { field, .. }
            | Self::FieldDisplayNameChanged { field, .. }
            | Self::FieldSummaryChanged { field, .. } => Some(field.clone()),
            Self::VariantAdded { variant }
            | Self::VariantRemoved { variant }
            | Self::VariantWireNameChanged { variant, .. }
            | Self::VariantDisplayNameChanged { variant, .. }
            | Self::VariantSummaryChanged { variant, .. }
            | Self::VariantTypeChanged { variant, .. } => Some(variant.clone()),
            _ => None,
        }
    }

    /// How it relates the revisions.
    ///
    /// A variant added widens what the type accepts and a variant removed narrows it, by set
    /// membership alone — no proof required, which is why these two are among the four the slice
    /// classifies. A field added to a struct is deliberately **not** a widening: a required field is
    /// a value every producer must now supply, which narrows what is accepted, and an optional one
    /// does not — and telling those apart is a rule this slice does not have.
    pub fn relation(&self) -> SemanticRelation {
        match self {
            Self::VariantAdded { .. }
            | Self::ShorthandChanged {
                before: None,
                after: Some(_),
            } => SemanticRelation::Expanded,
            Self::VariantRemoved { .. } | Self::ShorthandChanged { .. } => {
                SemanticRelation::Narrowed
            }
            Self::AlphabetChanged { before, after } => {
                alphabet_relation(before.as_deref(), after.as_deref())
            }
            Self::RepresentationChanged {
                admits: Some(admits),
                ..
            } => admits.relation(),
            Self::PrefixAdded { after } => prefix_relation(None, Some(after)),
            Self::PrefixRemoved { before } => prefix_relation(Some(before), None),
            Self::PrefixChanged { before, after } => prefix_relation(Some(before), Some(after)),
            Self::UndeclaredFieldsChanged { after, .. } => undeclared_fields_relation(*after),
            _ => SemanticRelation::Changed,
        }
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::ReadingContractChanged { before, after } => {
                format!("clock reading contract {before:?} → {after:?}")
            }
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::KindChanged { before, after } => format!("a {before} became a {after}"),
            Self::RepresentationChanged { .. } => self.rewrap_clause(),
            Self::FieldAdded { field, type_ref } => format!("field `{field}: {type_ref}` added"),
            Self::FieldRemoved { field } => format!("field `{field}` removed"),
            Self::FieldTypeChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}`, was `{before}`"),
            Self::FieldWireNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}` on the wire, was `{before}`"),
            Self::FieldDisplayNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is shown as `{after}`, was `{before}`"),
            Self::FieldSummaryChanged { field, .. } => format!("field `{field}` summary changed"),
            Self::FieldOrderChanged { before, after } => {
                format!(
                    "fields reordered: {} → {}",
                    before.join(", "),
                    after.join(", ")
                )
            }
            Self::VariantAdded { variant } => format!("variant `{variant}` added"),
            Self::VariantRemoved { variant } => format!("variant `{variant}` removed"),
            Self::VariantOrderChanged { before, after } => {
                format!(
                    "variants reordered: {} → {}",
                    before.join(", "),
                    after.join(", ")
                )
            }
            Self::VariantWireNameChanged {
                variant,
                before,
                after,
            } => format!("variant `{variant}` is `{after}` on the wire, was `{before}`"),
            Self::VariantDisplayNameChanged {
                variant,
                before,
                after,
            } => format!("variant `{variant}` display name `{before}` → `{after}`"),
            Self::VariantSummaryChanged { variant, .. } => {
                format!("variant `{variant}` summary changed")
            }
            Self::VariantTypeChanged {
                variant,
                before,
                after,
            } => format!("variant `{variant}` carries `{after}`, carried `{before}`"),
            Self::UnionTagChanged { before, after } => {
                format!("tag field `{before}` → `{after}`")
            }
            Self::AlphabetChanged { before, after } => format!(
                "alphabet {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            Self::PrefixAdded { after } => format!("prefix (none) → `{after}`"),
            Self::PrefixRemoved { before } => format!("prefix `{before}` → (none)"),
            Self::PrefixChanged { before, after } => format!("prefix `{before}` → `{after}`"),
            Self::UndeclaredFieldsChanged { before, after } => {
                format!("undeclared fields {before} → {after}")
            }
            Self::ShorthandChanged { before, after } => format!(
                "shorthand {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            Self::OrderedChanged { before, after } => format!("ordered {before} → {after}"),
            Self::InvariantsChanged { before, after } => format!(
                "invariants [{}] → [{}]",
                before.join("; "),
                after.join("; ")
            ),
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// What moved about an event.
///
/// Complete over [`ResolvedEvent`](ess_compiler::ir::ResolvedEvent): its `domain`, its `fields` and
/// its `naming`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum EventChange {
    /// The event is declared in the later revision and not in the earlier one.
    Added,
    /// The event was declared in the earlier revision and is not in the later one.
    Removed,
    /// A different bounded context owns it.
    DomainChanged {
        /// The context that owned it.
        before: DomainRef,
        /// The context that owns it.
        after: DomainRef,
    },
    /// The payload gained a field.
    FieldAdded {
        /// Which field.
        field: String,
        /// Its type.
        type_ref: String,
    },
    /// The payload lost a field.
    FieldRemoved {
        /// Which field.
        field: String,
    },
    /// A payload field's type moved.
    FieldTypeChanged {
        /// Which field.
        field: String,
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// A payload field's wire name moved.
    FieldWireNameChanged {
        /// Which field.
        field: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// A payload field's display name moved.
    FieldDisplayNameChanged {
        /// Which field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// A payload field's one-line summary moved. Documentation only.
    FieldSummaryChanged {
        /// Which field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The payload's fields are declared in a different order.
    FieldOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// The event's wire name moved.
    ///
    /// The change design §41 uses as its worked example, and the reason logical identity and wire
    /// name are separate in the model: this breaks every deployed consumer and moves no reference
    /// inside the specification, where renaming the event itself does the opposite.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The event's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The event's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
}

impl EventChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DomainChanged { .. } => "domain-changed",
            Self::FieldAdded { .. } => "field-added",
            Self::FieldRemoved { .. } => "field-removed",
            Self::FieldTypeChanged { .. } => "field-type-changed",
            Self::FieldWireNameChanged { .. } => "field-wire-name-changed",
            Self::FieldDisplayNameChanged { .. } => "field-display-name-changed",
            Self::FieldSummaryChanged { .. } => "field-summary-changed",
            Self::FieldOrderChanged { .. } => "field-order-changed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// The field inside the event that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::FieldAdded { field, .. }
            | Self::FieldRemoved { field }
            | Self::FieldTypeChanged { field, .. }
            | Self::FieldWireNameChanged { field, .. }
            | Self::FieldDisplayNameChanged { field, .. }
            | Self::FieldSummaryChanged { field, .. } => Some(field.clone()),
            _ => None,
        }
    }

    /// How it relates the revisions. No event change is a widening or a narrowing in this slice.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DomainChanged { before, after } => format!("owned by {after}, was {before}"),
            Self::FieldAdded { field, type_ref } => format!("field `{field}: {type_ref}` added"),
            Self::FieldRemoved { field } => format!("field `{field}` removed"),
            Self::FieldTypeChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}`, was `{before}`"),
            Self::FieldWireNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}` on the wire, was `{before}`"),
            Self::FieldDisplayNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is shown as `{after}`, was `{before}`"),
            Self::FieldSummaryChanged { field, .. } => format!("field `{field}` summary changed"),
            Self::FieldOrderChanged { before, after } => {
                format!(
                    "fields reordered: {} → {}",
                    before.join(", "),
                    after.join(", ")
                )
            }
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// What moved about a declared error.
///
/// Complete over [`ResolvedError`](ess_compiler::ir::ResolvedError): its `domain`, its `summary` and
/// its `fields` and explicit naming metadata. Wire spelling never replaces semantic identity.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ErrorChange {
    /// The error is declared in the later revision and not in the earlier one.
    Added,
    /// The error was declared in the earlier revision and is not in the later one.
    Removed,
    /// A different bounded context owns it.
    DomainChanged {
        /// The context that owned it.
        before: DomainRef,
        /// The context that owns it.
        after: DomainRef,
    },
    /// The emitted error code changed.
    WireNameChanged {
        /// Previous value.
        before: String,
        /// Current value.
        after: String,
    },
    /// The display spelling changed.
    DisplayNameChanged {
        /// Previous value.
        before: String,
        /// Current value.
        after: String,
    },
    /// The naming summary changed independently of the legacy summary.
    NamingSummaryChanged {
        /// Previous value.
        before: Option<String>,
        /// Current value.
        after: Option<String>,
    },
    /// The payload gained a field.
    FieldAdded {
        /// Which field.
        field: String,
        /// Its type.
        type_ref: String,
    },
    /// The payload lost a field.
    FieldRemoved {
        /// Which field.
        field: String,
    },
    /// A payload field's type moved.
    FieldTypeChanged {
        /// Which field.
        field: String,
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// A payload field's wire name moved.
    FieldWireNameChanged {
        /// Which field.
        field: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// A payload field's display name moved.
    FieldDisplayNameChanged {
        /// Which field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// A payload field's one-line summary moved. Documentation only.
    FieldSummaryChanged {
        /// Which field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The payload's fields are declared in a different order.
    FieldOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// The line the person who receives the error is shown moved.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
}

impl ErrorChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::NamingSummaryChanged { .. } => "naming-summary-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DomainChanged { .. } => "domain-changed",
            Self::FieldAdded { .. } => "field-added",
            Self::FieldRemoved { .. } => "field-removed",
            Self::FieldTypeChanged { .. } => "field-type-changed",
            Self::FieldWireNameChanged { .. } => "field-wire-name-changed",
            Self::FieldDisplayNameChanged { .. } => "field-display-name-changed",
            Self::FieldSummaryChanged { .. } => "field-summary-changed",
            Self::FieldOrderChanged { .. } => "field-order-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// The field inside the error that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::FieldAdded { field, .. }
            | Self::FieldRemoved { field }
            | Self::FieldTypeChanged { field, .. }
            | Self::FieldWireNameChanged { field, .. }
            | Self::FieldDisplayNameChanged { field, .. }
            | Self::FieldSummaryChanged { field, .. } => Some(field.clone()),
            _ => None,
        }
    }

    /// How it relates the revisions. No error change is a widening or a narrowing in this slice.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::WireNameChanged { before, after } => format!("wire code `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => format!("display `{before}` → `{after}`"),
            Self::NamingSummaryChanged { .. } => "naming summary changed".to_owned(),
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DomainChanged { before, after } => format!("owned by {after}, was {before}"),
            Self::FieldAdded { field, type_ref } => format!("field `{field}: {type_ref}` added"),
            Self::FieldRemoved { field } => format!("field `{field}` removed"),
            Self::FieldTypeChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}`, was `{before}`"),
            Self::FieldWireNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}` on the wire, was `{before}`"),
            Self::FieldDisplayNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is shown as `{after}`, was `{before}`"),
            Self::FieldSummaryChanged { field, .. } => format!("field `{field}` summary changed"),
            Self::FieldOrderChanged { before, after } => {
                format!(
                    "fields reordered: {} → {}",
                    before.join(", "),
                    after.join(", ")
                )
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// What moved about an actor.
///
/// Complete over [`ResolvedActor`](ess_compiler::ir::ResolvedActor): its `domain`, its `may` and its
/// `naming`. `may` is where two of the four mechanically decidable relations live.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ActorChange {
    /// The actor is declared in the later revision and not in the earlier one.
    Added,
    /// The actor was declared in the earlier revision and is not in the later one.
    Removed,
    /// A different bounded context declares it.
    DomainChanged {
        /// The context that declared it.
        before: DomainRef,
        /// The context that declares it.
        after: DomainRef,
    },
    /// The actor may invoke a command it could not invoke before. The second of the two widenings.
    GrantAdded {
        /// Which command it may now invoke.
        command: CommandRef,
    },
    /// The actor may no longer invoke a command it could invoke before. The second of the two
    /// narrowings, and the one that breaks a caller in production.
    GrantRemoved {
        /// Which command it may no longer invoke.
        command: CommandRef,
    },
    /// The actor's wire name moved.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The actor's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The actor's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The actor became the system itself, or stopped being it (`system:`, `ess/27`,
    /// beyond10x/ess#542). Only an `ess-diff/20` delta carries it.
    ///
    /// An actor that becomes the system stops being a caller of every command it is granted, as a
    /// grant removed does; one that stops being the system becomes a caller again.
    SystemChanged {
        /// Whether it was the system.
        before: bool,
        /// Whether it is.
        after: bool,
    },
}

impl ActorChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DomainChanged { .. } => "domain-changed",
            Self::GrantAdded { .. } => "grant-added",
            Self::GrantRemoved { .. } => "grant-removed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
            Self::SystemChanged { .. } => "system-changed",
        }
    }

    /// The command a grant change is about, where the change is one.
    fn member(&self) -> Option<String> {
        match self {
            Self::GrantAdded { command } | Self::GrantRemoved { command } => {
                Some(command.to_string())
            }
            _ => None,
        }
    }

    /// How it relates the revisions.
    ///
    /// A grant added widens what the system permits and a grant removed narrows it, by set
    /// membership on [`ResolvedActor::may`](ess_compiler::ir::ResolvedActor::may) alone. Nothing
    /// else about an actor decides a direction.
    pub const fn relation(&self) -> SemanticRelation {
        match self {
            Self::GrantAdded { .. } => SemanticRelation::Expanded,
            Self::GrantRemoved { .. } => SemanticRelation::Narrowed,
            _ => SemanticRelation::Changed,
        }
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DomainChanged { before, after } => format!("declared by {after}, was {before}"),
            Self::GrantAdded { command } => format!("may invoke `{command}`"),
            Self::GrantRemoved { command } => format!("may no longer invoke `{command}`"),
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            Self::SystemChanged { after: true, .. } => "is now the system itself".to_owned(),
            Self::SystemChanged { after: false, .. } => "is no longer the system itself".to_owned(),
        }
    }
}

/// What moved about a component.
///
/// Complete over [`ResolvedComponent`](ess_compiler::ir::ResolvedComponent): its `owns`, its
/// `accepts`, its `publishes` and its `naming`.
///
/// # Why a component's sets are not grants
///
/// `accepts` and `publishes` are set memberships that look like
/// [`ActorChange::GrantAdded`] and are not classified as one. A component's
/// surface is an **assignment of work**: moving `CreateInvoice` from one component to another says
/// which process serves it, and the system permits exactly what it permitted before. An actor's
/// `may` is an **authority**, and adding one is a caller that could not do something and now can.
/// Calling the first a widening would put an ownership refactor and a permission grant in the same
/// bucket, which is the bucket a reviewer reads first.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ComponentChange {
    /// The component is declared in the later revision and not in the earlier one.
    Added,
    /// The component was declared in the earlier revision and is not in the later one.
    Removed,
    /// It owns a bounded context it did not own.
    OwnsAdded {
        /// Which context.
        domain: DomainRef,
    },
    /// It no longer owns a bounded context it owned.
    OwnsRemoved {
        /// Which context.
        domain: DomainRef,
    },
    /// It accepts a command it did not accept.
    AcceptsAdded {
        /// Which command.
        command: CommandRef,
    },
    /// It no longer accepts a command it accepted.
    AcceptsRemoved {
        /// Which command.
        command: CommandRef,
    },
    /// It publishes an event it did not publish.
    PublishesAdded {
        /// Which event.
        event: EventRef,
    },
    /// It no longer publishes an event it published.
    PublishesRemoved {
        /// Which event.
        event: EventRef,
    },
    /// The component's wire name moved.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The component's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The component's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// Semantic coverage added in `ess-diff/2`: reach-changed.
    ReachChanged {
        /// The previous contract.
        before: String,
        /// The new contract.
        after: String,
    },
    /// Semantic coverage added in `ess-diff/2`: cli-changed.
    CliChanged {
        /// The previous contract.
        before: Option<CliContract>,
        /// The new contract.
        after: Option<CliContract>,
    },
    /// It starts a step it did not start (ess/38).
    StepAdded {
        /// The step, as `<form> [<view> →] <command> as <actor> [every <period>]`.
        step: String,
    },
    /// It no longer starts a step it started.
    StepRemoved {
        /// The step, rendered as in `StepAdded`.
        step: String,
    },
    /// A step of one form, view and command runs as another actor or at another period.
    StepChanged {
        /// The step it was.
        before: String,
        /// The step it is.
        after: String,
    },
}

impl ComponentChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::ReachChanged { .. } => "reach-changed",
            Self::CliChanged { .. } => "cli-changed",
            Self::StepAdded { .. } => "step-added",
            Self::StepRemoved { .. } => "step-removed",
            Self::StepChanged { .. } => "step-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::OwnsAdded { .. } => "owns-added",
            Self::OwnsRemoved { .. } => "owns-removed",
            Self::AcceptsAdded { .. } => "accepts-added",
            Self::AcceptsRemoved { .. } => "accepts-removed",
            Self::PublishesAdded { .. } => "publishes-added",
            Self::PublishesRemoved { .. } => "publishes-removed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// The construct inside the component's surface that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::OwnsAdded { domain } | Self::OwnsRemoved { domain } => Some(domain.to_string()),
            Self::AcceptsAdded { command } | Self::AcceptsRemoved { command } => {
                Some(command.to_string())
            }
            Self::PublishesAdded { event } | Self::PublishesRemoved { event } => {
                Some(event.to_string())
            }
            _ => None,
        }
    }

    /// How it relates the revisions. See the type's own documentation for why a component's sets are
    /// not grants.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::ReachChanged { before, after } => format!("reach {before} → {after}"),
            Self::CliChanged { .. } => "command-line surface changed".to_owned(),
            Self::StepAdded { step } => format!("starts the step {step}"),
            Self::StepRemoved { step } => format!("no longer starts the step {step}"),
            Self::StepChanged { before, after } => format!("step {before} → {after}"),
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::OwnsAdded { domain } => format!("owns {domain}"),
            Self::OwnsRemoved { domain } => format!("no longer owns {domain}"),
            Self::AcceptsAdded { command } => format!("accepts `{command}`"),
            Self::AcceptsRemoved { command } => format!("no longer accepts `{command}`"),
            Self::PublishesAdded { event } => format!("publishes `{event}`"),
            Self::PublishesRemoved { event } => format!("no longer publishes `{event}`"),
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// What moved about an entity.
///
/// Complete over [`ResolvedEntity`](ess_compiler::ir::ResolvedEntity): its `domain`, its
/// `identity`, its `fields`, its `lifecycle`, its `invariants` and its `naming`. Two fields are
/// deliberately not compared here, and neither is a gap:
///
/// * `state_type` is derived from the entity's own name (`<Entity>.State`), so with the name as the
///   map key it cannot differ between two revisions of one entity.
/// * the lifecycle's **state set** is exactly the variant set of that synthesised enum, which lives
///   in the IR's type map and is compared by the type family — a state added is already
///   `type/<Entity>.State/variant-added`, and reporting it here as well would be one edit reported
///   twice. What the enum cannot say — where an instance starts, where it may rest, which moves are
///   permitted — is what the lifecycle kinds below say.
///
/// The identity has its own kinds rather than travelling through the field walk, because an entity
/// has exactly one and it is not a member of `fields`: reporting a renamed identity as a field
/// removed and a field added would claim the entity lost a field it never listed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum EntityChange {
    /// The entity is declared in the later revision and not in the earlier one.
    Added,
    /// The entity was declared in the earlier revision and is not in the later one.
    Removed,
    /// A different bounded context owns it.
    DomainChanged {
        /// The context that owned it.
        before: DomainRef,
        /// The context that owns it.
        after: DomainRef,
    },
    /// The field an instance is identified by has a different name.
    ///
    /// A rename, exceptionally — an entity has exactly one identity, so "which declaration is this"
    /// has no room for the ambiguity the no-rename rule exists to refuse.
    IdentityRenamed {
        /// What it was called.
        before: String,
        /// What it is called.
        after: String,
    },
    /// The identity field's type moved.
    IdentityTypeChanged {
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// The identity field's wire name moved.
    IdentityWireNameChanged {
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// The identity field's display name moved.
    IdentityDisplayNameChanged {
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// The identity field's one-line summary moved. Documentation only.
    IdentitySummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The entity gained a field.
    FieldAdded {
        /// Which field.
        field: String,
        /// Its type.
        type_ref: String,
    },
    /// The entity lost a field.
    FieldRemoved {
        /// Which field.
        field: String,
    },
    /// A field's type moved.
    FieldTypeChanged {
        /// Which field.
        field: String,
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// A field's wire name moved.
    FieldWireNameChanged {
        /// Which field.
        field: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// A field's display name moved.
    FieldDisplayNameChanged {
        /// Which field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// A field's one-line summary moved. Documentation only.
    FieldSummaryChanged {
        /// Which field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The entity's fields are declared in a different order.
    FieldOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// A new instance starts somewhere else.
    InitialStateChanged {
        /// Where one started.
        before: String,
        /// Where one starts.
        after: String,
    },
    /// A state an instance may now rest in forever.
    TerminalAdded {
        /// Which state.
        state: String,
    },
    /// A state an instance may no longer rest in forever.
    TerminalRemoved {
        /// Which state.
        state: String,
    },
    /// The lifecycle permits a move it did not permit.
    ///
    /// [`Changed`](SemanticRelation::Changed), deliberately, although it looks like a widening: what
    /// a lifecycle permits is meaningless apart from the command outcomes that take the move, and
    /// `ess-domain` refuses a transition no outcome takes — so a transition never arrives alone, and
    /// classifying the arrival would classify half of an edit whose other half is a command change.
    TransitionAdded {
        /// The move's own name.
        transition: String,
    },
    /// The lifecycle no longer permits a move it permitted.
    TransitionRemoved {
        /// The move's own name.
        transition: String,
    },
    /// A declared move starts or ends somewhere else.
    TransitionRouteChanged {
        /// The move's own name.
        transition: String,
        /// The route it took, `from, from -> to`.
        before: String,
        /// The route it takes.
        after: String,
    },
    /// A declared move's one-line summary (`ess/33`) was added, dropped or edited
    /// (`ess-diff/22`). Documentation only.
    ///
    /// A state's summary has no kind here: it is the summary of the state's variant of
    /// `<Entity>.State`, reported there as `variant-summary-changed`.
    TransitionSummaryChanged {
        /// The move's own name.
        transition: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// What must hold of every instance at rest differs.
    ///
    /// **That they differ, never which is stronger** — gap register D-1's boundary, and the change
    /// kind W7.2 exists to make nameable: before this slice, an edited entity invariant fell into
    /// the fail-closed catch-all and owed everything. The comparison is canonical equality over the
    /// parsed predicates *and* the statements the author wrote, because the model keeps both and a
    /// documentation projection quotes the statement.
    InvariantsChanged {
        /// The conditions it stated, as the author wrote them.
        before: Vec<String>,
        /// The conditions it states.
        after: Vec<String>,
    },
    /// The entity's wire name moved.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The entity's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The entity's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// Semantic coverage added in `ess-diff/2`: relations-changed.
    RelationsChanged {
        /// The previous contract.
        before: Vec<RelationContract>,
        /// The new contract.
        after: Vec<RelationContract>,
    },
}

impl EntityChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::RelationsChanged { .. } => "relations-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DomainChanged { .. } => "domain-changed",
            Self::IdentityRenamed { .. } => "identity-renamed",
            Self::IdentityTypeChanged { .. } => "identity-type-changed",
            Self::IdentityWireNameChanged { .. } => "identity-wire-name-changed",
            Self::IdentityDisplayNameChanged { .. } => "identity-display-name-changed",
            Self::IdentitySummaryChanged { .. } => "identity-summary-changed",
            Self::FieldAdded { .. } => "field-added",
            Self::FieldRemoved { .. } => "field-removed",
            Self::FieldTypeChanged { .. } => "field-type-changed",
            Self::FieldWireNameChanged { .. } => "field-wire-name-changed",
            Self::FieldDisplayNameChanged { .. } => "field-display-name-changed",
            Self::FieldSummaryChanged { .. } => "field-summary-changed",
            Self::FieldOrderChanged { .. } => "field-order-changed",
            Self::InitialStateChanged { .. } => "initial-state-changed",
            Self::TerminalAdded { .. } => "terminal-added",
            Self::TerminalRemoved { .. } => "terminal-removed",
            Self::TransitionAdded { .. } => "transition-added",
            Self::TransitionRemoved { .. } => "transition-removed",
            Self::TransitionRouteChanged { .. } => "transition-route-changed",
            Self::TransitionSummaryChanged { .. } => "transition-summary-changed",
            Self::InvariantsChanged { .. } => "invariants-changed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// The member inside the entity that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::FieldAdded { field, .. }
            | Self::FieldRemoved { field }
            | Self::FieldTypeChanged { field, .. }
            | Self::FieldWireNameChanged { field, .. }
            | Self::FieldDisplayNameChanged { field, .. }
            | Self::FieldSummaryChanged { field, .. } => Some(field.clone()),
            Self::TerminalAdded { state } | Self::TerminalRemoved { state } => Some(state.clone()),
            Self::TransitionAdded { transition }
            | Self::TransitionRemoved { transition }
            | Self::TransitionRouteChanged { transition, .. }
            | Self::TransitionSummaryChanged { transition, .. } => Some(transition.clone()),
            _ => None,
        }
    }

    /// How it relates the revisions. No entity change decides a direction — see
    /// [`TransitionAdded`](Self::TransitionAdded) for the nearest miss, and the module
    /// documentation for why an invariant never does.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::RelationsChanged { before, after } => format!(
                "relations changed: {} → {} declarations",
                before.len(),
                after.len()
            ),
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DomainChanged { before, after } => format!("owned by {after}, was {before}"),
            Self::IdentityRenamed { before, after } => {
                format!("identified by `{after}`, was `{before}`")
            }
            Self::IdentityTypeChanged { before, after } => {
                format!("identity is `{after}`, was `{before}`")
            }
            Self::IdentityWireNameChanged { before, after } => {
                format!("identity is `{after}` on the wire, was `{before}`")
            }
            Self::IdentityDisplayNameChanged { before, after } => {
                format!("identity is shown as `{after}`, was `{before}`")
            }
            Self::IdentitySummaryChanged { .. } => "identity summary changed".to_owned(),
            Self::FieldAdded { field, type_ref } => format!("field `{field}: {type_ref}` added"),
            Self::FieldRemoved { field } => format!("field `{field}` removed"),
            Self::FieldTypeChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}`, was `{before}`"),
            Self::FieldWireNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}` on the wire, was `{before}`"),
            Self::FieldDisplayNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is shown as `{after}`, was `{before}`"),
            Self::FieldSummaryChanged { field, .. } => format!("field `{field}` summary changed"),
            Self::FieldOrderChanged { before, after } => {
                format!(
                    "fields reordered: {} → {}",
                    before.join(", "),
                    after.join(", ")
                )
            }
            Self::InitialStateChanged { before, after } => {
                format!("a new instance starts in `{after}`, started in `{before}`")
            }
            Self::TerminalAdded { state } => format!("may rest in `{state}` forever"),
            Self::TerminalRemoved { state } => format!("may no longer rest in `{state}` forever"),
            Self::TransitionAdded { transition } => format!("permits the move `{transition}`"),
            Self::TransitionRemoved { transition } => {
                format!("no longer permits the move `{transition}`")
            }
            Self::TransitionRouteChanged {
                transition,
                before,
                after,
            } => format!("move `{transition}` goes {after}, went {before}"),
            Self::TransitionSummaryChanged {
                transition,
                before,
                after,
            } => format!(
                "move `{transition}` summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            Self::InvariantsChanged { before, after } => format!(
                "invariants [{}] → [{}]",
                before.join("; "),
                after.join("; ")
            ),
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// What moved about a command.
///
/// Complete over [`ResolvedCommand`](ess_compiler::ir::ResolvedCommand): its `domain`, its `input`,
/// its `outcomes` and its `naming`, with each outcome compared down to every field of
/// [`ResolvedOutcome`](ess_compiler::ir::ResolvedOutcome) except `test_strategy` — which is a pure
/// function of the condition ([`OutcomeCondition::test_strategy`](ess_domain::command::OutcomeCondition::test_strategy)),
/// so a strategy that moved is a condition that moved, already reported.
///
/// An outcome's name is its identity inside the command, exactly as a field's name is inside a
/// struct: an outcome renamed is an outcome removed and an outcome added.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum CommandChange {
    /// Complete effect-free refusal observation changed, without changing product effects.
    OutcomeObservationChanged {
        /// Declaring outcome.
        outcome: String,
        /// Previous complete-refusal requirement.
        before: bool,
        /// Current complete-refusal requirement.
        after: bool,
    },
    /// A command-local retained-result origin changed.
    OutcomeReplayChanged {
        /// Branch whose retained authority changed.
        outcome: String,
        /// Former original outcome, absent for an ordinary branch.
        before: Option<String>,
        /// Current original outcome, absent for an ordinary branch.
        after: Option<String>,
    },
    /// Response or explicitly generated payload ownership changed on an outcome.
    OutcomeResponsePayloadChanged {
        /// The declaring branch.
        outcome: String,
        /// Previous canonical mappings.
        before: Vec<String>,
        /// New canonical mappings.
        after: Vec<String>,
    },
    /// The command's ordered typed response contract changed.
    ResponseChanged {
        /// Previous closed fields.
        before: Vec<ParameterContract>,
        /// New closed fields.
        after: Vec<ParameterContract>,
    },
    /// The command's `undeclared_fields:`, which governs its response only, moved between
    /// `refused` and `ignored` (`ess/24`, beyond10x/ess#500). Only an `ess-diff/18` delta carries
    /// it. Opening the response widens what it may carry; closing it narrows it.
    ResponseUndeclaredFieldsChanged {
        /// What the response did with a field the command does not declare.
        before: ess_domain::types::UndeclaredFields,
        /// What it does.
        after: ess_domain::types::UndeclaredFields,
    },
    /// How soon the system claims to take a step it issues itself moved, `await_within:` declared,
    /// dropped or changed (`ess/27`, beyond10x/ess#542). Only an `ess-diff/20` delta carries it.
    AwaitWithinChanged {
        /// The bound it declared, if any.
        before: Option<ess_domain::binding::periodic::Period>,
        /// The bound it declares, if any.
        after: Option<ess_domain::binding::periodic::Period>,
    },
    /// The command is declared in the later revision and not in the earlier one.
    Added,
    /// The command was declared in the earlier revision and is not in the later one.
    Removed,
    /// A different bounded context owns it.
    DomainChanged {
        /// The context that owned it.
        before: DomainRef,
        /// The context that owns it.
        after: DomainRef,
    },
    /// The input gained a field.
    InputAdded {
        /// Which field.
        field: String,
        /// Its type.
        type_ref: String,
    },
    /// The input lost a field.
    InputRemoved {
        /// Which field.
        field: String,
    },
    /// An input field's type moved.
    InputTypeChanged {
        /// Which field.
        field: String,
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// An input's authored `example:` moved (ess/11). `Changed`: an example is a witness input,
    /// not a constraint, so what a caller may send does not move. Only `ess-diff/8` carries it.
    InputExampleChanged {
        /// Which input.
        field: String,
        /// The example it had, as canonical JSON, if any.
        before: Option<String>,
        /// The example it has, as canonical JSON, if any.
        after: Option<String>,
    },
    /// An input field's wire name moved.
    InputWireNameChanged {
        /// Which field.
        field: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// An input field's display name moved.
    InputDisplayNameChanged {
        /// Which field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// An input field's one-line summary moved. Documentation only.
    InputSummaryChanged {
        /// Which field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The input's fields are declared in a different order.
    InputOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// The command can result in something it could not.
    OutcomeAdded {
        /// Which branch.
        outcome: String,
    },
    /// The command can no longer result in something it could.
    OutcomeRemoved {
        /// Which branch.
        outcome: String,
    },
    /// What decides that a branch is the one taken differs.
    ///
    /// The change kind gap register D-1 unblocked, and the polarity is the whole point: where both
    /// conditions are `when:` predicates, the comparison is canonical equality over the parsed
    /// [`Predicate`](ess_primitives::predicate::Predicate)s — a `when:` rewritten with different
    /// spacing resolves to the same predicate and says nothing here, and a genuinely different one
    /// is *changed* with no direction, because whether the new guard accepts everything the old
    /// one did is a proof obligation, not a comparison.
    OutcomeConditionChanged {
        /// Which branch.
        outcome: String,
        /// What decided it, rendered canonically.
        before: String,
        /// What decides it.
        after: String,
    },
    /// What a branch does to which entity differs.
    OutcomeSubjectChanged {
        /// Which branch.
        outcome: String,
        /// What it did, rendered — `None` when it changed no entity.
        before: Option<String>,
        /// What it does.
        after: Option<String>,
    },
    /// The events a branch emits differ.
    OutcomeEmitsChanged {
        /// Which branch.
        outcome: String,
        /// What it emitted, in the order it happened.
        before: Vec<String>,
        /// What it emits.
        after: Vec<String>,
    },
    /// Which emitted payload fields a branch determines, or from what, differs.
    OutcomePayloadChanged {
        /// Which branch.
        outcome: String,
        /// What it determined, one line per field.
        before: Vec<String>,
        /// What it determines.
        after: Vec<String>,
    },
    /// A branch declares where its reported error's fields come from (ess/19 error `payload:`),
    /// and did not before. Only an `ess-diff/12` delta carries it (beyond10x/ess#253).
    OutcomeErrorPayloadAdded {
        /// Which branch.
        outcome: String,
        /// What it determines, one line per error field.
        after: Vec<String>,
    },
    /// A branch no longer declares any source for its reported error's fields. `ess-diff/12`.
    OutcomeErrorPayloadRemoved {
        /// Which branch.
        outcome: String,
        /// What it determined, one line per error field.
        before: Vec<String>,
    },
    /// Which of its reported error's fields a branch determines, or from what, differs.
    /// `ess-diff/12`.
    OutcomeErrorPayloadChanged {
        /// Which branch.
        outcome: String,
        /// What it determined, one line per error field.
        before: Vec<String>,
        /// What it determines.
        after: Vec<String>,
    },
    /// Whether a branch accepts a request and changes nothing observable (ess/15
    /// `accepts: nothing`) moved. `ess-diff/12`.
    OutcomeAcceptsNothingChanged {
        /// Which branch.
        outcome: String,
        /// Whether it accepted nothing.
        before: bool,
        /// Whether it accepts nothing.
        after: bool,
    },
    /// Which fields a branch may disclose only on its originating response moved (ess-diff/13).
    OutcomeOneTimeResponseChanged {
        /// Which originating outcome.
        outcome: String,
        /// Previously restricted response fields.
        before: Vec<String>,
        /// Now restricted response fields.
        after: Vec<String>,
    },
    /// Whether a refusal declares the compensating change it makes to its addressed row before
    /// answering (`compensates: true`, ess/22, beyond10x/ess#197) moved. `ess-diff/14`.
    ///
    /// Breaking for callers and readers either way: a caller retrying after the refusal, and a
    /// reader of the row, meet a different state. The change itself is reported beside it as the
    /// branch's `outcome-subject-changed`.
    OutcomeCompensatesChanged {
        /// Which branch.
        outcome: String,
        /// Whether it compensated.
        before: bool,
        /// Whether it compensates.
        after: bool,
    },
    /// Whether the outcome returns its response (ess-diff/12).
    OutcomeReturnsChanged {
        /// Which branch.
        outcome: String,
        /// Whether it returned the response.
        before: bool,
        /// Whether it returns the response.
        after: bool,
    },
    /// Whether the authenticated caller decides a branch (ess/16), so a refusal answers as
    /// forbidden rather than as a bad request, moved. `ess-diff/12`.
    OutcomeDecidedByCallerChanged {
        /// Which branch.
        outcome: String,
        /// Whether the caller decided it.
        before: bool,
        /// Whether the caller decides it.
        after: bool,
    },
    /// The error a branch reports differs.
    OutcomeErrorChanged {
        /// Which branch.
        outcome: String,
        /// What it reported — `None` when it reported none.
        before: Option<String>,
        /// What it reports.
        after: Option<String>,
    },
    /// A branch's one-line summary moved. Documentation only.
    OutcomeSummaryChanged {
        /// Which branch.
        outcome: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The outcomes are declared in a different order.
    ///
    /// A real difference, not source noise: a conditional outcome is decided in declaration order,
    /// so two `when:` branches swapped can take different inputs to different branches.
    OutcomeOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// The command's wire name moved.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The command's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The command's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// Semantic coverage added in `ess-diff/2`: outcome-sets-changed.
    OutcomeSetsChanged {
        /// The branch whose behavior changed.
        outcome: String,
        /// The previous contract.
        before: Vec<String>,
        /// The new contract.
        after: Vec<String>,
    },
    /// Semantic coverage added in `ess-diff/2`: outcome-refuses-changed.
    OutcomeRefusesChanged {
        /// The branch whose behavior changed.
        outcome: String,
        /// The previous contract.
        before: bool,
        /// The new contract.
        after: bool,
    },
    /// Which rows a branch changes by a filter moved (`ess-diff/9`, ess/16 `instances:` and
    /// `affects:`): one line per construct on each side, empty where the branch declares none.
    OutcomeSetEffectChanged {
        /// The branch whose behavior changed.
        outcome: String,
        /// The previous contract.
        before: Vec<String>,
        /// The new contract.
        after: Vec<String>,
    },
}

impl CommandChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::ResponseChanged { .. } => "response-changed",
            Self::ResponseUndeclaredFieldsChanged { .. } => "response-undeclared-fields-changed",
            Self::AwaitWithinChanged { .. } => "await-within-changed",
            Self::OutcomeReplayChanged { .. } => "outcome-replay-changed",
            Self::OutcomeObservationChanged { .. } => "outcome-observation-changed",
            Self::OutcomeResponsePayloadChanged { .. } => "outcome-response-payload-changed",
            Self::OutcomeSetsChanged { .. } => "outcome-sets-changed",
            Self::OutcomeRefusesChanged { .. } => "outcome-refuses-changed",
            Self::OutcomeSetEffectChanged { .. } => "outcome-set-effect-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DomainChanged { .. } => "domain-changed",
            Self::InputAdded { .. } => "input-added",
            Self::InputRemoved { .. } => "input-removed",
            Self::InputTypeChanged { .. } => "input-type-changed",
            Self::InputExampleChanged { .. } => "input-example-changed",
            Self::InputWireNameChanged { .. } => "input-wire-name-changed",
            Self::InputDisplayNameChanged { .. } => "input-display-name-changed",
            Self::InputSummaryChanged { .. } => "input-summary-changed",
            Self::InputOrderChanged { .. } => "input-order-changed",
            Self::OutcomeAdded { .. } => "outcome-added",
            Self::OutcomeRemoved { .. } => "outcome-removed",
            Self::OutcomeConditionChanged { .. } => "outcome-condition-changed",
            Self::OutcomeSubjectChanged { .. } => "outcome-subject-changed",
            Self::OutcomeEmitsChanged { .. } => "outcome-emits-changed",
            Self::OutcomePayloadChanged { .. } => "outcome-payload-changed",
            Self::OutcomeErrorPayloadAdded { .. } => "outcome-error-payload-added",
            Self::OutcomeErrorPayloadRemoved { .. } => "outcome-error-payload-removed",
            Self::OutcomeErrorPayloadChanged { .. } => "outcome-error-payload-changed",
            Self::OutcomeAcceptsNothingChanged { .. } => "outcome-accepts-nothing-changed",
            Self::OutcomeReturnsChanged { .. } => "outcome-returns-changed",
            Self::OutcomeCompensatesChanged { .. } => "outcome-compensates-changed",
            Self::OutcomeOneTimeResponseChanged { .. } => "outcome-one-time-response-changed",
            Self::OutcomeDecidedByCallerChanged { .. } => "outcome-decided-by-caller-changed",
            Self::OutcomeErrorChanged { .. } => "outcome-error-changed",
            Self::OutcomeSummaryChanged { .. } => "outcome-summary-changed",
            Self::OutcomeOrderChanged { .. } => "outcome-order-changed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// The member inside the command that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::InputAdded { field, .. }
            | Self::InputRemoved { field }
            | Self::InputTypeChanged { field, .. }
            | Self::InputExampleChanged { field, .. }
            | Self::InputWireNameChanged { field, .. }
            | Self::InputDisplayNameChanged { field, .. }
            | Self::InputSummaryChanged { field, .. } => Some(field.clone()),
            Self::OutcomeReplayChanged { outcome, .. }
            | Self::OutcomeObservationChanged { outcome, .. }
            | Self::OutcomeSetsChanged { outcome, .. }
            | Self::OutcomeRefusesChanged { outcome, .. }
            | Self::OutcomeSetEffectChanged { outcome, .. }
            | Self::OutcomeAdded { outcome }
            | Self::OutcomeRemoved { outcome }
            | Self::OutcomeConditionChanged { outcome, .. }
            | Self::OutcomeSubjectChanged { outcome, .. }
            | Self::OutcomeEmitsChanged { outcome, .. }
            | Self::OutcomePayloadChanged { outcome, .. }
            | Self::OutcomeResponsePayloadChanged { outcome, .. }
            | Self::OutcomeErrorPayloadAdded { outcome, .. }
            | Self::OutcomeErrorPayloadRemoved { outcome, .. }
            | Self::OutcomeErrorPayloadChanged { outcome, .. }
            | Self::OutcomeAcceptsNothingChanged { outcome, .. }
            | Self::OutcomeReturnsChanged { outcome, .. }
            | Self::OutcomeCompensatesChanged { outcome, .. }
            | Self::OutcomeOneTimeResponseChanged { outcome, .. }
            | Self::OutcomeDecidedByCallerChanged { outcome, .. }
            | Self::OutcomeErrorChanged { outcome, .. }
            | Self::OutcomeSummaryChanged { outcome, .. } => Some(outcome.clone()),
            _ => None,
        }
    }

    /// Disclosure restrictions and a response opened or closed (`ess/24`) have a set direction, and
    /// so has an `each:` entry coming to admit, or no longer admitting, a list that names one row
    /// more than once (`repeated: last_wins`, ess/35); other command edits remain changed.
    pub fn relation(&self) -> SemanticRelation {
        if let Self::ResponseUndeclaredFieldsChanged { after, .. } = self {
            return undeclared_fields_relation(*after);
        }
        if let Self::OutcomeSetEffectChanged { before, after, .. } = self {
            return repeated_relation(before, after);
        }
        if let Self::OutcomeOneTimeResponseChanged { before, after, .. } = self {
            if before.iter().all(|field| after.contains(field)) {
                return SemanticRelation::Narrowed;
            }
            if after.iter().all(|field| before.contains(field)) {
                return SemanticRelation::Expanded;
            }
        }
        SemanticRelation::Changed
    }

    /// Whether this is `ess-diff/12` vocabulary — an error payload change or an outcome flag
    /// (`accepts: nothing`, `returns:`, caller-decided) that moved: `ess-diff/11` shipped in 0.42.0
    /// without them.
    const fn is_diff_12(&self) -> bool {
        matches!(
            self,
            Self::OutcomeErrorPayloadAdded { .. }
                | Self::OutcomeErrorPayloadRemoved { .. }
                | Self::OutcomeErrorPayloadChanged { .. }
                | Self::OutcomeAcceptsNothingChanged { .. }
                | Self::OutcomeReturnsChanged { .. }
                | Self::OutcomeDecidedByCallerChanged { .. }
        )
    }

    const fn is_one_time_response(&self) -> bool {
        matches!(self, Self::OutcomeOneTimeResponseChanged { .. })
    }

    /// Whether this is a refusal's compensating change moving (`ess-diff/14`, ess/22,
    /// beyond10x/ess#197).
    pub const fn is_compensation(&self) -> bool {
        matches!(self, Self::OutcomeCompensatesChanged { .. })
    }

    /// The clause for an outcome flag or error payload change, and empty for every other change.
    fn flag_clause(&self) -> String {
        if let Self::OutcomeOneTimeResponseChanged {
            outcome,
            before,
            after,
        } = self
        {
            return format!(
                "outcome `{outcome}` one-time response fields: {} → {}",
                before.join(", "),
                after.join(", ")
            );
        }
        let (outcome, flag, before, after) = match self {
            Self::OutcomeAcceptsNothingChanged {
                outcome,
                before,
                after,
            } => (outcome, "accepts nothing", before, after),
            Self::OutcomeReturnsChanged {
                outcome,
                before,
                after,
            } => (outcome, "returns the response", before, after),
            Self::OutcomeDecidedByCallerChanged {
                outcome,
                before,
                after,
            } => (outcome, "decided by the caller", before, after),
            Self::OutcomeCompensatesChanged {
                outcome,
                before,
                after,
            } => (outcome, "compensates its refusal", before, after),
            _ => return self.error_payload_clause(),
        };
        format!("outcome `{outcome}` {flag} {before} → {after}")
    }

    /// The clause for an error payload change; otherwise [`Self::undeclared_fields_clause`].
    fn error_payload_clause(&self) -> String {
        match self {
            Self::OutcomeErrorPayloadAdded { outcome, after } => format!(
                "outcome `{outcome}` determines error payload [{}], determined none",
                after.join(", ")
            ),
            Self::OutcomeErrorPayloadRemoved { outcome, before } => format!(
                "outcome `{outcome}` determines no error payload, determined [{}]",
                before.join(", ")
            ),
            Self::OutcomeErrorPayloadChanged {
                outcome,
                before,
                after,
            } => format!(
                "outcome `{outcome}` determines error payload [{}], determined [{}]",
                after.join(", "),
                before.join(", ")
            ),
            // `await-within-changed` (ess/27) shares the clause of the other response-side bound.
            _ => self.undeclared_fields_clause(),
        }
    }

    /// The clause for [`Self::OutcomeSetEffectChanged`], and empty for every other change.
    fn set_effect_clause(&self) -> String {
        match self {
            Self::OutcomeSetEffectChanged {
                outcome,
                before,
                after,
            } => format!(
                "outcome `{outcome}` changes [{}], changed [{}]",
                after.join("; "),
                before.join("; ")
            ),
            _ => String::new(),
        }
    }

    /// The clause for [`Self::ResponseUndeclaredFieldsChanged`] and [`Self::AwaitWithinChanged`],
    /// and empty for every other change.
    fn undeclared_fields_clause(&self) -> String {
        match self {
            Self::ResponseUndeclaredFieldsChanged { before, after } => {
                format!("response undeclared fields {before} → {after}")
            }
            Self::AwaitWithinChanged { before, after } => {
                let bound = |period: &Option<ess_domain::binding::periodic::Period>| {
                    period.map_or_else(|| "(none)".to_owned(), |period| period.to_string())
                };
                format!("awaited within {} → {}", bound(before), bound(after))
            }
            _ => String::new(),
        }
    }

    fn example_clause(&self) -> String {
        match self {
            Self::InputExampleChanged {
                field,
                before,
                after,
            } => format!(
                "input `{field}` example {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            _ => String::new(),
        }
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::OutcomeObservationChanged {
                outcome,
                before,
                after,
            } => format!("outcome `{outcome}` complete refusal observation {before} → {after}"),
            Self::OutcomeSetsChanged {
                outcome,
                before,
                after,
            } => sets_clause(outcome, before, after),
            Self::OutcomeRefusesChanged {
                outcome,
                before,
                after,
            } => format!("outcome `{outcome}` refusal {before} → {after}"),
            Self::OutcomeSetEffectChanged { .. } => self.set_effect_clause(),
            Self::ResponseChanged { .. } => "typed command response changed".to_owned(),
            Self::ResponseUndeclaredFieldsChanged { .. } => self.undeclared_fields_clause(),
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DomainChanged { before, after } => format!("owned by {after}, was {before}"),
            Self::InputAdded { field, type_ref } => format!("input `{field}: {type_ref}` added"),
            Self::InputRemoved { field } => format!("input `{field}` removed"),
            Self::InputTypeChanged {
                field,
                before,
                after,
            } => format!("input `{field}` is `{after}`, was `{before}`"),
            Self::InputExampleChanged { .. } => self.example_clause(),
            Self::InputWireNameChanged {
                field,
                before,
                after,
            } => format!("input `{field}` is `{after}` on the wire, was `{before}`"),
            Self::InputDisplayNameChanged {
                field,
                before,
                after,
            } => format!("input `{field}` is shown as `{after}`, was `{before}`"),
            Self::InputSummaryChanged { field, .. } => format!("input `{field}` summary changed"),
            Self::InputOrderChanged { before, after } => reordered("inputs", before, after),
            Self::OutcomeAdded { outcome } => format!("outcome `{outcome}` added"),
            Self::OutcomeRemoved { outcome } => format!("outcome `{outcome}` removed"),
            Self::OutcomeConditionChanged {
                outcome,
                before,
                after,
            } => format!("outcome `{outcome}` is decided by `{after}`, was `{before}`"),
            Self::OutcomeReplayChanged {
                outcome,
                before,
                after,
            } => format!("outcome `{outcome}` retains {after:?}, retained {before:?} before"),
            Self::OutcomeSubjectChanged {
                outcome,
                before,
                after,
            } => format!(
                "outcome `{outcome}` {}, {} before",
                after.as_deref().unwrap_or("changes no entity"),
                before.as_deref().unwrap_or("changed none")
            ),
            Self::OutcomeEmitsChanged {
                outcome,
                before,
                after,
            } => format!(
                "outcome `{outcome}` emits [{}], emitted [{}]",
                after.join(", "),
                before.join(", ")
            ),
            Self::OutcomePayloadChanged { outcome, .. }
            | Self::OutcomeResponsePayloadChanged { outcome, .. } => {
                format!("outcome `{outcome}` determines different payload fields")
            }
            Self::OutcomeErrorChanged {
                outcome,
                before,
                after,
            } => format!(
                "outcome `{outcome}` reports {}, reported {}",
                optional(after.as_ref()),
                optional(before.as_ref())
            ),
            Self::OutcomeSummaryChanged { outcome, .. } => {
                format!("outcome `{outcome}` summary changed")
            }
            Self::OutcomeOrderChanged { before, after } => reordered("outcomes", before, after),
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            // Later outcome kinds: error payloads, flags and one-time restrictions.
            _ => self.flag_clause(),
        }
    }
}

fn reordered(kind: &str, before: &[String], after: &[String]) -> String {
    format!(
        "{kind} reordered: {} → {}",
        before.join(", "),
        after.join(", ")
    )
}

/// What moved about a view.
///
/// Complete over [`ResolvedView`](ess_compiler::ir::ResolvedView): its `domain`, its `source`, its
/// `fields`, its `filter`, its `consistency` and its `naming`. `assertion_style` is a pure function
/// of the consistency ([`Consistency::assertion_style`](ess_domain::view::Consistency::assertion_style)),
/// so it is not compared: a style that moved is a consistency that moved, already reported.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ViewChange {
    /// The view is declared in the later revision and not in the earlier one.
    Added,
    /// The view was declared in the earlier revision and is not in the later one.
    Removed,
    /// A different bounded context owns it.
    DomainChanged {
        /// The context that owned it.
        before: DomainRef,
        /// The context that owns it.
        after: DomainRef,
    },
    /// The view projects a different entity.
    SourceChanged {
        /// The entity it projected.
        before: EntityRef,
        /// The entity it projects.
        after: EntityRef,
    },
    /// The view exposes a field it did not.
    FieldAdded {
        /// Which field.
        field: String,
        /// Its type.
        type_ref: String,
    },
    /// The view no longer exposes a field it did.
    FieldRemoved {
        /// Which field.
        field: String,
    },
    /// An exposed field's type moved.
    FieldTypeChanged {
        /// Which field.
        field: String,
        /// The type it had.
        before: String,
        /// The type it has.
        after: String,
    },
    /// An exposed field's wire name moved.
    FieldWireNameChanged {
        /// Which field.
        field: String,
        /// What it was called on the wire.
        before: String,
        /// What it is called.
        after: String,
    },
    /// An exposed field's display name moved.
    FieldDisplayNameChanged {
        /// Which field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// An exposed field's one-line summary moved. Documentation only.
    FieldSummaryChanged {
        /// Which field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The exposed fields are declared in a different order.
    FieldOrderChanged {
        /// The order it had.
        before: Vec<String>,
        /// The order it has.
        after: Vec<String>,
    },
    /// Which instances the view contains differs.
    ///
    /// The third predicate-bearing change kind, under D-1's rule: canonical equality over the
    /// parsed filters, `None` meaning *all instances*, and any difference is *changed* — a filter
    /// that admits more rows and one that admits fewer are the same answer here, because telling
    /// them apart is implication.
    FilterChanged {
        /// The filter it had, rendered canonically — `None` when it contained every instance.
        before: Option<String>,
        /// The filter it has.
        after: Option<String>,
    },
    /// The view fields its admitted rows are grouped by differ (`ess-diff/7`).
    ///
    /// Empty means ungrouped: one row. A view that stops being an aggregate view reports its grouping
    /// as empty and every field that was an aggregate as [`FieldAggregateChanged`](Self::FieldAggregateChanged).
    GroupingChanged {
        /// The group keys it had, in declaration order.
        before: Vec<String>,
        /// The group keys it has.
        after: Vec<String>,
    },
    /// What one field computes over a group differs (`ess-diff/7`), compared over the union of
    /// field names. Rendered `sum(talk_seconds)` or `count()`; `None` means the field is not an
    /// aggregate on that side.
    FieldAggregateChanged {
        /// The field.
        field: String,
        /// What it computed.
        before: Option<String>,
        /// What it computes.
        after: Option<String>,
    },
    /// How soon the view reflects a command that has returned differs.
    ///
    /// [`Changed`](SemanticRelation::Changed), although `read_your_writes` is strictly the stronger
    /// promise: the four directional relations are about what the *system permits*, and a
    /// consistency level is a promise about when an observation holds, which is a different axis —
    /// classifying it would put a timing promise in the bucket a reviewer reads for authority.
    ConsistencyChanged {
        /// The promise it made.
        before: String,
        /// The promise it makes.
        after: String,
    },
    /// The view's wire name moved.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The view's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The view's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// Semantic coverage added in `ess-diff/2`: params-changed.
    ParamsChanged {
        /// The previous contract.
        before: Vec<ParameterContract>,
        /// The new contract.
        after: Vec<ParameterContract>,
    },
    /// Semantic coverage added in `ess-diff/2`: ranking-changed.
    RankingChanged {
        /// The previous contract.
        before: Vec<RankingContract>,
        /// The new contract.
        after: Vec<RankingContract>,
    },
    /// How the view is paged differs (`ess-diff/9`, ess/16 `paging:`). `None` on a side where
    /// the view is not paged.
    PagingChanged {
        /// The paging it had.
        before: Option<PagingContract>,
        /// The paging it has.
        after: Option<PagingContract>,
    },
    /// What a read answers for an identity no row carries differs (`ess-diff/19`, ess/25
    /// `absent:`): each side the default row, field to literal text, or `None` where the read
    /// answers no row.
    AbsentChanged {
        /// The default row it had.
        before: Option<std::collections::BTreeMap<String, String>>,
        /// The default row it has.
        after: Option<std::collections::BTreeMap<String, String>>,
    },
    /// Where a view field reads its value differs (`ess-diff/21`, ess/28 `field: {related: …}`,
    /// beyond10x/ess#564): each side `<reference>.<field>`, the row a reference of the source names,
    /// or `None` where the field is the source's own of that name.
    FieldSourceChanged {
        /// The view field.
        field: String,
        /// What it read.
        before: Option<String>,
        /// What it reads.
        after: Option<String>,
    },
}

impl ViewChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::ParamsChanged { .. } => "params-changed",
            Self::RankingChanged { .. } => "ranking-changed",
            Self::PagingChanged { .. } => "paging-changed",
            Self::AbsentChanged { .. } => "absent-changed",
            Self::FieldSourceChanged { .. } => "field-source-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::DomainChanged { .. } => "domain-changed",
            Self::SourceChanged { .. } => "source-changed",
            Self::FieldAdded { .. } => "field-added",
            Self::FieldRemoved { .. } => "field-removed",
            Self::FieldTypeChanged { .. } => "field-type-changed",
            Self::FieldWireNameChanged { .. } => "field-wire-name-changed",
            Self::FieldDisplayNameChanged { .. } => "field-display-name-changed",
            Self::FieldSummaryChanged { .. } => "field-summary-changed",
            Self::FieldOrderChanged { .. } => "field-order-changed",
            Self::FilterChanged { .. } => "filter-changed",
            Self::GroupingChanged { .. } => "grouping-changed",
            Self::FieldAggregateChanged { .. } => "field-aggregate-changed",
            Self::ConsistencyChanged { .. } => "consistency-changed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
        }
    }

    /// The field inside the view that moved, where the change names one.
    fn member(&self) -> Option<String> {
        match self {
            Self::FieldAdded { field, .. }
            | Self::FieldRemoved { field }
            | Self::FieldTypeChanged { field, .. }
            | Self::FieldWireNameChanged { field, .. }
            | Self::FieldDisplayNameChanged { field, .. }
            | Self::FieldSummaryChanged { field, .. }
            | Self::FieldAggregateChanged { field, .. }
            | Self::FieldSourceChanged { field, .. } => Some(field.clone()),
            _ => None,
        }
    }

    /// How it relates the revisions. No view change decides a direction — see
    /// [`FilterChanged`](Self::FilterChanged) and [`ConsistencyChanged`](Self::ConsistencyChanged)
    /// for the two nearest misses.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    #[allow(
        clippy::too_many_lines,
        reason = "one sentence per view change, every change named"
    )]
    pub fn describe(&self) -> String {
        match self {
            Self::ParamsChanged { before, after } => {
                format!("parameters changed: {} → {}", before.len(), after.len())
            }
            Self::RankingChanged { before, after } => {
                format!("ranking changed: {} → {} keys", before.len(), after.len())
            }
            Self::PagingChanged { before, after } => format!(
                "{}, was {}",
                PagingContract::render(after.as_ref()),
                PagingContract::render(before.as_ref())
            ),
            Self::AbsentChanged { before, after } => format!(
                "an unknown identity answers {}, answered {}",
                default_row(after.as_ref()),
                default_row(before.as_ref())
            ),
            Self::FieldSourceChanged {
                field,
                before,
                after,
            } => {
                let read = |side: &Option<String>| {
                    side.as_ref().map_or_else(
                        || "the source's own field".to_owned(),
                        |read| format!("`{read}` through a reference"),
                    )
                };
                format!(
                    "field `{field}` reads {}, read {}",
                    read(after),
                    read(before)
                )
            }
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::DomainChanged { before, after } => format!("owned by {after}, was {before}"),
            Self::SourceChanged { before, after } => {
                format!("projects `{after}`, projected `{before}`")
            }
            Self::FieldAdded { field, type_ref } => format!("field `{field}: {type_ref}` added"),
            Self::FieldRemoved { field } => format!("field `{field}` removed"),
            Self::FieldTypeChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}`, was `{before}`"),
            Self::FieldWireNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is `{after}` on the wire, was `{before}`"),
            Self::FieldDisplayNameChanged {
                field,
                before,
                after,
            } => format!("field `{field}` is shown as `{after}`, was `{before}`"),
            Self::FieldSummaryChanged { field, .. } => format!("field `{field}` summary changed"),
            Self::FieldOrderChanged { before, after } => {
                format!(
                    "fields reordered: {} → {}",
                    before.join(", "),
                    after.join(", ")
                )
            }
            Self::FilterChanged { before, after } => format!(
                "contains {}, contained {}",
                after
                    .as_ref()
                    .map_or_else(|| "every instance".to_owned(), |it| format!("`{it}`")),
                before
                    .as_ref()
                    .map_or_else(|| "every instance".to_owned(), |it| format!("`{it}`"))
            ),
            Self::GroupingChanged { before, after } => {
                let render = |keys: &[String]| {
                    if keys.is_empty() {
                        "one row".to_owned()
                    } else {
                        format!("grouped by {}", keys.join(", "))
                    }
                };
                format!("{}, was {}", render(after), render(before))
            }
            Self::FieldAggregateChanged {
                field,
                before,
                after,
            } => {
                let render = |computed: Option<&String>| {
                    computed.map_or_else(|| "not an aggregate".to_owned(), |it| format!("`{it}`"))
                };
                format!(
                    "field `{field}` computes {}, computed {}",
                    render(after.as_ref()),
                    render(before.as_ref())
                )
            }
            Self::ConsistencyChanged { before, after } => {
                format!("consistency `{before}` → `{after}`")
            }
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
        }
    }
}

/// A view's answer for an unknown identity, for [`ViewChange::describe`]: its default row, field to
/// literal text, or `no row` where it declares none.
fn default_row(row: Option<&std::collections::BTreeMap<String, String>>) -> String {
    row.map_or_else(
        || "no row".to_owned(),
        |row| {
            let values: Vec<String> = row
                .iter()
                .map(|(field, literal)| format!("`{field}` `{literal}`"))
                .collect();
            format!("a default row ({})", values.join(", "))
        },
    )
}

/// What moved about a binding.
///
/// Complete over [`ResolvedBinding`](ess_compiler::ir::ResolvedBinding): its `cause`, its
/// `command`, its `mapping`, its `delivery`, its `failure` with its `escalation`, and its `naming`.
/// One absence is deliberate:
///
/// * the mapping's order is the invoked command's declaration order by construction, so a mapping
///   reordered without an entry changing is a command input reordered, reported there.
///
/// `delivery` used to be a second absence, because
/// [`Delivery`](ess_domain::binding::Delivery) had one inhabitant and a kind that could never fire
/// is the defect class `docs/reviews/2026-08-20-guard-efficacy-review.md` exists about.
/// `a_binding_still_has_one_delivery_a_document_can_write` in `tests/canonical.rs` was the guard
/// that said so; `at_most_once` made it fire, and [`DeliveryChanged`](Self::DeliveryChanged) is
/// what it pointed at.
///
/// The escalation travels inside [`FailureChanged`](Self::FailureChanged) rather than having a kind
/// of its own, because `ess-domain` refuses either half without the other: an escalation that moved
/// *is* the failure answer having moved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum BindingChange {
    /// Selection input, predicate, occurrence order, exclusion or fallback semantics moved.
    SelectionPlanChanged {
        /// Previous complete typed selection plan, when present.
        before: Option<ess_domain::selection::SelectionPlan>,
        /// New complete typed selection plan, when present.
        after: Option<ess_domain::selection::SelectionPlan>,
    },
    /// The binding is declared in the later revision and not in the earlier one.
    Added,
    /// The binding was declared in the earlier revision and is not in the later one.
    Removed,
    /// It reacts to a different event.
    EventChanged {
        /// The event it reacted to.
        before: EventRef,
        /// The event it reacts to.
        after: EventRef,
    },
    /// Its cause or complete required periodic host contract changed. With an `external` cause
    /// (a delivery context, ess/18) on either side, this is `ess-diff/10` vocabulary.
    CauseChanged {
        /// The previous typed event or periodic source contract.
        before: Box<ess_domain::binding::BindingCause>,
        /// The current typed event or periodic source contract.
        after: Box<ess_domain::binding::BindingCause>,
    },
    /// It invokes a different command.
    CommandChanged {
        /// The command it invoked.
        before: CommandRef,
        /// The command it invokes.
        after: CommandRef,
    },
    /// A command input is filled that was not.
    MappingAdded {
        /// Which command input.
        target: String,
        /// Where its value comes from, rendered.
        value: String,
    },
    /// A command input is no longer filled.
    MappingRemoved {
        /// Which command input.
        target: String,
    },
    /// A filled command input is filled differently.
    ///
    /// From a different source, through a different conversion, or with a source whose resolved
    /// type moved — the comparison is over the whole resolved mapping entry, because a narrower one
    /// would have to decide which differences "count", and deciding that wrongly is silence about a
    /// model that moved.
    MappingValueChanged {
        /// Which command input.
        target: String,
        /// How it was filled, rendered.
        before: String,
        /// How it is filled.
        after: String,
    },
    /// How many times the command may run differs.
    ///
    /// Never cosmetic in either direction, and the two directions are not one scale.
    /// `at_least_once` → `at_most_once` withdraws the promise that a lost invocation arrives again;
    /// `at_most_once` → `at_least_once` obliges every handler of the invoked command to survive a
    /// repeat it was not previously told about. Both are [`SemanticRelation::Changed`] for the
    /// reason every binding change is: a binding is a wiring of work, and this crate reports what
    /// moved rather than ruling on who has to act.
    DeliveryChanged {
        /// The word it used, as a document writes it.
        before: String,
        /// The word it uses.
        after: String,
    },
    /// What happens when the command does not run differs.
    FailureChanged {
        /// The policy it had, rendered — an escalation names the event it publishes.
        before: String,
        /// The policy it has.
        after: String,
    },
    /// A failure policy selected per refusal of the invoked command differs, or one appeared or
    /// went away (ess/22, beyond10x/ess#269). `ess-diff/14` vocabulary.
    ///
    /// The complete resolved table and fallback on each side, `None` for a universal policy —
    /// whose own change is [`FailureChanged`](Self::FailureChanged), reported beside this one.
    /// Aliases are resolved before the comparison, so naming the same refusals differently is no
    /// change. No direction is decided: a table is a wiring of work, as every binding is.
    RefusalPolicyChanged {
        /// The table it had.
        before: Option<crate::refusal_policy::RefusalPolicyContent>,
        /// The table it has.
        after: Option<crate::refusal_policy::RefusalPolicyContent>,
    },
    /// The binding's wire name moved.
    WireNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The binding's display name moved.
    DisplayNameChanged {
        /// What it was.
        before: String,
        /// What it is.
        after: String,
    },
    /// The binding's one-line summary moved. Documentation only.
    SummaryChanged {
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// A delivery-context field's display name moved (ess/18). Documentation only; its name,
    /// type and wire name are part of the cause. `ess-diff/10` vocabulary.
    ContextFieldDisplayChanged {
        /// Which context field.
        field: String,
        /// What it was shown as.
        before: String,
        /// What it is shown as.
        after: String,
    },
    /// A delivery-context field's one-line summary moved (ess/18). Documentation only.
    /// `ess-diff/10` vocabulary.
    ContextFieldSummaryChanged {
        /// Which context field.
        field: String,
        /// What it said.
        before: Option<String>,
        /// What it says.
        after: Option<String>,
    },
    /// The event-payload condition (ess/22, beyond10x/ess#268) was added, removed or changed: the
    /// occurrences the binding invokes for moved. `ess-diff/14` vocabulary, and so always written
    /// classified.
    ///
    /// [`SemanticRelation::Changed`] like every binding change: whether a predicate admits more or
    /// fewer occurrences is not decided here, and no equivalence of two spellings is guessed.
    PredicateChanged {
        /// The condition it had, as written; `None` where it had none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<ess_primitives::predicate::Predicate>,
        /// The condition it has; `None` where it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<ess_primitives::predicate::Predicate>,
    },
}

impl BindingChange {
    /// The subtype word, which is also the document's `kind`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::SelectionPlanChanged { .. } => "selection-plan-changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::EventChanged { .. } => "event-changed",
            Self::CauseChanged { .. } => "cause-changed",
            Self::CommandChanged { .. } => "command-changed",
            Self::MappingAdded { .. } => "mapping-added",
            Self::MappingRemoved { .. } => "mapping-removed",
            Self::MappingValueChanged { .. } => "mapping-value-changed",
            Self::DeliveryChanged { .. } => "delivery-changed",
            Self::FailureChanged { .. } => "failure-changed",
            Self::RefusalPolicyChanged { .. } => "refusal-policy-changed",
            Self::WireNameChanged { .. } => "wire-name-changed",
            Self::DisplayNameChanged { .. } => "display-name-changed",
            Self::SummaryChanged { .. } => "summary-changed",
            Self::ContextFieldDisplayChanged { .. } => "context-field-display-changed",
            Self::ContextFieldSummaryChanged { .. } => "context-field-summary-changed",
            Self::PredicateChanged { .. } => "predicate-changed",
        }
    }

    /// Whether this is `ess-diff/14` vocabulary: a refusal-selected failure policy (ess/22,
    /// beyond10x/ess#269), the coordinated `/14` allocation every earlier reader refuses.
    pub const fn is_refusal_policy(&self) -> bool {
        matches!(self, Self::RefusalPolicyChanged { .. })
    }

    /// The command input a mapping change is about, or the context field a context-field change
    /// is about, where the change is one.
    fn member(&self) -> Option<String> {
        match self {
            Self::MappingAdded { target, .. }
            | Self::MappingRemoved { target }
            | Self::MappingValueChanged { target, .. } => Some(target.clone()),
            Self::ContextFieldDisplayChanged { field, .. }
            | Self::ContextFieldSummaryChanged { field, .. } => Some(field.clone()),
            _ => None,
        }
    }

    /// How it relates the revisions. No binding change decides a direction: a binding is a wiring
    /// of work, like a component's surface, not an authority.
    pub const fn relation(&self) -> SemanticRelation {
        SemanticRelation::Changed
    }

    /// One clause saying what moved.
    pub fn describe(&self) -> String {
        match self {
            Self::SelectionPlanChanged { .. } => "ordered typed selection plan changed".to_owned(),
            Self::Added => "declared".to_owned(),
            Self::Removed => "no longer declared".to_owned(),
            Self::EventChanged { before, after } => {
                format!("reacts to `{after}`, reacted to `{before}`")
            }
            Self::CauseChanged { before, after } => {
                format!("cause or required host contract changed: `{before}` → `{after}`")
            }
            Self::CommandChanged { before, after } => {
                format!("invokes `{after}`, invoked `{before}`")
            }
            Self::MappingAdded { target, value } => format!("fills `{target}` from {value}"),
            Self::MappingRemoved { target } => format!("no longer fills `{target}`"),
            Self::MappingValueChanged {
                target,
                before,
                after,
            } => format!("fills `{target}` from {after}, filled it from {before}"),
            Self::DeliveryChanged { before, after } => {
                format!("delivered `{after}`, was `{before}`")
            }
            Self::FailureChanged { before, after } => {
                format!("on failure {after}, was {before}")
            }
            Self::RefusalPolicyChanged { before, after } => {
                let side = |content: &Option<crate::refusal_policy::RefusalPolicyContent>| {
                    content.as_ref().map_or_else(
                        || "one universal policy".to_owned(),
                        crate::refusal_policy::RefusalPolicyContent::describe,
                    )
                };
                format!("policy per refusal: {}, was: {}", side(after), side(before))
            }
            Self::WireNameChanged { before, after } => format!("wire name `{before}` → `{after}`"),
            Self::DisplayNameChanged { before, after } => {
                format!("display name `{before}` → `{after}`")
            }
            Self::SummaryChanged { before, after } => format!(
                "summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            Self::ContextFieldDisplayChanged {
                field,
                before,
                after,
            } => format!("context field `{field}` display name `{before}` → `{after}`"),
            Self::ContextFieldSummaryChanged {
                field,
                before,
                after,
            } => format!(
                "context field `{field}` summary {} → {}",
                optional(before.as_ref()),
                optional(after.as_ref())
            ),
            Self::PredicateChanged { before, after } => format!(
                "invokes {}, invoked {}",
                occurrences(after.as_ref()),
                occurrences(before.as_ref())
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a command name for a fixture.
    fn command(name: &str) -> CommandRef {
        CommandRef::new(QualifiedName::new(name).expect("a valid qualified name"))
    }

    /// Builds a type name for a fixture.
    fn declared_type(name: &str) -> DeclaredTypeRef {
        DeclaredTypeRef::new(QualifiedName::new(name).expect("a valid qualified name"))
    }

    /// Builds an actor name for a fixture.
    fn actor(name: &str) -> ActorRef {
        ActorRef::new(QualifiedName::new(name).expect("a valid qualified name"))
    }

    /// `ess-diff/24` is open for the constructs of one release; a component's step changes are the
    /// first kinds that ask for it.
    #[test]
    fn delta_format_24_is_open_and_the_step_kinds_ask_for_it() {
        let opened = crate::DeltaFormat::parse("ess-diff/24").expect("a well formed version");
        assert!(opened.is_supported());
        assert_eq!(ORDERED_DELTA_FORMAT, 23);
        assert_eq!(STEPS_DELTA_FORMAT, 24);
    }

    /// `ess-diff/25` is the newest: a rewrapped newtype's admitted values ask for it.
    #[test]
    fn delta_format_25_is_the_newest_and_a_rewrap_s_admitted_values_ask_for_it() {
        let opened = crate::DeltaFormat::parse("ess-diff/25").expect("a well formed version");
        assert!(opened.is_supported());
        assert_eq!(crate::SUPPORTED_DELTA_FORMATS.last(), Some(&25));
        assert!(!crate::DeltaFormat::parse("ess-diff/26")
            .expect("a well formed version")
            .is_supported());
        assert_eq!(crate::admits::ADMITS_DELTA_FORMAT, 25);
        let rewrap = |admits| SemanticChange::Type {
            subject: declared_type("keypad.dial.KeySequence"),
            changed: TypeChange::RepresentationChanged {
                before: "String".to_owned(),
                after: "keypad.dial.Keys".to_owned(),
                admits,
            },
        };
        assert_eq!(rewrap(None).minimum_format(), 1);
        let admits = crate::admits::Admits {
            before: crate::admits::AdmittedValues::default(),
            after: crate::admits::AdmittedValues::default(),
        };
        assert_eq!(rewrap(Some(Box::new(admits))).minimum_format(), 25);
    }

    #[test]
    fn a_change_id_names_its_category_subject_subtype_and_member_in_that_order() {
        let change = SemanticChange::Actor {
            subject: actor("catalog.pricing.PricingManager"),
            changed: ActorChange::GrantAdded {
                command: command("catalog.pricing.RetirePriceList"),
            },
        };

        assert_eq!(
            change.id().to_string(),
            "actor/catalog.pricing.PricingManager/grant-added/catalog.pricing.RetirePriceList"
        );
    }

    #[test]
    fn a_change_with_no_member_renders_three_parts_rather_than_a_trailing_slash() {
        let change = SemanticChange::Type {
            subject: declared_type("catalog.pricing.Currency"),
            changed: TypeChange::Added,
        };

        assert_eq!(
            change.id().to_string(),
            "type/catalog.pricing.Currency/added"
        );
    }

    #[test]
    fn the_canonical_order_is_the_category_order_and_not_the_alphabet() {
        // Alphabetically `actor` precedes `system` and `type`. Design §60's order does not, and the
        // whole point of writing the order down as a contract is that it is not the accident a
        // sort on the rendered id would produce — so the fixture is exactly the pair that would
        // come out backwards under one.
        let mut ids = [
            SemanticChange::Actor {
                subject: actor("catalog.pricing.Auditor"),
                changed: ActorChange::Added,
            }
            .id(),
            SemanticChange::System {
                subject: QualifiedName::new("catalog").expect("a valid name"),
                changed: SystemChange::VersionChanged {
                    before: Version::V1,
                    after: Version::new(2).expect("v2"),
                },
            }
            .id(),
        ];
        ids.sort();

        assert_eq!(ids[0].category(), ChangeCategory::System);
        assert_eq!(ids[1].category(), ChangeCategory::Actor);
        assert!(
            ids[0].to_string() > ids[1].to_string(),
            "the fixture must be one a lexicographic sort would order the other way, or this test \
             passes whether the contract holds or not"
        );
    }

    #[test]
    fn only_a_grant_and_a_variant_decide_a_direction() {
        assert_eq!(
            ActorChange::GrantAdded {
                command: command("catalog.pricing.RetirePriceList")
            }
            .relation(),
            SemanticRelation::Expanded
        );
        assert_eq!(
            ActorChange::GrantRemoved {
                command: command("catalog.pricing.RetirePriceList")
            }
            .relation(),
            SemanticRelation::Narrowed
        );
        assert_eq!(
            TypeChange::VariantAdded {
                variant: "CHF".to_owned()
            }
            .relation(),
            SemanticRelation::Expanded
        );
        assert_eq!(
            TypeChange::VariantRemoved {
                variant: "GBP".to_owned()
            }
            .relation(),
            SemanticRelation::Narrowed
        );

        // The two nearest misses, and they are the reason the rule is written down rather than
        // inferred: both are set memberships that look exactly like a grant.
        assert_eq!(
            ComponentChange::AcceptsAdded {
                command: command("catalog.pricing.RetirePriceList")
            }
            .relation(),
            SemanticRelation::Changed,
            "a component accepting a command is an assignment of work, not an authority"
        );
        assert_eq!(
            TypeChange::FieldAdded {
                field: "note".to_owned(),
                type_ref: "String".to_owned()
            }
            .relation(),
            SemanticRelation::Changed,
            "a required field added narrows what is accepted and an optional one does not; this \
             slice has no rule that tells them apart"
        );
    }
}

/// One declared entity relation, without a handle tied to either compared IR.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationContract {
    /// Declaration name.
    pub name: String,
    /// `owns` or `references`.
    pub kind: String,
    /// Entity at the other end.
    pub target: EntityRef,
    /// `one` or `many`.
    pub cardinality: String,
    /// Field carrying the relation.
    pub via: String,
}

/// The complete command-line placement contract.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliContract {
    /// Executable name.
    pub binary: String,
    /// Top-level command set.
    pub commands: std::collections::BTreeSet<CommandRef>,
    /// Top-level view set.
    pub views: std::collections::BTreeSet<ViewRef>,
    /// Groups in authored order.
    pub groups: Vec<CliGroupContract>,
}

/// One named CLI group.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliGroupContract {
    /// Group word.
    pub name: String,
    /// Help text.
    pub summary: Option<String>,
    /// Group commands.
    pub commands: std::collections::BTreeSet<CommandRef>,
    /// Group views.
    pub views: std::collections::BTreeSet<ViewRef>,
}

/// One parameter's normalized external contract.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterContract {
    /// Logical name.
    pub name: String,
    /// Resolved type spelling.
    pub type_ref: String,
    /// Effective wire name.
    pub wire: String,
    /// Effective display name.
    pub display: String,
    /// Documentation.
    pub summary: Option<String>,
}

/// One ranking key, in significance order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankingContract {
    /// Projected field.
    pub field: String,
    /// `asc` or `desc`.
    pub direction: String,
}

/// A view's paging, as a delta carries it (`ess-diff/9`): the parameters that carry the page and
/// its size, the number of the first page, and whether a total is answered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagingContract {
    /// The parameter that selects the page.
    pub page: String,
    /// The parameter that bounds a page.
    pub size: String,
    /// The number of the first page.
    pub first_page: u64,
    /// Whether the answer carries the filtered count.
    pub total: bool,
}

impl PagingContract {
    /// One side of a paging change, as a clause.
    fn render(paging: Option<&Self>) -> String {
        paging.map_or_else(
            || "not paged".to_owned(),
            |paging| {
                format!(
                    "paged by `{}` and `{}` from page {}{}",
                    paging.page,
                    paging.size,
                    paging.first_page,
                    if paging.total { " with a total" } else { "" }
                )
            },
        )
    }
}
