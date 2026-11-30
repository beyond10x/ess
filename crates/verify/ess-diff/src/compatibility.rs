//! Whether a change breaks someone, and on which side of the system it does (beyond10x/ess#290).
//!
//! A [`SemanticRelation`] says which way a set moved. It does not say who is hurt by the move,
//! because that depends on who *reads* the construct: a variant removed from a type a caller sends
//! refuses a request that used to succeed, and the same variant removed from a type only the system
//! writes is one value a reader will never see again. Design §29 asks for compatibility as a
//! directional answer for that reason, and this module gives it in three dimensions:
//!
//! | dimension | the question |
//! |---|---|
//! | [`Dimension::Callers`] | can a caller written against the `before` revision invoke the `after` one? |
//! | [`Dimension::Readers`] | can a reader written against `before` read what `after` produces? |
//! | [`Dimension::History`] | can `after` read what `before` already wrote — stored entity state and emitted events? |
//!
//! Each answers [`Compatibility::Compatible`], [`Compatibility::Breaking`] or
//! [`Compatibility::Unknown`], and the change's verdict is the worst of the three.
//!
//! # Where a type is used
//!
//! A type change is answered from its [`TypeUse`]s: every role the type reaches in either revision,
//! through any number of structs, newtypes, unions, lists, maps and optionals. Nesting is read from
//! the compiler's [`SemanticDependencyGraph`] — the walk impact analysis uses — and the one fact
//! that graph does not separate, whether a command field is an input or a response, is read from
//! the command itself. A component setting, an external channel's delivery context and a periodic
//! host's context and read fields are inputs too: a party outside the system supplies them.
//!
//! The walk fails closed. Every other mention of the type anywhere in the serialized model is a
//! [`TypeUse::Unmodelled`] use, and makes every dimension `unknown` for any change to the type
//! other than documentation or adding or removing it; only a type referenced nowhere answers `compatible` by having no use. The uses are written into
//! the document beside the answer, so a reader can re-derive the answer from the document alone
//! and refuses one that does not match.
//!
//! # `Unknown` is an answer
//!
//! Design §30: whether an added field or a renamed wire spelling breaks a consumer depends on
//! assumptions about the consumer that the model does not hold. Without a profile stating them, the
//! answer is `Unknown`, never a guess. Only these are decided:
//!
//! | change | decided as |
//! |---|---|
//! | display name, summary or example moved, a domain's included (`ess-diff/20`) and a lifecycle transition's (`ess-diff/22`, ess/33) | compatible everywhere: documentation |
//! | a type widened (`expanded`) | breaking for readers of an output use; compatible for callers and history |
//! | a type narrowed (`narrowed`) | breaking for callers of an input use and for stored history; compatible for readers |
//! | a newtype rewrapped onto a chain that admits the same values (`ess-diff/25`) | compatible everywhere; one that admits fewer or more is `narrowed` or `expanded` above |
//! | a union variant gains or loses a required payload (ess/22) | breaking for every use: neither revision reads what the other writes |
//! | a unit variant gains, or loses, an `Optional<…>` payload (ess/22) | decided as `expanded`, or `narrowed`: the tag alone is a value of both |
//! | a type added or removed | compatible: every use of it is its own change |
//! | an actor gains a grant, or any construct is added | compatible |
//! | a domain is removed (`ess-diff/15`) | breaking for callers and readers; compatible for history, which each removed entity and event answers for |
//! | an actor loses a grant, an actor or a command is removed | breaking for callers |
//! | a command input's type moves between a scalar and a record, list or map, or between a list and an object (`ess-diff/16`) | breaking for callers; unknown for readers; compatible for history |
//! | a type with an input use keeps its name while its kind, its representation, a member's type or a variant's payload moves between those wire forms (`ess-diff/16`) | breaking for callers; readers and history as its uses answer them |
//! | a refusal gains or loses its compensating change (`compensates: true`, ess/22) | breaking for callers and readers; compatible for history |
//! | an input whose type is not `Optional` added, or a refusal added or its guard changed so that an input the earlier revision accepted is refused by it, where the guards decide that (`ess-diff/17`) | breaking for callers; unknown for readers; compatible for history |
//! | a struct opened or closed, `undeclared_fields: ignored` ↔ `refused` (`ess-diff/18`, ess/24) | decided as `expanded`, or `narrowed`: an open record admits every value the closed one did and more |
//! | a struct's `shorthand:` declared, or dropped or moved to another field (`ess-diff/20`, ess/27) | decided as `expanded`, or `narrowed`: a short form is a value of the struct only while it declares that field |
//! | a command response opened (`ess-diff/18`) | breaking for readers: one written against the closed response may be sent a field it refuses; compatible for callers and history |
//! | a command response closed (`ess-diff/18`) | compatible: it carries only what every reader of the open one admitted |
//! | a view's answer for an identity no row carries gained, lost or changed (`absent:`, `ess-diff/19`, ess/25) | breaking for readers; compatible for callers and history |
//! | a view field reads the row a reference names instead of its source's own field, or another one (`field: {related: …}`, `ess-diff/21`, ess/28) | breaking for readers; compatible for callers and history |
//! | an actor becomes the system itself (`ess-diff/20`, ess/27) | breaking for callers: it stops being a caller, as a grant removed does |
//! | an actor stops being the system, or a system-issued command's `await_within:` moves (`ess-diff/20`) | compatible |
//! | a view is removed | breaking for readers |
//! | an event or an entity is removed | breaking for history |
//!
//! Everything else is `Unknown` in the dimensions its family touches and compatible in the rest.
//!
//! # Where an input's shape moves
//!
//! An input field's type names say nothing about its wire form: `catalog.items.Receipt` may be a
//! newtype of `String` or a struct. So an input type change whose two types have different wire
//! forms ([`InputShape::wire_form`]) records the [`InputShapes`] it was read from beside the answer,
//! exactly as a type change records its uses, and a reader re-derives the answer from them. Every
//! caller still sending the old shape is refused by the decoder before anything runs, so the change
//! is breaking for callers. A change between two types of one wire form records nothing and keeps
//! the catch-all answer; so does one where either side is `Json`, which accepts every form.
//!
//! The same move happens under one name: `Receipt` redefined from a newtype of `String` into a
//! struct, a newtype rewrapped, a struct member or a union variant's payload retyped. Such a type
//! change records the shapes of what moved beside its uses when the type has an input use and the
//! wire forms differ, and is breaking for callers; readers and history keep the answers its uses
//! give. A type no command takes records nothing and keeps its answer.
//!
//! # The gate
//!
//! [`Gate`] turns a classified delta into a pass or a failure: it fails on any change at or above
//! its [`FailOn`] threshold in the dimensions it considers, unless an [`Acknowledgements`] document
//! bound to the same two revisions names that change's id.

use std::collections::BTreeSet;
use std::fmt;

use ess_compiler::ir::EssIr;
use ess_conformance::scenario::{DeclaredTypeRef, EssSemanticRef};
use ess_primitives::error::{ValidationCode, ValidationError, ValidationErrors};
use ess_primitives::evidence::SpecDigest;

use crate::change::{
    ActorChange, BindingChange, ChangeId, CommandChange, ComponentChange, DomainChange,
    EntityChange, ErrorChange, EventChange, SemanticChange, SemanticRelation, SystemChange,
    TypeChange, ViewChange,
};
use crate::delta::EssDelta;
use crate::graph::{DependencyRelation, SemanticDependencyGraph};

/// The first delta format whose changes carry a [`ChangeCompatibility`].
pub const CLASSIFIED_DELTA_FORMAT: u32 = 14;

/// The first delta format whose classification records an input's [`InputShapes`].
///
/// A classified delta that records one is written in it; every other delta keeps its earlier
/// format and bytes. Below it, `input-type-changed` is `unknown` for callers whatever the types,
/// and a document written that way still reads back as it was written.
pub const SHAPED_DELTA_FORMAT: u32 = 16;

/// The first delta format whose classification records a [`Narrowing`].
///
/// A classified delta that records one is written in it; every other delta keeps its earlier
/// format and bytes. Below it, `outcome-added`, `input-added` and `outcome-condition-changed` are
/// `unknown` for callers whatever they hold, and a document written that way still reads back as
/// it was written.
pub const NARROWED_DELTA_FORMAT: u32 = 17;

/// How a command change narrows what a caller written against the earlier revision may send
/// (`ess-diff/17`, beyond10x/ess#514).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Narrowing {
    /// On `outcome-added`: the added outcome reports an error, and refuses some input a caller of
    /// the earlier revision could send and had accepted.
    RefusalAdded,
    /// On `input-added`: the added input is not `Optional`, read through newtypes, so a caller that
    /// leaves it out is refused.
    RequiredInput,
    /// On `outcome-condition-changed`: the outcome reports an error, and some input the earlier
    /// revision accepted is refused by it in the later one.
    RefusalWidened,
}

impl Narrowing {
    /// How it is written.
    pub const fn written(self) -> &'static str {
        match self {
            Self::RefusalAdded => "refusal-added",
            Self::RequiredInput => "required-input",
            Self::RefusalWidened => "refusal-widened",
        }
    }

    /// Whether `change` is the kind of change this narrowing is recorded on. A `required-input`
    /// also needs the input's written type not to be `Optional<…>`.
    pub fn fits(self, change: &SemanticChange) -> bool {
        let SemanticChange::Command { changed, .. } = change else {
            return false;
        };
        match (self, changed) {
            (Self::RefusalAdded, CommandChange::OutcomeAdded { .. })
            | (Self::RefusalWidened, CommandChange::OutcomeConditionChanged { .. }) => true,
            (Self::RequiredInput, CommandChange::InputAdded { type_ref, .. }) => {
                !type_ref.starts_with("Optional<")
            }
            _ => false,
        }
    }
}

impl fmt::Display for Narrowing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.written())
    }
}

/// The wire form of a command input's type, read through `Optional` and every newtype.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum InputShape {
    /// One JSON value that is not an object or an array: a primitive other than `Json`, an enum.
    Scalar,
    /// A JSON object with declared members: a struct, or a tagged union.
    Record,
    /// A JSON array.
    List,
    /// A JSON object with any keys.
    Map,
}

/// The JSON container a value of an [`InputShape`] is written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireForm {
    /// Neither an object nor an array.
    Value,
    /// An object.
    Object,
    /// An array.
    Array,
}

impl InputShape {
    /// How it is written.
    pub const fn written(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Record => "record",
            Self::List => "list",
            Self::Map => "map",
        }
    }

    /// The JSON container a value of this shape is: a record and a map are both objects, so a
    /// change between them is not decided by its shapes.
    pub const fn wire_form(self) -> WireForm {
        match self {
            Self::Scalar => WireForm::Value,
            Self::Record | Self::Map => WireForm::Object,
            Self::List => WireForm::Array,
        }
    }
}

impl fmt::Display for InputShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.written())
    }
}

/// The shapes of one command input field's type in the two revisions (`ess-diff/16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputShapes {
    /// The field's shape in the earlier revision.
    pub before: InputShape,
    /// The field's shape in the later revision.
    pub after: InputShape,
}

impl InputShapes {
    /// Whether a value of one shape is never a value of the other.
    pub fn disjoint(self) -> bool {
        self.before.wire_form() != self.after.wire_form()
    }
}

/// One answer to one compatibility question.
///
/// Ordered by severity, so the verdict of several answers is their maximum.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Compatibility {
    /// Nobody on this side is broken by the change.
    Compatible,
    /// The model does not hold the assumption that would decide it.
    Unknown,
    /// Somebody on this side is broken by the change.
    Breaking,
}

impl Compatibility {
    /// How it is written.
    pub const fn written(self) -> &'static str {
        match self {
            Self::Compatible => "compatible",
            Self::Unknown => "unknown",
            Self::Breaking => "breaking",
        }
    }
}

impl fmt::Display for Compatibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.written())
    }
}

/// Which side of the system a compatibility answer is about.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Dimension {
    /// Callers written against `before` invoking `after`: command inputs, view parameters, grants.
    Callers,
    /// Readers written against `before` reading what `after` produces: responses, events, errors,
    /// views.
    Readers,
    /// `after` reading what `before` already wrote: entity state and emitted events.
    History,
}

impl Dimension {
    /// All three, in order.
    pub const ALL: [Self; 3] = [Self::Callers, Self::Readers, Self::History];

    /// How it is written.
    pub const fn written(self) -> &'static str {
        match self {
            Self::Callers => "callers",
            Self::Readers => "readers",
            Self::History => "history",
        }
    }
}

impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.written())
    }
}

/// A role a declared type plays, directly or nested inside another type.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum TypeUse {
    /// A caller supplies it: a command input or a view parameter.
    Input,
    /// The system produces it: a command response, an event, an error or a view row.
    Output,
    /// The system keeps it: an entity's identity, fields or state, or an event.
    Stored,
    /// The model references it somewhere this classifier does not read a role from — an actor
    /// attribute, a conversion, an aggregate, a selection plan, a binding's event accessor, or
    /// anything a later format adds. Fails closed: every dimension of a non-documentation change
    /// to it is `unknown`.
    Unmodelled,
}

/// How one change bears on callers, readers and history, and the verdict over all three.
///
/// Derived, never declared: [`ChangeCompatibility::derive`] is the only constructor, and a delta
/// read back is refused when its written classification differs from the one its content derives.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeCompatibility {
    verdict: Compatibility,
    callers: Compatibility,
    readers: Compatibility,
    history: Compatibility,
    /// Where the changed type is used. Present on a type change only.
    #[serde(skip_serializing_if = "Option::is_none")]
    uses: Option<BTreeSet<TypeUse>>,
    /// The shapes an input field's type moved between (`ess-diff/16`). Present on an input type
    /// change whose two shapes have different wire forms only.
    #[serde(skip_serializing_if = "Option::is_none")]
    shapes: Option<InputShapes>,
    /// How the change narrows what a caller may send (`ess-diff/17`). Present on an added refusal,
    /// an added required input or a widened refusal guard only.
    #[serde(skip_serializing_if = "Option::is_none")]
    narrows: Option<Narrowing>,
}

/// One classification as a document writes it, before anything has checked it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawChangeCompatibility {
    /// The verdict the document claims.
    pub verdict: Compatibility,
    /// The callers answer it claims.
    pub callers: Compatibility,
    /// The readers answer it claims.
    pub readers: Compatibility,
    /// The history answer it claims.
    pub history: Compatibility,
    /// The uses it claims for a type change.
    #[serde(default)]
    pub uses: Option<BTreeSet<TypeUse>>,
    /// The shapes it claims for an input type change (`ess-diff/16`).
    #[serde(default)]
    pub shapes: Option<InputShapes>,
    /// The narrowing it claims for a command change (`ess-diff/17`).
    #[serde(default)]
    pub narrows: Option<Narrowing>,
}

impl ChangeCompatibility {
    /// The classification `change` derives, given where its type is used.
    ///
    /// `uses` is read for a type change and recorded with it; every other family ignores it. An
    /// input type change is answered without its shapes, as below `ess-diff/16`; see
    /// [`Self::derive_shaped`].
    pub fn derive(change: &SemanticChange, uses: &BTreeSet<TypeUse>) -> Self {
        Self::derive_shaped(change, uses, None)
    }

    /// The classification `change` derives, given where its type is used and, for a change that
    /// can move a wire form (`shape_bearing`), the shapes the moved type has in the two
    /// revisions.
    ///
    /// The shapes are read, and recorded, only on a shape-bearing change whose two shapes have
    /// different wire forms ([`InputShapes::disjoint`]); everywhere else they are ignored, so the
    /// classification and its bytes are what [`Self::derive`] gives.
    pub fn derive_shaped(
        change: &SemanticChange,
        uses: &BTreeSet<TypeUse>,
        shapes: Option<InputShapes>,
    ) -> Self {
        Self::derive_narrowed(change, uses, shapes, None)
    }

    /// [`Self::derive_shaped`], given also how a command change narrows what a caller may send.
    ///
    /// The narrowing is read, and recorded, only where it [`fits`](Narrowing::fits) the change;
    /// there the change is breaking for callers and keeps its other answers. Everywhere else it is
    /// ignored, so the classification and its bytes are what [`Self::derive_shaped`] gives.
    pub fn derive_narrowed(
        change: &SemanticChange,
        uses: &BTreeSet<TypeUse>,
        shapes: Option<InputShapes>,
        narrows: Option<Narrowing>,
    ) -> Self {
        let shapes = shapes.filter(|shapes| shape_bearing(change, uses) && shapes.disjoint());
        let narrows = narrows.filter(|narrows| narrows.fits(change));
        let [callers, readers, history] = match (shapes, narrows, change) {
            // A caller written against `before` is refused where it was not: by the added refusal,
            // for the input it leaves out, or by the widened guard. What a reader sees and what
            // is stored keep the catch-all's answers.
            (None, Some(_), _) => {
                let [_, readers, history] = dimensions(change, uses);
                [B, readers, history]
            }
            (shapes, _, change) => Self::shaped_dimensions(change, uses, shapes),
        };
        Self {
            verdict: callers.max(readers).max(history),
            callers,
            readers,
            history,
            uses: matches!(change, SemanticChange::Type { .. }).then(|| uses.clone()),
            shapes,
            narrows,
        }
    }

    fn shaped_dimensions(
        change: &SemanticChange,
        uses: &BTreeSet<TypeUse>,
        shapes: Option<InputShapes>,
    ) -> Dimensions {
        match (shapes, change) {
            // Every caller still sending the old shape is refused by the decoder before anything
            // runs. A type change keeps the answers its uses give readers and history; a command
            // input's field flows into the catch-all's answer, and nothing stored is read
            // differently.
            (Some(_), SemanticChange::Type { .. }) => {
                let [_, readers, history] = dimensions(change, uses);
                [B, readers, history]
            }
            (Some(_), _) => [B, U, C],
            (None, _) => dimensions(change, uses),
        }
    }

    /// The shapes an input type change moved between, when they decided its answer.
    pub fn shapes(&self) -> Option<InputShapes> {
        self.shapes
    }

    /// How a command change narrows what a caller may send, when that decided its answer.
    pub fn narrows(&self) -> Option<Narrowing> {
        self.narrows
    }

    /// The worst of the three answers.
    pub fn verdict(&self) -> Compatibility {
        self.verdict
    }

    /// Whether a caller written against `before` can invoke `after`.
    pub fn callers(&self) -> Compatibility {
        self.callers
    }

    /// Whether a reader written against `before` can read what `after` produces.
    pub fn readers(&self) -> Compatibility {
        self.readers
    }

    /// Whether `after` can read what `before` wrote.
    pub fn history(&self) -> Compatibility {
        self.history
    }

    /// One dimension's answer.
    pub fn dimension(&self, dimension: Dimension) -> Compatibility {
        match dimension {
            Dimension::Callers => self.callers,
            Dimension::Readers => self.readers,
            Dimension::History => self.history,
        }
    }

    /// Where the changed type is used, for a type change; `None` for every other family.
    pub fn uses(&self) -> Option<&BTreeSet<TypeUse>> {
        self.uses.as_ref()
    }

    /// The worst answer among `dimensions`.
    pub fn worst_of(&self, dimensions: &BTreeSet<Dimension>) -> Compatibility {
        dimensions
            .iter()
            .map(|dimension| self.dimension(*dimension))
            .max()
            .unwrap_or(Compatibility::Compatible)
    }

    /// The answers in one clause: `breaking for callers, history` or `compatible`.
    pub fn describe(&self) -> String {
        let at = |level: Compatibility| {
            Dimension::ALL
                .into_iter()
                .filter(|dimension| self.dimension(*dimension) == level)
                .map(Dimension::written)
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self.verdict {
            Compatibility::Compatible => "compatible".to_owned(),
            Compatibility::Breaking if self.unknowns() => format!(
                "breaking for {}; unknown for {}",
                at(Compatibility::Breaking),
                at(Compatibility::Unknown)
            ),
            level => format!("{level} for {}", at(level)),
        }
    }

    fn unknowns(&self) -> bool {
        Dimension::ALL
            .into_iter()
            .any(|dimension| self.dimension(dimension) == Compatibility::Unknown)
    }
}

impl RawChangeCompatibility {
    /// Whether this is what `change` derives from the uses the document claims.
    ///
    /// # Errors
    /// Every way it is not, accumulated, located under `location`.
    pub fn check(&self, change: &SemanticChange, location: &str) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let is_type = matches!(change, SemanticChange::Type { .. });
        if is_type != self.uses.is_some() {
            errors.push(ValidationError::new(
                ValidationCode::ConflictingDeclaration,
                format!("{location}.uses"),
                if is_type {
                    "a type change records where the type is used".to_owned()
                } else {
                    "only a type change records where a type is used".to_owned()
                },
            ));
            return Err(errors);
        }
        if let Some(shapes) = self.shapes {
            let bearing = shape_bearing(change, self.uses.as_ref().unwrap_or(&BTreeSet::new()));
            if !bearing || !shapes.disjoint() {
                errors.push(ValidationError::new(
                    ValidationCode::ConflictingDeclaration,
                    format!("{location}.shapes"),
                    if bearing {
                        format!(
                            "`{}` records the shapes {} and {}, which share a wire form; only \
                             shapes that do not are recorded",
                            change.id(),
                            shapes.before,
                            shapes.after
                        )
                    } else {
                        "only an input type change, or a kind, representation, member or payload \
                         change of a type with an input use, records the shapes it moved between"
                            .to_owned()
                    },
                ));
                return Err(errors);
            }
        }
        if let Some(narrows) = self.narrows {
            if !narrows.fits(change) {
                errors.push(ValidationError::new(
                    ValidationCode::ConflictingDeclaration,
                    format!("{location}.narrows"),
                    format!(
                        "`{}` records the narrowing `{narrows}`, which only an added refusal \
                         (`refusal-added`), an added input whose type is not `Optional<…>` \
                         (`required-input`) or a changed outcome condition (`refusal-widened`) \
                         records",
                        change.id()
                    ),
                ));
                return Err(errors);
            }
        }
        let derived = ChangeCompatibility::derive_narrowed(
            change,
            &self.uses.clone().unwrap_or_default(),
            self.shapes,
            self.narrows,
        );
        let written = [
            ("verdict", self.verdict, derived.verdict),
            ("callers", self.callers, derived.callers),
            ("readers", self.readers, derived.readers),
            ("history", self.history, derived.history),
        ];
        for (field, claimed, derives) in written {
            if claimed != derives {
                errors.push(
                    ValidationError::new(
                        ValidationCode::ConflictingDeclaration,
                        format!("{location}.{field}"),
                        format!(
                            "the document calls `{}` {claimed} for {field} and its own content \
                             derives {derives}",
                            change.id()
                        ),
                    )
                    .with_hint(
                        "a classification is derived, not declared; regenerate the delta rather \
                         than editing it",
                    ),
                );
            }
        }
        errors.into_result(())
    }

    /// The validated classification, once [`Self::check`] has passed.
    pub(crate) fn admitted(self) -> ChangeCompatibility {
        ChangeCompatibility {
            verdict: self.verdict,
            callers: self.callers,
            readers: self.readers,
            history: self.history,
            uses: self.uses,
            shapes: self.shapes,
            narrows: self.narrows,
        }
    }
}

/// Whether `change` can move the wire form of something a caller sends: a command input field's
/// type, or, where the type has an input use, a declared type's kind, a newtype's representation,
/// a struct member's type or a union variant's payload.
fn shape_bearing(change: &SemanticChange, uses: &BTreeSet<TypeUse>) -> bool {
    match change {
        SemanticChange::Command {
            changed: CommandChange::InputTypeChanged { .. },
            ..
        } => true,
        SemanticChange::Type { changed, .. } => {
            uses.contains(&TypeUse::Input)
                && matches!(
                    changed,
                    TypeChange::KindChanged { .. }
                        | TypeChange::RepresentationChanged { .. }
                        | TypeChange::FieldTypeChanged { .. }
                        | TypeChange::VariantTypeChanged { .. }
                )
        }
        _ => false,
    }
}

/// Callers, readers, history — in that order.
type Dimensions = [Compatibility; 3];

use Compatibility::{Breaking as B, Compatible as C, Unknown as U};

/// The three answers for one change.
fn dimensions(change: &SemanticChange, uses: &BTreeSet<TypeUse>) -> Dimensions {
    if documentation_only(change) {
        return [C, C, C];
    }
    match change {
        SemanticChange::System { .. } | SemanticChange::Binding { .. } => [U, U, U],
        // A domain arriving adds a namespace and breaks nobody. One going away takes its wire name
        // from every surface a caller or a reader addresses through it; what it stored is named by
        // each removed entity and event, each breaking history on its own (beyond10x/ess#469).
        SemanticChange::Domain { changed, .. } => match changed {
            // A domain's display name and summary are documentation, answered above.
            DomainChange::Added
            | DomainChange::DisplayNameChanged { .. }
            | DomainChange::SummaryChanged { .. } => [C, C, C],
            DomainChange::Removed => [B, B, C],
        },
        SemanticChange::Type { changed, .. } => type_dimensions(changed, change.relation(), uses),
        SemanticChange::Actor { changed, .. } => match changed {
            // An actor that becomes the system (ess/27, beyond10x/ess#542) can no longer be sent
            // as a caller of what it is granted, as a grant removed; one that stops being the
            // system can again, as a grant added.
            ActorChange::Added
            | ActorChange::GrantAdded { .. }
            | ActorChange::SystemChanged { after: false, .. } => [C, C, C],
            ActorChange::Removed
            | ActorChange::GrantRemoved { .. }
            | ActorChange::SystemChanged { after: true, .. } => [B, C, C],
            _ => [U, C, C],
        },
        SemanticChange::Command { changed, .. } => match changed {
            // How soon the system claims to take its own step (ess/27, beyond10x/ess#542): no
            // caller sends it, no reader's shape moves, and nothing stored reads it.
            CommandChange::Added | CommandChange::AwaitWithinChanged { .. } => [C, C, C],
            CommandChange::Removed => [B, C, C],
            // A refusal that now changes its row, or no longer does (ess/22, beyond10x/ess#197):
            // a caller retrying after it and a reader of the row meet a different state; nothing
            // stored changes shape.
            CommandChange::OutcomeCompensatesChanged { .. } => [B, B, C],
            // A response opened (`ess/24`) may now carry a field a reader written against the
            // closed one refuses; closed again, it carries only what every such reader admitted.
            // A caller sends nothing to it, and nothing stored reads it.
            CommandChange::ResponseUndeclaredFieldsChanged { after, .. } => {
                if after.is_ignored() {
                    [C, B, C]
                } else {
                    [C, C, C]
                }
            }
            _ => [U, U, C],
        },
        SemanticChange::Event { changed, .. } => match changed {
            EventChange::Added => [C, C, C],
            EventChange::Removed => [C, C, B],
            _ => [C, U, U],
        },
        SemanticChange::Error { changed, .. } => match changed {
            ErrorChange::Added | ErrorChange::Removed => [C, C, C],
            _ => [C, U, C],
        },
        SemanticChange::View { changed, .. } => match changed {
            ViewChange::Added => [C, C, C],
            // `AbsentChanged`: a read of an unknown identity answers a different row, or a row
            // where it answered none (`absent:`, ess/25): a reader written against the old answer
            // meets the new one. Nothing is sent to a view, and nothing stored changes.
            // `FieldSourceChanged`: a field reads another row's value, or its source's own where it
            // read through a reference (ess/28, beyond10x/ess#564): a reader meets other values.
            ViewChange::Removed
            | ViewChange::AbsentChanged { .. }
            | ViewChange::FieldSourceChanged { .. } => [C, B, C],
            _ => [U, U, C],
        },
        SemanticChange::Entity { changed, .. } => match changed {
            EntityChange::Added => [C, C, C],
            EntityChange::Removed => [C, C, B],
            _ => [U, U, U],
        },
        SemanticChange::Component { changed, .. } => match changed {
            ComponentChange::Added => [C, C, C],
            _ => [U, U, C],
        },
    }
}

/// A type change, read through the roles the type plays.
///
/// A widening hands readers a value they have never seen and costs callers and history nothing; a
/// narrowing refuses a value callers may still send and history may still hold, and costs readers
/// nothing. A change with no direction is unknown wherever the type is used.
fn type_dimensions(
    changed: &TypeChange,
    relation: SemanticRelation,
    uses: &BTreeSet<TypeUse>,
) -> Dimensions {
    if matches!(changed, TypeChange::Added | TypeChange::Removed) {
        return [C, C, C];
    }
    let [input, output, stored] = unit_variant_dimensions(changed)
        .or_else(|| admits_the_same_values(changed).then_some([C, C, C]))
        .unwrap_or(match relation {
            SemanticRelation::Expanded => [C, B, C],
            SemanticRelation::Narrowed => [B, C, B],
            SemanticRelation::Changed => [U, U, U],
        });
    let at = |used: TypeUse, answer: Compatibility| if uses.contains(&used) { answer } else { C };
    // A use the classifier cannot place is a question the model does not answer: never better
    // than unknown, in any dimension.
    let floor = if uses.contains(&TypeUse::Unmodelled) {
        U
    } else {
        C
    };
    [
        at(TypeUse::Input, input).max(floor),
        at(TypeUse::Output, output).max(floor),
        at(TypeUse::Stored, stored).max(floor),
    ]
}

/// Callers, readers and history for a union variant that gained or lost its payload (ess/22,
/// beyond10x/ess#418), or `None` for any other change.
///
/// A required payload changes every value of the variant in both directions — `{"kind": "Open"}`
/// against `{"kind": "Open", "value": …}` — so neither revision reads what the other writes:
/// breaking wherever the union is used. An `Optional<…>` payload is read without its content
/// member, so the tag alone stays a value of it: gaining one widens the variant, as `expanded`
/// does, and losing one narrows it.
fn unit_variant_dimensions(changed: &TypeChange) -> Option<Dimensions> {
    let TypeChange::VariantTypeChanged { before, after, .. } = changed else {
        return None;
    };
    let unit = |side: &str| side == crate::change::UNIT_PAYLOAD;
    let optional = |side: &str| side.starts_with("Optional<");
    match (before.as_str(), after.as_str()) {
        (was, is) if unit(was) && optional(is) => Some([C, B, C]),
        (was, is) if optional(was) && unit(is) => Some([B, C, B]),
        (was, is) if unit(was) || unit(is) => Some([B, B, B]),
        _ => None,
    }
}

/// Whether `changed` is a newtype rewrapped onto a chain that admits exactly the values it admitted
/// (`ess-diff/25`): written as the same type, it is sent, read and stored as before.
fn admits_the_same_values(changed: &TypeChange) -> bool {
    matches!(
        changed,
        TypeChange::RepresentationChanged {
            admits: Some(admits),
            ..
        } if admits.order() == crate::admits::ValueOrder::Same
    )
}

/// A change to a display name, a summary or an example, which no caller, reader or stored value
/// depends on.
fn documentation_only(change: &SemanticChange) -> bool {
    match change {
        SemanticChange::Domain { changed, .. } => changed.is_naming(),
        SemanticChange::System { changed, .. } => {
            matches!(changed, SystemChange::SummaryChanged { .. })
        }
        SemanticChange::Type { changed, .. } => matches!(
            changed,
            TypeChange::DisplayNameChanged { .. }
                | TypeChange::SummaryChanged { .. }
                | TypeChange::FieldDisplayNameChanged { .. }
                | TypeChange::FieldSummaryChanged { .. }
                | TypeChange::VariantDisplayNameChanged { .. }
                | TypeChange::VariantSummaryChanged { .. }
        ),
        SemanticChange::Entity { changed, .. } => matches!(
            changed,
            EntityChange::IdentityDisplayNameChanged { .. }
                | EntityChange::IdentitySummaryChanged { .. }
                | EntityChange::FieldDisplayNameChanged { .. }
                | EntityChange::FieldSummaryChanged { .. }
                | EntityChange::TransitionSummaryChanged { .. }
                | EntityChange::DisplayNameChanged { .. }
                | EntityChange::SummaryChanged { .. }
        ),
        SemanticChange::Command { changed, .. } => matches!(
            changed,
            CommandChange::InputExampleChanged { .. }
                | CommandChange::InputDisplayNameChanged { .. }
                | CommandChange::InputSummaryChanged { .. }
                | CommandChange::OutcomeSummaryChanged { .. }
                | CommandChange::DisplayNameChanged { .. }
                | CommandChange::SummaryChanged { .. }
        ),
        SemanticChange::Event { changed, .. } => matches!(
            changed,
            EventChange::FieldDisplayNameChanged { .. }
                | EventChange::FieldSummaryChanged { .. }
                | EventChange::DisplayNameChanged { .. }
                | EventChange::SummaryChanged { .. }
        ),
        SemanticChange::Error { changed, .. } => matches!(
            changed,
            ErrorChange::DisplayNameChanged { .. }
                | ErrorChange::NamingSummaryChanged { .. }
                | ErrorChange::FieldDisplayNameChanged { .. }
                | ErrorChange::FieldSummaryChanged { .. }
                | ErrorChange::SummaryChanged { .. }
        ),
        SemanticChange::View { changed, .. } => matches!(
            changed,
            ViewChange::FieldDisplayNameChanged { .. }
                | ViewChange::FieldSummaryChanged { .. }
                | ViewChange::DisplayNameChanged { .. }
                | ViewChange::SummaryChanged { .. }
        ),
        SemanticChange::Actor { changed, .. } => matches!(
            changed,
            ActorChange::DisplayNameChanged { .. } | ActorChange::SummaryChanged { .. }
        ),
        SemanticChange::Component { changed, .. } => matches!(
            changed,
            ComponentChange::DisplayNameChanged { .. } | ComponentChange::SummaryChanged { .. }
        ),
        SemanticChange::Binding { changed, .. } => matches!(
            changed,
            BindingChange::DisplayNameChanged { .. }
                | BindingChange::SummaryChanged { .. }
                | BindingChange::ContextFieldDisplayChanged { .. }
                | BindingChange::ContextFieldSummaryChanged { .. }
        ),
    }
}

/// Where each declared type is used, across both revisions.
pub(crate) struct UseIndex<'a> {
    revisions: [(&'a EssIr, SemanticDependencyGraph, Residual); 2],
}

impl<'a> UseIndex<'a> {
    /// The index over two revisions.
    pub(crate) fn new(before: &'a EssIr, after: &'a EssIr) -> Self {
        Self {
            revisions: [
                (
                    before,
                    SemanticDependencyGraph::of(before),
                    Residual::of(before),
                ),
                (
                    after,
                    SemanticDependencyGraph::of(after),
                    Residual::of(after),
                ),
            ],
        }
    }

    /// Every role `subject` plays in either revision, directly or nested in another type.
    pub(crate) fn uses(&self, subject: &DeclaredTypeRef) -> BTreeSet<TypeUse> {
        let mut uses = BTreeSet::new();
        for (ir, graph, residual) in &self.revisions {
            uses.extend(uses_in(ir, graph, residual, subject));
        }
        uses
    }

    /// The shapes input `field` of `command` has in the two revisions, or `None` when either side
    /// does not declare it or has no single shape (`Json`).
    pub(crate) fn input_shapes(
        &self,
        command: &ess_domain::name::QualifiedName,
        field: &str,
    ) -> Option<InputShapes> {
        let [before, after] = self.revisions.each_ref().map(|(ir, _, _)| {
            let declared = ir.commands().get(command)?;
            let input = declared.input.iter().find(|input| input.name == field)?;
            shape_of(ir, &input.type_ref, 0)
        });
        Some(InputShapes {
            before: before?,
            after: after?,
        })
    }

    /// How `changed`, a change to command `command`, narrows what a caller may send, or `None`
    /// where it does not or where that is not decided here.
    ///
    /// - An added input whose type is not `Optional`, read through newtypes, is a required input.
    /// - An added outcome is an added refusal, and a changed condition a widened refusal, where the
    ///   outcome reports an error in the later revision and
    ///   [`satisfiable_by_declared_values`](ess_conformance::mutate::satisfiable_by_declared_values)
    ///   finds an input a caller of the earlier revision can send that the earlier revision
    ///   accepted — no refusal of it takes the input, an accepting outcome does — and that the
    ///   later revision answers with this refusal ([`refuses_more`]). An input the earlier
    ///   revision already refused, by any refusal under any name, does not count. Anything that
    ///   check leaves undecided stays `None` — a guard over an input the earlier revision does not
    ///   declare, any outcome of the earlier revision or before this one that is not a plain
    ///   `when:` or `otherwise` branch (`unknown_instance:`, `when_subject:` …) — and so does a
    ///   guard that only narrowed. The check still tries a text or number literal a type
    ///   invariant refuses, so it can call a refusal narrowing where no admitted input moved.
    pub(crate) fn narrowing(
        &self,
        command: &ess_domain::name::QualifiedName,
        changed: &CommandChange,
    ) -> Option<Narrowing> {
        let [(before, _, _), (after, _, _)] = &self.revisions;
        let is = after.commands().get(command)?;
        match changed {
            CommandChange::OutcomeAdded { outcome } => {
                let was = before.commands().get(command)?;
                refuses_more(before, was, is, outcome).then_some(Narrowing::RefusalAdded)
            }
            CommandChange::InputAdded { field, .. } => {
                let input = is.input.iter().find(|input| &input.name == field)?;
                (!optional_on_wire(after, &input.type_ref, 0)).then_some(Narrowing::RequiredInput)
            }
            CommandChange::OutcomeConditionChanged { outcome, .. } => {
                let was = before.commands().get(command)?;
                refuses_more(before, was, is, outcome).then_some(Narrowing::RefusalWidened)
            }
            _ => None,
        }
    }

    /// The shapes of what `changed` moved in type `subject` — the type itself for a kind or
    /// representation change, the member for a field type change, the payload for a variant type
    /// change — or `None` for any other change, or when either side has no single shape.
    pub(crate) fn type_shapes(
        &self,
        subject: &DeclaredTypeRef,
        changed: &TypeChange,
    ) -> Option<InputShapes> {
        use ess_compiler::ir::{ResolvedBody, ResolvedTypeRef};

        let [before, after] = self.revisions.each_ref().map(|(ir, _, _)| {
            let body = &ir.types().get(subject.name())?.body;
            match changed {
                TypeChange::KindChanged { .. } | TypeChange::RepresentationChanged { .. } => {
                    body_shape(ir, body, 0)
                }
                TypeChange::FieldTypeChanged { field, .. } => match body {
                    ResolvedBody::Struct { fields, .. } => {
                        let member = fields.iter().find(|member| &member.name == field)?;
                        shape_of(ir, &member.type_ref, 0)
                    }
                    _ => None,
                },
                TypeChange::VariantTypeChanged { variant, .. } => match body {
                    ResolvedBody::Union { variants, .. } => {
                        let payload: &ResolvedTypeRef = variants.get(variant)?.as_ref()?;
                        shape_of(ir, payload, 0)
                    }
                    _ => None,
                },
                _ => None,
            }
        });
        Some(InputShapes {
            before: before?,
            after: after?,
        })
    }
}

/// The wire form of `type_ref` in `ir`: through `Optional`, which adds `null` to a form and keeps
/// it, and through every newtype, which is written as what it wraps.
///
/// `None` for `Json`, which accepts every form, and past [`MAX_TYPE_DEPTH`] newtype layers, which a
/// compiled model never reaches.
///
/// [`MAX_TYPE_DEPTH`]: ess_domain::types::MAX_TYPE_DEPTH
fn shape_of(
    ir: &EssIr,
    type_ref: &ess_compiler::ir::ResolvedTypeRef,
    depth: usize,
) -> Option<InputShape> {
    use ess_compiler::ir::ResolvedTypeRef;
    use ess_domain::types::Primitive;

    if depth > ess_domain::types::MAX_TYPE_DEPTH {
        return None;
    }
    match type_ref {
        ResolvedTypeRef::Primitive {
            name: Primitive::Json,
        } => None,
        ResolvedTypeRef::Primitive { .. } => Some(InputShape::Scalar),
        ResolvedTypeRef::Optional { of } => shape_of(ir, of, depth + 1),
        ResolvedTypeRef::List { .. } => Some(InputShape::List),
        ResolvedTypeRef::Map { .. } => Some(InputShape::Map),
        // Through the name and this IR's own map, never a handle accessor: the handle is read in
        // the revision that minted it here, but the map holds that true for any caller.
        ResolvedTypeRef::Declared { name } => {
            body_shape(ir, &ir.types().get(name.name())?.body, depth)
        }
    }
}

/// Whether a caller may leave a field of this type out: it is `Optional`, directly or through
/// newtypes in `ir`.
fn optional_on_wire(
    ir: &EssIr,
    type_ref: &ess_compiler::ir::ResolvedTypeRef,
    depth: usize,
) -> bool {
    use ess_compiler::ir::{ResolvedBody, ResolvedTypeRef};

    if depth > ess_domain::types::MAX_TYPE_DEPTH {
        return true;
    }
    match type_ref {
        ResolvedTypeRef::Optional { .. } => true,
        // Through the name and this IR's own map, never a handle accessor.
        ResolvedTypeRef::Declared { name } => {
            match ir.types().get(name.name()).map(|it| &it.body) {
                Some(ResolvedBody::Newtype { of, .. }) => optional_on_wire(ir, of, depth + 1),
                Some(_) => false,
                // Not found is not decided: read as optional, which keeps the earlier answer.
                None => true,
            }
        }
        ResolvedTypeRef::Primitive { .. }
        | ResolvedTypeRef::List { .. }
        | ResolvedTypeRef::Map { .. } => false,
    }
}

/// Whether outcome `outcome` of command `is` refuses, in the later revision, an input that a
/// caller of the earlier revision's `was` (in `before`) could send and had accepted there; see
/// [`UseIndex::narrowing`].
///
/// The witness is an input the later revision answers with `outcome` — its guard holds and no
/// outcome declared before it does — that the earlier revision accepted: no refusal of `was`
/// takes it, wherever declared, and some accepting outcome does (an `otherwise` one takes every
/// input). `false` wherever one of those guards is not a plain input guard (`when:`), so nothing
/// that depends on stored state is decided here.
fn refuses_more(
    before: &EssIr,
    was: &ess_compiler::ir::ResolvedCommand,
    is: &ess_compiler::ir::ResolvedCommand,
    outcome: &str,
) -> bool {
    use ess_compiler::ir::{ResolvedCondition, ResolvedOutcome};
    use ess_primitives::predicate::Predicate;

    /// The plain input guard of `outcome`, or `None` where it has none.
    fn when(outcome: &ResolvedOutcome) -> Option<&Predicate> {
        match &outcome.condition {
            ResolvedCondition::When { predicate } => Some(predicate),
            _ => None,
        }
    }

    let Some(at) = is
        .outcomes
        .iter()
        .position(|it| it.name.as_str() == outcome)
    else {
        return false;
    };
    if is.outcomes[at].error.is_none() {
        return false;
    }
    let not = |guard: &Predicate| Predicate::Not(Box::new(guard.clone()));
    let mut region = Vec::new();
    // Answered by `outcome` in the later revision.
    for (index, later) in is.outcomes[..=at].iter().enumerate() {
        let Some(guard) = when(later) else {
            return false;
        };
        region.push(if index == at {
            guard.clone()
        } else {
            not(guard)
        });
    }
    // Accepted by the earlier revision: refused by none of its refusals, taken by an accepting
    // outcome. An input every refusal lets through is answered by the first accepting outcome
    // that takes it, whatever the declaration order.
    let mut accepting = Vec::new();
    for earlier in &was.outcomes {
        match (&earlier.condition, earlier.error.is_some()) {
            (ResolvedCondition::When { predicate }, true) => region.push(not(predicate)),
            (ResolvedCondition::When { predicate }, false) => accepting.push(predicate.clone()),
            (ResolvedCondition::Otherwise, false) => accepting.push(Predicate::Always),
            _ => return false,
        }
    }
    region.push(Predicate::Any(accepting));
    ess_conformance::mutate::satisfiable_by_declared_values(before, was, &Predicate::All(region))
        == Some(true)
}

/// The wire form of a declared type's body in `ir`, as [`shape_of`] reads it.
fn body_shape(
    ir: &EssIr,
    body: &ess_compiler::ir::ResolvedBody,
    depth: usize,
) -> Option<InputShape> {
    use ess_compiler::ir::ResolvedBody;

    match body {
        ResolvedBody::Newtype { of, .. } => shape_of(ir, of, depth + 1),
        ResolvedBody::Struct { .. } | ResolvedBody::Union { .. } => Some(InputShape::Record),
        ResolvedBody::Enum { .. } => Some(InputShape::Scalar),
    }
}

/// The roles `subject` plays in one revision.
///
/// The closure backwards from a type reaches every type that holds it — a type is only ever the
/// dependent of another type's `wraps`, `has a field of type` or `has a variant carrying` edge,
/// or of its own domain, which nothing reaches — so the declared types it collects are exactly the
/// containers. Each container's direct dependents then say the role.
fn uses_in(
    ir: &EssIr,
    graph: &SemanticDependencyGraph,
    residual: &Residual,
    subject: &DeclaredTypeRef,
) -> BTreeSet<TypeUse> {
    let reach = graph.closure(&subject.clone().into());
    let containers: BTreeSet<&EssSemanticRef> = reach
        .constructs()
        .filter(|construct| matches!(construct, EssSemanticRef::Type { .. }))
        .collect();
    let names: BTreeSet<_> = containers
        .iter()
        .filter_map(|construct| match construct {
            EssSemanticRef::Type { name } => Some(name.name().clone()),
            _ => None,
        })
        .collect();

    let mut uses = BTreeSet::new();
    for container in &containers {
        for edge in graph.dependents_of(container) {
            match (&edge.dependent, edge.relation) {
                (EssSemanticRef::Command { name }, DependencyRelation::FieldType) => {
                    let Some(command) = ir.commands().get(name.name()) else {
                        continue;
                    };
                    let reaches = |fields: &[ess_compiler::ir::ResolvedField]| {
                        fields.iter().any(|field| {
                            field
                                .type_ref
                                .named_leaves()
                                .into_iter()
                                .any(|leaf| names.contains(leaf.name()))
                        })
                    };
                    if reaches(&command.input) {
                        uses.insert(TypeUse::Input);
                    }
                    if reaches(&command.response) {
                        uses.insert(TypeUse::Output);
                    }
                }
                (EssSemanticRef::Event { .. }, DependencyRelation::FieldType) => {
                    uses.insert(TypeUse::Output);
                    uses.insert(TypeUse::Stored);
                }
                (EssSemanticRef::Error { .. }, DependencyRelation::FieldType)
                | (
                    EssSemanticRef::View { .. },
                    DependencyRelation::FieldType | DependencyRelation::RowShape,
                ) => {
                    uses.insert(TypeUse::Output);
                }
                (EssSemanticRef::View { .. }, DependencyRelation::ParameterType) => {
                    uses.insert(TypeUse::Input);
                }
                (
                    EssSemanticRef::Entity { .. },
                    DependencyRelation::FieldType | DependencyRelation::StateType,
                ) => {
                    uses.insert(TypeUse::Stored);
                }
                // Not dropped: every edge is minted from IR content, and `Residual` reads all of
                // that content except the places this match reads. A binding's `maps`, for one, is
                // a host or channel input there, or unmodelled.
                _ => {}
            }
        }
    }
    uses.extend(residual.uses(&names));
    uses
}

/// The IR content [`uses_in`]'s graph match does not read, for the fail-closed half of the walk.
///
/// The graph says where a type sits in commands, events, errors, views and entities. Everything
/// else in the serialized model is split two ways: values a party outside the system supplies — a
/// component's `settings:`, an external channel's delivery context, a periodic host's context and
/// read fields — which are an [`TypeUse::Input`], and the rest, where any mention of the type is a
/// [`TypeUse::Unmodelled`] use. The same serialize-and-strip shape the residual comparison in
/// `diff.rs` uses, for the same reason: a field the model gains later is visible by default.
pub(crate) struct Residual {
    supplied: Vec<serde_json::Value>,
    rest: serde_json::Value,
}

/// Declaration families, and the members of each whose type uses the graph match reads.
const MODELLED: [(&str, &[&str]); 9] = [
    // A type body is containment, which the closure follows.
    ("types", &["body"]),
    ("entities", &["identity", "fields", "state_type"]),
    ("commands", &["input", "response"]),
    ("events", &["fields"]),
    ("errors", &["fields"]),
    ("views", &["fields", "params", "shape"]),
    ("actors", &[]),
    ("bindings", &[]),
    ("components", &[]),
];

impl Residual {
    /// Splits one compiled model.
    pub(crate) fn of(ir: &EssIr) -> Self {
        let mut rest = serde_json::to_value(ir).expect("the canonical IR serializes");
        let mut supplied = Vec::new();
        for (family, modelled) in MODELLED {
            let Some(declarations) = rest
                .get_mut(family)
                .and_then(serde_json::Value::as_object_mut)
            else {
                continue;
            };
            for declaration in declarations.values_mut() {
                let Some(object) = declaration.as_object_mut() else {
                    continue;
                };
                object.remove("name");
                for key in modelled {
                    object.remove(*key);
                }
                match family {
                    // An outcome reads and writes fields; each `type_ref` in it restates the type
                    // of an input, event, error, response or entity field read above.
                    "commands" => {
                        if let Some(outcomes) = object.get_mut("outcomes") {
                            remove_everywhere(outcomes, "type_ref");
                        }
                    }
                    "components" => supplied.extend(object.remove("settings")),
                    "bindings" => {
                        supplied.extend(object.remove("context"));
                        if let Some(periodic) = object
                            .get_mut("periodic")
                            .and_then(serde_json::Value::as_object_mut)
                        {
                            supplied.extend(periodic.remove("context"));
                            supplied.extend(periodic.remove("read"));
                            if let Some(host) = periodic
                                .get_mut("host")
                                .and_then(serde_json::Value::as_object_mut)
                            {
                                supplied.extend(host.remove("context_fields"));
                                supplied.extend(host.remove("read_fields"));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        // Domain membership declares a type; it does not use one.
        if let Some(domains) = rest
            .get_mut("domains")
            .and_then(serde_json::Value::as_object_mut)
        {
            for domain in domains.values_mut() {
                if let Some(domain) = domain.as_object_mut() {
                    domain.remove("types");
                }
            }
        }
        // Which structs ignore undeclared fields (`ess/24`), and which may be written as one field
        // alone (`ess/27`), is a property of each, not a use.
        if let Some(model) = rest.as_object_mut() {
            model.remove("undeclared_fields_ignored");
            model.remove("shorthands");
        }
        // A payload or mapping target type restates the event, error or command-input field it
        // fills, each of which is read above.
        remove_everywhere(&mut rest, "target_type");
        Self { supplied, rest }
    }

    /// The uses outside the graph match of any of `names` — a type and every type holding it.
    fn uses(&self, names: &BTreeSet<ess_domain::name::QualifiedName>) -> BTreeSet<TypeUse> {
        let names: Vec<String> = names.iter().map(ToString::to_string).collect();
        let mut uses = BTreeSet::new();
        if self.supplied.iter().any(|value| mentions(value, &names)) {
            uses.insert(TypeUse::Input);
        }
        // Declaration keys are the declarations' own names, not uses: read below the key.
        let unmodelled = match &self.rest {
            serde_json::Value::Object(model) => model.iter().any(|(family, value)| {
                let declarations = MODELLED.iter().any(|(name, _)| name == family);
                match value {
                    serde_json::Value::Object(map) if declarations => {
                        map.values().any(|value| mentions(value, &names))
                    }
                    other => mentions(other, &names),
                }
            }),
            other => mentions(other, &names),
        };
        if unmodelled {
            uses.insert(TypeUse::Unmodelled);
        }
        uses
    }
}

fn remove_everywhere(value: &mut serde_json::Value, key: &str) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove(key);
            map.values_mut()
                .for_each(|value| remove_everywhere(value, key));
        }
        serde_json::Value::Array(items) => items
            .iter_mut()
            .for_each(|value| remove_everywhere(value, key)),
        _ => {}
    }
}

/// Whether any key or string in `value` names one of `names` — whole, or inside a written type
/// such as `List<demo.calls.Channel>`, never as the prefix of a longer name.
fn mentions(value: &serde_json::Value, names: &[String]) -> bool {
    match value {
        serde_json::Value::String(text) => names.iter().any(|name| names_in(text, name)),
        serde_json::Value::Array(items) => items.iter().any(|item| mentions(item, names)),
        serde_json::Value::Object(map) => map.iter().any(|(key, value)| {
            names.iter().any(|name| names_in(key, name)) || mentions(value, names)
        }),
        _ => false,
    }
}

fn names_in(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '.' || c == '_' || c == '-';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

/// What a [`Gate`] fails on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FailOn {
    /// A change that is breaking in a considered dimension.
    Breaking,
    /// A change that is breaking or unknown in a considered dimension.
    BreakingOrUnknown,
}

impl FailOn {
    /// The least severe answer that fails.
    const fn threshold(self) -> Compatibility {
        match self {
            Self::Breaking => Compatibility::Breaking,
            Self::BreakingOrUnknown => Compatibility::Unknown,
        }
    }
}

/// A compatibility gate over a classified delta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    fail_on: FailOn,
    dimensions: BTreeSet<Dimension>,
}

impl Gate {
    /// A gate failing on `fail_on` in every dimension.
    pub fn new(fail_on: FailOn) -> Self {
        Self {
            fail_on,
            dimensions: Dimension::ALL.into_iter().collect(),
        }
    }

    /// The same gate, considering only `dimensions`.
    #[must_use]
    pub fn dimensions(mut self, dimensions: impl IntoIterator<Item = Dimension>) -> Self {
        self.dimensions = dimensions.into_iter().collect();
        self
    }

    /// Judges `delta`, excusing every change `acknowledged` names.
    ///
    /// # Errors
    /// [`GateRefusal::Unclassified`] when `delta` carries no classification.
    pub fn judge(
        &self,
        delta: &EssDelta,
        acknowledged: Option<&Acknowledgements>,
    ) -> Result<GateOutcome, GateRefusal> {
        let classifications = delta.compatibility().ok_or(GateRefusal::Unclassified)?;
        let mut outcome = GateOutcome {
            failing: Vec::new(),
            acknowledged: Vec::new(),
        };
        for (change, compatibility) in delta.changes().iter().zip(classifications) {
            if compatibility.worst_of(&self.dimensions) < self.fail_on.threshold() {
                continue;
            }
            let id = change.id();
            if acknowledged.is_some_and(|acknowledged| acknowledged.ids.contains(&id)) {
                outcome.acknowledged.push(id);
            } else {
                outcome.failing.push(id);
            }
        }
        Ok(outcome)
    }
}

/// What a [`Gate`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateOutcome {
    failing: Vec<ChangeId>,
    acknowledged: Vec<ChangeId>,
}

impl GateOutcome {
    /// `true` when no change fails.
    pub fn passed(&self) -> bool {
        self.failing.is_empty()
    }

    /// The changes that fail, in canonical order.
    pub fn failing(&self) -> &[ChangeId] {
        &self.failing
    }

    /// The changes that would fail and are acknowledged, in canonical order.
    pub fn acknowledged(&self) -> &[ChangeId] {
        &self.acknowledged
    }
}

/// Why a [`Gate`] cannot judge a delta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateRefusal {
    /// The delta carries no classification; produce it with [`crate::classified`].
    Unclassified,
}

impl fmt::Display for GateRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unclassified => f.write_str(
                "the delta carries no compatibility classification, so there is nothing to gate on",
            ),
        }
    }
}

impl std::error::Error for GateRefusal {}

/// An acknowledgements document as it is written.
///
/// ```json
/// {
///   "format": "ess-diff-acknowledgements/1",
///   "before": "<spec digest of --from>",
///   "after": "<spec digest of --to>",
///   "acknowledged": ["type/demo.calls.Channel/variant-removed/Chat"]
/// }
/// ```
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawAcknowledgements {
    /// `ess-diff-acknowledgements/1`.
    pub format: String,
    /// The `before` digest of the delta it acknowledges.
    pub before: SpecDigest,
    /// The `after` digest of the delta it acknowledges.
    pub after: SpecDigest,
    /// Change ids that are allowed to fail the gate.
    pub acknowledged: Vec<String>,
}

/// Change ids allowed past a [`Gate`], bound to the one pair of revisions they were written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acknowledgements {
    ids: BTreeSet<ChangeId>,
}

impl Acknowledgements {
    /// The one format this build reads.
    pub const FORMAT: &'static str = "ess-diff-acknowledgements/1";

    /// Admits `raw` for `delta`.
    ///
    /// # Errors
    /// Every way `raw` does not acknowledge changes of `delta`, accumulated: another format,
    /// another pair of revisions, an id the delta does not hold, an id twice.
    pub fn admit(raw: &RawAcknowledgements, delta: &EssDelta) -> Result<Self, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if raw.format != Self::FORMAT {
            errors.push(ValidationError::new(
                ValidationCode::UnsupportedFormatVersion,
                "acknowledgements.format",
                format!(
                    "this build reads `{}`, and the document is written in `{}`",
                    Self::FORMAT,
                    raw.format
                ),
            ));
        }
        for (side, written, compared) in [
            ("before", &raw.before, &delta.before.spec_digest),
            ("after", &raw.after, &delta.after.spec_digest),
        ] {
            if written != compared {
                errors.push(
                    ValidationError::new(
                        ValidationCode::ConflictingDeclaration,
                        format!("acknowledgements.{side}"),
                        format!(
                            "the acknowledgements are for `{side}` {written}, and this comparison's \
                             `{side}` is {compared}"
                        ),
                    )
                    .with_hint(
                        "an acknowledgement holds for the exact pair it was reviewed against; \
                         review the new delta and write its digests",
                    ),
                );
            }
        }
        let mut ids = BTreeSet::new();
        for (index, written) in raw.acknowledged.iter().enumerate() {
            let Some(change) = delta
                .changes()
                .iter()
                .find(|change| change.id().to_string() == *written)
            else {
                errors.push(ValidationError::new(
                    ValidationCode::UndeclaredReference,
                    format!("acknowledgements.acknowledged[{index}]"),
                    format!("`{written}` is not a change of this delta"),
                ));
                continue;
            };
            if !ids.insert(change.id()) {
                errors.push(ValidationError::new(
                    ValidationCode::DuplicateDeclaration,
                    format!("acknowledgements.acknowledged[{index}]"),
                    format!("`{written}` is acknowledged twice"),
                ));
            }
        }
        errors.into_result(Self { ids })
    }

    /// Parses and admits an acknowledgements document for `delta`.
    ///
    /// # Errors
    /// [`AcknowledgementRefusal::Malformed`] when it is not the document's shape, and
    /// [`AcknowledgementRefusal::Invalid`] when [`Self::admit`] refuses it.
    pub fn from_json(text: &str, delta: &EssDelta) -> Result<Self, AcknowledgementRefusal> {
        let raw: RawAcknowledgements = serde_json::from_str(text)
            .map_err(|error| AcknowledgementRefusal::Malformed(error.to_string()))?;
        Self::admit(&raw, delta).map_err(AcknowledgementRefusal::Invalid)
    }

    /// The acknowledged ids, in canonical order.
    pub fn ids(&self) -> &BTreeSet<ChangeId> {
        &self.ids
    }
}

/// Why an acknowledgements document was not admitted.
#[derive(Debug, Clone)]
pub enum AcknowledgementRefusal {
    /// It is not JSON of the acknowledgements shape.
    Malformed(String),
    /// It is, and it does not acknowledge changes of this delta.
    Invalid(ValidationErrors),
}

impl fmt::Display for AcknowledgementRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(error) => write!(f, "acknowledgements: {error}"),
            Self::Invalid(errors) => write!(f, "{errors}"),
        }
    }
}

impl std::error::Error for AcknowledgementRefusal {}
