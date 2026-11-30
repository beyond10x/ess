//! The normalized IR: what a specification means, with every reference resolved.
//!
//! # A handle is the guarantee
//!
//! A [`Specification`](ess_domain::spec::Specification) holds [`QualifiedName`]s. Every one of them
//! *probably* names something declared, and "probably" is what this module exists to delete.
//!
//! So nothing in the IR is a bare name where a reference is meant. A [`ResolvedField`]'s type is a
//! [`ResolvedTypeRef`] whose named leaves are [`TypeHandle`]s, and a handle has **no public
//! constructor**: the only way to hold one is to have been given it by an [`EssIr`], and the only
//! way to obtain an [`EssIr`] is [`compile`](crate::resolve::compile), which is where the check
//! runs. That makes the lookups total — [`EssIr::named_type`] returns `&ResolvedType`, not
//! `Option<&ResolvedType>` — and it makes an unresolved reference *unrepresentable* rather than
//! merely absent.
//!
//! The rule the shape follows: **a question a projection will ask must have an answer in here.**
//! Where the answer would have been "re-read the source" or "look it up and hope", the field is a
//! handle or the field is not a name at all.
//!
//! | question | answered by |
//! |---|---|
//! | is this field a `List` of a named type? | [`ResolvedTypeRef`], a tree rather than rendered text |
//! | what is that named type made of? | [`EssIr::named_type`], total |
//! | which event does this outcome emit, and which branch is it? | [`ResolvedOutcome`] |
//! | what does this command's error carry? | [`EssIr::errors`], which the skeleton lacked |
//! | what is this field called on the wire? | [`ResolvedField::naming`] |
//! | which component runs how many times? | [`EssIr::workloads`] |
//! | which states can this entity move between, and by which named move? | [`ResolvedEntity::lifecycle`] |
//! | does a generated scenario assert this view with `expect` or `eventually`? | [`ResolvedView::assertion_style`] |
//! | which commands may this actor invoke? | [`ResolvedActor::may`] |
//! | which entity does this outcome change, and how? | [`ResolvedOutcome::subject`] |
//! | which command outcome takes this transition? | [`EssIr::drivers`] |
//! | in which states does this command refuse to act at all? | [`EssIr::wrong_states`] |
//! | what does this binding publish when it escalates? | [`ResolvedBinding::escalation`] |
//!
//! # A state is a variant, not a handle
//!
//! [`StateName`] stays a name inside [`ResolvedEntity::lifecycle`],
//! and that is not an exception to the rule above. A handle exists because a reference can point
//! outside the declaration that writes it; a lifecycle's states are declared *by that same
//! lifecycle*, so [`StateMachine::states`] is the whole answer and it travels in the same struct.
//! Minting a `StateHandle` would have meant inventing a qualified name for
//! `billing.invoice.Invoice.State.Draft`, which the model never spells, and an `EssIr` map keyed by
//! it. What a projection actually asks — "what type do I emit for this entity's state" — is
//! [`ResolvedEntity::state_type`], which *is* a handle, because the enum it names is a declaration
//! of its own.
//!
//! # A predicate travels parsed, not resolved
//!
//! [`ResolvedView::filter`] and [`ResolvedEntity::invariants`] carry
//! [`Predicate`] trees — the same shape
//! [`ResolvedCondition::When`] and [`ResolvedBody::Struct`] already carry, and the same one
//! `ess-domain` parsed. So nothing downstream re-parses a filter, and
//! [`Invariant`] keeps the author's own spelling beside the tree for a
//! diagnostic to quote.
//!
//! What a predicate does *not* carry is a handle per leaf. `state == Issued` reads the fact path
//! `state`, and that stays a path rather than becoming a reference to
//! [`ResolvedEntity::state_type`]'s variant. The cost is real and worth naming: a generator that
//! wants the type behind a filter's root matches the path's first segment against
//! [`ResolvedEntity::observable_fields`] by name. `ess-domain` guarantees that match succeeds — it
//! refuses a filter reading something the source does not have — but the IR does not make the
//! failure unrepresentable, so that one lookup returns an `Option`. Buying it back means a mirror of
//! ten `Predicate` variants, `Operand` and `FactValue`, plus a rule for the deep paths (`total.amount`
//! walking into a struct) that `ess-domain` deliberately leaves open — a new rejection class in a
//! pass whose job is to resolve, not to grow rules.
//!
//! # Determinism
//!
//! Every collection here is a [`BTreeMap`], a [`BTreeSet`], or a [`Vec`] in declaration order.
//! Nothing takes a clock or an RNG. Review F8's point is that those sentences are worth nothing
//! unasserted, so `tests/billing.rs` compiles the example twice and compares bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ess_domain::binding::{BindingName, Delivery, Failure};
use ess_domain::command::ordered_head::Ties;
use ess_domain::command::{OutcomeName, TestStrategy};
use ess_domain::component::{environment_variable, CliName, ComponentName, Reach};
use ess_domain::entity::{
    Cardinality, EntitySpec, Invariant, RelationKind, StateMachine, StateName, Transition,
};
use ess_domain::name::{Naming, QualifiedName, Version};
use ess_domain::refs::Refs;
use ess_domain::topology::{Replicas, Resource};
use ess_domain::types::Primitive;
use ess_domain::view::{AggregateFunction, AssertionStyle, Consistency, Paging, Ranking};
use ess_primitives::facts::FactPath;
use ess_primitives::predicate::Predicate;

mod precedence;
pub use precedence::{PlannedPhase, PrecedencePlan};
mod refusal;
pub use refusal::{ResolvedRefusalAction, ResolvedRefusalPolicy, ResolvedRefusalRule};

/// Declares every handle kind, its accessor on [`EssIr`], and the map it indexes — from one line
/// each, so a handle cannot exist without a total lookup for it.
///
/// The accessor is generated rather than hand-written because the two halves are the same claim: a
/// handle is only mintable by this crate, therefore the map contains it, therefore the lookup does
/// not return an `Option`. Written by hand, the day someone adds a handle and forgets the accessor
/// is the day a projection starts calling `.get()` and handling `None` — which is the state this
/// whole crate exists to leave.
macro_rules! handles {
    (
        $(
            $(#[$attribute:meta])*
            $handle:ident($inner:ty) => $accessor:ident : $resolved:ident in $field:ident,
            $what:literal;
        )*
    ) => {
        $(
            $(#[$attribute])*
            ///
            /// Mintable only by [`compile`](crate::resolve::compile). That is the mechanism, not a
            /// convention: a projection cannot construct one, so it cannot hold a reference to
            /// something the compiler did not resolve.
            #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
            #[serde(transparent)]
            pub struct $handle($inner);

            impl $handle {
                /// Records a resolved reference. Crate-private: minting is the check.
                pub(crate) fn new(name: $inner) -> Self {
                    Self(name)
                }

                /// The identity it carries.
                ///
                /// Readable, because a generator emits identities. Not constructible from one,
                /// because that is the door this type closes.
                pub fn name(&self) -> &$inner {
                    &self.0
                }
            }

            impl fmt::Display for $handle {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    write!(f, "{}", self.0)
                }
            }

            impl EssIr {
                #[doc = concat!("The ", $what, " a handle names.")]
                ///
                /// Total. It cannot answer "not found", because a handle for something absent
                /// cannot be built. The one way to reach the panic is to use a handle from one
                /// [`EssIr`] against another, which is a programming mistake and not a
                /// specification's problem.
                pub fn $accessor(&self, handle: &$handle) -> &$resolved {
                    self.$field.get(&handle.0).unwrap_or_else(|| {
                        panic!(
                            "`{handle}` is not a {} this IR declares: a handle belongs to the IR \
                             that minted it",
                            $what
                        )
                    })
                }
            }
        )*
    };
}

handles! {
    /// A named type that is declared.
    TypeHandle(QualifiedName) => named_type : ResolvedType in types, "type";
    /// An entity that is declared.
    EntityHandle(QualifiedName) => entity : ResolvedEntity in entities, "entity";
    /// A command that is declared.
    CommandHandle(QualifiedName) => command : ResolvedCommand in commands, "command";
    /// An event that is declared.
    EventHandle(QualifiedName) => event : ResolvedEvent in events, "event";
    /// An error that is declared.
    ErrorHandle(QualifiedName) => error : ResolvedError in errors, "error";
    /// A view that is declared.
    ViewHandle(QualifiedName) => view : ResolvedView in views, "view";
    /// An actor that is declared.
    ActorHandle(QualifiedName) => actor : ResolvedActor in actors, "actor";
    /// A bounded context that is declared.
    DomainHandle(QualifiedName) => domain : ResolvedDomain in domains, "domain";
    /// A component that is declared.
    ComponentHandle(ComponentName) => component : ResolvedComponent in components, "component";
}

/// A type reference with every named leaf resolved.
///
/// A *tree*, where the skeleton had the rendered string `Optional<billing.invoice.Email>`. Rendering
/// is lossy in the direction that matters: a generator asking "is this a `List` of a named type"
/// would have to re-parse the text this crate had already parsed, and a second parser is a second
/// place for `Map<String, Money>` to mean something slightly different. [`Display`](fmt::Display)
/// still produces exactly that text, so nothing that wanted the rendering lost it.
///
/// # Depth
///
/// At most [`MAX_TYPE_DEPTH`](ess_domain::types::MAX_TYPE_DEPTH). The only way to obtain one is
/// `Resolver::type_ref`, which maps one [`TypeRef`](ess_domain::types::TypeRef) constructor to one
/// of these and so preserves depth exactly, and `spec_type_ref` maps it back the same way; a
/// `TypeRef` in turn can only come from a parser that refuses past 32. That is what lets
/// [`Self::declared`], [`Self::named_leaves`], [`Self::required`], [`Display`](fmt::Display) and the
/// projection walkers in `ess-gen` recurse without counting. Bounding them again would put a second
/// number beside the first with nothing keeping the two in step, and a limit that can only ever fire
/// on a value this crate built itself is a limit that can only ever be wrong.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedTypeRef {
    /// A primitive: `String`, `Decimal`, `Timestamp`.
    Primitive {
        /// Which one.
        name: Primitive,
    },
    /// A named type declared in this specification.
    Declared {
        /// Which one, as a handle rather than a name.
        name: TypeHandle,
    },
    /// A value that may be absent.
    Optional {
        /// What it wraps.
        of: Box<ResolvedTypeRef>,
    },
    /// An ordered sequence.
    List {
        /// What it holds.
        of: Box<ResolvedTypeRef>,
    },
    /// A mapping with a primitive key.
    Map {
        /// The key.
        key: Primitive,
        /// The value.
        value: Box<ResolvedTypeRef>,
    },
}

impl ResolvedTypeRef {
    /// The named type at the root, when there is one. `None` for a primitive.
    ///
    /// Derived rather than stored — the skeleton kept it beside the rendered type as a second
    /// field, and two fields describing one fact are two fields that can disagree.
    pub fn declared(&self) -> Option<&TypeHandle> {
        match self {
            Self::Primitive { .. } => None,
            Self::Declared { name } => Some(name),
            Self::Optional { of } | Self::List { of } | Self::Map { value: of, .. } => {
                of.declared()
            }
        }
    }

    /// Every named type this reference reaches, including through `List` and `Map`.
    pub fn named_leaves(&self) -> Vec<&TypeHandle> {
        match self {
            Self::Primitive { .. } => Vec::new(),
            Self::Declared { name } => vec![name],
            Self::Optional { of } | Self::List { of } | Self::Map { value: of, .. } => {
                of.named_leaves()
            }
        }
    }

    /// `true` when a value of this type may be absent.
    pub fn is_optional(&self) -> bool {
        matches!(self, Self::Optional { .. })
    }

    /// This reference with any `Optional` wrapper removed.
    pub fn required(&self) -> &Self {
        match self {
            Self::Optional { of } => of.required(),
            other => other,
        }
    }

    /// This reference as a document writes it, with every handle read back to its name.
    pub fn written(&self) -> ess_domain::types::TypeRef {
        use ess_domain::types::TypeRef;
        match self {
            Self::Primitive { name } => TypeRef::Primitive(*name),
            Self::Declared { name } => TypeRef::Named(name.name().clone()),
            Self::Optional { of } => TypeRef::Optional(Box::new(of.written())),
            Self::List { of } => TypeRef::List(Box::new(of.written())),
            Self::Map { key, value } => TypeRef::Map(*key, Box::new(value.written())),
        }
    }
}

impl fmt::Display for ResolvedTypeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Primitive { name } => write!(f, "{name}"),
            Self::Declared { name } => write!(f, "{name}"),
            Self::Optional { of } => write!(f, "Optional<{of}>"),
            Self::List { of } => write!(f, "List<{of}>"),
            Self::Map { key, value } => write!(f, "Map<{key}, {value}>"),
        }
    }
}

/// A field whose type is resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedField {
    /// Its name.
    pub name: String,
    /// Its type.
    pub type_ref: ResolvedTypeRef,
    /// What it is called on the wire, and shown as.
    ///
    /// Carried because a projection emitting JSON needs the wire name, and the alternative is that
    /// every projection re-reads the source to find it.
    pub naming: Naming,
}

/// What a named type is made of, with every reference resolved.
///
/// Not [`TypeBody`](ess_domain::types::TypeBody): that holds
/// [`TypeRef`](ess_domain::types::TypeRef)s, which are names. A `ResolvedType` carrying one would
/// have been an IR node with an unresolved reference inside it, which is the exact thing this crate
/// promises does not exist.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedBody {
    /// A wrapper around one representation, distinct from it.
    Newtype {
        /// What it wraps.
        of: ResolvedTypeRef,
        /// The characters every value is drawn from, when declared (ess/11).
        ///
        /// Skipped when absent, so the IR of a model that declares none keeps its bytes and its
        /// `spec_digest`.
        #[serde(skip_serializing_if = "Option::is_none")]
        alphabet: Option<String>,
        /// The text every value starts with, when declared (ess/15). Skipped when absent, for the
        /// same reason.
        #[serde(skip_serializing_if = "Option::is_none")]
        prefix: Option<String>,
        /// Conditions every value satisfies, as predicates over `value`.
        invariants: Vec<Invariant>,
    },
    /// Named fields.
    Struct {
        /// Its fields, in declaration order.
        fields: Vec<ResolvedField>,
        /// Conditions every value satisfies, as predicates over those fields.
        invariants: Vec<Invariant>,
    },
    /// One of a fixed set of names.
    ///
    /// A variant that declares no naming serializes as a bare name, so an IR document for a model
    /// that predates declared variant naming keeps its bytes.
    Enum {
        /// The variants, in declaration order.
        variants: Vec<ess_domain::types::EnumVariant>,
    },
    /// One of several shapes, distinguished by a tag field.
    Union {
        /// The field carrying the variant's name.
        tag: String,
        /// The variants, by tag value, each with the payload it carries.
        ///
        /// `None` is a unit variant (ess/22, beyond10x/ess#418), written `null`; a payload is
        /// written as the reference it is, so the IR of a union with no unit variant keeps its
        /// bytes and its `spec_digest`.
        variants: BTreeMap<String, Option<ResolvedTypeRef>>,
    },
}

impl ResolvedBody {
    /// Whether a value of this type is held to more than its representation: a newtype or a struct
    /// with any invariant, or a newtype with a declared alphabet or prefix.
    ///
    /// The one question every site that refuses a constrained type asks. Matching on `invariants`
    /// alone, as those sites did before ess/11, would let an alphabet-only newtype through where
    /// an invariant-carrying one is refused (`docs/design/string-alphabet-and-length.md`, section
    /// 6).
    pub fn is_constrained(&self) -> bool {
        match self {
            Self::Newtype {
                alphabet,
                prefix,
                invariants,
                ..
            } => alphabet.is_some() || prefix.is_some() || !invariants.is_empty(),
            Self::Struct { invariants, .. } => !invariants.is_empty(),
            Self::Enum { .. } | Self::Union { .. } => false,
        }
    }
}

/// A type that is known to be declared.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedType {
    /// Its identity.
    pub name: QualifiedName,
    /// What it is made of.
    pub body: ResolvedBody,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
    /// Declared clock-reading authority retained through resolution.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<ess_domain::reading::ReadingContract>,
    /// An enum whose declaration order is the order of its values (`ordered: true`, `ess/36`,
    /// beyond10x/ess#566): `min` and `max` over it read the variant declared last as the
    /// greatest. Omitted when false, so every type declared without it keeps its IR bytes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ordered: bool,
}

/// An entity: something with stable identity, with its fields and its lifecycle resolved.
///
/// The skeleton kept only the *state set*, as the synthesised enum. That is what a state diagram
/// with no arrows is made of: the transitions, the initial state, the terminal states, the
/// invariants and the identity's name were all gone, and a documentation projection had to warn its
/// readers not to read the empty diagram as a claim about what the model permits.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedEntity {
    /// Its identity — `billing.invoice.Invoice`.
    pub name: QualifiedName,
    /// The bounded context that owns it.
    pub domain: DomainHandle,
    /// How an instance is identified: the field's **name** as well as its type.
    ///
    /// The name is load-bearing, and carrying it was a wave-1 decision rather than a convenience. A
    /// view projects `invoice_id`; without the name in the model, every projection invents one, and
    /// the same field is `id` in the contract, `invoice_id` in the specification and something else
    /// again in the generated code.
    pub identity: ResolvedField,
    /// What it holds, in declaration order.
    pub fields: Vec<ResolvedField>,
    /// The enum its lifecycle forms — `billing.invoice.Invoice.State`.
    ///
    /// A handle, so the states a projection emits and the states a filter compares are the same
    /// declaration. Synthesised by [`EntitySpec::state_type`] rather than written by an author, which
    /// is why it is derived from the lifecycle and cannot disagree with it; the variants of
    /// [`EssIr::named_type`] on this handle are [`StateMachine::states`], rendered.
    pub state_type: TypeHandle,
    /// Its lifecycle: every state, where an instance starts, where it may rest, and every named
    /// move.
    ///
    /// `ess-domain`'s own [`StateMachine`], not a copy of it. It holds no reference that points
    /// outside itself — a transition's `from` and `to` name states this same value declares — so the
    /// questions a projection asks ([`StateMachine::outgoing`], [`StateMachine::can_move`]) are
    /// already answered here, by the code that owns the rule that a move nobody declared is a move
    /// nobody may make.
    pub lifecycle: StateMachine,
    /// What must hold of every instance, at rest, as predicates over its fields.
    pub invariants: Vec<Invariant>,
    /// What it owns and what it names, in declaration order.
    ///
    /// Resolved: the target is an [`EntityHandle`], so a projection reading a relation cannot reach
    /// an entity the compiler did not resolve. Which *field* carries it is not stored beside it —
    /// the field is on the target for `owns` and on the source for `references`, and
    /// [`EssIr::relations_carried_by`] is the one place that answers which.
    ///
    /// Left out of the serialised form when there are none, so that a specification declaring no
    /// relation produces the bytes — and therefore the digests — it produced before this construct
    /// existed. An additive construct that moves every committed artifact of every model is not
    /// additive.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<ResolvedRelation>,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
    /// Whether the deployment provides its rows (ess/33, `provided: true`,
    /// `docs/design/pre-execution-fixture-values.md` § Provided rows): where no declared outcome
    /// creates the row a scenario needs, conformance asks the target for one in a state.
    ///
    /// Left out of the serialised form when `false`, so a model that does not declare it keeps the
    /// IR bytes it had before the key existed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub provided: bool,
}

/// One relation an entity declares, with its target resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedRelation {
    /// What the relation is called — `invoices`.
    pub name: String,
    /// Whether the source owns the target or merely names it.
    pub kind: RelationKind,
    /// The entity at the other end.
    pub target: EntityHandle,
    /// How many of the target one source has.
    pub cardinality: Cardinality,
    /// The field carrying it: on the target for `owns`, on the source for `references`.
    pub via: String,
}

/// One relation as the field carrying it sees it.
///
/// A relation is declared on its source, and for `owns` the field that carries it is on the
/// *target* — so a projection annotating a property needs the source's name as well as the
/// relation, or it publishes one end of a two-ended fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedRelation<'a> {
    /// The entity that declared it.
    pub source: &'a QualifiedName,
    /// What it declared.
    pub relation: &'a ResolvedRelation,
}

/// Who owns one entity, as [`EssIr::owner_of`] answers it.
///
/// The owner is a *handle* and not a name, which is the whole reason this type exists beside
/// [`CarriedRelation`]: a caller that has to arrange an owner has to look the owner's lifecycle and
/// drivers up, and a [`QualifiedName`] cannot do that. Minted here rather than by the caller because
/// minting is the check — the name came out of `entities`, so the entity is there.
#[derive(Debug)]
pub struct OwnedBy<'a> {
    /// The entity that declared the `owns`.
    pub owner: EntityHandle,
    /// The field of the owned entity that carries the owner's identity.
    pub via: &'a str,
    /// The relation as it was declared, on the owner.
    pub relation: &'a ResolvedRelation,
}

impl ResolvedEntity {
    /// The declared field with this name. The identity is not one; it is [`ResolvedEntity::identity`].
    pub fn field(&self, name: &str) -> Option<&ResolvedField> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// The `state` pseudo-field, typed as [`ResolvedEntity::state_type`].
    ///
    /// Derived, and it stays derived: a stored copy would be a second declaration of the one thing
    /// the lifecycle already says. The name is [`EntitySpec::STATE`], so the specification, the
    /// domain crate and every projection spell it the same way.
    pub fn state_field(&self) -> ResolvedField {
        ResolvedField {
            name: EntitySpec::STATE.to_owned(),
            type_ref: ResolvedTypeRef::Declared {
                name: self.state_type.clone(),
            },
            naming: Naming::default(),
        }
    }

    /// What a view may project or filter on: the identity, the declared fields, and the state.
    ///
    /// The same surface [`EntitySpec::observable_fields`] defines, in the same order — because it is
    /// the surface `ess-domain` validated a view against, and a projection computing a different one
    /// would accept a view the compiler refused or refuse one it accepted.
    pub fn observable_fields(&self) -> Vec<ResolvedField> {
        let mut observable = Vec::with_capacity(self.fields.len() + 2);
        observable.push(self.identity.clone());
        observable.extend(self.fields.iter().cloned());
        observable.push(self.state_field());
        observable
    }

    /// The observable field a name refers to, including the identity and `state`.
    ///
    /// This is the lookup a filter's or an invariant's fact path needs, and it returns an `Option`
    /// because a predicate carries paths rather than handles — the one place in this IR where a
    /// reference is a name. `ess-domain` refuses a predicate reading something absent, so `None`
    /// means a `Specification` nothing validated.
    ///
    /// Searches [`ResolvedEntity::observable_fields`]' order without building it, and clones only
    /// the match: synthesis asks this once per row.
    pub fn observable_field(&self, name: &str) -> Option<ResolvedField> {
        if self.identity.name == name {
            return Some(self.identity.clone());
        }
        if let Some(field) = self.fields.iter().find(|field| field.name == name) {
            return Some(field.clone());
        }
        (name == EntitySpec::STATE).then(|| self.state_field())
    }

    /// Every named type this entity reaches, through its identity and its fields.
    ///
    /// [`ResolvedEntity::state_type`] is deliberately not in it: this answers "which declared types
    /// does an author's entity use", and the state enum is one this compiler synthesised.
    pub fn named_leaves(&self) -> Vec<&TypeHandle> {
        let mut leaves = self.identity.type_ref.named_leaves();
        for field in &self.fields {
            leaves.extend(field.type_ref.named_leaves());
        }
        leaves
    }

    /// Every fact an invariant reads, in declaration order.
    pub fn invariant_reads(&self) -> Vec<&FactPath> {
        self.invariants
            .iter()
            .flat_map(|invariant| invariant.predicate.fact_paths())
            .collect()
    }
}

/// A crossing the specification permits, with both ends resolved.
///
/// In the IR as a whole set, not only where a mapping uses one: "what is this system willing to
/// treat as what, and who said so" is a question about the system, and a conversion nobody uses yet
/// is still an answer to it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedConversion {
    /// The type a value has.
    pub from: ResolvedTypeRef,
    /// The type it may be used as.
    pub to: ResolvedTypeRef,
    /// Why this crossing is allowed, as the author wrote it.
    pub because: String,
}

/// What decides that an outcome is the one taken.
///
/// A mirror of [`OutcomeCondition`](ess_domain::command::OutcomeCondition), which is deliberately
/// not serialisable in the domain crate. Same cases, no extra meaning — with one lookup performed,
/// on [`StateChange`](Self::StateChange).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedCondition {
    /// Equality on an independently observed enum field of the existing subject.
    SubjectField {
        /// The entity field.
        field: String,
        /// Its admitted enum variant.
        equals: String,
        /// Additional input eligibility.
        predicate: Option<Predicate>,
    },
    /// A predicate over the existing subject's declared stored fields, conjunctive with an optional
    /// input guard (ess/9).
    ///
    /// Beside [`SubjectField`](Self::SubjectField), which is unchanged so every ess/6 model keeps
    /// its IR bytes. A branch carrying it without a subject of its own reads the subject its
    /// siblings name.
    SubjectPredicate {
        /// What must hold of the subject's stored fields, read immediately before selection.
        predicate: Predicate,
        /// The ordinary input guard, when declared.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<Predicate>,
    },
    /// A row of another entity, named by an identity the input carries, is absent — or present and
    /// satisfying a predicate over its stored fields — and the optional input guard holds
    /// (`when_related:`, ess/18, beyond10x/ess#211).
    ///
    /// A missing row makes the predicate `Unknown`, so it selects only the
    /// [`Absent`](ResolvedRelatedTest::Absent) branch: never a predicate branch and never the
    /// default.
    Related {
        /// The field carrying the other entity's identity: an input field, or from ess/22 a stored
        /// field of the addressed subject as it was before the branch (beyond10x/ess#304).
        via: ResolvedRelatedVia,
        /// The entity whose identity that field carries.
        entity: EntityHandle,
        /// What the branch requires of the row.
        test: ResolvedRelatedTest,
        /// The ordinary input guard, when declared.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<Predicate>,
        /// The further rows the branch requires at once (`when_related: {all: […]}`, ess/28, the
        /// downstream report of 2026-10-19, finding 11): each named by another input identity and
        /// satisfying its own predicate; `via`, `entity` and `test` are the first. Empty, and then
        /// omitted, for a guard over one row, so every other model keeps its IR bytes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<ResolvedRelatedAlso>,
    },
    /// The rows of an entity a selector selects pass a test — `exists`, `count` or `forall` — and
    /// the optional input guard holds (`when_related: {entity, where, …}`, ess/22,
    /// beyond10x/ess#228, #299). Read from the store as it was before the branch is selected; a row
    /// of unknown membership stays a possible member, and a test it leaves undecided selects
    /// nothing.
    RelatedSet {
        /// The entity and the predicate selecting its rows.
        selection: ResolvedRowSelection,
        /// What the branch requires of the selected rows.
        test: ResolvedRowSetTest,
        /// The ordinary input guard, when declared.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<Predicate>,
    },
    /// Taken when this predicate over the command's input holds.
    When {
        /// The predicate.
        predicate: Predicate,
    },
    /// The existing subject must hold one of these states and satisfy the optional input guard.
    ///
    /// One state is written as the state itself, so every model before `ess/18` keeps its IR
    /// bytes; a list (ess/18, beyond10x/ess#201) is written as a sequence in name order. A refusal
    /// may carry it without a subject of its own and reads the one its siblings name — see
    /// [`ResolvedCommand::selection_subject`].
    SubjectState {
        /// The declared lifecycle states immediately before command selection.
        state: ess_domain::entity::HeldStates,
        /// The additional ordinary input predicate, when declared.
        predicate: Option<Predicate>,
    },
    /// The branch's own move must — or must not — change the state the subject already holds.
    ///
    /// The condition that separates the **first** report of a state from every later one. The
    /// author writes one word and names no state; `states` is that word resolved against the
    /// transition's own `from` set, which follows this module's rule — *a question a projection
    /// will ask must have an answer in here*. A consumer arranging a scenario needs the held states
    /// this branch admits, and re-deriving them means re-implementing the partition rule beside
    /// every generator that asks.
    StateChange {
        /// `true` when the branch requires its move to change the state already held.
        changes: bool,
        /// The held states that select this branch: the move's `from` set, partitioned by whether
        /// each state is the one it arrives at. Never empty — an empty side is refused by
        /// `ess-domain` as an unreachable branch.
        states: BTreeSet<StateName>,
        /// The additional ordinary input predicate, when declared.
        predicate: Option<Predicate>,
    },
    /// The default branch, taken when no conditional outcome matched.
    Otherwise,
    /// Decided by something outside the input.
    ExternalWhen {
        /// The external cause to arrange.
        cause: String,
        /// The input eligibility, not the verdict.
        predicate: Predicate,
    },
    /// An externally decided outcome without an input guard.
    External {
        /// What decides it, in one phrase.
        cause: String,
    },
    /// An externally decided outcome narrowed to the records a predicate over the addressed
    /// subject's stored fields selects, and the optional input guard (`external:` beside
    /// `when_subject: {predicate: …}`, ess/29, `story:external-branch-narrowed-by-subject-guard`).
    ///
    /// Answered at the held-state step of the one precedence rule, in declaration order among the
    /// branches the stored row selects; on a row its predicate does not select the provider is not
    /// asked and the branch is not taken. A refusal naming no subject reads the one its siblings
    /// name ([`ResolvedCommand::selection_subject`]). A new variant, so no model below `ess/29`
    /// changes its bytes.
    ExternalSubject {
        /// What decides it, in one phrase.
        cause: String,
        /// The records the cause applies to, read immediately before selection.
        predicate: Predicate,
        /// The ordinary input guard, when declared.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<Predicate>,
    },
    /// Taken when the subject is resting in a state none of this command's moves start from.
    ///
    /// Carries nothing, like its mirror, and *which* states those are is not a lookup a consumer has
    /// to perform either: [`EssIr::wrong_states`] answers it once for the whole workspace, from the
    /// lifecycles the transitions already declare.
    WrongState,
    /// Taken when the identity the command names is one no record carries (ess/15,
    /// `unknown_instance:`). Answered before a declared external not-found refusal and before
    /// [`WrongState`](Self::WrongState).
    UnknownInstance,
    /// Taken when the request carries no input at all (ess/16, `input_absent:`): an absent
    /// request body, not `{}`. Answered before any input field is read.
    InputAbsent,
    /// Taken when a record already carries the identity the command's creating branch would
    /// create (ess/16, `existing_instance:`): the refusal half of create-or-refuse. An input-guarded
    /// refusal (`when:` with an `error:`) is answered first; only a request none claims is answered
    /// by existence (`docs/design/outcome-shapes.md`, "Precedence").
    ExistingInstance,
}

/// What one outcome does to the entity it acts on, resolved.
///
/// A mirror of [`Effect`](ess_domain::command::Effect) with one difference, and the difference is
/// the point: [`Moves`](ResolvedEffect::Moves) carries the [`Transition`] **itself** rather than its
/// name. That follows this module's own rule — *a question a projection will ask must have an answer
/// in here*, and where the answer would have been a lookup, the field is a handle or the field is
/// not a name at all. A transition is declared inside an entity's lifecycle and has no map on
/// [`EssIr`] to be keyed in, so there is no handle to mint for one; resolving it to the value is the
/// same guarantee reached the other way, and a projection asking "which states does this move go
/// between" has `from` and `to` in hand rather than an `Option`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum ResolvedEffect {
    /// A new instance comes into existence, at its lifecycle's initial state.
    ///
    /// Which state that is comes from [`ResolvedEntity::lifecycle`], not from a copy here: the
    /// lifecycle already declares it, and a second copy is a second thing to keep in step.
    Creates,
    /// An existing instance moves along this declared transition.
    Moves {
        /// The move, as the entity's lifecycle declares it.
        transition: Transition,
    },
    /// An existing instance changes without moving along its lifecycle.
    Updates,
    /// A silent accepted outcome preserves the existing subject and its fields.
    Preserves,
    /// An existing instance is removed (ess/15, `deletes:`); every immediate view of the entity
    /// holds no row with its identity afterwards.
    Deletes,
}

impl ResolvedEffect {
    /// The transition this effect takes, when it takes one.
    pub fn transition(&self) -> Option<&Transition> {
        match self {
            Self::Moves { transition } => Some(transition),
            Self::Creates | Self::Updates | Self::Preserves | Self::Deletes => None,
        }
    }

    /// How it reads in a sentence: `creates`, `moves`, `updates`.
    pub fn verb(&self) -> &'static str {
        match self {
            Self::Creates => "creates",
            Self::Moves { .. } => "moves",
            Self::Updates => "updates",
            Self::Preserves => "preserves",
            Self::Deletes => "deletes",
        }
    }
}

/// Where a scenario reads the identity of the instance an outcome acts on, resolved.
///
/// The mirror of [`Subject::instance`](ess_domain::command::Subject::instance) with the lookup
/// already done, and it is two variants rather than one field for the reason this module resolves
/// anything: a consumer must not have to re-derive which surface the name belongs to, and a
/// `creates:` link additionally needs the [`EventHandle`] of the event that publishes the identity —
/// which is a lookup, and lookups are what this crate exists to have already performed.
///
/// The field is carried as a whole [`ResolvedField`], so a projection has the wire name and the type
/// in hand: a generated scenario sends the wire name, and the type is the entity's identity type by
/// construction, because `ess-domain` refuses the link otherwise.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum ResolvedInstance {
    /// The caller names the instance in this field of the command's input — `moves:`, `updates:`.
    Supplied {
        /// The input field carrying the identity, or the declared segments of a path to a member
        /// of a struct input joined by `.` (ess/38); the field's `naming` is the root input's.
        field: ResolvedField,
    },
    /// The new instance's identity is published in this field of this emitted event — `creates:`.
    Observed {
        /// The event that carries it.
        event: EventHandle,
        /// Its field.
        field: ResolvedField,
    },
}

impl ResolvedInstance {
    /// The field carrying the identity, whichever surface it is on.
    pub fn field(&self) -> &ResolvedField {
        match self {
            Self::Supplied { field } | Self::Observed { event: _, field } => field,
        }
    }

    /// The event publishing the identity, where the identity is observed rather than supplied.
    pub fn event(&self) -> Option<&EventHandle> {
        match self {
            Self::Supplied { .. } => None,
            Self::Observed { event, .. } => Some(event),
        }
    }
}

/// The entity an outcome acts on, what it does to it, and which instance.
///
/// Design §19's "subject and verb", resolved: the subject is an [`EntityHandle`], so
/// [`EssIr::entity`] answers *whose* invariants a §20 scenario evaluates after this branch, and the
/// verb is a [`ResolvedEffect`], so a §19 scenario knows which states to move between.
///
/// [`ResolvedSubject::instance`] is the third part, and without it the first two are not enough to
/// write a scenario with: "a `PayInvoice` moves an invoice from `Issued` to `Paid`" does not say
/// *which* invoice, and a synthesised id would be a test that fails a correct implementation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedSubject {
    /// The entity this outcome acts on.
    pub entity: EntityHandle,
    /// What it does to it.
    #[serde(flatten)]
    pub effect: ResolvedEffect,
    /// Where the identity of the instance it acts on is read.
    pub instance: ResolvedInstance,
    /// The declared state a created instance comes into existence in, where it is not the
    /// lifecycle's `initial` (ess/15, `into:`). Left out of the document otherwise, so every model
    /// that does not write it keeps its bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into: Option<StateName>,
}

/// A command-local original success and its retained identity authority.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedReplay {
    /// Name of the original successful outcome.
    pub origin: OutcomeName,
    /// Original subject; this is observation authority, not a replay effect.
    pub subject: ResolvedSubject,
    /// Resolver-owned index into the same command's outcomes.
    #[serde(skip)]
    pub(crate) index: usize,
}

/// Whether a branch takes the default answer, so the key is left out of the compiled document.
///
/// Only `refuses: false` is written. The IR is serialised and never read back, and an IR that
/// gained `refuses: true` on every outcome would change the bytes of every pinned corpus tree for
/// a value that says what its absence already says.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_refusing(refuses: &bool) -> bool {
    *refuses
}

/// One thing a command can result in.
///
/// The skeleton flattened every outcome's events into one `emits` list on the command. That answers
/// "what may this command emit" and loses "on which branch" — so a generated test could not tell the
/// refusal path from the happy one, which is the distinction wave 1 restructured the model to keep
/// (review F1).
// Each flag is its own skipped-when-default key, so every model that sets none keeps its IR bytes.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedOutcome {
    /// What this outcome is called.
    pub name: OutcomeName,
    /// What decides that this is the outcome taken.
    pub condition: ResolvedCondition,
    /// The entity this outcome acts on, and what it does to it.
    ///
    /// `None` when the branch changes no entity — `billing.email.SendEmail` does not, and neither
    /// does any refusal. The other direction is total: a transition no outcome takes is refused by
    /// `ess-domain`, so every arrow in a lifecycle diagram has at least one outcome here that draws
    /// it. [`EssIr::drivers`] is that relation, from the entity's side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<ResolvedSubject>,
    /// Retained result observed from an earlier success of this command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replays: Option<ResolvedReplay>,
    /// This branch returns a retained typed result, even without an event payload mapping.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retains_result: bool,
    /// Compiler-minted source/7 requirement: observe the complete held subject and zero direct
    /// events for an ordinary named wrong-state refusal, and from source/23 for a named refusal
    /// selected by `when_subject: {predicate: …}` that names no subject of its own
    /// (beyond10x/ess#461); validation admits no such refusal in the `{field, equals}` shape. From
    /// source/26 also for a named `external:` refusal naming no subject on a command that addresses
    /// an existing row through its input (beyond10x/ess#587), and from source/34 for a named
    /// `when:` or `when_related:` refusal naming no subject on such a command. This grants no
    /// product effect authority.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub complete_refusal: bool,
    /// How a generated test reaches this branch.
    ///
    /// Computed once here, from the domain's own answer, so two projections cannot disagree about
    /// whether a branch is reachable by constructing an input.
    pub test_strategy: TestStrategy,
    /// The events it emits, in the order they happen.
    pub emits: Vec<EventHandle>,
    /// Which of those events' payload fields this branch determines, and from what.
    ///
    /// One entry per emitted event the specification says anything about, in event name order.
    /// Empty is the common case and a statement, not a gap: every payload field is then the
    /// implementation's to choose, and a suite may assert presence and type but never a value.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub payload: Vec<ResolvedPayload>,
    /// The error it reports, if it reports one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorHandle>,
    /// Which of that error's fields this branch determines, and from what (ess/19,
    /// `story:error-payload-sources`), in the error's declaration order.
    ///
    /// The relation [`Self::payload`] holds for an emitted event, pointed at the reported error. A
    /// field with no entry is carried as none, as every error field was before `ess/19`; an outcome
    /// declaring none leaves the key out of the document, so its IR keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_payload: Vec<ResolvedPayloadField>,
    /// Whether a [`WrongState`](ResolvedCondition::WrongState) branch refuses or accepts.
    ///
    /// `true` everywhere else and read by nothing there. Carried rather than derived from `error`
    /// being absent, because those are different documents: an author who left `error:` off a
    /// refusing branch made a mistake the domain refuses, and a consumer that read the absence as
    /// *accepts* would turn that mistake into a claim.
    #[serde(skip_serializing_if = "is_refusing")]
    pub refuses: bool,
    /// An accepted request that changes nothing observable (ess/15, `accepts: nothing`): no
    /// subject, no event, no error, witnessed by every immediate view staying as it was. Left out
    /// of the document when `false`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accepts_nothing: bool,
    /// The outcome returns the command's complete typed response (ess/17).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returns: bool,
    /// A refusal that changes its addressed row before answering (`compensates: true`, ess/22,
    /// beyond10x/ess#197, `docs/design/refusal-with-effect.md`): [`Self::error`] beside the
    /// [`Self::subject`] it moves or updates and the [`Self::sets`] it writes, on an `external:`
    /// branch, with no event. Every other branch naming an error changes nothing. A pure function of
    /// `error` and `subject` both being present, written so a consumer refuses it by name. Left out
    /// of the document when `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compensates: bool,
    /// An `external:` refusal answered at step 2 of the precedence order, before existence and the
    /// held state (`before_row: true`, ess/25, beyond10x/ess#534): the implementation decides it
    /// from the request alone, before it reads the addressed row. Left out of the document when
    /// `false`, so every model without it keeps its IR bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before_row: bool,
    /// Required String response fields disclosed only by their originating invocation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub one_time_response: Vec<String>,
    /// One line for generated documentation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The records outside this model that explain it, such as `jira:EX-1`.
    ///
    /// Carried through from the declaration so a projection can publish it. Empty by default.
    #[serde(default, skip_serializing_if = "ess_domain::refs::is_empty")]
    pub refs: Refs,
    /// Which fields of the subject this outcome sets, and from what.
    ///
    /// The same relation [`ResolvedOutcome::payload`] holds for an emitted event, pointed at the
    /// entity instead: one entry per field the branch determines, in the entity's declaration
    /// order. It is what relates a command's input to the state a view of that entity later
    /// shows. Without it a scenario can arrange an instance and know only its identity — enough to
    /// find the row, not enough to say which of two rows a declared order puts first.
    ///
    /// Empty is the common case and a statement, not a gap, exactly as for `payload`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<ResolvedPayloadField>,
    /// Whether the authenticated caller decides the branch (ess/16, beyond10x/ess#168): its guard
    /// reads `caller.<attribute>` in `when:` or `when_subject:`, or it is an unguarded refusal
    /// after an accepting branch whose guard does. A refusal decided so is answered as forbidden
    /// rather than as a bad request. Left out of the document when `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub decided_by_caller: bool,
    /// The rows a `moves:` or `updates:` branch changes by a filter rather than by an input
    /// (ess/16, beyond10x/ess#167, `instances:`); [`Self::subject`] is `None` beside it. Left out
    /// of the document otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instances: Option<ResolvedSetSubject>,
    /// Secondary effects on the rows filters select (ess/16, beyond10x/ess#175, `affects:`), in the
    /// order written. Left out of the document when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affects: Vec<ResolvedAffect>,
}

impl ResolvedOutcome {
    /// The `sets:` entry that writes the identity of the row an `updates:` addresses, where the
    /// branch writes one: the branch re-keys the record (ess/23, beyond10x/ess#429,
    /// `docs/design/identity-changing-updates.md`). The row read under `instance:` comes to rest
    /// under the identity this entry writes, every field `sets:` does not name carried over, and
    /// the old identity names nothing.
    ///
    /// Derived rather than carried: the IR of a re-key is the IR the same document compiled to
    /// before `ess/23` gave it this meaning, so no model's bytes move.
    pub fn identity_write(&self, ir: &EssIr) -> Option<&ResolvedPayloadField> {
        let subject = self
            .subject
            .as_ref()
            .filter(|subject| subject.effect == ResolvedEffect::Updates)?;
        let identity = &ir.entity(&subject.entity).identity.name;
        self.sets.iter().find(|set| set.target == *identity)
    }
}

/// Every stored row of an entity a filter selects, and what a set outcome does to each (ess/16).
///
/// A `moves:` takes the selected rows resting in the transition's `from` states and skips the
/// others; an `updates:` changes every selected row; a `deletes:` (ess/23, beyond10x/ess#452)
/// removes every selected row. The outcome's own [`sets`](ResolvedOutcome::sets) apply to each
/// changed row.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedSetSubject {
    /// The entity whose rows change.
    pub entity: EntityHandle,
    /// [`ResolvedEffect::Moves`], [`ResolvedEffect::Updates`] or [`ResolvedEffect::Deletes`].
    #[serde(flatten)]
    pub effect: ResolvedEffect,
    /// The rows selected: the entity's stored fields, with `input.<field>` operands.
    pub filter: Predicate,
    /// The events published once per changed row (ess/25, beyond10x/ess#531), in the order the
    /// outcome's `emits` lists them; each is among those `emits`. Left out of the document where
    /// there is none, so every other model keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<ResolvedPerRowEvent>,
}

/// An event a set outcome publishes once per row it changed (ess/25, beyond10x/ess#531): at its
/// place among the outcome's events, one occurrence per changed row, in ascending order of the
/// rows' identities, its `{changed: …}` fields read from that row as it was before the outcome.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedPerRowEvent {
    /// The event.
    pub event: EventHandle,
    /// The states a changed row held before the outcome for the event to be published for it, in
    /// name order; left out where every changed row publishes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when_state: Vec<String>,
}

/// One `affects:` entry (ess/16): every row of an entity its filter selects comes to hold what its
/// `sets:` say, and from ess/22 takes the entry's move. Where the entity is the subject's, the subject is not among the rows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedAffect {
    /// The entity whose rows change.
    pub entity: EntityHandle,
    /// The rows selected: the entity's stored fields, `input.<field>` and `subject.<field>` — the
    /// subject as it was before the outcome. `None` exactly where [`Self::each`] names the rows
    /// instead, and then left out of the document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Predicate>,
    /// One row per element of an input list (ess/23, beyond10x/ess#459). Left out of the document
    /// where the entry selects by its filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub each: Option<ResolvedEach>,
    /// What every selected row comes to hold, in the entity's declaration order; beside
    /// [`Self::each`], every source but the element's members, which [`ResolvedEach::reads`] holds.
    pub sets: Vec<ResolvedPayloadField>,
    /// The move every selected row resting in its `from` states takes; a selected row resting
    /// elsewhere is skipped (ess/22, beyond10x/ess#229). Left out of the document where the entry
    /// only sets fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moves: Option<Transition>,
    /// Every selected row is removed (ess/23, beyond10x/ess#452). Left out of the document where
    /// the entry sets fields or moves its rows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deletes: bool,
}

/// An `affects:` entry's `each:` (ess/23, beyond10x/ess#459): for each element of the input list,
/// in order, the row whose identity [`Self::member`] holds is updated if held and created in the
/// lifecycle's `initial` state if not, and comes to hold the entry's `sets:` and [`Self::reads`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedEach {
    /// The input field holding the list, or the declared segments of a path to a member of a
    /// struct input joined by `.` (ess/38).
    pub list: String,
    /// The name each element is read under, as written.
    pub binder: String,
    /// The member of the element holding the identity of the row it writes.
    pub member: String,
    /// The fields written from a member of the element, in the entity's declaration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<ResolvedElementRead>,
    /// The elements the entry acts on, over `<binder>.<member>` and `input.<field>` (ess/27,
    /// beyond10x/ess#596). Left out of the document where it acts on every element, so every other
    /// model keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Predicate>,
    /// `repeated: last_wins` (ess/35, beyond10x/ess#748): the list may name one row more than
    /// once, and its elements apply in list order, each to the row as the elements before it left
    /// it. Left out of the document where absent, so every model without the key keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeated: Option<ess_domain::command::set_effects::Repeated>,
}

/// One entity field an `each:` entry fills from a member of the element (ess/23,
/// beyond10x/ess#459).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedElementRead {
    /// The entity field written.
    pub target: String,
    /// The member of the element read.
    pub member: String,
    /// The entity field's declared type.
    pub target_type: ResolvedTypeRef,
}

/// Where a determined payload field's value comes from, resolved.
///
/// The mirror of [`ResolvedMappingValue`], one construct over: a binding fills a command's input
/// from the triggering event, an outcome fills an emitted event's payload from the command's input,
/// and in both the reference variant carries the source's type because the check that admitted it
/// needed the type in hand.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedPayloadValue {
    /// One declared field of the actual returned command response.
    ResponseField {
        /// The source field.
        field: String,
        /// Its resolved type.
        type_ref: ResolvedTypeRef,
    },
    /// Explicit implementation ownership, retaining ordinary type assertions: `{generated: true}`,
    /// or from `ess/27` `{generated: true, present: true}` over an `Optional` field, whose minted
    /// value is present (beyond10x/ess#545, `docs/design/minted-value-sources.md`).
    Generated {
        /// Whether the minted value of an `Optional` target is present. Serialized only when set,
        /// so a model without a present mint keeps its IR bytes.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        present: bool,
    },
    /// A value computed by an expression, `{expr: "input.ended_at - input.started_at"}` (`ess/27`,
    /// beyond10x/ess#560, `docs/design/generic-language-features.md` § G1). `ess-domain` typed it
    /// against the target and admitted only `input.` and, on an existing subject, `subject.` reads;
    /// every read carries the kind its declaration gives it. Serialized as its canonical text.
    Expression {
        /// The expression.
        expr: ess_primitives::expr::Expr,
        /// What it computes.
        computes: ess_primitives::expr::Kind,
        /// Whether it may be absent: an `Optional` read or a quotient not wrapped in `coalesce`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        optional: bool,
    },
    /// The value this outcome publishes in `field` of `event` (`ess/27`, beyond10x/ess#545):
    /// `{payload: <Event>.<field>}` in `sets:`, so one mint feeds the event and the row.
    /// `ess-domain` admitted it only where this outcome fills that field under `payload:`, at a type
    /// assignable to the target's without a conversion.
    PayloadRead {
        /// The event, one this outcome emits.
        event: EventHandle,
        /// Its field.
        field: String,
        /// The field's declared type.
        type_ref: ResolvedTypeRef,
    },
    /// A field of the command's input, or from ess/22 (Family F A4) a member of a struct input
    /// reached by a path.
    InputField {
        /// The field's name, or the declared segments of a path joined by `.`: `opening.label`.
        field: String,
        /// Its type, which had to be assignable to the event field's or declared convertible. For a
        /// path, the last segment's type, or `Optional<…>` of it where an `Optional` before it may
        /// leave it absent.
        type_ref: ResolvedTypeRef,
    },
    /// A value written in the outcome itself.
    ///
    /// `ess-domain` verifies enum membership or admits text for String-backed targets, following
    /// every Optional/newtype wrapper the document writes, as for bindings. A representation that
    /// resolves through itself is refused there rather than admitted, so a literal that reaches
    /// this IR was checked. Type invariants and the existence of external resources are not
    /// verified.
    Literal {
        /// The value, as written.
        value: String,
    },
    /// The branch leaves the field holding nothing. An entity field only, and `Optional<…>`:
    /// `ess-domain` refuses it on an event payload and on a required field, so one that reaches
    /// this IR was checked.
    Cleared,
    /// The branch stores the empty list in the field (ess/31). An entity field only, and a
    /// `List<…>`: `ess-domain` refuses it on an event payload and on any other type, so one that
    /// reaches this IR was checked.
    EmptyList,
    /// A field of the addressed entity as it was immediately before this outcome (ess/14).
    SubjectField {
        /// The entity field read.
        field: String,
        /// Its resolved type.
        type_ref: ResolvedTypeRef,
    },
    /// The lifecycle state the addressed row held immediately before this outcome (ess/23,
    /// beyond10x/ess#458): `{subject: state}`, read as `when_subject` and invariants read `state`.
    ///
    /// A variant of its own rather than [`Self::SubjectField`] naming `state`, so a reader that
    /// looks a field up among the entity's declared fields never meets one that is not there. Only
    /// a model using it carries it, so every other model keeps its bytes.
    SubjectState {
        /// The entity's `State` type.
        type_ref: ResolvedTypeRef,
    },
    /// The subject's value of the target field before this outcome, plus `by` (ess/14, `sets:`).
    Increment {
        /// The amount, as canonical text.
        by: String,
    },
    /// The list the subject held in the target field before this outcome, absent read as empty,
    /// with the input's element last (ess/31, `sets:`). `ess-domain` admitted it only over a
    /// `List<T>` or `Optional<List<T>>` field of an existing subject, with an element of type `T`;
    /// only a model using it carries it, so every other model keeps its bytes.
    Append {
        /// The input read: a field, or from ess/22 the declared segments of a path joined by `.`.
        field: String,
        /// Its resolved type, the list's element type.
        type_ref: ResolvedTypeRef,
    },
    /// The optional input when the caller sent it, otherwise implementation-generated (ess/14),
    /// the literal written after `else:` (ess/16), or another input (ess/22).
    ///
    /// From ess/22 (Family F A4) `field` may be a path through struct inputs, `opening.label`:
    /// absent where any `Optional` on it is.
    InputOrGenerated {
        /// The input read: a field, or from ess/22 the declared segments of a path joined by `.`.
        field: String,
        /// Its resolved type, `Optional<…>`.
        type_ref: ResolvedTypeRef,
        /// What stands in for an absent input. Absent for `{generated: true}`, which keeps the
        /// bytes an `ess/14` document compiled to.
        #[serde(skip_serializing_if = "Option::is_none")]
        otherwise: Option<ResolvedFallback>,
    },
    /// One source per field of a struct-typed target, in the struct's declaration order (ess/14).
    Struct {
        /// The struct's fields.
        fields: Vec<ResolvedPayloadField>,
    },
    /// A field of the row another row references, as it was immediately before this outcome
    /// (ess/16, beyond10x/ess#166): `{related: {via: customer_id, field: region}}`.
    ///
    /// From ess/22 (beyond10x/ess#285) `via` may be `Optional<…>` and `through` may name one
    /// further reference; where any reference may be absent, `type_ref` is `Optional<…>` and the
    /// value is absent where a reference is.
    RelatedField {
        /// Where the other row's identity is read.
        via: ResolvedRelatedVia,
        /// The further references followed after `via`, in order: each a field of the row the
        /// reference before it names. Empty for a one-hop read, and then omitted, so a model
        /// without a chained read keeps its IR bytes.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        through: Vec<ResolvedRelatedHop>,
        /// The entity the last reference names: `via`'s for a one-hop read.
        entity: EntityHandle,
        /// The field of that entity read.
        field: String,
        /// The type of the value: the field's resolved type, or `Optional<…>` of it where a
        /// reference may be absent and the field is not already `Optional<…>`.
        type_ref: ResolvedTypeRef,
    },
    /// The lifecycle state of the row a reference names, as it was immediately before this outcome
    /// (ess/28, beyond10x/ess#557, `docs/design/generic-language-features.md` § G2):
    /// `{related: {via: desk_id, field: state}}`, read as the row's guards read `state`.
    ///
    /// A variant of its own, as [`Self::SubjectState`] is beside [`Self::SubjectField`], so a
    /// reader that looks a field up among the entity's declared fields never meets one that is not
    /// there. Only a model using it carries it, so every other model keeps its bytes.
    RelatedState {
        /// Where the other row's identity is read.
        via: ResolvedRelatedVia,
        /// The further references followed after `via`, as [`Self::RelatedField`] follows them.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        through: Vec<ResolvedRelatedHop>,
        /// The entity the last reference names, whose state is read.
        entity: EntityHandle,
        /// The entity's `State` type, or `Optional<…>` of it where a reference may be absent.
        type_ref: ResolvedTypeRef,
    },
    /// The first element, in list order, of a list input that names no row of the entity the
    /// branch's `when_related: {via: input.<list>, exists: false}` guard reads (ess/28,
    /// beyond10x/ess#558): `{missing: input.<list>}`. Only a model using it carries it, so every
    /// other model keeps its bytes.
    MissingElement {
        /// The list input read, or the declared segments of a path joined by `.` (ess/38).
        field: String,
        /// The element's type.
        type_ref: ResolvedTypeRef,
    },
    /// An attribute of the authenticated caller (ess/16, beyond10x/ess#168): `{caller:
    /// account_id}`. Every actor that may invoke the command declares it, at this type.
    CallerAttribute {
        /// The actor attribute read.
        attribute: String,
        /// Its resolved type.
        type_ref: ResolvedTypeRef,
    },
    /// How many rows the set outcome changed (ess/16, beyond10x/ess#167): `{count: changed}`.
    ChangedCount,
    /// A field of the changed row an event published once per changed row is for, as the row was
    /// immediately before the outcome (ess/25, beyond10x/ess#531): `{changed: user_id}`.
    ChangedField {
        /// The entity field read, the identity included.
        field: String,
        /// Its resolved type.
        type_ref: ResolvedTypeRef,
    },
    /// The lifecycle state the changed row an event published once per changed row is for held
    /// immediately before the outcome (ess/25, beyond10x/ess#531): `{changed: state}`. A variant
    /// of its own, as [`Self::SubjectState`] is.
    ChangedState {
        /// The entity's `State` type.
        type_ref: ResolvedTypeRef,
    },
    /// A field of the one row a selector selects, as the store held it before this outcome
    /// (ess/22, beyond10x/ess#299): `{related: {entity, where, field}}`. Zero or several selected
    /// rows supply no value, and no first or latest is chosen.
    RelatedSelection {
        /// The entity and the predicate selecting its rows.
        selection: ResolvedRowSelection,
        /// The field of the selected row read.
        field: String,
        /// The field's resolved type as declared.
        type_ref: ResolvedTypeRef,
    },
    /// A field of the first row a selector selects, ranked by `order_by`, as the store held it
    /// before this outcome (ess/27, beyond10x/ess#543, `docs/design/ordered-related-head.md`):
    /// `{related: {entity, where, order_by, first}}`.
    ///
    /// `ess-domain` admitted the order only where it is total — the last key is the entity's
    /// identity, a struct one ranked by its members in declaration order, and no key follows it —
    /// or where it declares `ties: unordered` and holds no identity; every key a required,
    /// orderable field of the candidate row. An empty selection supplies no value. A variant of
    /// its own, rather than an order on [`Self::RelatedSelection`], so no reader of the
    /// exactly-one read takes a head for one.
    RelatedHead {
        /// The entity and the predicate selecting its rows.
        selection: ResolvedRowSelection,
        /// The ranking keys, most significant first, written as a view's are.
        order_by: Vec<Ranking>,
        /// How rows tying on every key rank: recorded only as `unordered`, so a total order's head
        /// keeps its bytes.
        #[serde(skip_serializing_if = "Ties::is_total")]
        ties: Ties,
        /// The field of the head row read.
        field: String,
        /// The field's resolved type as declared.
        type_ref: ResolvedTypeRef,
    },
}

/// What stands in for an absent input in [`ResolvedPayloadValue::InputOrGenerated`].
///
/// Untagged, so a literal keeps the bytes an `ess/16` document compiled to:
/// `"otherwise": "Standard"`. An input fallback (ess/22, Family F A4) is the one mapping:
/// `"otherwise": {"input": {"field": "settings.defaults.label", "type_ref": …}}`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub enum ResolvedFallback {
    /// A literal, as [`ResolvedPayloadValue::Literal`] carries one: checked by `ess-domain`
    /// against the target's type.
    Literal(String),
    /// Another input, required along its whole route.
    Input {
        /// The input read.
        input: ResolvedInputRead,
    },
}

impl ResolvedFallback {
    /// The literal, where the fallback is one.
    pub fn literal(&self) -> Option<&str> {
        match self {
            Self::Literal(value) => Some(value),
            Self::Input { .. } => None,
        }
    }

    /// The input read, where the fallback is one.
    pub fn input(&self) -> Option<&ResolvedInputRead> {
        match self {
            Self::Literal(_) => None,
            Self::Input { input } => Some(input),
        }
    }
}

impl fmt::Display for ResolvedFallback {
    /// As a reader of generated documentation sees it: `"Standard"`, or `input.settings.label`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Literal(value) => write!(f, "\"{value}\""),
            Self::Input { input } => write!(f, "input.{}", input.field),
        }
    }
}

/// A read of the command's input: a field, or a path through struct inputs (ess/22, A4).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedInputRead {
    /// The field, or the declared segments of a path joined by `.`.
    pub field: String,
    /// The type it is read at.
    pub type_ref: ResolvedTypeRef,
}

/// The segments of an input read: `["opening", "label"]` for `opening.label`, and the field alone
/// for a top-level one (ess/22, Family F A4).
pub fn input_segments(field: &str) -> impl Iterator<Item = &str> {
    field.split('.')
}

/// The value an input read finds in a request's `input`: the field, or the member a path reaches
/// through nested mappings (ess/22, Family F A4). `None` where a member on the way is missing, or
/// an `Optional` before the last segment is absent; a top-level read answers exactly what
/// `input.get(field)` does, `null` included.
pub fn read_input<'a>(
    input: &'a std::collections::BTreeMap<String, ess_primitives::node::Node>,
    field: &str,
) -> Option<&'a ess_primitives::node::Node> {
    let mut segments = input_segments(field);
    let mut value = input.get(segments.next()?)?;
    for segment in segments {
        value = value.as_map()?.get(segment)?;
    }
    Some(value)
}

/// One further row a [`ResolvedCondition::Related`] branch requires at once (`when_related: {all:
/// […]}`, ess/28): the row another input identity names, which exists and satisfies `predicate`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedRelatedAlso {
    /// The input field carrying that row's identity.
    pub via: ResolvedRelatedVia,
    /// The entity whose identity it carries.
    pub entity: EntityHandle,
    /// What must hold of the row's stored fields — and `input.`.
    pub predicate: Predicate,
}

/// What a [`ResolvedCondition::Related`] branch requires of the row the input names (ess/18).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedRelatedTest {
    /// `exists: false`: no row carries the identity.
    Absent,
    /// The row exists and this predicate over its stored fields — and `input.` — holds.
    Holds {
        /// The predicate.
        predicate: Predicate,
    },
}

/// The sentence a published contract opens a [`ResolvedCondition::Related`] branch with, without
/// its input guard or final stop: one phrasing, shared by every projection that prints it.
pub fn related_sentence(
    via: &ResolvedRelatedVia,
    entity: &EntityHandle,
    test: &ResolvedRelatedTest,
) -> String {
    // An Optional input reference (ess/22, beyond10x/ess#304) is checked only when present: an
    // absent one reads no row and selects no related branch, so it is never a missing row.
    if via.type_ref().is_optional() {
        return match test {
            ResolvedRelatedTest::Absent => format!(
                "Taken when `{via}`, checked only when present, names an identity no `{}` carries",
                entity.name()
            ),
            ResolvedRelatedTest::Holds { predicate } => format!(
                "Taken when `{via}`, checked only when present, names a `{}` that exists and whose \
                 stored fields satisfy `{predicate}`",
                entity.name()
            ),
        };
    }
    match test {
        ResolvedRelatedTest::Absent => format!(
            "Taken when no `{}` carries the identity `{via}` names",
            entity.name()
        ),
        ResolvedRelatedTest::Holds { predicate } => format!(
            "Taken when the `{}` that `{via}` names exists and its stored fields satisfy \
             `{predicate}`",
            entity.name()
        ),
    }
}

impl ResolvedCondition {
    /// Every row a [`Self::Related`] guard reads with a predicate, and that predicate: the first
    /// row's, where it holds one, then each further row an `all:` branch lists (ess/28). Empty for
    /// every other condition, and for an `exists: false` branch.
    pub fn related_predicates(&self) -> Vec<(&ResolvedRelatedVia, &EntityHandle, &Predicate)> {
        let Self::Related {
            via,
            entity,
            test,
            also,
            ..
        } = self
        else {
            return Vec::new();
        };
        let first = match test {
            ResolvedRelatedTest::Holds { predicate } => Some((via, entity, predicate)),
            ResolvedRelatedTest::Absent => None,
        };
        first
            .into_iter()
            .chain(
                also.iter()
                    .map(|row| (&row.via, &row.entity, &row.predicate)),
            )
            .collect()
    }
}

/// [`related_sentence`], followed by every further row an `all:` branch requires at once (ess/28):
/// one sentence for the whole conjunction.
pub fn related_rows_sentence(
    via: &ResolvedRelatedVia,
    entity: &EntityHandle,
    test: &ResolvedRelatedTest,
    also: &[ResolvedRelatedAlso],
) -> String {
    use std::fmt::Write as _;
    let mut sentence = related_sentence(via, entity, test);
    for row in also {
        let _ = write!(
            sentence,
            ", and the `{}` that `{}` names exists and its stored fields satisfy `{}`",
            row.entity.name(),
            row.via,
            row.predicate
        );
    }
    sentence
}

/// The rows of an entity a selector selects (ess/22, beyond10x/ess#228, #299,
/// `docs/design/filtered-related-reads.md`): what a [`ResolvedCondition::RelatedSet`] guard tests
/// and a [`ResolvedPayloadValue::RelatedSelection`] reads one row of.
///
/// The predicate reads a candidate row's declared fields, identity and held lifecycle state as
/// `state` bare, the command's input under `input.` and the addressed subject, as it was before the
/// outcome, under `subject.`; `now` is the decision's one instant. The rows are the store as it was
/// immediately before the branch is selected.
///
/// From `ess/27` (beyond10x/ess#549, `docs/design/published-value-operand.md`) the selector of a
/// value source may also read what its outcome publishes, `payload.<Event>.<field>`. Those reads
/// are listed in [`reads`](Self::reads), so an evaluator routes the `payload` namespace by the list
/// and never by the candidate entity's fields. A guard's selection reads none.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedRowSelection {
    /// The entity whose rows are candidates.
    pub entity: EntityHandle,
    /// What a candidate must satisfy to be selected.
    #[serde(rename = "where")]
    pub filter: Predicate,
    /// The values of this outcome's payload the predicate reads, in dependency order: a read whose
    /// field's own selectors read another of the list comes after it. Omitted when empty, so a
    /// selection reading none keeps its bytes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<ResolvedPublishedRead>,
}

/// A value of its own outcome's payload that a selector reads: `payload.<event>.<field>` in its
/// predicate, where the path may continue into the members of a struct field (ess/27,
/// beyond10x/ess#549). The value is the one the outcome publishes, resolved before the field
/// whose selector reads it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedPublishedRead {
    /// The event the outcome emits and fills.
    pub event: EventHandle,
    /// The event field read.
    pub field: String,
    /// The field's declared type.
    pub type_ref: ResolvedTypeRef,
}

/// What a [`ResolvedCondition::RelatedSet`] branch requires of the rows its selector selects,
/// written as the document writes it: `{exists: true}`, `{count: {gt: 1}}`, `{forall: <predicate>}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedRowSetTest {
    /// Some row is selected (`true`), or none is (`false`).
    Exists(bool),
    /// The number of rows selected compares with `bound` by `op`, exactly.
    Count {
        /// The comparison.
        op: ess_domain::command::row_set::CountOp,
        /// The nonnegative bound.
        bound: u64,
    },
    /// Every selected row satisfies the predicate; true of no rows.
    Forall(Predicate),
}

impl serde::Serialize for ResolvedRowSetTest {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(1))?;
        match self {
            Self::Exists(exists) => map.serialize_entry("exists", exists)?,
            Self::Count { op, bound } => {
                let count: BTreeMap<&str, u64> = [(op.keyword(), *bound)].into();
                map.serialize_entry("count", &count)?;
            }
            Self::Forall(predicate) => map.serialize_entry("forall", predicate)?,
        }
        map.end()
    }
}

/// One candidate row of a row set, as far as it is known: whether the selector selects it, and —
/// for a `forall` test — whether it satisfies the tested predicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowMember {
    /// Whether the row is selected: `Unknown` keeps it as a possible member, never dropped.
    pub selected: ess_primitives::predicate::Truth,
    /// Whether it satisfies the `forall` predicate; `True` for every other test.
    pub satisfies: ess_primitives::predicate::Truth,
}

/// How many rows a selector selected, as far as membership is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowCount {
    /// Rows certainly selected.
    pub certain: u64,
    /// Rows possibly selected: the certain ones and every one of unknown membership.
    pub possible: u64,
}

impl RowCount {
    /// The counts of `members`.
    pub fn of(members: &[RowMember]) -> Self {
        use ess_primitives::predicate::Truth;
        let count = |keep: &dyn Fn(&RowMember) -> bool| {
            u64::try_from(members.iter().filter(|member| keep(member)).count()).unwrap_or(u64::MAX)
        };
        Self {
            certain: count(&|member| member.selected == Truth::True),
            possible: count(&|member| member.selected != Truth::False),
        }
    }
}

impl ResolvedRowSetTest {
    /// Whether the test holds of `members`, by the three-valued table of
    /// `docs/design/filtered-related-reads.md` ("Shared row-set guard contract"): a decision is
    /// made only where it is the same for every completion of the unknown memberships and facts.
    pub fn decide(&self, members: &[RowMember]) -> ess_primitives::predicate::Truth {
        use ess_primitives::predicate::Truth;
        let count = RowCount::of(members);
        let by_count = |holds: &dyn Fn(u64) -> bool| {
            let first = holds(count.certain);
            if (count.certain..=count.possible).all(|n| holds(n) == first) {
                Truth::from_bool(first)
            } else {
                Truth::Unknown
            }
        };
        match self {
            Self::Exists(exists) => by_count(&|n| (n > 0) == *exists),
            Self::Count { op, bound } => by_count(&|n| op.holds(n, *bound)),
            Self::Forall(_) => {
                let possible: Vec<&RowMember> = members
                    .iter()
                    .filter(|member| member.selected != Truth::False)
                    .collect();
                if possible.iter().any(|member| {
                    member.selected == Truth::True && member.satisfies == Truth::False
                }) {
                    Truth::False
                } else if possible
                    .iter()
                    .all(|member| member.satisfies == Truth::True)
                {
                    Truth::True
                } else {
                    Truth::Unknown
                }
            }
        }
    }

    /// The `forall` predicate, where the test is one.
    pub fn predicate(&self) -> Option<&Predicate> {
        match self {
            Self::Forall(predicate) => Some(predicate),
            Self::Exists(_) | Self::Count { .. } => None,
        }
    }
}

impl fmt::Display for ResolvedRowSetTest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exists(true) => f.write_str("at least one row is selected"),
            Self::Exists(false) => f.write_str("no row is selected"),
            Self::Count { op, bound } => {
                let compared = match op {
                    ess_domain::command::row_set::CountOp::Eq => "exactly",
                    ess_domain::command::row_set::CountOp::Ne => "other than",
                    ess_domain::command::row_set::CountOp::Lt => "fewer than",
                    ess_domain::command::row_set::CountOp::Lte => "at most",
                    ess_domain::command::row_set::CountOp::Gt => "more than",
                    ess_domain::command::row_set::CountOp::Gte => "at least",
                };
                write!(f, "{compared} {bound} rows are selected")
            }
            Self::Forall(predicate) => write!(f, "every selected row satisfies `{predicate}`"),
        }
    }
}

/// The sentence a published contract opens a [`ResolvedCondition::RelatedSet`] branch with,
/// without its input guard or final stop: one phrasing, shared by every projection that prints it.
pub fn row_set_sentence(selection: &ResolvedRowSelection, test: &ResolvedRowSetTest) -> String {
    format!(
        "Taken when, of the `{}` rows whose stored fields satisfy `{}` before the outcome, {test}",
        selection.entity.name(),
        selection.filter
    )
}

/// What a [`ResolvedPayloadValue::RelatedSelection`] reads, as far as membership is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selected {
    /// Exactly this candidate, by its position among the members.
    One(usize),
    /// No row: the read supplies no value.
    None,
    /// Several rows: the read supplies no value, and no first or latest is chosen.
    Several,
    /// Which, or how many, is not known.
    Unknown,
}

impl Selected {
    /// The one row `members` selects, or why there is not one.
    pub fn of(members: &[RowMember]) -> Self {
        use ess_primitives::predicate::Truth;
        let count = RowCount::of(members);
        match (count.certain, count.possible) {
            (0, 0) => Self::None,
            (1, 1) => members
                .iter()
                .position(|member| member.selected == Truth::True)
                .map_or(Self::Unknown, Self::One),
            (certain, _) if certain >= 2 => Self::Several,
            _ => Self::Unknown,
        }
    }
}

/// Whether a [`ResolvedPayloadValue::RelatedField`] reading through `via` and then `through` may
/// find a reference absent (ess/22, beyond10x/ess#285): any of them is `Optional<…>`. Its value is
/// then absent too.
pub fn related_may_be_absent(via: &ResolvedRelatedVia, through: &[ResolvedRelatedHop]) -> bool {
    via.type_ref().is_optional() || through.iter().any(|hop| hop.type_ref.is_optional())
}

/// One further reference a chained [`ResolvedPayloadValue::RelatedField`] follows (ess/22,
/// beyond10x/ess#285): the field of the row read so far that holds the next row's identity.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedRelatedHop {
    /// The entity whose row holds the field: the one the reference before names.
    pub entity: EntityHandle,
    /// The field.
    pub field: String,
    /// Its resolved type as declared: the next entity's identity, or `Optional<…>` of it.
    pub type_ref: ResolvedTypeRef,
}

impl fmt::Display for ResolvedRelatedHop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.entity.name(), self.field)
    }
}

/// Where a [`ResolvedPayloadValue::RelatedField`] reads the other row's identity (ess/16).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum ResolvedRelatedVia {
    /// A field of the addressed entity, as it was immediately before the outcome.
    Subject {
        /// The entity field.
        field: String,
        /// Its resolved type as declared: the referenced entity's identity, or — for a
        /// `when_related` guard from ess/22 (beyond10x/ess#304) — `Optional<…>` of it, checked only
        /// when present.
        type_ref: ResolvedTypeRef,
    },
    /// A field of the command's input.
    Input {
        /// The input field, or the declared segments of a path joined by `.` (ess/38).
        field: String,
        /// Its resolved type as declared: the referenced entity's identity, or — for a
        /// `when_related` guard from ess/22 (beyond10x/ess#304) — `Optional<…>` of it, checked only
        /// when present.
        type_ref: ResolvedTypeRef,
    },
}

impl ResolvedRelatedVia {
    /// The field read, without its prefix.
    pub fn field(&self) -> &str {
        match self {
            Self::Subject { field, .. } | Self::Input { field, .. } => field,
        }
    }

    /// The field's type.
    pub fn type_ref(&self) -> &ResolvedTypeRef {
        match self {
            Self::Subject { type_ref, .. } | Self::Input { type_ref, .. } => type_ref,
        }
    }
}

impl fmt::Display for ResolvedRelatedVia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Subject { field, .. } => write!(f, "subject.{field}"),
            Self::Input { field, .. } => write!(f, "input.{field}"),
        }
    }
}

impl ResolvedPayloadValue {
    /// The source as a reader of generated documentation or a delta sees it.
    #[allow(
        clippy::too_many_lines,
        reason = "one sentence per payload source, every source named"
    )]
    pub fn describe(&self) -> String {
        match self {
            Self::InputField { field, .. } => format!("input.{field}"),
            Self::Literal { value } => format!("\"{value}\""),
            Self::ResponseField { field, .. } => format!("response field `{field}`"),
            Self::Generated { present: false } => "implementation-generated".to_owned(),
            Self::Generated { present: true } => "implementation-generated, present".to_owned(),
            Self::PayloadRead { event, field, .. } => {
                format!("the published `{}.{field}`", event.name())
            }
            Self::Expression { expr, .. } => format!("{{expr: \"{expr}\"}}"),
            Self::Cleared => "cleared".to_owned(),
            Self::EmptyList => "the empty list".to_owned(),
            Self::SubjectField { field, .. } => format!("subject.{field} before the outcome"),
            Self::SubjectState { .. } => "the state the subject held before the outcome".to_owned(),
            Self::RelatedField {
                via,
                through,
                entity,
                field,
                ..
            } => {
                let mut named = format!("the row {via} names");
                for hop in through {
                    named = format!("the row {hop} of {named}");
                }
                if related_may_be_absent(via, through) {
                    format!(
                        "{}.{field} of {named}, absent where a reference is",
                        entity.name()
                    )
                } else {
                    format!("{}.{field} of {named}", entity.name())
                }
            }
            Self::RelatedState {
                via,
                through,
                entity,
                ..
            } => {
                let mut named = format!("the row {via} names");
                for hop in through {
                    named = format!("the row {hop} of {named}");
                }
                let absent = if related_may_be_absent(via, through) {
                    ", absent where a reference is"
                } else {
                    ""
                };
                format!(
                    "the state {} held before the outcome in {named}{absent}",
                    entity.name()
                )
            }
            Self::CallerAttribute { attribute, .. } => format!("the caller's {attribute}"),
            Self::RelatedSelection {
                selection, field, ..
            } => format!(
                "{}.{field} of the one row whose stored fields satisfy `{}` before the outcome",
                selection.entity.name(),
                selection.filter
            ),
            Self::RelatedHead {
                selection,
                order_by,
                ties,
                field,
                ..
            } => format!(
                "{}.{field} of the first row by `{}`{} whose stored fields satisfy `{}` before \
                 the outcome",
                selection.entity.name(),
                order_by
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
                if ties.is_total() {
                    ""
                } else {
                    " (rows tying on every key in no order the model fixes)"
                },
                selection.filter
            ),
            Self::ChangedCount => "how many rows the outcome changed".to_owned(),
            Self::ChangedField { field, .. } => {
                format!("changed row.{field} before the outcome")
            }
            Self::ChangedState { .. } => {
                "the state the changed row held before the outcome".to_owned()
            }
            Self::MissingElement { field, .. } => {
                format!("the first element of input.{field} that names no row")
            }
            Self::Increment { by } => format!("its previous value plus {by}"),
            Self::Append { field, .. } => {
                format!("its previous list, absent read as empty, with input.{field} last")
            }
            Self::InputOrGenerated {
                field,
                otherwise: None,
                ..
            } => {
                format!("input.{field}, else implementation-generated")
            }
            Self::InputOrGenerated {
                field,
                otherwise: Some(value),
                ..
            } => format!("input.{field}, else {value}"),
            Self::Struct { fields } => format!(
                "{{{}}}",
                fields
                    .iter()
                    .map(|field| format!("{}: {}", field.target, field.value.describe()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

/// One event field an outcome determines, with both ends resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedPayloadField {
    /// The event field being filled.
    pub target: String,
    /// Its type.
    pub target_type: ResolvedTypeRef,
    /// Where the value comes from.
    pub value: ResolvedPayloadValue,
    /// Why the two types are allowed to meet, when they differ.
    ///
    /// `None` when the source type is already assignable — the same reading
    /// [`ResolvedMapping::conversion`] gives the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion: Option<String>,
}

/// One emitted event's determined payload fields.
///
/// Legacy specifications may omit undetermined fields. Source ess/4 retains every emitted field's
/// explicit input, literal, response or generated ownership; `Generated` promises shape only.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedPayload {
    /// The event whose payload is being described.
    pub event: EventHandle,
    /// The determined fields, in the event's declaration order.
    pub fields: Vec<ResolvedPayloadField>,
}

/// A command, with its input and every outcome resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedCommand {
    /// Its identity.
    pub name: QualifiedName,
    /// The bounded context that owns it.
    pub domain: DomainHandle,
    /// Its input, in declaration order.
    pub input: Vec<ResolvedField>,
    /// The authored `example:` of each input that declares one, by input name (ess/11).
    ///
    /// Skipped when empty, so the IR of a command without examples keeps its bytes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub examples: BTreeMap<String, ess_primitives::node::Node>,
    /// Source-declared fixture inputs (ess/13); no generator-chosen placeholder may replace them.
    ///
    /// Skipped when empty, so the IR of a command without fixture inputs keeps its bytes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fixture_inputs: BTreeMap<String, ess_domain::command::fixture_inputs::FixtureName>,
    /// Declared response fields, omitted for legacy commands. Closed unless
    /// [`Self::undeclared_fields`] is `ignored`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub response: Vec<ResolvedField>,
    /// What a reader does with a response field the command does not declare (`ess/24`,
    /// beyond10x/ess#500). Governs [`Self::response`] only. Omitted when `refused`, the default,
    /// so the IR of a command that does not ignore undeclared fields keeps its bytes and its
    /// `spec_digest`.
    #[serde(
        default,
        skip_serializing_if = "ess_domain::types::UndeclaredFields::is_refused"
    )]
    pub undeclared_fields: ess_domain::types::UndeclaredFields,
    /// Everything it can result in.
    pub outcomes: Vec<ResolvedOutcome>,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
    /// The records outside this model that explain it, such as `jira:EX-1`.
    ///
    /// Carried through from the declaration so a projection can publish it. Empty by default.
    #[serde(default, skip_serializing_if = "ess_domain::refs::is_empty")]
    pub refs: Refs,
    /// Whether the system issues this command itself: it has at least one grant and every actor
    /// granting it is declared `system: true` (ess/27, beyond10x/ess#542,
    /// `docs/design/system-issued-commands.md`).
    ///
    /// A pure function of the grants, written anyway so a consumer can refuse it by name without
    /// deriving it again. Conformance awaits such a command rather than invoking it. Omitted when
    /// `false`, so a model without a system actor keeps its IR bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub system_issued: bool,
    /// How soon the system takes this step, where it declares a bound (ess/27). Omitted when
    /// absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub await_within: Option<ess_domain::binding::periodic::Period>,
}

/// One configuration input a component declares, with its type resolved.
///
/// The handle is what makes this worth carrying into the IR rather than reading the declaration
/// again: a projector that binds a setting into a container reaches the type's invariants through
/// the same total lookup every other reference uses, so "what shape is this value" is a question
/// the deployment layer answers without a second parse of the specification.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedComponentSetting {
    /// Its identity.
    pub name: CliName,
    /// Its type.
    #[serde(rename = "type")]
    pub type_ref: ResolvedTypeRef,
    /// Whether a value must be present.
    ///
    /// The **answer**, not the document's restatement of it. A written `required:` is a
    /// restatement of the type that
    /// [`ComponentSpec::validate_settings`](ess_domain::component::ComponentSpec::validate_settings)
    /// refuses the moment it disagrees, so two documents that differ only by that line state one
    /// specification — and [`EssIr::source_digest`] is SHA-256 over these bytes and is the
    /// `semantic_digest` every realization, runtime, build and release document pins. Carrying the
    /// `Option<bool>` the document wrote made adding or deleting a line that changes no answer
    /// invalidate the whole pinned chain. It is resolved once, in `resolve.rs`, through
    /// `ess-domain`'s own [`requires_a_value`](ess_domain::component::requires_a_value) and
    /// never a second copy of the rule.
    ///
    /// Always serialised, unlike every other optional key here: a reader of the serialised IR sees
    /// requiredness without parsing a type expression, which is the entire reason the authored key
    /// exists.
    pub required: bool,
    /// Whether the model may not hold the value.
    #[serde(skip_serializing_if = "unstated_secrecy")]
    pub secret: bool,
    /// A public literal the specification fixes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// What it is, in one line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl ResolvedComponentSetting {
    /// The environment variable a runtime binds this setting to.
    ///
    /// Upper-snake-cased from the name, through `ess-domain`'s own function rather than a second
    /// copy of the rule. See
    /// [`ComponentSetting::environment`](ess_domain::component::ComponentSetting::environment) for
    /// why two setting names cannot derive one variable.
    pub fn environment(&self) -> String {
        environment_variable(&self.name)
    }

    /// Whether a value must be present.
    ///
    /// Reads the resolved field. The rule —
    /// `ess-domain`'s [`requires_a_value`](ess_domain::component::requires_a_value), and why silence
    /// cannot be read as "optional" — was applied once, where the declaration was resolved, so
    /// this is a projection of an answer and not a second place the answer is computed.
    pub fn is_required(&self) -> bool {
        self.required
    }
}

/// `true` where a setting's secrecy is the unstated default.
///
/// A free function for the reason [`unstated_reach`] is one: `skip_serializing_if` hands the field
/// by reference and there is no by-value form of the attribute.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn unstated_secrecy(secret: &bool) -> bool {
    !*secret
}

impl ResolvedCommand {
    /// The refusal a re-keying `outcome` (see [`ResolvedOutcome::identity_write`]) takes for a new
    /// identity another row already carries: the sibling refusal guarded by exactly
    /// `when_related: {entity: <the entity>, where: <identity> == input.<field>, exists: true}`,
    /// over the input the identity is written from (ess/23, beyond10x/ess#429). `ess-domain`
    /// refuses a re-key without one, so every re-key that reaches the IR has it.
    pub fn collision_answer<'a>(
        &'a self,
        ir: &EssIr,
        outcome: &ResolvedOutcome,
    ) -> Option<&'a ResolvedOutcome> {
        let write = outcome.identity_write(ir)?;
        let ResolvedPayloadValue::InputField { field, .. } = &write.value else {
            return None;
        };
        let entity = &outcome.subject.as_ref()?.entity;
        let identity = &ir.entity(entity).identity.name;
        let input = format!(
            "{}.{field}",
            ess_domain::command::subject_fact::INPUT_NAMESPACE
        );
        self.outcomes.iter().find(|candidate| {
            candidate.error.is_some()
                && matches!(
                    &candidate.condition,
                    ResolvedCondition::RelatedSet {
                        selection,
                        test: ResolvedRowSetTest::Exists(true),
                        input: None,
                    } if selection.entity == *entity
                        && matches!(
                            &selection.filter,
                            Predicate::Compare {
                                left,
                                op: ess_primitives::predicate::CompareOp::Eq,
                                right,
                                ..
                            } if matches!(
                                (left.fact_path(), right.fact_path()),
                                (Some(left), Some(right))
                                    if (left.to_string() == *identity && right.to_string() == input)
                                        || (right.to_string() == *identity
                                            && left.to_string() == input)
                            )
                        )
                )
        })
    }

    /// Resolve the original success using the index minted with this command.
    pub fn replay_origin(&self, replay: &ResolvedReplay) -> &ResolvedOutcome {
        &self.outcomes[replay.index]
    }

    /// The entity identity used to select a held-state branch, independently of its effects.
    pub fn selection_subject(&self, outcome: &ResolvedOutcome) -> Option<&ResolvedSubject> {
        self.outcomes
            .iter()
            .find(|o| o.name == outcome.name)
            .and_then(|o| {
                o.subject
                    .as_ref()
                    .or_else(|| o.replays.as_ref().map(|r| &r.subject))
            })
            .or_else(|| {
                (matches!(outcome.condition, ResolvedCondition::Otherwise)
                    && outcome.error.is_some())
                .then(|| self.outcomes.iter().find_map(|o| o.subject.as_ref()))
                .flatten()
            })
            .or_else(|| {
                // A refusal guarded by the subject's stored fields names no subject of its own and
                // reads the existing one its siblings name (ess/9); so does a refusal guarded by
                // a literal held state (ess/18, beyond10x/ess#201).
                (matches!(
                    outcome.condition,
                    ResolvedCondition::SubjectPredicate { .. }
                        | ResolvedCondition::ExternalSubject { .. }
                ) || (matches!(outcome.condition, ResolvedCondition::SubjectState { .. })
                    && outcome.error.is_some()))
                .then(|| {
                    self.outcomes
                        .iter()
                        .filter_map(|o| o.subject.as_ref())
                        .find(|subject| {
                            matches!(subject.instance, ResolvedInstance::Supplied { .. })
                        })
                })
                .flatten()
            })
    }

    /// Every event any outcome emits, in outcome order.
    ///
    /// An event emitted by two outcomes appears twice: the caller asking this question is usually
    /// building a graph, and collapsing it here would hide that two branches produce the same fact.
    pub fn emits(&self) -> impl Iterator<Item = &EventHandle> {
        self.outcomes
            .iter()
            .flat_map(|outcome| outcome.emits.iter())
    }

    /// Every error any outcome names, in outcome order.
    pub fn errors(&self) -> impl Iterator<Item = &ErrorHandle> {
        self.outcomes
            .iter()
            .filter_map(|outcome| outcome.error.as_ref())
    }

    /// The input field with this name.
    pub fn input_field(&self, name: &str) -> Option<&ResolvedField> {
        self.input.iter().find(|field| field.name == name)
    }
}

/// An event, with its payload resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedEvent {
    /// Its identity.
    pub name: QualifiedName,
    /// The bounded context that owns it.
    pub domain: DomainHandle,
    /// What it carries, in declaration order.
    pub fields: Vec<ResolvedField>,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
}

impl ResolvedEvent {
    /// The field with this name.
    pub fn field(&self, name: &str) -> Option<&ResolvedField> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// An error a command may report, with its payload resolved.
///
/// Absent from the skeleton, where a command's `errors` were [`QualifiedName`]s pointing at nothing
/// in the IR — so "what does this failure carry" was a question the IR could not answer, and an
/// error-response generator would have had to re-read the source.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedError {
    /// Its identity.
    pub name: QualifiedName,
    /// Explicit transport spelling and presentation metadata; absent for legacy errors.
    #[serde(skip_serializing_if = "Naming::is_empty")]
    pub naming: Naming,
    /// The bounded context that owns it.
    pub domain: DomainHandle,
    /// One line saying what went wrong, for the person who receives it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// What it carries beyond its name.
    pub fields: Vec<ResolvedField>,
}

impl ResolvedError {
    /// The declared transport code, retaining the qualified-name fallback of legacy responses.
    pub fn wire_code(&self) -> String {
        self.naming
            .wire
            .clone()
            .unwrap_or_else(|| self.name.to_string())
    }
}

/// A view: what the outside world is promised it can observe, and how soon.
///
/// Absent from the skeleton, which is why nothing downstream could see a view's source, the fields
/// it projects, its filter — or its [`Consistency`], the field the whole construct exists to carry.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedView {
    /// Its identity.
    pub name: QualifiedName,
    /// The bounded context that owns it.
    pub domain: DomainHandle,
    /// The entity it projects, as a handle.
    ///
    /// So "what is this a view *of*" is answered by [`EssIr::entity`] rather than by a name a
    /// projection has to look up and hope about.
    pub source: EntityHandle,
    /// The reusable struct this view names as its row contract.
    ///
    /// `None` means the author declared [`Self::fields`] inline. When present, the fields below are
    /// the checked expansion of this handle, so generators can either consume the normalized row or
    /// preserve schema reuse with a reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<TypeHandle>,
    /// What it exposes, in declaration order.
    ///
    /// The view's own declaration of each field, not the entity's. They are checked to agree by
    /// `ess-domain` — a projection that widens a type is a promise the entity cannot keep — and this
    /// is the side a contract is generated from.
    pub fields: Vec<ResolvedField>,
    /// What a caller must supply to ask for this view, in declaration order.
    ///
    /// Empty is the common case and is what every view declared before `params:` existed means.
    /// The filter reads each as `param.<name>`; `ess-domain` checks the two sets are the same, so
    /// a consumer of this IR can bind every declared parameter and know the filter uses it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ResolvedField>,
    /// Which instances it contains, as a parsed predicate. `None` means all of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<Predicate>,
    /// The fields computed from the source row rather than projected from it, by name (`expr:`,
    /// ess/27, beyond10x/ess#560): each expression reads the row's fields by name, every read
    /// carrying its kind, and computes the field's declared type, checked by `ess-domain`.
    ///
    /// Omitted when empty, so the IR bytes and digest of every model without one are unchanged.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub computed: BTreeMap<String, ess_primitives::expr::Expr>,
    /// What makes this an aggregate view, where it is one (`docs/design/aggregate-views.md`).
    ///
    /// Omitted when `None`, so the IR bytes and digest of every model without an aggregate view
    /// are unchanged. The aggregate fields stay in [`Self::fields`] under their declared result
    /// types; a consumer that assumes one row per entity row must skip a view for which
    /// [`Self::is_aggregate`] holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregation: Option<ResolvedAggregation>,
    /// The order the rows are ranked in, most significant key first. Empty means unordered.
    ///
    /// Every key names a field in [`Self::fields`], checked by `ess-domain`, so a consumer of this
    /// IR can assert the order against the rows it was handed rather than against a field it was
    /// never shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order_by: Vec<Ranking>,
    /// How its rows are paged, where they are (ess/16, `docs/design/view-paging.md`).
    ///
    /// Omitted when `None`, so the IR bytes and digest of every model without a paged view are
    /// unchanged. Both parameters it names are in [`Self::params`], and every key of
    /// [`Self::order_by`] is what a page slices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paging: Option<Paging>,
    /// What a read answers for an identity no row of the source carries (`absent:`, ess/25,
    /// beyond10x/ess#533): the default row.
    ///
    /// Omitted when `None`, so the IR bytes and digest of every model without one are unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub absent: Option<ResolvedAbsent>,
    /// The references of its source it reads through, one hop (ess/28, beyond10x/ess#564): each
    /// with the entity it names and the view fields read from that row. A filter path
    /// `<via>.<member>` reads the row a reference here names.
    ///
    /// Omitted when empty, so the IR bytes and digest of every model whose views read their
    /// source's own fields only are unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<ResolvedViewReference>,
    /// How soon it reflects a command that has already returned.
    pub consistency: Consistency,
    /// The block a generated scenario must assert this view in.
    ///
    /// Stored, computed once from [`ViewSpec::assertion_style`](ess_domain::view::ViewSpec::assertion_style),
    /// for the reason [`ResolvedOutcome::test_strategy`] is: it is a decision, and a decision made
    /// per projection is a decision made wrong eventually. Asserting an `eventual` view with
    /// `expect` races the projection, and the repair everyone reaches for is a sleep — which makes
    /// the suite a test of the machine it runs on.
    pub assertion_style: AssertionStyle,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
}

/// A reference of a view's source the view reads through, one hop (ess/28, beyond10x/ess#564,
/// `docs/design/generic-language-features.md` § G2): the row it names, read when the view is read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedViewReference {
    /// The source field holding the other row's identity.
    pub via: String,
    /// Its resolved type: the other entity's identity, or `Optional<…>` of it.
    pub via_type: ResolvedTypeRef,
    /// The entity it names.
    pub entity: EntityHandle,
    /// The view fields read from that row, in declaration order. Empty where only the filter
    /// navigates the reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ResolvedViewRead>,
}

/// One view field read from the row a reference names: `field: {related: {via, field}}`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedViewRead {
    /// The view field.
    pub field: String,
    /// What it reads of the referenced row: a declared field, the identity, or `state`.
    pub read: String,
}

/// What a view read answers for an identity no row of its source carries (`absent:`, ess/25,
/// beyond10x/ess#533, `docs/design/read-api-view-idioms.md`, "An identity no row carries").
///
/// The view's filter is the one comparison `<identity> == param.<param>`, checked by `ess-domain`.
/// The default row holds the requested value in the identity field, where the view projects it,
/// each literal of [`Self::row`] in its field, and nothing in every other field, each of which is
/// `Optional`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedAbsent {
    /// The view parameter the identity is read from.
    pub param: String,
    /// Each projected field the default row gives a value, with its literal's canonical text,
    /// ordered by name: an `Integer` or `Decimal` by value, so `1.50` is held as `1.5`. Typed by
    /// the field's type as a payload literal is ([`EssIr::literal_primitive`]).
    pub row: BTreeMap<String, String>,
}

/// One aggregate field's computation, with its input resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedAggregate {
    /// The function.
    pub function: AggregateFunction,
    /// The source field read, resolved against the source entity's observable fields. Absent for
    /// `count`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<ResolvedField>,
    /// The expression of the source row it reads instead of one field (`{sum: {expr: …}}`,
    /// `ess/36`, beyond10x/ess#561, `docs/design/generic-language-features.md` § G3). Never
    /// beside [`Self::input`]: a measure with neither is `count`. Omitted when `None`, so a model
    /// whose measures read fields keeps its IR bytes and digests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expr: Option<ResolvedMeasureExpr>,
    /// Absent values of the input are skipped, as SQL skips `NULL` (`ess/15`,
    /// beyond10x/ess#148). Omitted when false, so a model that does not write it keeps its bytes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skip_absent: bool,
    /// Which of the group's rows this measure reads (`where:`, `ess/22`, beyond10x/ess#363): the
    /// resolved predicate over one source row and the view's parameters. Omitted when the source
    /// writes none, so a model without one keeps its IR bytes and digests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<Predicate>,
}

/// The expression a measure computes per source row (ess/36, § G3), as the checker typed it: each
/// read carries its kind, and [`Self::typed`] is what it computes. A read is one of the source's
/// observable fields, or `<field>.<attribute>`, an attribute of that field's enum, read off the
/// variant the row holds (`ess-conformance`'s `aggregate::measured`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedMeasureExpr {
    /// The expression.
    pub expr: ess_primitives::expr::Expr,
    /// What it computes per row, `Duration` or `Optional<Decimal>`.
    #[serde(serialize_with = "serialize_expr_type")]
    pub typed: ess_primitives::expr::ExprType,
}

impl ResolvedMeasureExpr {
    /// The top-level fields of the source row it reads, each once, in the order first read.
    pub fn fields(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for path in self.expr.reads() {
            let field = path.segments()[0].clone();
            if !out.contains(&field) {
                out.push(field);
            }
        }
        out
    }
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's `serialize_with` hands the field by reference"
)]
fn serialize_expr_type<S: serde::Serializer>(
    typed: &ess_primitives::expr::ExprType,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(typed)
}

impl std::fmt::Display for ResolvedAggregate {
    /// `sum(talk_seconds)`, `sum(duration, skip_absent)`, `avg(ended_at - started_at)`,
    /// `count()`, or `count() where state == Completed`: the rendering every projection of the
    /// construct uses.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let read = match (&self.input, &self.expr) {
            (Some(input), _) => input.name.clone(),
            (None, Some(measured)) => measured.expr.to_string(),
            (None, None) => String::new(),
        };
        write!(
            f,
            "{}({}{})",
            self.function,
            read,
            if self.skip_absent {
                ", skip_absent"
            } else {
                ""
            }
        )?;
        if let Some(condition) = &self.r#where {
            write!(f, " where {condition}")?;
        }
        Ok(())
    }
}

/// What makes a view an aggregate view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedAggregation {
    /// Group-key view field names, in declaration order. Empty: exactly one row.
    pub group_by: Vec<String>,
    /// Aggregate view field name → its computation.
    pub functions: BTreeMap<String, ResolvedAggregate>,
}

impl ResolvedAggregate {
    /// What the field reports, for a reader: "count of instances", "sum of `talk_seconds`", …
    ///
    /// One wording, read by every projection that renders the construct — the `OpenAPI` response
    /// description, the documentation page, the native plan and the generated row types — so two
    /// artifacts of one model cannot describe one field two ways.
    pub fn describe(&self) -> String {
        let input = match (&self.input, &self.expr) {
            (Some(input), _) => format!("`{}`", input.name),
            (None, Some(measured)) => format!("`{}`", measured.expr),
            (None, None) => String::new(),
        };
        let described = match self.function {
            AggregateFunction::Count => "count of instances".to_owned(),
            AggregateFunction::CountDistinct => format!("count of distinct {input} values"),
            AggregateFunction::Sum => format!("sum of {input}"),
            AggregateFunction::Min => format!("least {input}"),
            AggregateFunction::Max => format!("greatest {input}"),
            AggregateFunction::Avg => {
                format!("average of {input}, rounded to 6 places half-even")
            }
        };
        let described = if self.skip_absent {
            format!("{described}, skipping absent values")
        } else {
            described
        };
        match &self.r#where {
            Some(condition) => format!("{described}, over the rows where {condition}"),
            None => described,
        }
    }
}

impl ResolvedAggregation {
    /// Whether the view returns exactly one row.
    pub fn is_ungrouped(&self) -> bool {
        self.group_by.is_empty()
    }

    /// "grouped by `agent_id`, `channel`", or "one row": the clause a contract line carries.
    pub fn grouping_clause(&self) -> String {
        if self.is_ungrouped() {
            "one row".to_owned()
        } else {
            format!("grouped by {}", self.keys())
        }
    }

    /// The sentence a description carries: "Grouped by `agent_id`; one row per group holding at
    /// least one instance.", or "Always exactly one row."
    pub fn grouping_sentence(&self) -> String {
        if self.is_ungrouped() {
            "Always exactly one row.".to_owned()
        } else {
            format!(
                "Grouped by {}; one row per group holding at least one instance.",
                self.keys()
            )
        }
    }

    /// One `field` = what it computes clause per aggregate field, in field-name order.
    pub fn clauses(&self) -> Vec<String> {
        self.functions
            .iter()
            .map(|(field, aggregate)| format!("`{field}` = {}", aggregate.describe()))
            .collect()
    }

    fn keys(&self) -> String {
        self.group_by
            .iter()
            .map(|key| format!("`{key}`"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl ResolvedView {
    /// Whether this view computes aggregates rather than one row per instance.
    pub fn is_aggregate(&self) -> bool {
        self.aggregation.is_some()
    }

    /// The projected field with this name.
    pub fn field(&self, name: &str) -> Option<&ResolvedField> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Every fact the filter reads, or nothing when there is no filter.
    ///
    /// The roots of these paths are observable fields of [`ResolvedView::source`]; resolve one with
    /// [`ResolvedEntity::observable_field`].
    pub fn filter_reads(&self) -> Vec<&FactPath> {
        self.filter
            .as_ref()
            .map(Predicate::fact_paths)
            .unwrap_or_default()
    }

    /// Whether this view reads through a reference of its source (ess/28, beyond10x/ess#564): a
    /// field reads the row it names, or the filter navigates it.
    pub fn reads_through(&self) -> bool {
        !self.references.is_empty()
    }

    /// The reference a view field reads through, and what it reads of that row, where the field is
    /// `field: {related: …}` (ess/28).
    pub fn related_read(&self, field: &str) -> Option<(&ResolvedViewReference, &str)> {
        self.references.iter().find_map(|reference| {
            reference
                .fields
                .iter()
                .find(|read| read.field == field)
                .map(|read| (reference, read.read.as_str()))
        })
    }

    /// The reference `path` navigates and the member it reads of the row it names, where `path` is
    /// `<via>.<member>…` over a reference this view reads through and `<member>` is an observable
    /// field of that row that no struct member of `<via>`'s own type is called (ess/28).
    pub fn navigated<'v>(
        &'v self,
        ir: &EssIr,
        path: &FactPath,
    ) -> Option<(&'v ResolvedViewReference, String)> {
        let [root, member, ..] = path.segments() else {
            return None;
        };
        let reference = self.references.iter().find(|held| held.via == *root)?;
        let far = ir.entity(&reference.entity);
        if !far
            .observable_fields()
            .iter()
            .any(|field| field.name == *member)
        {
            return None;
        }
        let mut held = reference.via_type.required();
        while let ResolvedTypeRef::Declared { name } = held {
            match &ir.named_type(name).body {
                ResolvedBody::Newtype { of, .. } => held = of.required(),
                ResolvedBody::Struct { fields, .. } => {
                    if fields.iter().any(|field| field.name == *member) {
                        return None;
                    }
                    break;
                }
                _ => break,
            }
        }
        Some((reference, member.clone()))
    }
}

/// An actor: who may ask the system for what, with every grant resolved.
///
/// Absent from the skeleton, which is why an interface generator had no source for a security
/// scheme: `may` *is* that source, and it was not in the IR to read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedActor {
    /// Its identity.
    pub name: QualifiedName,
    /// The bounded context that owns it.
    pub domain: DomainHandle,
    /// The commands it may invoke.
    ///
    /// Handles, so a grant naming a command nobody declares cannot be in here — which is the one
    /// failure worth catching about a grant, because it reads as an authorization decision and
    /// authorizes nothing.
    ///
    /// A set, ordered by name: the same grant written twice means the same thing, and anything
    /// generated from it has to be diffable.
    pub may: BTreeSet<CommandHandle>,
    /// The views it may read: the views its `may:` names, from ess/22 (beyond10x/ess#286).
    ///
    /// A view no actor names is open to every caller; one some actor names is read-granted, and
    /// only the actors naming it may read it. Left out of the document when empty, so a model
    /// that names no view keeps its bytes.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub may_read: BTreeSet<ViewHandle>,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
    /// What its credential carries about it (ess/16, beyond10x/ess#168), each type resolved.
    ///
    /// Left out of the document when empty, so a model without them keeps its bytes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<ResolvedField>,
    /// Whether this actor is the system itself (ess/27, beyond10x/ess#542). Omitted when
    /// `false`, so a model without a system actor keeps its IR bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub system: bool,
}

impl ResolvedActor {
    /// `true` when this actor may invoke `command`.
    pub fn may_invoke(&self, command: &CommandHandle) -> bool {
        self.may.contains(command)
    }

    /// `true` when this actor's `may:` names `view` (beyond10x/ess#286).
    pub fn may_read(&self, view: &QualifiedName) -> bool {
        self.may_read.iter().any(|granted| granted.name() == view)
    }
}

/// Where a mapped value comes from, resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolvedMappingValue {
    /// A typed field of the delivery context the triggering event arrived with (ess/18,
    /// beyond10x/ess#195): declared in [`ResolvedBinding::context`], supplied by the external
    /// channel with each occurrence, never read from the payload.
    DeliveryContext {
        /// Declared context field.
        field: String,
        /// Resolved source type.
        type_ref: ResolvedTypeRef,
    },
    /// A typed lifetime-constant field from the authenticated host.
    HostContext {
        /// Declared host field.
        field: String,
        /// Resolved source type.
        type_ref: ResolvedTypeRef,
    },
    /// A typed fresh field acquired for this periodic occurrence.
    HostRead {
        /// Declared host read field.
        field: String,
        /// Resolved source type.
        type_ref: ResolvedTypeRef,
    },
    /// Projection from an ordered binding-local occurrence selector.
    Selection {
        /// Selector table index.
        selector: usize,
        /// Typed member projection from the present selected item.
        projection: ess_domain::accessor::ProjectionPlan,
        /// Effective Optional result type.
        type_ref: ResolvedTypeRef,
    },
    /// A field of the triggering event.
    EventField {
        /// The field's name.
        field: String,
        /// Its type, which had to be assignable to the target's or declared convertible to it.
        type_ref: ResolvedTypeRef,
    },
    /// A typed, bounded projection; never a dotted legacy field name.
    EventAccessor {
        /// Shared source operations and exact declared member names.
        plan: ess_domain::accessor::AccessorPlan,
        /// Effective source type for assignment and conversion.
        type_ref: ResolvedTypeRef,
        /// Compiler-minted handles for every nominal type used by the plan.
        types: BTreeMap<QualifiedName, TypeHandle>,
    },
    /// A value written in the binding itself.
    ///
    /// Enum membership is verified through every Optional/newtype wrapper the document writes, and
    /// String-backed targets admit text. A `Boolean`, `Integer` or `Decimal` target admits the
    /// constants `sets:` admits, written quoted or not (`is_bridged: true`, beyond10x/ess#445), and
    /// `value` is then the canonical text of the value: it is read against the mapping's
    /// `target_type` ([`EssIr::literal_primitive`]), as `ResolvedPayloadValue::Literal` is, never
    /// sent as text. A representation that resolves through itself is refused in `ess-domain`
    /// rather than admitted, so a literal that reaches this IR was checked. Type invariants and the
    /// existence of external resources are not verified; `invoice-created` being accepted for a
    /// String-backed `TemplateId` does not establish that the template exists.
    Literal {
        /// The value: as written for text and an enum, canonical for a typed constant.
        value: String,
    },
}

/// One filled command input.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedMapping {
    /// The command input being filled.
    pub target: String,
    /// Its type.
    pub target_type: ResolvedTypeRef,
    /// Where the value comes from.
    pub value: ResolvedMappingValue,
    /// Why the two types are allowed to meet, when they differ.
    ///
    /// `None` when the source type is already assignable to the target. `Some` carries the declared
    /// conversion's stated reason — where the skeleton had `converted: bool`. The reason is the
    /// entire point of making a crossing a declaration: a generator emitting this mapping has to
    /// emit the conversion too, and a reader auditing the system wants to find who justified it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion: Option<String>,
}

/// A periodic cause with its required host fields resolved against this model.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedPeriodic {
    /// The admitted profile and nominal host types.
    #[serde(flatten)]
    pub contract: ess_domain::binding::periodic::PeriodicCause,
    /// Lifetime-constant fields with compiler-minted type handles.
    pub context: Vec<ResolvedField>,
    /// Fresh per-occurrence fields with compiler-minted type handles.
    pub read: Vec<ResolvedField>,
}

/// The typed delivery context an event from an external channel arrives with (ess/18,
/// beyond10x/ess#195), its fields resolved against this model.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedDeliveryContext {
    /// The binding-local name of the external channel whose authority binds the context.
    pub authority: BindingName,
    /// The declared context fields, in declaration order, each type resolved.
    pub fields: Vec<ResolvedField>,
}

impl ResolvedDeliveryContext {
    /// The declared context field with this name.
    pub fn field(&self, name: &str) -> Option<&ResolvedField> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// The real cause; serialization retains the old event member exactly.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedBindingCause {
    /// A resolved event.
    Event(EventHandle),
    /// A periodic host contract.
    Periodic(ResolvedPeriodic),
}
impl ResolvedBindingCause {
    /// Event-only callers must explicitly handle absence.
    pub fn event(&self) -> Option<&EventHandle> {
        match self {
            Self::Event(event) => Some(event),
            Self::Periodic(_) => None,
        }
    }
    /// Periodic contract, when this is a host poll.
    pub fn periodic(&self) -> Option<&ResolvedPeriodic> {
        match self {
            Self::Periodic(periodic) => Some(periodic),
            Self::Event(_) => None,
        }
    }
}

impl std::fmt::Display for ResolvedBindingCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Event(event) => event.fmt(f),
            Self::Periodic(periodic) => write!(
                f,
                "periodic {} via required host {}",
                periodic.contract.every, periodic.contract.host.authority
            ),
        }
    }
}

/// Compiler-minted references for the finite domain selection plan.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedSelectionPlan {
    /// Declared operation and read plan.
    pub plan: ess_domain::selection::SelectionPlan,
    /// Total nominal references used by selection inputs and projections.
    pub types: BTreeMap<QualifiedName, TypeHandle>,
}

/// A binding's event-payload condition, resolved against the declared event (ess/22,
/// beyond10x/ess#268, beyond10x/ess#194, [`ess_domain::binding::condition`]).
///
/// Evaluated before selection, conversion, mapping and invocation: True invokes, False skips this
/// binding occurrence, Unknown is an unmet obligation that invokes nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedBindingCondition {
    /// The predicate and every path it reads.
    #[serde(flatten)]
    pub plan: ess_domain::binding::condition::ConditionPlan,
    /// The `event.<members>` paths the condition proves present when it holds, in order: what
    /// admits an Optional source into a required input.
    pub present: Vec<String>,
}

impl ResolvedBindingCondition {
    /// The resolved form of an admitted plan.
    pub fn of(plan: ess_domain::binding::condition::ConditionPlan) -> Self {
        let present = plan
            .proves_present()
            .into_iter()
            .map(|members| {
                format!(
                    "{}.{}",
                    ess_domain::binding::condition::ROOT,
                    members.join(".")
                )
            })
            .collect();
        Self { plan, present }
    }

    /// Whether `members` is proved present when the condition holds.
    pub fn proves(&self, members: &[String]) -> bool {
        let written = format!(
            "{}.{}",
            ess_domain::binding::condition::ROOT,
            members.join(".")
        );
        self.present.contains(&written)
    }
}

/// A binding whose mapping is known to typecheck.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedBinding {
    /// Its identifier.
    pub name: BindingName,
    /// The resolved cause, preserving legacy event representation.
    #[serde(flatten)]
    pub cause: ResolvedBindingCause,
    /// The delivery context an event cause arrives with, where the binding declares one (ess/18).
    ///
    /// Beside the cause rather than inside it, so that the event member keeps its place and a
    /// binding without a context keeps its bytes. `Some` only for an event cause.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<ResolvedDeliveryContext>,
    /// The event-payload condition, where the binding declares one (ess/22). Beside the cause, as
    /// the context is, so a binding without one keeps its bytes.
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub condition: Option<ResolvedBindingCondition>,
    /// The command it invokes.
    pub command: CommandHandle,
    /// One entry per mapped command input, in the command's declaration order.
    ///
    /// The command's order, not the document's: a generator emitting a call needs the argument
    /// order the command declares, and a mapping written in a different order is the same mapping.
    pub mapping: Vec<ResolvedMapping>,
    /// Shared typed inputs and occurrence selections; absent for legacy bindings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<ResolvedSelectionPlan>,
    /// How many times the command may run.
    pub delivery: Delivery,
    /// What happens when it does not.
    pub failure: Failure,
    /// The event an escalation publishes, resolved.
    ///
    /// `Some` exactly when [`Self::failure`] is [`Failure::Escalate`] — `ess-domain` refuses either
    /// half without the other — so a projection reading `escalate` off the word always has an event
    /// to name, and never has to write "the specification does not say".
    ///
    /// A handle, like every other reference in here, because that is the guarantee: a binding
    /// cannot escalate into an event nobody declares, so [`EssIr::event`] answers what a scenario
    /// asserts and what shape the assertion has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalation: Option<EventHandle>,
    /// The bound a [`Failure::Retry`] states, resolved against the invoked command (ess/16).
    ///
    /// `None` for a retry with no count, and for every other policy. [`Self::on_failure`] pairs
    /// it with the word, so a projection reads [`ResolvedFailure::BoundedRetry`] rather than this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<ResolvedRetryBound>,
    /// The failure policy selected per refusal of the invoked command (ess/22,
    /// beyond10x/ess#269), where the binding declares one.
    ///
    /// The authority where present, read through [`ResolvedFailure::ByRefusal`]. Then
    /// [`Self::failure`] is the fallback's word, [`Self::escalation`] the table's escalation event
    /// and [`Self::retry`] its bound — a view [`ResolvedRefusalPolicy::agrees_with`] checks, which a
    /// consumer asking what a binding may publish reads, and which no consumer may apply to every
    /// refusal. Serialized only when present, so every other binding keeps its bytes.
    #[serde(rename = "on_refusal", skip_serializing_if = "Option::is_none")]
    pub refusal_policy: Option<ResolvedRefusalPolicy>,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
    /// The records outside this model that explain it, such as `jira:EX-1`.
    ///
    /// Carried through from the declaration so a projection can publish it. Empty by default.
    #[serde(default, skip_serializing_if = "ess_domain::refs::is_empty")]
    pub refs: Refs,
}

/// How many attempts a bounded retry makes, and which of the invoked command's outcomes end it at
/// once (ess/16, beyond10x/ess#165).
///
/// The document's `final:` names an outcome or the error it reports; here each is resolved to the
/// outcomes of the invoked command it stands for, in the command's declaration order, so a reader
/// asks [`is_final`](Self::is_final) about an outcome rather than re-reading names.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedRetryBound {
    /// Invocations in all, the first included. At least two.
    pub attempts: u32,
    /// The invoked command's outcomes that end the retry at once.
    #[serde(rename = "final", skip_serializing_if = "Vec::is_empty")]
    pub final_outcomes: Vec<OutcomeName>,
}

impl ResolvedRetryBound {
    /// The bound as `command` reads it.
    pub fn resolve(
        bound: &ess_domain::binding::retry::RetryBound,
        command: &ess_domain::command::CommandSpec,
    ) -> Self {
        Self {
            attempts: bound.attempts,
            final_outcomes: bound.final_outcomes(command).into_iter().cloned().collect(),
        }
    }

    /// Whether `outcome` ends the retry at once.
    pub fn is_final(&self, outcome: &OutcomeName) -> bool {
        self.final_outcomes.contains(outcome)
    }
}

/// What happens when a binding's command does not run, with whatever that publishes.
///
/// [`ResolvedBinding::failure`] is the word and [`ResolvedBinding::escalation`] is the event, in
/// that shape because the word is what a document writes and what every projection prints. This
/// pairs the two, and it exists so that a projection *rendering* an escalation cannot forget to
/// name the event: there is no `Option` to unwrap and no arm to leave out. `ess-gen`'s
/// documentation projection matches it with no wildcard arm, so a fourth policy stops that file
/// compiling rather than being silently dropped from a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedFailure<'a> {
    /// Try again, on whatever schedule the transport provides.
    ///
    /// Publishes nothing, and needs to publish nothing: a retry is another invocation of the
    /// command, which [`Delivery::AtLeastOnce`] already obliges the handler to survive.
    Retry,
    /// Surface it to a person, and publish this event to say so.
    Escalate {
        /// The event the escalation emits.
        emits: &'a EventHandle,
    },
    /// Give up silently.
    ///
    /// Publishes nothing, deliberately: an event here would make it a notification, which is a
    /// different decision with a different word.
    Drop,
    /// Try again up to a stated number of attempts, stop at once on a final refusal, and then
    /// give up silently (ess/16).
    ///
    /// A policy of its own rather than a field beside [`Retry`](Self::Retry), so that a projection
    /// matching this enum cannot render a bound as "retried on whatever schedule the transport
    /// provides" by leaving an arm out.
    BoundedRetry {
        /// The attempts and the final outcomes.
        bound: &'a ResolvedRetryBound,
    },
    /// A policy selected per refusal of the invoked command, with an explicit fallback for a
    /// failure that carries no declared outcome (ess/22, beyond10x/ess#269).
    ///
    /// Its own arm, so that a consumer matching this enum cannot apply one word to every refusal
    /// by reading the binding's universal fields: it has to say what it does per refusal, or
    /// refuse.
    ByRefusal {
        /// The table and the fallback.
        policy: &'a ResolvedRefusalPolicy,
    },
}

impl ResolvedBinding {
    /// What happens when the command does not run, paired with what it publishes.
    ///
    /// Total. An `escalate` that names no event is refused by `ess-domain`, and
    /// [`compile`](crate::resolve::compile) keeps a binding whose escalation did not resolve out of
    /// the IR rather than building one that says it escalates and cannot say into what — so the one
    /// way to reach the panic is to assemble a [`ResolvedBinding`] by hand out of step with itself,
    /// which is a programming mistake and not a specification's problem. The same reasoning, and
    /// the same wording, as the handle accessors above.
    pub fn on_failure(&self) -> ResolvedFailure<'_> {
        if let Some(policy) = &self.refusal_policy {
            return ResolvedFailure::ByRefusal { policy };
        }
        match self.failure {
            Failure::Retry => match &self.retry {
                None => ResolvedFailure::Retry,
                Some(bound) => ResolvedFailure::BoundedRetry { bound },
            },
            Failure::Drop => ResolvedFailure::Drop,
            Failure::Escalate => {
                let Some(emits) = &self.escalation else {
                    panic!(
                        "binding `{}` escalates and names no event: `ess-domain` refuses that, so \
                         this `ResolvedBinding` did not come from `compile`",
                        self.name
                    )
                };
                ResolvedFailure::Escalate { emits }
            }
        }
    }
}

/// A component: one unit of ownership, with its surface resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedComponent {
    /// Its name.
    pub name: ComponentName,
    /// The domains it owns.
    pub owns: BTreeSet<DomainHandle>,
    /// The commands it accepts.
    pub accepts: BTreeSet<CommandHandle>,
    /// The events it publishes.
    pub publishes: BTreeSet<EventHandle>,
    /// Where the callers of its surface are.
    ///
    /// Left out of the serialisation when it is the unstated default, which is what keeps a
    /// specification that says nothing about reach digesting exactly as it did before the word
    /// existed: the model digest is the serialised IR, and a field that appears everywhere to say
    /// "nothing was said" would have moved every committed artifact in the repository for a
    /// statement no author made.
    #[serde(skip_serializing_if = "unstated_reach")]
    pub reached_by: Reach,
    /// Where each accepted command sits in the command tree.
    ///
    /// `None` for every component that is not a command-line surface, and skipped when it is, for
    /// the same reason `reached_by` is: a key that appeared everywhere to say nothing was declared
    /// would move every committed digest in the repository for a statement no author made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cli: Option<ResolvedCommandLineSurface>,
    /// What it is called on the wire, and shown as.
    pub naming: Naming,
    /// The configuration inputs it reads, in the order the document declared them.
    ///
    /// Skipped when empty, for the reason `reached_by` and `cli` are: the model digest is the
    /// serialised IR, and a key that appeared everywhere to say nothing was declared would have
    /// moved every committed artifact in the repository for a statement no author made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<ResolvedComponentSetting>,
    /// The records outside this model that explain it, such as `jira:EX-1`.
    ///
    /// Carried through from the declaration so a projection can publish it. Empty by default.
    #[serde(default, skip_serializing_if = "ess_domain::refs::is_empty")]
    pub refs: Refs,
    /// The work it starts itself (ess/38), in declaration order: a level step runs its command
    /// once per row its view answers, a time step runs its command every period.
    ///
    /// Skipped when empty, for the reason `settings` is: a model with no step keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ResolvedComponentStep>,
}

/// One step of a component (ess/38, `docs/design/component-steps.md`), its names resolved and its
/// actor settled: the one the step names, else the one system actor of a system-issued command.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedComponentStep {
    /// What starts it.
    pub form: ess_domain::component::StepForm,
    /// The view whose rows start a level step; `None` for a time step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<ViewHandle>,
    /// The command it runs.
    pub command: CommandHandle,
    /// Who runs it.
    pub actor: ActorHandle,
    /// How often it runs: the period of a time step, the polling period of a level step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every: Option<ess_domain::binding::periodic::Period>,
}

/// Where a command-line surface puts each command it accepts, with its commands resolved.
///
/// The handles are what make this worth carrying into the IR rather than reading the declaration
/// again: a projection walking the tree reaches the command's input fields and outcomes through the
/// same total lookup every other handle uses.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedCommandLineSurface {
    /// What the binary is called.
    pub binary: CliName,
    /// Commands at the top level, under no group.
    pub commands: BTreeSet<CommandHandle>,
    /// Views read at the top level, under no group.
    pub views: BTreeSet<ViewHandle>,
    /// The groups, in the order the document wrote them.
    pub groups: Vec<ResolvedCommandGroup>,
}

/// One first-level word in a command tree, with its commands resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedCommandGroup {
    /// The word.
    pub name: CliName,
    /// What the group is, in one line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The commands under it.
    pub commands: BTreeSet<CommandHandle>,
    /// The views read under it.
    pub views: BTreeSet<ViewHandle>,
}

/// `true` where a component's reach is the unstated default.
///
/// A free function rather than a method on [`Reach`], because `skip_serializing_if` hands the field
/// by reference and there is no by-value form of the attribute. The lint below is asking for a
/// signature serde does not accept, so it is allowed here and nowhere else.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn unstated_reach(reach: &Reach) -> bool {
    reach.is_in_process()
}

/// One component's runtime requirements, with the component resolved.
///
/// Semantic, not a deployment: `replicas.min: 2` says the system is not correct with one instance.
/// Nothing in this wave generates a manifest from it — it is in the IR because "the topology names a
/// component nobody declared" is a design §20 rejection, and a rejection about something the IR does
/// not hold is a rejection nothing downstream can be held to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedWorkload {
    /// The component this runs.
    pub component: ComponentHandle,
    /// How many instances.
    pub replicas: Replicas,
    /// Whether an instance holds state that outlives a request.
    pub stateless: bool,
    /// What it needs in order to run.
    pub requires: Vec<Resource>,
}

/// A bounded context, and what it owns.
///
/// Every member list is handles, never names: "who owns this" has to be answerable, and a roster of
/// [`QualifiedName`]s pointing at nothing is exactly what this crate exists to remove.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedDomain {
    /// Its namespace — `billing.invoice`.
    pub name: QualifiedName,
    /// What it is called on the wire, and shown as.
    ///
    /// A documentation or contract projection groups by domain and titles the group with this. The
    /// skeleton
    /// held no domains at all, so that title had to come from the source.
    pub naming: Naming,
    /// The types declared inside it.
    ///
    /// Including the enum each of its entities' lifecycles forms, which this compiler synthesises.
    pub types: BTreeSet<TypeHandle>,
    /// The entities it owns.
    pub entities: BTreeSet<EntityHandle>,
    /// The commands it owns.
    pub commands: BTreeSet<CommandHandle>,
    /// The events it owns.
    pub events: BTreeSet<EventHandle>,
    /// The errors its commands may report.
    pub errors: BTreeSet<ErrorHandle>,
    /// The views it publishes.
    pub views: BTreeSet<ViewHandle>,
    /// The actors it declares.
    pub actors: BTreeSet<ActorHandle>,
}

/// One command outcome that changes an entity, seen from the entity's side.
///
/// What [`EssIr::drivers`] hands back. Borrowed rather than owned because every part of it is
/// already in the IR: this is an index, not a second copy of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Driver<'a> {
    /// The command whose outcome this is.
    pub command: &'a ResolvedCommand,
    /// The branch that does it. `None` of a command's other branches need do the same thing.
    pub outcome: &'a ResolvedOutcome,
    /// What it does to the entity.
    pub effect: &'a ResolvedEffect,
}

impl Driver<'_> {
    /// `true` when this driver takes the transition named `transition`.
    pub fn takes(&self, transition: &str) -> bool {
        self.effect
            .transition()
            .is_some_and(|declared| declared.name == transition)
    }
}

/// The whole specification, resolved.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EssIr {
    /// The system's name.
    system: QualifiedName,
    /// Its version.
    version: Version,
    /// What it is called on the wire, and shown as.
    naming: Naming,
    /// What the system is, in one paragraph.
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    /// Every bounded context, by name.
    domains: BTreeMap<QualifiedName, ResolvedDomain>,
    /// Every type, by name.
    types: BTreeMap<QualifiedName, ResolvedType>,
    /// The struct types that ignore the fields they do not declare, `undeclared_fields: ignored`
    /// (`ess/24`, beyond10x/ess#500), by name.
    ///
    /// Beside the types rather than in [`ResolvedBody::Struct`] or [`ResolvedType`]: every
    /// exhaustive pattern over that variant and every literal of that type, in the generators and
    /// the conformance crates, keeps its shape, and a reader asks [`EssIr::undeclared_fields`].
    /// Left out of the document when empty, so a model with no such struct keeps its bytes and
    /// its `spec_digest`.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    undeclared_fields_ignored: BTreeSet<QualifiedName>,
    /// The struct types that may be written as one of their fields alone, `shorthand: <field>`
    /// (`ess/27`, beyond10x/ess#594), each with that field's declared name.
    ///
    /// Beside the types, as [`Self::undeclared_fields_ignored`] is and for the same reason, and left
    /// out of the document when empty, so a model with no shorthand keeps its bytes and its
    /// `spec_digest`. A reader asks [`EssIr::shorthand`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    shorthands: BTreeMap<QualifiedName, String>,
    /// Every crossing the specification permits.
    conversions: Vec<ResolvedConversion>,
    /// Every entity, by name.
    entities: BTreeMap<QualifiedName, ResolvedEntity>,
    /// Every command, by name.
    commands: BTreeMap<QualifiedName, ResolvedCommand>,
    /// Every event, by name.
    events: BTreeMap<QualifiedName, ResolvedEvent>,
    /// Every error, by name.
    errors: BTreeMap<QualifiedName, ResolvedError>,
    /// Every view, by name.
    views: BTreeMap<QualifiedName, ResolvedView>,
    /// Every actor, by name.
    actors: BTreeMap<QualifiedName, ResolvedActor>,
    /// Every binding, by name.
    bindings: BTreeMap<BindingName, ResolvedBinding>,
    /// Every component, by name.
    components: BTreeMap<ComponentName, ResolvedComponent>,
    /// The runtime shape: one entry per component that runs.
    workloads: BTreeMap<ComponentName, ResolvedWorkload>,
    /// The ambient command invocations every scenario and explored sequence runs inside, in
    /// order (ess/15). Left out of the document when empty, so a model without them keeps its
    /// bytes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    preconditions: Vec<ResolvedPrecondition>,
    /// The specification format the document declares, which `ess-domain` validated it under:
    /// a consumer whose behaviour a format admits reads it here. Not serialized, so a model
    /// keeps its bytes and compiled digest under any header.
    #[serde(skip)]
    format: ess_domain::system::FormatVersion,
    /// What scanning the model for `Binary64` found, kept for the model's lifetime: an IR never
    /// changes once built, so the first scan's answer is every later one's, and
    /// [`EssIr::with_commands_rewritten`] gives its rewritten copy an empty scan. Not serialized,
    /// and equal on every IR, so a model keeps its bytes, digest and equality.
    #[serde(skip)]
    binary64: crate::binary64::Scan,
}

/// One ambient command invocation, with its command and actor resolved (ess/15,
/// `docs/design/outcome-shapes.md`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedPrecondition {
    /// The command invoked.
    pub command: CommandHandle,
    /// The one branch reporting no error its literal input selects, which every scenario and
    /// explored sequence requires it to take; `ess-domain` refuses an input selecting any other.
    pub outcome: OutcomeName,
    /// The actor it is invoked as: the one written, or else the first actor the specification
    /// grants the command to, in name order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<ActorHandle>,
    /// The literal input values, by declared field.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub input: BTreeMap<String, ess_primitives::node::Node>,
    /// The input fields read from the command's fixture inputs, by field (ess/13).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fixtures: BTreeMap<String, ess_domain::command::fixture_inputs::FixtureName>,
}

/// Compiler-owned parts of a fully resolved specification.
pub(crate) struct EssIrParts {
    pub(crate) system: QualifiedName,
    pub(crate) version: Version,
    pub(crate) naming: Naming,
    pub(crate) summary: Option<String>,
    pub(crate) domains: BTreeMap<QualifiedName, ResolvedDomain>,
    pub(crate) types: BTreeMap<QualifiedName, ResolvedType>,
    pub(crate) undeclared_fields_ignored: BTreeSet<QualifiedName>,
    pub(crate) shorthands: BTreeMap<QualifiedName, String>,
    pub(crate) conversions: Vec<ResolvedConversion>,
    pub(crate) entities: BTreeMap<QualifiedName, ResolvedEntity>,
    pub(crate) commands: BTreeMap<QualifiedName, ResolvedCommand>,
    pub(crate) events: BTreeMap<QualifiedName, ResolvedEvent>,
    pub(crate) errors: BTreeMap<QualifiedName, ResolvedError>,
    pub(crate) views: BTreeMap<QualifiedName, ResolvedView>,
    pub(crate) actors: BTreeMap<QualifiedName, ResolvedActor>,
    pub(crate) bindings: BTreeMap<BindingName, ResolvedBinding>,
    pub(crate) components: BTreeMap<ComponentName, ResolvedComponent>,
    pub(crate) workloads: BTreeMap<ComponentName, ResolvedWorkload>,
    pub(crate) preconditions: Vec<ResolvedPrecondition>,
    pub(crate) format: ess_domain::system::FormatVersion,
}

impl EssIr {
    /// Builds the IR from the compiler's resolved parts.
    pub(crate) fn from_parts(parts: EssIrParts) -> Self {
        Self {
            system: parts.system,
            version: parts.version,
            naming: parts.naming,
            summary: parts.summary,
            domains: parts.domains,
            types: parts.types,
            undeclared_fields_ignored: parts.undeclared_fields_ignored,
            shorthands: parts.shorthands,
            conversions: parts.conversions,
            entities: parts.entities,
            commands: parts.commands,
            events: parts.events,
            errors: parts.errors,
            views: parts.views,
            actors: parts.actors,
            bindings: parts.bindings,
            components: parts.components,
            workloads: parts.workloads,
            preconditions: parts.preconditions,
            format: parts.format,
            binary64: crate::binary64::Scan::default(),
        }
    }

    /// What scanning this model for `Binary64` found so far ([`crate::binary64`]).
    pub(crate) fn binary64_scan(&self) -> &crate::binary64::Scan {
        &self.binary64
    }

    /// The primitive a binding constant over `target` is read as, when it is one a literal spells
    /// as a value rather than as text: `Boolean`, `Integer` or `Decimal`, through `Optional` and
    /// newtype wrappers (beyond10x/ess#445).
    ///
    /// `None` for text, an enum and everything else, whose literal is the text itself. Every target
    /// that reads a [`ResolvedMappingValue::Literal`] asks this one question, so the interpreter,
    /// synthesis and the generators cannot disagree about which constants are typed.
    pub fn literal_primitive(&self, target: &ResolvedTypeRef) -> Option<Primitive> {
        let mut current = target.required();
        for _ in 0..=ess_domain::types::MAX_TYPE_DEPTH {
            match current {
                ResolvedTypeRef::Primitive {
                    name: name @ (Primitive::Boolean | Primitive::Integer | Primitive::Decimal),
                } => return Some(*name),
                ResolvedTypeRef::Declared { name } => match &self.named_type(name).body {
                    ResolvedBody::Newtype { of, .. } => current = of.required(),
                    _ => return None,
                },
                _ => return None,
            }
        }
        None
    }

    /// The system's name.
    pub fn system(&self) -> &QualifiedName {
        &self.system
    }
    /// The specification version.
    pub fn version(&self) -> &Version {
        &self.version
    }
    /// The system's display and wire naming.
    pub fn naming(&self) -> &Naming {
        &self.naming
    }
    /// The system summary, when one was declared.
    pub fn summary(&self) -> &Option<String> {
        &self.summary
    }
    /// Every bounded context, by name.
    pub fn domains(&self) -> &BTreeMap<QualifiedName, ResolvedDomain> {
        &self.domains
    }
    /// Every resolved type, by name.
    pub fn types(&self) -> &BTreeMap<QualifiedName, ResolvedType> {
        &self.types
    }
    /// What a reader does with a field the struct type `declared` does not declare (`ess/24`,
    /// beyond10x/ess#500): `ignored` where the struct says so, `refused` for every other struct
    /// and for any name that is no struct.
    pub fn undeclared_fields(
        &self,
        declared: &QualifiedName,
    ) -> ess_domain::types::UndeclaredFields {
        if self.undeclared_fields_ignored.contains(declared) {
            ess_domain::types::UndeclaredFields::Ignored
        } else {
            ess_domain::types::UndeclaredFields::Refused
        }
    }
    /// Every struct type that ignores the fields it does not declare (`ess/24`), by name.
    pub fn undeclared_fields_ignored(&self) -> &BTreeSet<QualifiedName> {
        &self.undeclared_fields_ignored
    }
    /// The declared name of the field a value of the struct type `declared` may be written as
    /// alone (`ess/27`, beyond10x/ess#594), or `None` where it declares no shorthand or is no
    /// struct.
    pub fn shorthand(&self, declared: &QualifiedName) -> Option<&str> {
        self.shorthands.get(declared).map(String::as_str)
    }
    /// Every struct type with a shorthand (`ess/27`), by name, each with its field.
    pub fn shorthands(&self) -> &BTreeMap<QualifiedName, String> {
        &self.shorthands
    }
    /// Every permitted type crossing.
    pub fn conversions(&self) -> &[ResolvedConversion] {
        &self.conversions
    }
    /// Every resolved entity, by name.
    pub fn entities(&self) -> &BTreeMap<QualifiedName, ResolvedEntity> {
        &self.entities
    }
    /// Every resolved command, by name.
    pub fn commands(&self) -> &BTreeMap<QualifiedName, ResolvedCommand> {
        &self.commands
    }
    /// This IR with every command passed through `rewrite`, and nothing else changed.
    ///
    /// For a consumer that reads the model under one fixed choice it cannot otherwise express —
    /// conformance synthesis reads each caller attribute as the value one chosen caller carries
    /// (ess/16, beyond10x/ess#168). The result is a view for that consumer, not a compilation: no
    /// reference is re-resolved, so `rewrite` may change values and guards but not names.
    #[must_use]
    pub fn with_commands_rewritten(
        &self,
        rewrite: impl Fn(&ResolvedCommand) -> ResolvedCommand,
    ) -> Self {
        let mut rewritten = self.clone();
        // A rewritten command may hold another input, so the copy scans for itself.
        rewritten.binary64 = crate::binary64::Scan::default();
        for command in rewritten.commands.values_mut() {
            *command = rewrite(command);
        }
        rewritten
    }
    /// This IR with every view passed through `rewrite`, and nothing else changed: for the consumer
    /// [`with_commands_rewritten`](Self::with_commands_rewritten) serves, which reads a view's
    /// filter as one chosen caller reads it (ess/39). Like that one a view, not a compilation:
    /// `rewrite` may change a filter but not a name.
    #[must_use]
    pub fn with_views_rewritten(mut self, rewrite: impl Fn(&ResolvedView) -> ResolvedView) -> Self {
        for view in self.views.values_mut() {
            *view = rewrite(view);
        }
        self
    }
    /// Every resolved event, by name.
    pub fn events(&self) -> &BTreeMap<QualifiedName, ResolvedEvent> {
        &self.events
    }
    /// Every resolved error, by name.
    pub fn errors(&self) -> &BTreeMap<QualifiedName, ResolvedError> {
        &self.errors
    }
    /// Every resolved view, by name.
    pub fn views(&self) -> &BTreeMap<QualifiedName, ResolvedView> {
        &self.views
    }
    /// Every resolved actor, by name.
    pub fn actors(&self) -> &BTreeMap<QualifiedName, ResolvedActor> {
        &self.actors
    }
    /// Every resolved binding, by name.
    pub fn bindings(&self) -> &BTreeMap<BindingName, ResolvedBinding> {
        &self.bindings
    }
    /// Every resolved component, by name.
    pub fn components(&self) -> &BTreeMap<ComponentName, ResolvedComponent> {
        &self.components
    }
    /// Every runtime workload, by component.
    pub fn workloads(&self) -> &BTreeMap<ComponentName, ResolvedWorkload> {
        &self.workloads
    }

    /// The ambient command invocations every scenario runs inside, in order (ess/15).
    pub fn preconditions(&self) -> &[ResolvedPrecondition] {
        &self.preconditions
    }
    /// The specification format the document declares (`ess/N`): what it may mean is what that
    /// format admits, as `ess-domain` validated it.
    pub fn format(&self) -> ess_domain::system::FormatVersion {
        self.format
    }

    /// Every relation carried by a field of `entity`, keyed by that field's name.
    ///
    /// The direction a projection needs, and the one the model does not store: a relation is
    /// declared on its source, and an `owns` relation's carrying field is on its target, so an
    /// entity cannot answer "what do my fields mean" from its own declaration alone. Computed
    /// rather than stored for that reason — a stored copy on the target would be a second
    /// declaration of the source's fact.
    ///
    /// A field carries at most one relation; `ess-domain`'s `validate_relations` refuses a second
    /// claim on one field as a duplicate declaration, so this map loses nothing.
    pub fn relations_carried_by(
        &self,
        entity: &QualifiedName,
    ) -> BTreeMap<&str, CarriedRelation<'_>> {
        let mut out = BTreeMap::new();
        for source in self.entities.values() {
            for relation in &source.relations {
                let carrier = match relation.kind {
                    RelationKind::Owns => relation.target.name(),
                    RelationKind::References => &source.name,
                };
                if carrier == entity {
                    out.insert(
                        relation.via.as_str(),
                        CarriedRelation {
                            source: &source.name,
                            relation,
                        },
                    );
                }
            }
        }
        out
    }

    /// The entity that declares it `owns` this one, and the field carrying that claim.
    ///
    /// [`Self::relations_carried_by`] answers "what do my fields mean" for both kinds; this asks the
    /// one question an *arrangement* has, and it is a different question: a row of an owned entity
    /// cannot exist without a row of its owner, so anything that brings one into being has to bring
    /// the other into being first. `references` is excluded for exactly that reason — the far side
    /// of a reference stands on its own (§1 of the entity-relations design), so it is not something
    /// the near side's existence depends on.
    ///
    /// `None` for a root. An unowned entity is not an error — refusing one would make every
    /// aggregate root an error — so the absence here is an answer and not a gap.
    ///
    /// At most one, and that is `ess-domain`'s rule rather than this function's: `validate_relations`
    /// refuses a second entity claiming to own one target as a `conflicting_declaration`. Where two
    /// ever reached this map the first in name order would be taken, because `entities` is ordered
    /// and the first `owns` wins — a deterministic answer to a question the specification should
    /// never have been able to ask.
    pub fn owner_of(&self, entity: &EntityHandle) -> Option<OwnedBy<'_>> {
        self.relations_carried_by(entity.name())
            .into_iter()
            .find(|(_, carried)| carried.relation.kind == RelationKind::Owns)
            .map(|(via, carried)| OwnedBy {
                owner: EntityHandle::new(carried.source.clone()),
                via,
                relation: carried.relation,
            })
    }

    /// Every event that causes a command, and the bindings that make it so.
    ///
    /// On the IR rather than computed by each consumer because it is the graph the whole interaction
    /// layer is about, and two consumers computing it separately would disagree the first time a
    /// second binding reacted to one event.
    pub fn reactions(&self) -> BTreeMap<&EventHandle, Vec<&ResolvedBinding>> {
        let mut out: BTreeMap<&EventHandle, Vec<&ResolvedBinding>> = BTreeMap::new();
        for binding in self.bindings.values() {
            if let Some(event) = binding.cause.event() {
                out.entry(event).or_default().push(binding);
            }
        }
        out
    }

    /// Every view of each entity, by the entity it projects.
    ///
    /// On the IR rather than computed per consumer for the same reason [`EssIr::reactions`] is: two
    /// consumers computing it separately disagree the first time a second view projects one entity.
    pub fn projections(&self) -> BTreeMap<&EntityHandle, Vec<&ResolvedView>> {
        let mut out: BTreeMap<&EntityHandle, Vec<&ResolvedView>> = BTreeMap::new();
        for view in self.views.values() {
            out.entry(&view.source).or_default().push(view);
        }
        out
    }

    /// Every command outcome that changes each entity, by the entity it changes.
    ///
    /// The link written the way a *reader of a lifecycle* asks about it. An outcome names the entity
    /// it acts on, which is the direction an author writes and a scenario generator executes; a
    /// state diagram needs the reverse — for this arrow, which command draws it — and computing that
    /// per projection is how two of them would come to disagree about who issues an invoice.
    ///
    /// Every declared transition appears in some [`Driver`] here, because `ess-domain` refuses a
    /// transition no outcome takes. An entity that nothing changes at all is simply absent from the
    /// map.
    pub fn drivers(&self) -> BTreeMap<&EntityHandle, Vec<Driver<'_>>> {
        let mut out: BTreeMap<&EntityHandle, Vec<Driver<'_>>> = BTreeMap::new();
        for command in self.commands.values() {
            for outcome in &command.outcomes {
                if let Some(subject) = &outcome.subject {
                    out.entry(&subject.entity).or_default().push(Driver {
                        command,
                        outcome,
                        effect: &subject.effect,
                    });
                }
            }
        }
        out
    }

    /// The drivers of one entity: [`EssIr::drivers`]' entry for `entity`, in the same order, and
    /// empty where the map has no entry.
    ///
    /// For a caller that reads one entity, which would otherwise build the map for all of them.
    pub fn drivers_of(&self, entity: &EntityHandle) -> Vec<Driver<'_>> {
        let mut out = Vec::new();
        for command in self.commands.values() {
            for outcome in &command.outcomes {
                match &outcome.subject {
                    Some(subject) if subject.entity == *entity => out.push(Driver {
                        command,
                        outcome,
                        effect: &subject.effect,
                    }),
                    _ => {}
                }
            }
        }
        out
    }

    /// The states each entity a command moves may be in for that command to refuse it (§19).
    ///
    /// The other half of [`EssIr::drivers`], and the reason
    /// [`ResolvedCondition::WrongState`] needs no fields: an outcome's `moves:` names a
    /// [`Transition`], a transition declares the states it may start from, and everything else the
    /// entity declares is therefore a state this command will not act from. Nobody writes that set
    /// down and nobody may, because a written copy of an absence is a copy that drifts —
    /// [`StateMachine::wrong_states`](ess_domain::entity::StateMachine::wrong_states) is the one
    /// place the subtraction happens.
    ///
    /// Here rather than in each consumer for the reason [`EssIr::drivers`] is: the synthesizer needs
    /// it to know which illegal-move scenarios exist, and the documentation projection needs it to
    /// say on the page which states a refusal branch answers in. Two of them computing it separately
    /// is two answers to one question the first time a transition gains a second `from`.
    ///
    /// A command that moves nothing is absent from the map, and so is an entity whose every state
    /// some move of this command starts from. Both are the shapes `validate_lifecycle_causes`
    /// refuses to let a `wrong_state:` branch be declared against.
    pub fn wrong_states<'a>(
        &'a self,
        command: &'a ResolvedCommand,
    ) -> BTreeMap<&'a EntityHandle, BTreeSet<&'a StateName>> {
        let mut moves: BTreeMap<&EntityHandle, BTreeSet<&str>> = BTreeMap::new();
        for outcome in &command.outcomes {
            if let Some(subject) = &outcome.subject {
                if let Some(transition) = subject.effect.transition() {
                    moves
                        .entry(&subject.entity)
                        .or_default()
                        .insert(transition.name.as_str());
                }
            }
        }

        let mut out: BTreeMap<&EntityHandle, BTreeSet<&StateName>> = BTreeMap::new();
        for (handle, taken) in moves {
            let wrong = self.entity(handle).lifecycle.wrong_states(taken);
            if !wrong.is_empty() {
                out.insert(handle, wrong);
            }
        }
        out
    }

    /// Every actor that may invoke each command, by command.
    ///
    /// The map an interface generator needs to emit a security requirement per operation, which is
    /// the direction `may` is not written in: an actor lists its commands, and the question asked of
    /// the IR is the other way round.
    pub fn grants(&self) -> BTreeMap<&CommandHandle, Vec<&ResolvedActor>> {
        let mut out: BTreeMap<&CommandHandle, Vec<&ResolvedActor>> = BTreeMap::new();
        for actor in self.actors.values() {
            for command in &actor.may {
                out.entry(command).or_default().push(actor);
            }
        }
        out
    }

    /// Whether some actor's `may:` names `view`, so that only those actors may read it
    /// (beyond10x/ess#286). A view no actor names is open to every caller.
    pub fn read_granted(&self, view: &QualifiedName) -> bool {
        self.actors.values().any(|actor| actor.may_read(view))
    }

    /// The actors whose `may:` names `view`, in name order (beyond10x/ess#286).
    pub fn readers<'a>(
        &'a self,
        view: &'a QualifiedName,
    ) -> impl Iterator<Item = &'a ResolvedActor> + 'a {
        self.actors
            .values()
            .filter(move |actor| actor.may_read(view))
    }

    /// Whether any actor's `may:` names a view (beyond10x/ess#286): what every projection asks
    /// before it says anything about read grants, so a model naming none keeps its bytes.
    pub fn grants_reads(&self) -> bool {
        self.actors.values().any(|actor| !actor.may_read.is_empty())
    }

    /// The IR as canonical JSON, with a trailing newline.
    ///
    /// Canonical means: key order comes from [`BTreeMap`], so it is the same on every machine and in
    /// every run; the indentation is `serde_json`'s two spaces; and the last byte is a newline,
    /// because a file without one is a file that shows up as modified in the next diff. This is the
    /// artifact review F8 asks be compared byte-for-byte, and `tests/billing.rs` compares it.
    ///
    /// Serialisation cannot fail. `serde_json` has exactly one error of its own — a map key that is
    /// not a string — and every map in this tree is keyed by [`QualifiedName`], [`BindingName`] or
    /// [`ComponentName`], each of which serialises as one. A float is *not* the second: the earlier
    /// claim that none is involved was wrong — `{amount: {any_of: [1.5]}}` in a guard reaches here
    /// as a number — but `serde_json` writes a float rather than refusing one.
    ///
    /// What it does refuse to write faithfully is a non-finite float, which it emits as `null`
    /// instead. `1e400` in a predicate literal parses to `+inf`
    /// ([`FactValue::parse_literal`](ess_primitives::facts::FactValue::parse_literal) rejects only NaN),
    /// so that guard is published as `any_of: [null]`. That is a defect in what the model accepts,
    /// not in this function, and it is filed as such: the fix belongs in `aep-domain`'s `Number`,
    /// which promises a total order it does not enforce on input.
    pub fn to_canonical_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self)
            .unwrap_or_else(|error| panic!("the IR serialises: {error}"));
        json.push('\n');
        json
    }

    /// The compact JSON of this model, with no trailing newline: exactly the bytes
    /// [`source_digest`](Self::source_digest) hashes.
    ///
    /// One function for both, so an emitted `ir.json` and the digest a suite carries cannot drift:
    /// a reader holding the file checks it against the digest and then depends on nothing else.
    pub fn to_compact_json(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|error| panic!("cannot digest an IR that does not serialize: {error}"))
    }

    /// The full SHA-256 digest of this resolved model's canonical semantic bytes.
    ///
    /// The digest ignores source-file layout and comments: two source trees that compile to the
    /// same [`EssIr`] name the same service contract. It uses the compact JSON form already used by
    /// generated-artifact provenance, so moving this capability into the compiler does not change
    /// any existing digest.
    pub fn source_digest(&self) -> String {
        use sha2::{Digest as _, Sha256};
        use std::fmt::Write as _;

        let hash = Sha256::digest(self.to_compact_json().as_bytes());
        let mut out = String::with_capacity(64);
        for byte in &hash {
            let _ = write!(out, "{byte:02x}");
        }
        out
    }
}
