//! Shared semantic admission for the existing predicate tree.
//!
//! Resolution describes required accesses; it does not promise that a producer publishes them,
//! that an optional value exists, or that any witness satisfies the predicate.

use std::collections::BTreeSet;
use std::fmt;

pub(crate) mod attributes;
pub mod lexical;
pub mod value;

use ess_primitives::error::{ValidationCode, ValidationError, ValidationErrors};
use ess_primitives::facts::{FactPath, FactValue};
use ess_primitives::predicate::{
    Collection, CompareKind, CompareOp, Derived, Distinct, DistinctKeyKind, FoldOp,
    OffsetMagnitude, OffsetOperand, Operand, Predicate, Quantified, TextNamespace, TextOp,
    TextOperand, TRIMMED, TRIMMED_WHITESPACE,
};
use ess_primitives::window::{CalendarWindow, WindowInstant};

use crate::{Field, Primitive, TypeBody, TypeRef, TypeRegistry};

/// Where one side of a comparison is a function of a fact (`ess/27`, beyond10x/ess#584), the type it
/// computes and the other side, where that side holds no value of that type: `String` against a
/// `String`, `Bytes` against text that is no `String`, an instant, a `Duration`, a number, a
/// Boolean.
fn computed_against<'v>(
    left: &'v ValueType,
    right: &'v ValueType,
) -> Option<(ess_primitives::expr::Kind, &'v ValueType)> {
    use ess_primitives::expr::Kind;
    let admits = |kind: Kind, other: &ValueType| match other.computes {
        Some(computed) => computed == kind,
        None => match kind {
            Kind::String => other.string || other.declared.starts_with("Text literal"),
            Kind::Bytes => {
                other.scalar == Some(ScalarKind::Text)
                    && !other.string
                    && !other.instant
                    && !other.duration
            }
            Kind::Timestamp => other.instant,
            Kind::Duration => other.duration,
            Kind::Integer | Kind::Decimal => other.scalar == Some(ScalarKind::Number),
            Kind::Boolean => other.scalar == Some(ScalarKind::Bool),
        },
    };
    match (left.computes, right.computes) {
        (Some(kind), _) if !admits(kind, right) => Some((kind, right)),
        (None, Some(kind)) if !admits(kind, left) => Some((kind, left)),
        _ => None,
    }
}

/// The three scalar representations understood by the predicate evaluator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarKind {
    /// Boolean truth.
    Bool,
    /// Integer or decimal numeric representation.
    Number,
    /// Text, including enums and text-backed primitives.
    Text,
}

impl ScalarKind {
    /// The existing evaluator representation of a declared primitive, or `None` for `Json`, which
    /// is no scalar: a predicate reads nothing from a JSON value (beyond10x/ess#138).
    pub fn of(primitive: Primitive) -> Option<Self> {
        match primitive {
            Primitive::Boolean => Some(Self::Bool),
            Primitive::Integer | Primitive::Decimal | Primitive::Binary64 => Some(Self::Number),
            Primitive::String
            | Primitive::Timestamp
            | Primitive::Duration
            | Primitive::Uuid
            | Primitive::Bytes => Some(Self::Text),
            Primitive::Json => None,
        }
    }

    fn literal(value: &FactValue) -> Self {
        match value {
            FactValue::Bool(_) => Self::Bool,
            FactValue::Number(_) => Self::Number,
            FactValue::Text(_) => Self::Text,
        }
    }
}

impl fmt::Display for ScalarKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// One shallow type shape; references remain in the environment's own vocabulary.
#[derive(Debug, Clone)]
pub enum Shape<T> {
    /// A primitive scalar.
    Scalar(ScalarKind),
    /// A closed text vocabulary.
    Enum(Vec<String>),
    /// A transparent named representation.
    Alias(T),
    /// A transparent possibly absent representation.
    Optional(T),
    /// A struct whose members are looked up through the environment.
    Struct,
    /// An ordered collection of elements.
    List(T),
    /// A map, quantified over its values.
    Map(T),
    /// Any JSON value (beyond10x/ess#138): no selectors, and no scalar a predicate could compare.
    Json,
    /// A tagged union with no predicate selectors.
    Union,
}

/// The typed attributes of one enum, as a predicate reads them (`ess/23`, beyond10x/ess#450).
#[derive(Debug, Clone)]
pub struct EnumAttributes {
    /// The enum's name.
    pub name: String,
    /// Each declared attribute: its name, the scalar a predicate reads it as, and its type as
    /// written.
    pub declared: Vec<(String, ScalarKind, String)>,
    /// Each variant, in declaration order, with the value it gives each attribute it fills.
    pub variants: Vec<(String, std::collections::BTreeMap<String, FactValue>)>,
    /// For each attribute whose type is an enum, that enum's variants: the only words a predicate
    /// may compare it with.
    pub words: std::collections::BTreeMap<String, Vec<String>>,
}

impl EnumAttributes {
    /// The declared attribute of that name.
    pub fn attribute(&self, name: &str) -> Option<&(String, ScalarKind, String)> {
        self.declared.iter().find(|(declared, ..)| declared == name)
    }
}

/// A read-only adapter over declarations or resolved compiler types.
pub trait TypeEnvironment {
    /// A reference owned by this environment, never a mirrored serialized model.
    type Type: Clone + fmt::Display;

    /// A declared observable root.
    fn root(&self, name: &str) -> Option<Self::Type>;
    /// The Integer reference used by collection cardinality.
    fn cardinality_type(&self) -> Self::Type;
    /// One shallow shape, or the name of an unresolved declaration.
    fn shape(&self, reference: &Self::Type) -> Result<Shape<Self::Type>, String>;
    /// Whether this nominal type requires occurrence-scoped clock evidence rather than scalar comparison.
    fn is_clock_reading(&self, _reference: &Self::Type) -> bool {
        false
    }
    /// Whether this terminal type is the `Timestamp` primitive, ordered by the instant it names.
    fn is_instant(&self, _reference: &Self::Type) -> bool {
        false
    }
    /// Whether this terminal type is the `Duration` primitive, which has no ordering.
    ///
    /// A `Duration` is carried as ISO 8601 text, and text is ordered by its bytes, which puts
    /// `PT10M` below `PT5M`. So an ordering over one is refused rather than answered wrongly.
    fn is_duration(&self, _reference: &Self::Type) -> bool {
        false
    }
    /// Whether this terminal type is the `String` primitive, the one type a string operator
    /// (`starts_with`, `ends_with`, `contains`) applies to.
    ///
    /// Asked of the resolved terminal, so a newtype of `String` at any depth and an `Optional` of
    /// one answer `true` too. [`ScalarKind::Text`] cannot say it: it also covers `Timestamp`,
    /// `Duration`, `Uuid`, `Bytes` and enums.
    fn is_string(&self, _reference: &Self::Type) -> bool {
        false
    }
    /// Whether this terminal type is the `Integer` primitive, the one numeric type an Integer
    /// offset (`upper == lower + 5`, `docs/design/expression-family-source22.md` A2) moves.
    ///
    /// Asked of the resolved terminal, so a newtype of `Integer` at any depth, an `Optional` of one
    /// and a collection's `.count` answer `true`; a `Decimal` and a `Binary64` answer `false`.
    fn is_integer(&self, _reference: &Self::Type) -> bool {
        false
    }
    /// The primitive this terminal type is, where it is one: what a `distinct` key compares under
    /// (`docs/design/expression-family-source22.md`, `distinct`).
    ///
    /// `None` by default, which admits no key: an environment that cannot name its primitives
    /// cannot say which equality a key has.
    fn primitive(&self, _reference: &Self::Type) -> Option<Primitive> {
        None
    }
    /// The primitive a function call's fact is, where it is one: what `coalesce(<fact>, …)` and
    /// the other functions read.
    ///
    /// [`Self::primitive`] by default. An environment that admits a call at one site only and
    /// answers no `distinct` key there names the primitive here alone (beyond10x/ess#627).
    fn function_primitive(&self, reference: &Self::Type) -> Option<Primitive> {
        self.primitive(reference)
    }
    /// Whether this environment admits `.count` on a `String`, the length in Unicode scalar values
    /// that `ess/11` introduced.
    ///
    /// `true` by default: the compiler's environment reads an IR, which exists only after
    /// validation admitted it. [`DomainEnvironment`] answers from the format its registry serves.
    fn admits_text_length(&self) -> bool {
        true
    }
    /// Whether this environment admits `defined(x)` where `x` is an `Optional` aggregate — a
    /// struct, list, map, union or `Json` — which `ess/16` introduced (beyond10x/ess#176).
    ///
    /// `true` by default, for the reason [`Self::admits_text_length`] is.
    fn admits_aggregate_presence(&self) -> bool {
        true
    }
    /// Whether this environment admits `trimmed:` (beyond10x/ess#532), which `ess/25` introduced.
    /// Below it the format gate refuses every `trimmed:` by name, so the checker reports nothing
    /// further about one, as a case-insensitive operator below `ess/15` is refused by format alone.
    ///
    /// `true` by default, for the reason [`Self::admits_text_length`] is.
    fn admits_trimmed(&self) -> bool {
        true
    }
    /// Where and under which format this environment admits the current-time operand, `now`, in an
    /// ordering over a `Timestamp` (beyond10x/ess#171, `ess/16`).
    ///
    /// Admitted everywhere by default, for the reason [`Self::admits_text_length`] is: the
    /// compiler's environment reads an IR that validation already admitted. [`DomainEnvironment`]
    /// admits it only where a command outcome's input guard (`when:`) is checked, under `ess/16`
    /// or later.
    fn current_time(&self) -> CurrentTimeAdmission {
        CurrentTimeAdmission {
            site: true,
            format: true,
        }
    }
    /// The format from which this site admits the current-time operand where its format does not
    /// yet, as a refusal of a well-formed ordering names it; `None` everywhere else.
    ///
    /// A `when_subject:` or `when_related:` predicate over a stored row admits it from `ess/22`
    /// (`docs/design/expression-family-source22.md`, A3). Below that format such a site answers
    /// [`Self::current_time`] as it did before — a site that does not admit the operand — so every
    /// other use of the word keeps the refusal or the meaning it had there.
    fn current_time_later(&self) -> Option<crate::system::FormatVersion> {
        None
    }
    /// Whether this site is a view's filter, where a refusal of the current time names the
    /// parameter idiom (`story:expression-arithmetic-and-time`, `now_relative_view_filter`).
    ///
    /// `false` by default.
    fn is_view_filter(&self) -> bool {
        false
    }
    /// Whether a one-segment fact that no binder names may stand on the right of a comparison —
    /// the operand the canonical form writes as `{fact: …}`, which `ess/22` introduced
    /// (`docs/design/expression-family-source22.md`, A1).
    ///
    /// `true` by default, for the reason [`Self::admits_text_length`] is.
    fn admits_root_facts(&self) -> bool {
        true
    }
    /// Whether the format admits a function of a fact as an operand, `sha256(…)`, which `ess/27`
    /// introduced (beyond10x/ess#584).
    ///
    /// `true` by default, for the reason [`Self::admits_text_length`] is.
    fn admits_calls(&self) -> bool {
        true
    }
    /// Whether the format reads a function call written on the left of a compact comparison,
    /// `coalesce(retries, 0) > 3`, as the expression it spells, which `ess/29` introduced
    /// (beyond10x/ess#620). Below it the spelling stays the text the reader kept, which the checker
    /// refuses naming `ess/29`.
    ///
    /// `true` by default, for the reason [`Self::admits_text_length`] is.
    fn admits_left_calls(&self) -> bool {
        true
    }
    /// The first function `expr` calls that a later format than this environment's introduced,
    /// with that format: `split_part` from `ess/40` (`docs/design/text-split-part.md`).
    ///
    /// `None` by default, for the reason [`Self::admits_text_length`] is.
    fn function_below(
        &self,
        _expr: &ess_primitives::expr::Expr,
    ) -> Option<(ess_primitives::expr::Function, crate::system::FormatVersion)> {
        None
    }
    /// What `word`, read here as the text it spells, names under another spelling, where it names
    /// something: from `ess/40` a `when_related:` predicate's related identity and input fields
    /// ([`Respelling`]). Such a word is refused wherever it stands as a text literal.
    ///
    /// `None` by default: a site that reads every name it knows as a root needs no repair.
    fn respelled(&self, _word: &str) -> Option<&Respelling> {
        None
    }
    /// Whether this site admits a function of a fact as an operand: a command outcome's guards
    /// (`when:`, `when_subject:`, `when_related:`), which are decided while a request is handled
    /// and never carried into a suite.
    ///
    /// `true` by default: the compiler's environment reads an IR validation already admitted.
    fn calls_here(&self) -> bool {
        true
    }
    /// Whether `field` is a field of the candidate row of a selector's `where:` — a row-set guard's
    /// (`when_related: {entity, where, …}`), a filtered read's or an ordered head's (`{related:
    /// {entity, where, …}}`) — where `coalesce(<field>, <literal>) <op> <literal>` selects the rows
    /// whose value, or the default where it is absent, compares so (beyond10x/ess#627):
    /// `Some(true)` where the format admits it, from `ess/30`; `Some(false)` below it, where the
    /// call keeps its refusal and the hint names `ess/30`; `None` at every other site and for
    /// every other fact.
    ///
    /// `None` by default: a site that admits calls ([`Self::calls_here`]) never asks.
    fn coalesces_candidate(&self, _field: &str) -> Option<bool> {
        None
    }
    /// Whether this environment checks an authored source whose bare words name roots (`ess/22`
    /// or later): a binder that shadows a root is then refused where a bare word would read it,
    /// and a quoted word naming a root is refused with the unquoted repair.
    ///
    /// `false` by default: an IR keeps no bare words, and a binder that shadowed a root in an
    /// admitted older source keeps meaning the binder.
    fn resolves_bare_words(&self) -> bool {
        false
    }
    /// One declared struct member, without using wire aliases.
    fn member(&self, reference: &Self::Type, name: &str) -> Option<Self::Type>;
    /// The type of `member` — a field, the identity or `state` — of the row the root `root`
    /// references, where this site navigates that reference (ess/28, beyond10x/ess#564,
    /// `docs/design/generic-language-features.md` § G2): `<root>.<member>` then reads the referenced
    /// row, one hop, and is absent where the reference is or names no row.
    ///
    /// `None` by default: only a view filter navigates.
    fn navigated(&self, _root: &str, _member: &str) -> Option<Self::Type> {
        None
    }
    /// The typed attributes of the enum this terminal type is, with each variant's values read as
    /// facts (`ess/23`, beyond10x/ess#450); `None` where it is no enum, or one that declares none.
    ///
    /// `None` by default: an IR's predicates were lowered to membership before it was compiled, so
    /// nothing reads an attribute there.
    fn enum_attributes(&self, _reference: &Self::Type) -> Option<EnumAttributes> {
        None
    }
    /// Whether the reserved filter parameter namespace exists in this environment.
    fn has_parameters(&self) -> bool {
        false
    }
    /// One declared filter parameter.
    fn parameter(&self, _name: &str) -> Option<Self::Type> {
        None
    }
    /// The root that names the parameter namespace: `param` for a view filter, `input` for a
    /// stored-field predicate reading the command's input (beyond10x/ess#157).
    fn parameter_namespace(&self) -> &'static str {
        "param"
    }
    /// Whether the roots of this environment are a command's input: a command outcome's plain
    /// `when:`, where `{input: <name>}` (beyond10x/ess#200) reads the input root `<name>` itself.
    ///
    /// `false` by default: a stored row's predicate reads the input under `input.`
    /// ([`Self::parameter_namespace`]), and every other site reads no input.
    fn reads_input_roots(&self) -> bool {
        false
    }
    /// Whether `{input: <name>}` (beyond10x/ess#200) may stand here: a command's guards — its
    /// plain `when:` and a `when_subject:` or `when_related:` predicate over a stored row. A
    /// set effect's filter reads `input.<path>` and no typed text operand.
    ///
    /// `false` by default.
    fn admits_input_operands(&self) -> bool {
        false
    }
    /// Whether `caller.<attribute>` reads the authenticated caller in this environment (ess/16,
    /// beyond10x/ess#168). A root field named `caller` keeps being read as itself.
    fn has_caller(&self) -> bool {
        false
    }
    /// One attribute every actor that may invoke the command declares.
    fn caller_attribute(&self, _name: &str) -> Option<Self::Type> {
        None
    }
    /// Whether a quantifier may walk the rows of `entity` here, `exists: {in: {entity: <E>}, …}`
    /// (`ess/27`, beyond10x/ess#551, `docs/design/related-rows-quantifier.md`), and the type each
    /// row is read as.
    ///
    /// [`RelatedRows::NotHere`] by default, which the checker refuses by name: only the selector of
    /// a related read and of a row-set guard admits rows, and every other predicate site refuses
    /// them without having to know the construct exists.
    fn related_rows(&self, _entity: &str) -> RelatedRows<Self::Type> {
        RelatedRows::NotHere
    }
}

/// What a predicate site answers for a quantifier over the rows of an entity
/// ([`TypeEnvironment::related_rows`]).
#[derive(Debug, Clone)]
pub enum RelatedRows<T> {
    /// Admitted here: the binder reads a row of this type, its fields as members.
    Admitted(T),
    /// A site that admits rows, where this use is refused by the site's own rules — below the
    /// format, or no declared entity — so the checker reports nothing and types no binder.
    Reported,
    /// Not admitted at this site.
    NotHere,
}

/// Whether a predicate site admits the current-time operand (beyond10x/ess#171), in two parts
/// because they are refused differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentTimeAdmission {
    /// The site is a command outcome's input guard (a `when:`, alone or beside a held state, a
    /// state change, a stored field, a `when_subject:` or an external cause): the predicate over a
    /// request's input, read while it is being handled, which is the moment `now` names. From
    /// `ess/22` it is also that outcome's `when_subject:` or `when_related:` predicate over a
    /// stored row, read in the same decision (`docs/design/expression-family-source22.md`, A3).
    pub site: bool,
    /// The specification's format is `ess/16` or later.
    pub format: bool,
}

/// Required traversal operations, independent of projection capability.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Access {
    /// The path requires collection cardinality or element projection.
    pub collection: bool,
    /// The path reads the length of a text (`keys.count` over a `String`, ess/11).
    ///
    /// Apart from [`Self::collection`], which a producer reads as "count the elements": a text
    /// length is a leaf read the evaluator derives from the text itself.
    pub text_length: bool,
    /// Transparent unwraps and member/element descents required by the path.
    pub depth: usize,
}

/// The result of one complete path lookup, tied to the checked environment.
#[derive(Debug, Clone)]
pub struct Resolution<T> {
    /// The terminal type after transparent unwrapping.
    pub terminal: T,
    /// The declared terminal reference, retaining its nominal name for diagnostics.
    pub declared: String,
    /// Scalar representation; None means a resolved aggregate.
    pub scalar: Option<ScalarKind>,
    /// Closed enum vocabulary, when the scalar is enum-backed.
    pub variants: Option<Vec<String>>,
    /// Whether any traversal passed through Optional.
    pub optional: bool,
    /// Traversal required of a producer.
    pub access: Access,
}

/// An ordered semantic failure, converted to the existing diagnostic envelope at the boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionError {
    /// Existing domain error classification.
    pub code: ValidationCode,
    /// The owner declaration and predicate location.
    pub owner: String,
    /// The full original fact path, when the failure concerns a path.
    pub path: Option<FactPath>,
    /// The first selector that could not be resolved.
    pub segment: Option<String>,
    /// The complete diagnostic without a fabricated source span.
    pub message: String,
    /// The boundary and the repair, present on a minority of refusals.
    ///
    /// Boxed: an `ExpressionError` is returned in `Result::Err`, and both fields inline put the
    /// error variant at 144 bytes, which `clippy::result_large_err` refuses.
    pub detail: Option<Box<ExpressionErrorDetail>>,
}

/// The fields of an [`ExpressionError`] that most refusals leave out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpressionErrorDetail {
    /// An aggregate boundary crossed by a forbidden selector, for existing projection refusals.
    pub boundary: Option<&'static str>,
    /// How to repair it, where the format that admits it is newer than the source's: kept apart
    /// from [`ExpressionError::message`], which stays the refusal older formats print.
    pub hint: Option<String>,
}

impl ExpressionError {
    /// Convert without changing the public diagnostic wire shape.
    pub fn validation_error(&self) -> ValidationError {
        let error = ValidationError::new(self.code, self.owner.clone(), self.message.clone());
        match self.hint() {
            Some(hint) => error.with_hint(hint.to_owned()),
            None => error,
        }
    }

    /// The aggregate boundary a forbidden selector crossed, if any.
    pub fn boundary(&self) -> Option<&'static str> {
        self.detail.as_ref().and_then(|detail| detail.boundary)
    }

    /// The repair for a form a newer format admits, if any.
    pub fn hint(&self) -> Option<&str> {
        self.detail
            .as_ref()
            .and_then(|detail| detail.hint.as_deref())
    }

    fn detail_mut(&mut self) -> &mut ExpressionErrorDetail {
        self.detail.get_or_insert_with(Box::default)
    }

    /// This refusal with `hint`, the repair a newer format admits.
    pub(crate) fn with_hint(mut self, hint: String) -> Self {
        self.detail_mut().hint = Some(hint);
        self
    }
}

/// One read checked directly from the AST, including quantified bodies.
#[derive(Debug, Clone)]
pub struct Read<T> {
    /// Original path, retaining lexical binder names.
    pub path: FactPath,
    /// Whether the root is free rather than a lexical binder.
    pub free: bool,
    /// Whether this read is a quantifier target rather than a scalar operand.
    pub collection_target: bool,
    /// Complete type and access information.
    pub resolution: Resolution<T>,
}

/// Transient results of checking one predicate against one environment.
#[derive(Debug, Clone)]
pub struct Checked<T> {
    /// Semantic errors in stable AST order.
    pub errors: Vec<ExpressionError>,
    /// Successfully resolved reads in stable AST order.
    pub reads: Vec<Read<T>>,
    /// Free parameter names used at any depth, excluding shadowed binders.
    pub parameters: BTreeSet<String>,
    /// Every `Timestamp` path ordered against the current-time operand (beyond10x/ess#171), in
    /// stable AST order: what a consumer that cannot read a clock refuses by name.
    pub current_time: Vec<FactPath>,
}

impl<T> Checked<T> {
    /// Existing domain errors, with owner locations preserved.
    pub fn validation_errors(&self) -> ValidationErrors {
        let mut errors = ValidationErrors::new();
        for error in &self.errors {
            errors.push(error.validation_error());
        }
        errors
    }
}

/// A word a site reads as the text it spells that names something the site reads under another
/// spelling: in a `when_related:` predicate, the related row's identity and an input field, which
/// are no stored field of the row (`docs/design/text-split-part.md`, ess/40).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Respelling {
    /// The word as written.
    pub word: String,
    /// What it names, as a refusal says it: ``the input field `step` ``.
    pub names: String,
    /// The spelling that reads it: `input.step`.
    pub repair: String,
}

/// Declaration adapter with owner fields and an optional filter parameter namespace.
pub struct DomainEnvironment<'a> {
    registry: &'a TypeRegistry,
    fields: &'a [Field],
    params: Option<&'a [Field]>,
    namespace: &'static str,
    current_time: CurrentTimeSite,
    caller: Option<&'a [Field]>,
    references: &'a [crate::view::navigation::ViewReference],
    respellings: &'a [Respelling],
}

/// Which predicate site a [`DomainEnvironment`] admits the current-time operand at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CurrentTimeSite {
    /// None: an invariant, a view filter, a selection, a set-effect filter.
    None,
    /// A command outcome's input guard, from `ess/16`.
    Input,
    /// A command outcome's `when_subject:` or `when_related:` predicate over a stored row, from
    /// `ess/22`.
    Stored,
    /// A view's filter, from `ess/30`: `now` is the instant of the view read, which a run fixes as
    /// the instant of the step reading the view (beyond10x/ess#560). Below `ess/30` the refusal
    /// names the `from`/`to` parameter idiom (`docs/design/generic-language-features.md`, grid R).
    ViewFilter,
}

impl<'a> DomainEnvironment<'a> {
    /// Observe these owner fields using the complete registry.
    pub fn new(registry: &'a TypeRegistry, fields: &'a [Field]) -> Self {
        Self {
            registry,
            fields,
            params: None,
            namespace: "param",
            current_time: CurrentTimeSite::None,
            caller: None,
            references: &[],
            respellings: &[],
        }
    }
    /// Refuse each of these words where the site reads it as text, naming the spelling that reads
    /// what it names ([`TypeEnvironment::respelled`]).
    #[must_use]
    pub fn with_respellings(mut self, respellings: &'a [Respelling]) -> Self {
        self.respellings = respellings;
        self
    }
    /// Enable the `caller` namespace over the attributes every actor that may invoke the command
    /// declares (ess/16, beyond10x/ess#168).
    #[must_use]
    pub fn with_caller(mut self, attributes: &'a [Field]) -> Self {
        self.caller = Some(attributes);
        self
    }
    /// Navigate these references one hop (ess/28, beyond10x/ess#564): `<via>.<member>` reads a
    /// member of the row `<via>` names. A view filter's environment.
    #[must_use]
    pub fn with_references(
        mut self,
        references: &'a [crate::view::navigation::ViewReference],
    ) -> Self {
        self.references = references;
        self
    }
    /// Enable the reserved param namespace, including when no parameters are declared.
    #[must_use]
    pub fn with_params(mut self, params: &'a [Field]) -> Self {
        self.params = Some(params);
        self
    }
    /// Enable the `input` namespace over a command's input fields, for a stored-field predicate
    /// comparing the subject with the input (beyond10x/ess#157). Replaces any param namespace.
    #[must_use]
    pub fn with_input(mut self, input: &'a [Field]) -> Self {
        self.params = Some(input);
        self.namespace = "input";
        self
    }
    /// Admit the current-time operand, `now`, where the format does (`ess/16`): the environment a
    /// command outcome's input guard (`when:`) is checked in (beyond10x/ess#171).
    #[must_use]
    pub fn with_current_time(mut self) -> Self {
        self.current_time = CurrentTimeSite::Input;
        self
    }
    /// Admit the current-time operand where the format does (`ess/22`): the environment a command
    /// outcome's `when_subject:` or `when_related:` predicate over a stored row is checked in. The
    /// decision reads every row with the one instant it reads its input guard with
    /// (`docs/design/expression-family-source22.md`, A3).
    #[must_use]
    pub fn with_stored_current_time(mut self) -> Self {
        self.current_time = CurrentTimeSite::Stored;
        self
    }
    /// Mark the environment a view's filter is checked in: `now` is admitted there from `ess/30`,
    /// and below it a refusal of `now` names the `from`/`to` parameter idiom.
    #[must_use]
    pub fn in_view_filter(mut self) -> Self {
        self.current_time = CurrentTimeSite::ViewFilter;
        self
    }
}

impl TypeEnvironment for DomainEnvironment<'_> {
    fn primitive(&self, reference: &TypeRef) -> Option<Primitive> {
        match reference {
            TypeRef::Primitive(primitive) => Some(*primitive),
            _ => None,
        }
    }
    fn is_instant(&self, reference: &TypeRef) -> bool {
        matches!(reference, TypeRef::Primitive(Primitive::Timestamp))
    }
    fn is_duration(&self, reference: &TypeRef) -> bool {
        matches!(reference, TypeRef::Primitive(Primitive::Duration))
    }
    fn is_string(&self, reference: &TypeRef) -> bool {
        matches!(reference, TypeRef::Primitive(Primitive::String))
    }
    fn is_integer(&self, reference: &TypeRef) -> bool {
        matches!(reference, TypeRef::Primitive(Primitive::Integer))
    }
    fn admits_text_length(&self) -> bool {
        self.registry
            .format()
            .is_none_or(|format| format.major() >= crate::system::FormatVersion::V11.major())
    }
    fn admits_aggregate_presence(&self) -> bool {
        self.registry
            .format()
            .is_none_or(|format| format.major() >= crate::system::FormatVersion::V16.major())
    }
    fn admits_trimmed(&self) -> bool {
        self.registry
            .format()
            .is_none_or(|format| format.major() >= crate::system::FormatVersion::V25.major())
    }
    fn admits_root_facts(&self) -> bool {
        self.registry
            .format()
            .is_none_or(|format| format.major() >= crate::system::FormatVersion::V22.major())
    }
    fn admits_calls(&self) -> bool {
        self.registry
            .format()
            .is_none_or(|format| format.major() >= crate::system::FormatVersion::V27.major())
    }
    fn admits_left_calls(&self) -> bool {
        self.registry
            .format()
            .is_none_or(|format| format.major() >= crate::system::FormatVersion::V29.major())
    }
    fn function_below(
        &self,
        expr: &ess_primitives::expr::Expr,
    ) -> Option<(ess_primitives::expr::Function, crate::system::FormatVersion)> {
        crate::system::FormatVersion::function_below(self.registry.format()?, expr)
    }
    fn respelled(&self, word: &str) -> Option<&Respelling> {
        self.respellings
            .iter()
            .find(|respelling| respelling.word == word)
    }
    fn calls_here(&self) -> bool {
        matches!(
            self.current_time,
            CurrentTimeSite::Input | CurrentTimeSite::Stored
        )
    }
    fn resolves_bare_words(&self) -> bool {
        self.registry
            .format()
            .is_some_and(|format| format.major() >= crate::system::FormatVersion::V22.major())
    }
    fn is_clock_reading(&self, reference: &TypeRef) -> bool {
        matches!(reference, TypeRef::Named(name) if self.registry.get(name).is_some_and(|declared| declared.reading.is_some()))
    }
    fn current_time(&self) -> CurrentTimeAdmission {
        let at = |version: crate::system::FormatVersion| {
            self.registry
                .format()
                .is_none_or(|format| format.major() >= version.major())
        };
        CurrentTimeAdmission {
            site: match self.current_time {
                CurrentTimeSite::None => false,
                CurrentTimeSite::Input => true,
                CurrentTimeSite::Stored => at(crate::system::FormatVersion::V22),
                CurrentTimeSite::ViewFilter => at(crate::system::FormatVersion::V30),
            },
            format: at(crate::system::FormatVersion::V16),
        }
    }
    fn current_time_later(&self) -> Option<crate::system::FormatVersion> {
        (self.current_time == CurrentTimeSite::Stored && !self.current_time().site)
            .then_some(crate::system::FormatVersion::V22)
    }
    fn is_view_filter(&self) -> bool {
        self.current_time == CurrentTimeSite::ViewFilter
    }
    type Type = TypeRef;

    fn root(&self, name: &str) -> Option<TypeRef> {
        self.fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.type_ref.clone())
    }
    fn cardinality_type(&self) -> TypeRef {
        TypeRef::Primitive(Primitive::Integer)
    }
    fn shape(&self, reference: &TypeRef) -> Result<Shape<TypeRef>, String> {
        Ok(match reference {
            TypeRef::Primitive(primitive) => {
                ScalarKind::of(*primitive).map_or(Shape::Json, Shape::Scalar)
            }
            TypeRef::Optional(of) => Shape::Optional((**of).clone()),
            TypeRef::List(of) => Shape::List((**of).clone()),
            TypeRef::Map(_, value) => Shape::Map((**value).clone()),
            TypeRef::Named(name) => match &self
                .registry
                .get(name)
                .ok_or_else(|| name.to_string())?
                .body
            {
                TypeBody::Newtype { of, .. } => Shape::Alias(of.clone()),
                TypeBody::Struct { .. } => Shape::Struct,
                TypeBody::Enum { variants, .. } => Shape::Enum(
                    variants
                        .iter()
                        .map(|variant| variant.name().to_owned())
                        .collect(),
                ),
                TypeBody::Union { .. } => Shape::Union,
            },
        })
    }
    fn enum_attributes(&self, reference: &TypeRef) -> Option<EnumAttributes> {
        let TypeRef::Named(declared) = reference else {
            return None;
        };
        let TypeBody::Enum { variants, .. } = &self.registry.get(declared)?.body else {
            return None;
        };
        let first = variants.first()?;
        if first.attributes.is_empty() {
            return None;
        }
        let read = |type_ref: &TypeRef| attribute_scalar(self.registry, type_ref);
        Some(EnumAttributes {
            name: declared.to_string(),
            declared: first
                .attributes
                .iter()
                .map(|attribute| {
                    (
                        attribute.name.clone(),
                        read(&attribute.type_ref),
                        attribute.type_ref.to_string(),
                    )
                })
                .collect(),
            variants: variants
                .iter()
                .map(|variant| {
                    let values = variant
                        .attributes
                        .iter()
                        .filter_map(|attribute| {
                            let text = attribute.value.as_ref()?;
                            let value = match read(&attribute.type_ref) {
                                ScalarKind::Bool => FactValue::Bool(text == "true"),
                                ScalarKind::Number => FactValue::Number(
                                    ess_primitives::facts::Number::decimal_literal(text)?,
                                ),
                                ScalarKind::Text => FactValue::Text(text.clone()),
                            };
                            Some((attribute.name.clone(), value))
                        })
                        .collect();
                    (variant.name().to_owned(), values)
                })
                .collect(),
            words: first
                .attributes
                .iter()
                .filter_map(|attribute| {
                    attribute_words(self.registry, &attribute.type_ref)
                        .map(|words| (attribute.name.clone(), words))
                })
                .collect(),
        })
    }
    fn member(&self, reference: &TypeRef, name: &str) -> Option<TypeRef> {
        let TypeRef::Named(declared) = reference else {
            return None;
        };
        let TypeBody::Struct { fields, .. } = &self.registry.get(declared)?.body else {
            return None;
        };
        fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.type_ref.clone())
    }
    fn navigated(&self, root: &str, member: &str) -> Option<TypeRef> {
        let reference = self
            .references
            .iter()
            .find(|reference| reference.via == root)?;
        // A struct identity's own member keeps the meaning it had (beyond10x/ess#428).
        let mut held = self.root(root)?;
        loop {
            match held {
                TypeRef::Optional(of) => held = *of,
                TypeRef::Named(ref declared) => match &self.registry.get(declared)?.body {
                    TypeBody::Newtype { of, .. } => held = of.clone(),
                    TypeBody::Struct { .. } if self.member(&held, member).is_some() => return None,
                    _ => break,
                },
                _ => break,
            }
        }
        reference
            .fields
            .iter()
            .find(|field| field.name == member)
            .map(|field| field.type_ref.clone())
    }
    fn has_parameters(&self) -> bool {
        self.params.is_some()
    }
    fn parameter_namespace(&self) -> &'static str {
        self.namespace
    }
    fn reads_input_roots(&self) -> bool {
        // The input-guard site is the one `with_current_time` marks.
        self.current_time == CurrentTimeSite::Input
    }
    fn admits_input_operands(&self) -> bool {
        // The guard sites are the ones that read the decision's instant.
        matches!(
            self.current_time,
            CurrentTimeSite::Input | CurrentTimeSite::Stored
        )
    }
    fn parameter(&self, name: &str) -> Option<TypeRef> {
        self.params?
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.type_ref.clone())
    }
    fn has_caller(&self) -> bool {
        self.caller.is_some()
    }
    fn caller_attribute(&self, name: &str) -> Option<TypeRef> {
        self.caller?
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.type_ref.clone())
    }
}

#[derive(Clone)]
struct Binding<T> {
    name: String,
    reference: Option<T>,
    access: Access,
    optional: bool,
}

fn error(
    owner: &str,
    code: ValidationCode,
    path: Option<&FactPath>,
    segment: Option<&str>,
    message: String,
) -> ExpressionError {
    ExpressionError {
        code,
        owner: owner.to_owned(),
        path: path.cloned(),
        segment: segment.map(str::to_owned),
        message,
        detail: None,
    }
}

/// Resolve a complete free path, without imposing a projection or witness depth limit.
pub fn resolve_path<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    owner: &str,
) -> Result<Resolution<E::Type>, ExpressionError> {
    resolve(environment, path, owner, &[])
}

struct Cursor<T> {
    current: T,
    position: usize,
    optional: bool,
    access: Access,
    context: String,
}

fn root_cursor<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    owner: &str,
    bindings: &[Binding<E::Type>],
) -> Result<Cursor<E::Type>, ExpressionError> {
    let segments = path.segments();
    let root = path.namespace();
    let binder = bindings.iter().rev().find(|binding| binding.name == root);
    let context = binder.map_or(String::new(), |binding| {
        format!(" in binder `{}`", binding.name)
    });
    let mut position = 1;
    let mut optional = binder.is_some_and(|binding| binding.optional);
    let access = binder.map_or(Access::default(), |binding| binding.access);
    // A reference navigated one hop (ess/28, beyond10x/ess#564): `<reference>.<member>` reads the
    // referenced row's member, absent where the reference is or names no row.
    let navigated = (binder.is_none() && environment.root(root).is_some())
        .then(|| segments.get(1))
        .flatten()
        .and_then(|member| environment.navigated(root, member));
    let current = if let Some(binding) = binder {
        binding.reference.clone()
    } else if let Some(far) = navigated {
        position = 2;
        optional = true;
        Some(far)
    } else if environment.has_parameters() && root == environment.parameter_namespace() {
        let (space, article, noun) = if root == "param" {
            ("parameter", "a", "parameter")
        } else {
            (root, "an", "input field")
        };
        let Some(name) = segments.get(1) else {
            return Err(error(
                owner,
                ValidationCode::UnobservableFact,
                Some(path),
                Some(root),
                format!("`{path}` names the {space} namespace without {article} {noun} selector"),
            ));
        };
        position = 2;
        Some(environment.parameter(name).ok_or_else(|| {
            error(
                owner,
                ValidationCode::UndeclaredReference,
                Some(path),
                Some(name),
                format!("`{path}` reads undeclared {noun} `{name}`"),
            )
        })?)
    } else if environment.has_caller()
        && root == crate::command::caller_value::CALLER_NAMESPACE
        && environment.root(root).is_none()
    {
        position = 2;
        Some(caller_root(environment, path, owner)?)
    } else {
        environment.root(root)
    }
    .ok_or_else(|| {
        error(
            owner,
            ValidationCode::UnobservableFact,
            Some(path),
            Some(root),
            format!("`{path}` reads `{root}`, which is not a declared observable root{context}"),
        )
    })?;
    Ok(Cursor {
        current,
        position,
        optional,
        access,
        context,
    })
}

/// The type of the caller attribute `caller.<attribute>` names (ess/16, beyond10x/ess#168).
fn caller_root<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    owner: &str,
) -> Result<E::Type, ExpressionError> {
    let root = path.namespace();
    let Some(name) = path.segments().get(1) else {
        return Err(error(
            owner,
            ValidationCode::UnobservableFact,
            Some(path),
            Some(root),
            format!("`{path}` names the caller without an attribute selector"),
        ));
    };
    environment.caller_attribute(name).ok_or_else(|| {
        error(
            owner,
            ValidationCode::UndeclaredReference,
            Some(path),
            Some(name),
            format!(
                "`{path}` reads caller attribute `{name}`, which not every actor that may \
                 invoke the command declares"
            ),
        )
    })
}

fn refuse_clock_reading<E: TypeEnvironment>(
    environment: &E,
    current: &E::Type,
    path: &FactPath,
    owner: &str,
) -> Result<(), ExpressionError> {
    if environment.is_clock_reading(current) {
        return Err(error(
                owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                format!(
                    "`{path}` is a clock reading; comparison requires observed source, epoch and formatter evidence"
                ),
            ));
    }
    Ok(())
}

// One step per shape; the enum attribute refusal (ess/23, beyond10x/ess#450) took it past the
// line limit.
#[allow(clippy::too_many_lines)]
fn resolve<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    owner: &str,
    bindings: &[Binding<E::Type>],
) -> Result<Resolution<E::Type>, ExpressionError> {
    let segments = path.segments();
    let Cursor {
        mut current,
        mut position,
        mut optional,
        mut access,
        context,
    } = root_cursor(environment, path, owner, bindings)?;
    let (mut declared, mut seen) = (current.to_string(), BTreeSet::new());
    loop {
        refuse_clock_reading(environment, &current, path, owner)?;
        let identity = current.to_string();
        if !seen.insert((identity.clone(), position)) {
            return Err(error(owner, ValidationCode::SelfReference, Some(path), segments.get(position).map(String::as_str),
                format!("`{path}` cannot resolve through the non-progress type cycle at `{identity}`{context}; traversed {}", seen.iter().map(|(name,_)| name.as_str()).collect::<Vec<_>>().join(", "))));
        }
        let shape = environment.shape(&current).map_err(|name| {
            error(
                owner,
                ValidationCode::UndeclaredReference,
                Some(path),
                segments
                    .get(position)
                    .or_else(|| segments.last())
                    .map(String::as_str),
                format!("`{path}` reaches `{name}`, which is not a declared type{context}"),
            )
        })?;
        match shape {
            Shape::Alias(of) => {
                current = of;
                access.depth += 1;
            }
            Shape::Optional(of) => {
                current = of;
                optional = true;
                access.depth += 1;
            }
            shape => {
                let Some(segment) = segments.get(position) else {
                    let (scalar, variants) = match shape {
                        Shape::Scalar(kind) => (Some(kind), None),
                        Shape::Enum(variants) => (Some(ScalarKind::Text), Some(variants)),
                        _ => (None, None),
                    };
                    return Ok(Resolution {
                        terminal: current,
                        declared,
                        scalar,
                        variants,
                        optional,
                        access,
                    });
                };
                let is_struct = matches!(shape, Shape::Struct);
                let boundary = match &shape {
                    Shape::List(_) => Some("a list"),
                    Shape::Map(_) => Some("a map"),
                    Shape::Union => Some("a union"),
                    Shape::Json => Some("a JSON value"),
                    _ => None,
                };
                if let Shape::Enum(variants) = &shape {
                    if let Some(refused) = attribute_read(
                        environment,
                        &current,
                        variants.len(),
                        (path, segment),
                        owner,
                        &context,
                    ) {
                        return Err(refused);
                    }
                }
                let next = match shape {
                    Shape::Struct => environment.member(&current, segment),
                    Shape::Scalar(ScalarKind::Text)
                        if text_selector(segment) && environment.is_string(&current) =>
                    {
                        let at = (position, optional, access);
                        return text_length(environment, path, owner, at, &context);
                    }
                    Shape::List(_) | Shape::Map(_) if segment == "count" => {
                        access.collection = true;
                        if let Some(next) = segments.get(position + 1) {
                            return Err(error(owner, ValidationCode::UnobservableFact, Some(path), Some(next),
                                format!("`{path}` cannot select `{next}` from collection count of type Integer (Number){context}")));
                        }
                        return Ok(count_of(environment, optional, access));
                    }
                    Shape::List(of) if canonical_ordinal(segment) => {
                        access.collection = true;
                        Some(of)
                    }
                    _ => None,
                };
                current = next.ok_or_else(|| {
                    let message = if is_struct {
                        format!("`{path}`: `{identity}` has no field `{segment}` (declared prefix `{declared}`){context}")
                    } else {
                        format!("`{path}` cannot select `{segment}` from `{declared}` (resolved prefix type `{identity}`){context}")
                    };
                    let mut failed = error(owner, ValidationCode::UnobservableFact, Some(path), Some(segment), message);
                    if boundary.is_some() {
                        failed.detail_mut().boundary = boundary;
                    }
                    failed
                })?;
                declared = current.to_string();
                position += 1;
                access.depth += 1;
            }
        }
    }
}

/// The selectors a `String` answers: `.count`, its length (ess/11), and `.utf8_bytes`, whose path
/// spelling [`utf8_bytes_path`] refuses (decision 11).
fn text_selector(segment: &str) -> bool {
    ["count", Derived::UTF8_BYTES].contains(&segment)
}

/// `.count` on a `String` at `(position, optional, access)`: the length of a text in Unicode scalar
/// values (beyond10x/ess#104).
///
/// Only a `String` has one — asked of the resolved terminal, so a newtype of one at any depth and
/// an `Optional` of one are admitted — and every other text scalar falls through to the
/// `cannot select` refusal it always had.
/// `.utf8_bytes` reaches here too, and is refused as a path: it is a derived operand.
fn text_length<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    owner: &str,
    (position, optional, mut access): (usize, bool, Access),
    context: &str,
) -> Result<Resolution<E::Type>, ExpressionError> {
    if path.segments().get(position).map(String::as_str) == Some(Derived::UTF8_BYTES) {
        return Err(utf8_bytes_path(environment, path, position, owner, context));
    }
    access.text_length = true;
    text_length_refusal(environment, path, position, owner, context)
        .map(|()| count_of(environment, optional, access))
}

/// A `.count` — of a collection or of a text — resolves to an `Integer`.
fn count_of<E: TypeEnvironment>(
    environment: &E,
    optional: bool,
    access: Access,
) -> Resolution<E::Type> {
    Resolution {
        terminal: environment.cardinality_type(),
        declared: "Integer".to_owned(),
        scalar: Some(ScalarKind::Number),
        variants: None,
        optional,
        access,
    }
}

/// The two refusals a text length can meet: a format before ess/11, and a selector past it.
fn text_length_refusal<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    position: usize,
    owner: &str,
    context: &str,
) -> Result<(), ExpressionError> {
    let segments = path.segments();
    let through = FactPath::from_segments(&segments[..=position]);
    if !environment.admits_text_length() {
        return Err(error(
            owner,
            ValidationCode::UnsupportedFormatVersion,
            Some(path),
            segments.get(position).map(String::as_str),
            format!("`{through}`: the length of a String requires specification format ess/11"),
        )
        .with_hint(crate::system::FormatVersion::V11.declaration_hint()));
    }
    if let Some(next) = segments.get(position + 1) {
        return Err(error(
            owner,
            ValidationCode::UnobservableFact,
            Some(path),
            Some(next),
            format!(
                "`{through}` is a text length of type Integer (Number); `{next}` selects nothing \
                 from it{context}"
            ),
        ));
    }
    Ok(())
}

/// The equality a `distinct` key resolved to `resolved` compares under
/// (`docs/design/expression-family-source22.md`, `distinct`): an enum through any newtype, or one of
/// the primitives `count_distinct` compares. `None` for every other terminal — a struct, list, map,
/// union or `Json` value, and a `Binary64`, `Duration` or `Bytes` scalar — which has no key equality.
pub fn distinct_key_kind<E: TypeEnvironment>(
    environment: &E,
    resolved: &Resolution<E::Type>,
) -> Option<DistinctKeyKind> {
    resolved.scalar?;
    if resolved.variants.is_some() {
        return Some(DistinctKeyKind::Enum);
    }
    match environment.primitive(&resolved.terminal)? {
        Primitive::Boolean => Some(DistinctKeyKind::Boolean),
        Primitive::Integer => Some(DistinctKeyKind::Integer),
        Primitive::Decimal => Some(DistinctKeyKind::Decimal),
        Primitive::String => Some(DistinctKeyKind::String),
        Primitive::Uuid => Some(DistinctKeyKind::Uuid),
        Primitive::Timestamp => Some(DistinctKeyKind::Timestamp),
        Primitive::Binary64 | Primitive::Duration | Primitive::Bytes | Primitive::Json => None,
    }
}

/// The refusal for `<text>.utf8_bytes` read as a path (`docs/design/expression-family-source22.md`,
/// final review decision 11): the UTF-8 byte length of a `String` is a derived comparison operand,
/// `{utf8_bytes: <text>}`, and never a fact at a path of its own. A comparison in an `ess/22`
/// source has already been resolved to the operand, so what still reads the path is another
/// position — a presence test, a value list, a text operator, a quantifier — a predicate assembled
/// without its source spelling, or a source before `ess/22`. Nothing is read after it.
fn utf8_bytes_path<E: TypeEnvironment>(
    environment: &E,
    path: &FactPath,
    position: usize,
    owner: &str,
    context: &str,
) -> ExpressionError {
    let segments = path.segments();
    let through = FactPath::from_segments(&segments[..=position]);
    let parent = FactPath::from_segments(&segments[..position]);
    let segment = segments.get(position).map(String::as_str);
    if !environment.admits_root_facts() {
        return error(
            owner,
            ValidationCode::UnsupportedFormatVersion,
            Some(path),
            segment,
            format!(
                "`{through}`: the UTF-8 byte length of a String requires specification format \
                 ess/22"
            ),
        )
        .with_hint(crate::system::FormatVersion::V22.declaration_hint());
    }
    if let Some(next) = segments.get(position + 1) {
        return error(
            owner,
            ValidationCode::UnobservableFact,
            Some(path),
            Some(next),
            format!(
                "`{through}` is the UTF-8 byte length of `{parent}`, an Integer; `{next}` selects \
                 nothing from it{context}"
            ),
        );
    }
    error(
        owner,
        ValidationCode::TypeMismatch,
        Some(path),
        segment,
        format!(
            "`{through}` is the UTF-8 byte length of `{parent}`, which is legal only as a \
             comparison operand, such as `{through} <= 255`, written `{{utf8_bytes: {parent}}}` \
             where a predicate is assembled; it is no field to test, list, match or quantify \
             over{context}"
        ),
    )
}

/// Reads `<parent>.utf8_bytes` on either side of every comparison as the UTF-8 byte length of the
/// text at `<parent>` (`docs/design/expression-family-source22.md`, "String `.utf8_bytes`",
/// decision 11) where it names no declared member — a struct member named `utf8_bytes` stays that
/// member — and `<parent>` resolves to a `String` through newtypes and `Optional`: a root, a dotted
/// path, a binder in scope, or, with `input_namespace`, `input.<path>` naming the input `<path>`.
/// Every other position keeps the path, which the checker refuses.
fn derive_selectors<E: TypeEnvironment>(
    environment: &E,
    predicate: Predicate,
    scope: &mut Vec<(Collection, String)>,
    input_namespace: bool,
) -> Predicate {
    match predicate {
        Predicate::Compare {
            left,
            op,
            right,
            kind,
        } => {
            let pairs: Vec<(&Collection, &str)> = scope
                .iter()
                .map(|(over, bind)| (over, bind.as_str()))
                .collect();
            let bindings = bindings_of(environment, &pairs);
            let derive = |operand: Operand| match operand {
                Operand::Fact(path) => {
                    derived_selector(environment, &bindings, &path, input_namespace)
                        .map_or(Operand::Fact(path), Operand::Derived)
                }
                other => other,
            };
            Predicate::Compare {
                left: derive(left),
                op,
                right: derive(right),
                kind,
            }
        }
        Predicate::All(children) => Predicate::All(
            children
                .into_iter()
                .map(|child| derive_selectors(environment, child, scope, input_namespace))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .into_iter()
                .map(|child| derive_selectors(environment, child, scope, input_namespace))
                .collect(),
        ),
        Predicate::Not(inner) => Predicate::Not(Box::new(derive_selectors(
            environment,
            *inner,
            scope,
            input_namespace,
        ))),
        Predicate::Forall(quantified) => Predicate::Forall(Box::new(derive_quantified(
            environment,
            *quantified,
            scope,
            input_namespace,
        ))),
        Predicate::Exists(quantified) => Predicate::Exists(Box::new(derive_quantified(
            environment,
            *quantified,
            scope,
            input_namespace,
        ))),
        other => other,
    }
}

fn derive_quantified<E: TypeEnvironment>(
    environment: &E,
    quantified: Quantified,
    scope: &mut Vec<(Collection, String)>,
    input_namespace: bool,
) -> Quantified {
    // The binder is typed where `key_kinds` types it: a collection written `input.<path>` in a
    // plain input guard is the input `<path>`, so `s.utf8_bytes` over `input.tags` reads the text
    // `s` as `{utf8_bytes: s}` does.
    let typed = quantified
        .over
        .map_fact(|over| typed_over(over, scope, input_namespace));
    scope.push((typed, quantified.bind.clone()));
    let body = derive_selectors(environment, quantified.body, scope, input_namespace);
    scope.pop();
    Quantified {
        over: quantified.over,
        bind: quantified.bind,
        body,
    }
}

/// The derived operand `path` spells, where it is `<parent>.utf8_bytes` naming no declared member
/// and `<parent>` resolves to a `String` here; see [`derive_selectors`].
fn derived_selector<E: TypeEnvironment>(
    environment: &E,
    bindings: &[Binding<E::Type>],
    path: &FactPath,
    input_namespace: bool,
) -> Option<Derived> {
    let (last, parent) = path.segments().split_last()?;
    if last != Derived::UTF8_BYTES || parent.is_empty() {
        return None;
    }
    if resolve(environment, path, "", bindings).is_ok() {
        return None;
    }
    let parent = FactPath::from_segments(parent);
    let namespace = crate::command::subject_fact::INPUT_NAMESPACE;
    let reading = if input_namespace
        && parent.namespace() == namespace
        && parent.segments().len() > 1
        && !bindings.iter().any(|binding| binding.name == namespace)
        && resolve(environment, &parent, "", bindings).is_err()
    {
        FactPath::from_segments(&parent.segments()[1..])
    } else {
        parent.clone()
    };
    let resolved = resolve(environment, &reading, "", bindings).ok()?;
    (resolved.scalar == Some(ScalarKind::Text) && environment.is_string(&resolved.terminal))
        .then_some(Derived::Utf8Bytes(parent))
}

fn canonical_ordinal(segment: &str) -> bool {
    segment == "0"
        || (!segment.starts_with('0')
            && !segment.is_empty()
            && segment.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Decides every bare word of an authored predicate against `environment`
/// (`docs/design/expression-family-source22.md`, A1), returning the resolved predicate.
///
/// In this order, for an unquoted, undotted word on the right of a comparison that no binder in
/// scope names (a binder was already read as the binder, #289):
///
/// 1. the left side is enum-backed and declares the word as a variant: the variant, so an admitted
///    `state == Open` keeps its meaning even beside a root named `Open`;
/// 2. the word is exactly an observable root of the environment: that fact — a root named `now`
///    included, which is why the current-time reading needs no root of that name;
/// 3. the text is `<binder | root | dotted path> ws? (+|-) ws? <magnitude>` whose base resolves here
///    and whose magnitude reads ([`OffsetMagnitude::parse`]): one constant offset of that fact (A2,
///    final review decision 4, rule 3a) — whatever the base's type, which the checker holds to
///    `Integer` or `Timestamp`;
/// 4. otherwise the text it always was.
///
/// Then, on either side of every comparison, `<text>.utf8_bytes` naming no declared member where
/// `<text>` is a `String` becomes the derived operand `{utf8_bytes: <text>}` (decision 11; see
/// `derive_selectors`), and two `Timestamp` facts are tagged to compare instants.
///
/// Nothing is refused here. [`check_predicate`] checks the result as it checks any predicate.
pub fn resolve_lexical<E: TypeEnvironment>(
    environment: &E,
    lexical: &lexical::LexicalPredicate,
) -> Predicate {
    resolve_lexical_reading(environment, lexical, false)
}

/// [`resolve_lexical`], with `input_namespace` saying whether `input.<path>` names the input
/// `<path>` here — a plain input guard whose command declares no root named `input`, which
/// [`read_input_namespace`] rewrites afterwards (decision 6) — so an offset's base written
/// `input.lower` resolves as `lower` does.
pub(crate) fn resolve_lexical_reading<E: TypeEnvironment>(
    environment: &E,
    lexical: &lexical::LexicalPredicate,
    input_namespace: bool,
) -> Predicate {
    let resolved = lexical.lower_scoped(
        &mut |left, _, spelling, scope| {
            let bindings = scope_bindings(environment, scope);
            let word = match spelling {
                lexical::Spelling::Word(word) => word,
                // A call spelling (beyond10x/ess#584): the expression it parses to, where it reads
                // one fact through a function; the checker admits it from `ess/27`. Any other call
                // stays text here, and `lexical::unread_calls` refuses it in every format.
                lexical::Spelling::Call(text) => {
                    return ess_primitives::expr::Expr::parse(text)
                        .ok()
                        .and_then(Derived::call)
                        .map_or_else(
                            || Operand::Literal(FactValue::Text(text.to_owned())),
                            Operand::Derived,
                        );
                }
                // A dotted path with a `-`: the fact it reads where it names one, else the offset
                // it also spells (`window.lower-5`), else the fact it always was, which the checker
                // refuses as unobservable as before.
                lexical::Spelling::Dotted(path) => {
                    if base_resolves(environment, &bindings, path, input_namespace) {
                        return Operand::Fact(path.clone());
                    }
                    return offset_spelled(
                        environment,
                        &bindings,
                        &path.to_string(),
                        input_namespace,
                    )
                    .map_or_else(|| Operand::Fact(path.clone()), Operand::Offset);
                }
            };
            word_operand(environment, &bindings, left, word, input_namespace)
        },
        &mut Vec::new(),
    );
    let resolved = if environment.admits_left_calls() {
        left_calls(resolved)
    } else {
        resolved
    };
    let resolved = derive_selectors(environment, resolved, &mut Vec::new(), input_namespace);
    let tagged = tag_instants(environment, resolved, &mut Vec::new());
    key_kinds(environment, tagged, &mut Vec::new(), input_namespace)
}

/// What an unquoted word, or unquoted text spelled `<fact> ± <magnitude>`, is on the right of
/// `left` (rules 1 to 4 of [`resolve_lexical`]): a variant of the enum `left` is, a root, one
/// constant offset of a fact, or the text it always was.
fn word_operand<E: TypeEnvironment>(
    environment: &E,
    bindings: &[Binding<E::Type>],
    left: &Operand,
    word: &str,
    input_namespace: bool,
) -> Operand {
    let variant = match left {
        Operand::Fact(path) => resolve(environment, path, "", bindings)
            .ok()
            .and_then(|resolved| resolved.variants)
            .is_some_and(|variants| variants.iter().any(|variant| variant == word)),
        Operand::Literal(_) | Operand::Offset(_) | Operand::Derived(_) => false,
    };
    let text = Operand::Literal(FactValue::Text(word.to_owned()));
    if variant {
        return text;
    }
    if environment.root(word).is_some() {
        if let Ok(path) = FactPath::new(word) {
            return Operand::Fact(path);
        }
    }
    offset_spelled(environment, bindings, word, input_namespace).map_or(text, Operand::Offset)
}

/// Every comparison of a String fact whose right side was written unquoted as an operator
/// between facts, `challenge != redirect_uri + input.verifier`: no offset, since a fact is no
/// magnitude, so [`resolve_lexical`] keeps the text, which a String admits, and the comparison
/// validated and compiled to that text. One refusal each, saying what it is; quoted, the same text
/// is the literal it spells. The compact reader marks only `+` and `-` after a fact as more than
/// text (rule 3a), so these are the operators found here.
pub(crate) fn operators_between_facts<E: TypeEnvironment>(
    environment: &E,
    lexical: &lexical::LexicalPredicate,
    input_namespace: bool,
) -> Vec<String> {
    let mut refused = Vec::new();
    lexical.lower_scoped(
        &mut |left, op, spelling, scope| {
            let unread = Operand::Literal(FactValue::Text(String::new()));
            let (lexical::Spelling::Word(word), Operand::Fact(compared)) = (spelling, left) else {
                return unread;
            };
            let bindings = scope_bindings(environment, scope);
            let string = resolved_here(environment, &bindings, compared, input_namespace)
                .is_some_and(|resolved| {
                    resolved.scalar == Some(ScalarKind::Text)
                        && environment.is_string(&resolved.terminal)
                });
            if !string
                || !matches!(
                    word_operand(environment, &bindings, left, word, input_namespace),
                    Operand::Literal(_)
                )
            {
                return unread;
            }
            let Ok(expr) = ess_primitives::expr::Expr::parse(word) else {
                return unread;
            };
            let reads = expr.reads();
            if reads.len() < 2
                || !reads
                    .iter()
                    .all(|path| base_resolves(environment, &bindings, path, input_namespace))
            {
                return unread;
            }
            refused.push(several_facts(
                &format!("{compared} {op} {word}"),
                word,
                &reads,
            ));
            unread
        },
        &mut Vec::new(),
    );
    refused
}

/// The refusal of `written`, a comparison whose right side `text` reads the facts `reads`: what
/// it was read as, and the one a comparison reads instead.
pub(crate) fn several_facts(written: &str, text: &str, reads: &[&FactPath]) -> String {
    let facts = reads
        .iter()
        .map(|path| format!("`{path}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "`{written}` reads `{text}` as text, but it is an expression of the facts {facts}: a \
         comparison reads one fact, one constant offset of a fact, or a function of exactly one \
         fact, and no specification format reads an expression of several facts there. Quoted, \
         \"{text}\" is the text it spells"
    )
}

/// Reads each function call the compact reader kept as text on the left of a comparison,
/// `coalesce(retries, 0) > 3`, as the expression it spells where that expression reads one fact
/// through a function (`ess/29`, beyond10x/ess#620). Text that is no such expression stays text,
/// and [`Checker::compare`] refuses it by name.
fn left_calls(predicate: Predicate) -> Predicate {
    let quantified = |quantified: Quantified| Quantified {
        over: quantified.over,
        bind: quantified.bind,
        body: left_calls(quantified.body),
    };
    match predicate {
        Predicate::Compare {
            left: Operand::Literal(FactValue::Text(text)),
            op,
            right,
            kind,
        } => {
            let left = ess_primitives::expr::Expr::parse(&text)
                .ok()
                .and_then(Derived::call)
                .map_or_else(
                    || Operand::Literal(FactValue::Text(text.clone())),
                    Operand::Derived,
                );
            Predicate::Compare {
                left,
                op,
                right,
                kind,
            }
        }
        Predicate::All(children) => Predicate::All(children.into_iter().map(left_calls).collect()),
        Predicate::Any(children) => Predicate::Any(children.into_iter().map(left_calls).collect()),
        Predicate::Not(inner) => Predicate::Not(Box::new(left_calls(*inner))),
        Predicate::Forall(inner) => Predicate::Forall(Box::new(quantified(*inner))),
        Predicate::Exists(inner) => Predicate::Exists(Box::new(quantified(*inner))),
        other => other,
    }
}

/// Writes the key kind of every `distinct` the source left it out of, read off the declarations
/// its key resolves to (`docs/design/expression-family-source22.md`, `distinct`), so the canonical
/// form carries it and no reader infers it from a spelling. A kind the source wrote is kept for
/// the checker to hold to the declarations; a key that resolves to no admitted domain keeps none,
/// and the checker refuses it by name. With `input_namespace`, a list written `input.<path>`
/// is typed as the input `<path>` (decision 6), which [`read_input_namespace`] rewrites afterwards.
fn key_kinds<E: TypeEnvironment>(
    environment: &E,
    predicate: Predicate,
    scope: &mut Vec<(Collection, String)>,
    input_namespace: bool,
) -> Predicate {
    let nested = |child: Predicate, scope: &mut Vec<(Collection, String)>| {
        key_kinds(environment, child, scope, input_namespace)
    };
    match predicate {
        Predicate::All(children) => Predicate::All(
            children
                .into_iter()
                .map(|child| nested(child, scope))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .into_iter()
                .map(|child| nested(child, scope))
                .collect(),
        ),
        Predicate::Not(inner) => Predicate::Not(Box::new(nested(*inner, scope))),
        Predicate::Forall(quantified) => Predicate::Forall(Box::new(kinds_in(
            environment,
            *quantified,
            scope,
            input_namespace,
        ))),
        Predicate::Exists(quantified) => Predicate::Exists(Box::new(kinds_in(
            environment,
            *quantified,
            scope,
            input_namespace,
        ))),
        Predicate::Distinct(distinct) => Predicate::Distinct(Box::new(with_key_kind(
            environment,
            *distinct,
            scope,
            input_namespace,
        ))),
        other => other,
    }
}

/// [`key_kinds`] in a quantifier body, its binder in scope.
fn kinds_in<E: TypeEnvironment>(
    environment: &E,
    quantified: Quantified,
    scope: &mut Vec<(Collection, String)>,
    input_namespace: bool,
) -> Quantified {
    let typed = quantified
        .over
        .map_fact(|over| typed_over(over, scope, input_namespace));
    scope.push((typed, quantified.bind.clone()));
    let body = key_kinds(environment, quantified.body, scope, input_namespace);
    scope.pop();
    Quantified {
        over: quantified.over,
        bind: quantified.bind,
        body,
    }
}

/// The path a collection is typed at: `over`, or with `input_namespace` the input `<path>` that
/// `input.<path>` names where no binder is called `input` (decision 6).
fn typed_over(over: &FactPath, scope: &[(Collection, String)], input_namespace: bool) -> FactPath {
    let namespace = crate::command::subject_fact::INPUT_NAMESPACE;
    if input_namespace
        && over.namespace() == namespace
        && over.segments().len() > 1
        && !scope.iter().any(|(_, bind)| bind == namespace)
    {
        FactPath::from_segments(&over.segments()[1..])
    } else {
        over.clone()
    }
}

/// [`Distinct`] with its key kind read off the declarations under `scope`.
fn with_key_kind<E: TypeEnvironment>(
    environment: &E,
    mut distinct: Distinct,
    scope: &[(Collection, String)],
    input_namespace: bool,
) -> Distinct {
    if distinct.key_kind.is_some() {
        return distinct;
    }
    let over = Collection::Fact(typed_over(&distinct.over, scope, input_namespace));
    let mut pairs: Vec<(&Collection, &str)> = scope
        .iter()
        .map(|(over, bind)| (over, bind.as_str()))
        .collect();
    pairs.push((&over, distinct.bind.as_str()));
    let bindings = bindings_of(environment, &pairs);
    distinct.key_kind = resolve(environment, &distinct.key_path(), "", &bindings)
        .ok()
        .and_then(|resolved| distinct_key_kind(environment, &resolved));
    distinct
}

/// The first way `text` splits into `<base> ± <magnitude>` ([`OffsetOperand::spellings`]) whose base
/// resolves under `bindings` and whose magnitude reads, as the offset it spells.
fn offset_spelled<E: TypeEnvironment>(
    environment: &E,
    bindings: &[Binding<E::Type>],
    text: &str,
    input_namespace: bool,
) -> Option<OffsetOperand> {
    OffsetOperand::spellings(text)
        .into_iter()
        .find_map(|(base, direction, magnitude)| {
            let magnitude = OffsetMagnitude::parse(magnitude)?;
            base_resolves(environment, bindings, &base, input_namespace).then_some(OffsetOperand {
                base,
                direction,
                magnitude,
            })
        })
}

/// Text that begins with one dotted word naming a view parameter or a command input
/// (`param.queues`, `input.limits.max`): that word, and the rest of the text after it, trimmed —
/// empty where the word is the whole text. `None` for any other text.
fn parameter_spelling(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let (namespace, name) = word.split_once('.')?;
    let identifier = |segment: &str| {
        segment
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    (matches!(namespace, "param" | "input") && name.split('.').all(identifier))
        .then(|| (word, rest.trim()))
}

/// Which membership a refused parameter operand was written under (beyond10x/ess#438).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Membership {
    /// `in`, `any_of`, `one_of`.
    AnyOf,
    /// `not_in`, `none_of`.
    NoneOf,
    /// `in_ignore_case`.
    Folded,
}

/// What a parameter or input word names, for the rewrite a refusal suggests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// A `List` or a `Map`: a quantifier ranges over it.
    Collection,
    /// One scalar value: an equality compares with it.
    Value,
}

/// The hint for a comparison operand that starts with a parameter or an input and goes on as text
/// (`param.limit_s * 1000`, beyond10x/ess#438): a comparison has no arithmetic but one constant
/// offset, and a scale belongs before the read, in the unit the parameter is declared in.
fn scaled_parameter(text: &str) -> Option<String> {
    let (word, rest) = parameter_spelling(text)?;
    if rest.is_empty() {
        return None;
    }
    let constant = rest
        .split(|c: char| !c.is_ascii_digit())
        .rfind(|digits| !digits.is_empty())
        .unwrap_or("1");
    Some(format!(
        "`{text}` is read as text, because a comparison does no arithmetic but one constant \
         offset of a fact, such as `{word} + {constant}`: declare the parameter in the unit the \
         field is stored in, and convert at the adapter before the read"
    ))
}

/// Whether an offset's base names something here: a binder in scope, a root, or a dotted path
/// through either — and, with `input_namespace`, `input.<path>` naming the input `<path>`.
fn base_resolves<E: TypeEnvironment>(
    environment: &E,
    bindings: &[Binding<E::Type>],
    base: &FactPath,
    input_namespace: bool,
) -> bool {
    resolved_here(environment, bindings, base, input_namespace).is_some()
}

/// What `path` resolves to here, read as [`base_resolves`] reads it.
fn resolved_here<E: TypeEnvironment>(
    environment: &E,
    bindings: &[Binding<E::Type>],
    path: &FactPath,
    input_namespace: bool,
) -> Option<Resolution<E::Type>> {
    if let Ok(resolved) = resolve(environment, path, "", bindings) {
        return Some(resolved);
    }
    let namespace = crate::command::subject_fact::INPUT_NAMESPACE;
    if !input_namespace
        || path.namespace() != namespace
        || path.segments().len() < 2
        || bindings.iter().any(|binding| binding.name == namespace)
    {
        return None;
    }
    resolve(
        environment,
        &FactPath::from_segments(&path.segments()[1..]),
        "",
        bindings,
    )
    .ok()
}

/// Tags every comparison of two facts that both resolve to `Timestamp` to compare instants
/// (`docs/design/expression-family-source22.md`, final review decision 2), so a reader with no
/// declared types compares the instants and never the spellings. Everything else is unchanged.
fn tag_instants<E: TypeEnvironment>(
    environment: &E,
    predicate: Predicate,
    scope: &mut Vec<(Collection, String)>,
) -> Predicate {
    match predicate {
        Predicate::Compare {
            left: Operand::Fact(left),
            op,
            right: Operand::Fact(right),
            kind: CompareKind::Value,
        } => {
            let pairs: Vec<(&Collection, &str)> = scope
                .iter()
                .map(|(over, bind)| (over, bind.as_str()))
                .collect();
            let bindings = bindings_of(environment, &pairs);
            let instant = |path: &FactPath| {
                resolve(environment, path, "", &bindings).is_ok_and(|resolved| {
                    resolved.scalar.is_some() && environment.is_instant(&resolved.terminal)
                })
            };
            let kind = if instant(&left) && instant(&right) {
                CompareKind::Instant
            } else {
                CompareKind::Value
            };
            Predicate::Compare {
                left: Operand::Fact(left),
                op,
                right: Operand::Fact(right),
                kind,
            }
        }
        Predicate::All(children) => Predicate::All(
            children
                .into_iter()
                .map(|child| tag_instants(environment, child, scope))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .into_iter()
                .map(|child| tag_instants(environment, child, scope))
                .collect(),
        ),
        Predicate::Not(inner) => Predicate::Not(Box::new(tag_instants(environment, *inner, scope))),
        Predicate::Forall(quantified) => {
            Predicate::Forall(Box::new(tag_quantified(environment, *quantified, scope)))
        }
        Predicate::Exists(quantified) => {
            Predicate::Exists(Box::new(tag_quantified(environment, *quantified, scope)))
        }
        other => other,
    }
}

fn tag_quantified<E: TypeEnvironment>(
    environment: &E,
    quantified: Quantified,
    scope: &mut Vec<(Collection, String)>,
) -> Quantified {
    scope.push((quantified.over.clone(), quantified.bind.clone()));
    let body = tag_instants(environment, quantified.body, scope);
    scope.pop();
    Quantified {
        over: quantified.over,
        bind: quantified.bind,
        body,
    }
}

/// The binders `scope` introduces, typed as [`Checker::quantified`] types them.
fn scope_bindings<E: TypeEnvironment>(
    environment: &E,
    scope: &[&lexical::LexicalQuantified],
) -> Vec<Binding<E::Type>> {
    let pairs: Vec<(&Collection, &str)> = scope
        .iter()
        .map(|quantified| (&quantified.over, quantified.bind.as_str()))
        .collect();
    bindings_of(environment, &pairs)
}

/// The binders of `(collection, binder)` pairs, outermost first, typed as
/// [`Checker::quantified`] types them.
fn bindings_of<E: TypeEnvironment>(
    environment: &E,
    scope: &[(&Collection, &str)],
) -> Vec<Binding<E::Type>> {
    let mut bindings: Vec<Binding<E::Type>> = Vec::new();
    for (over, bind) in scope {
        let over = match over {
            Collection::Fact(over) => over,
            // A row of an entity, where this environment admits one: its fields are members.
            Collection::Rows { entity } => {
                let reference = match environment.related_rows(entity) {
                    RelatedRows::Admitted(row) => Some(row),
                    RelatedRows::Reported | RelatedRows::NotHere => None,
                };
                bindings.push(Binding {
                    name: (*bind).to_owned(),
                    reference,
                    access: Access {
                        collection: true,
                        text_length: false,
                        depth: 1,
                    },
                    optional: false,
                });
                continue;
            }
        };
        let target = resolve(environment, over, "", &bindings).ok();
        let reference =
            target
                .as_ref()
                .and_then(|target| match environment.shape(&target.terminal) {
                    Ok(Shape::List(element) | Shape::Map(element)) if target.scalar.is_none() => {
                        Some(element)
                    }
                    _ => None,
                });
        bindings.push(Binding {
            name: (*bind).to_owned(),
            reference,
            access: Access {
                collection: true,
                text_length: false,
                depth: target.as_ref().map_or(0, |target| target.access.depth + 1),
            },
            optional: target.is_some_and(|target| target.optional),
        });
    }
    bindings
}

/// A command's input guard with `input.<path>` read as the input `<path>` names
/// (`docs/design/expression-family-source22.md`, A1, decision 6).
///
/// For a command that declares no input field named `input`, the caller's guard: the plain `when:`
/// reads the command's input as its roots, so `input.depends_on` is `depends_on`. A path under a
/// binder named `input` is the binder's and is left alone, and so is a bare `input`, which the
/// checker refuses as the root it is not.
pub fn read_input_namespace(predicate: &Predicate) -> Predicate {
    fn strip(path: &FactPath, bound: &[&str]) -> FactPath {
        let namespace = crate::command::subject_fact::INPUT_NAMESPACE;
        if path.namespace() == namespace && path.segments().len() > 1 && !bound.contains(&namespace)
        {
            FactPath::from_segments(&path.segments()[1..])
        } else {
            path.clone()
        }
    }
    fn operand(operand: &Operand, bound: &[&str]) -> Operand {
        operand.map_path(|path| strip(path, bound))
    }
    fn walk<'a>(predicate: &'a Predicate, bound: &mut Vec<&'a str>) -> Predicate {
        match predicate {
            Predicate::Always | Predicate::Never => predicate.clone(),
            Predicate::All(children) => {
                Predicate::All(children.iter().map(|child| walk(child, bound)).collect())
            }
            Predicate::Any(children) => {
                Predicate::Any(children.iter().map(|child| walk(child, bound)).collect())
            }
            Predicate::Not(inner) => Predicate::Not(Box::new(walk(inner, bound))),
            Predicate::Trimmed(inner) => Predicate::Trimmed(Box::new(walk(inner, bound))),
            Predicate::Compare {
                left,
                op,
                right,
                kind,
            } => Predicate::Compare {
                kind: *kind,
                left: operand(left, bound),
                op: *op,
                right: operand(right, bound),
            },
            Predicate::Truthy(path) => Predicate::Truthy(strip(path, bound)),
            Predicate::Defined(path) => Predicate::Defined(strip(path, bound)),
            Predicate::AnyOf { path, values } => Predicate::AnyOf {
                path: strip(path, bound),
                values: values.clone(),
            },
            Predicate::NoneOf { path, values } => Predicate::NoneOf {
                path: strip(path, bound),
                values: values.clone(),
            },
            // `{input: <name>}` reads the input root too (beyond10x/ess#200).
            Predicate::TextMatch { path, op, value } => Predicate::TextMatch {
                path: strip(path, bound),
                op: *op,
                value: value.map_path(|read| strip(read, bound)),
            },
            Predicate::FoldMatch { path, op, values } => Predicate::FoldMatch {
                path: strip(path, bound),
                op: *op,
                values: values.clone(),
            },
            Predicate::Forall(quantified) => {
                Predicate::Forall(Box::new(quantifier(quantified, bound)))
            }
            Predicate::Exists(quantified) => {
                Predicate::Exists(Box::new(quantifier(quantified, bound)))
            }
            // The key is read under the binder; only the list is a free path.
            Predicate::Distinct(distinct) => Predicate::Distinct(Box::new(Distinct {
                over: strip(&distinct.over, bound),
                ..(**distinct).clone()
            })),
            Predicate::Window(window) => Predicate::Window(Box::new(CalendarWindow {
                at: match &window.at {
                    WindowInstant::Fact(path) => WindowInstant::Fact(strip(path, bound)),
                    WindowInstant::Now => WindowInstant::Now,
                },
                ..(**window).clone()
            })),
        }
    }
    fn quantifier<'a>(quantified: &'a Quantified, bound: &mut Vec<&'a str>) -> Quantified {
        let over = quantified.over.map_fact(|over| strip(over, bound));
        bound.push(&quantified.bind);
        let body = walk(&quantified.body, bound);
        bound.pop();
        Quantified {
            over,
            bind: quantified.bind.clone(),
            body,
        }
    }
    walk(predicate, &mut Vec::new())
}

/// Check every child and operand without evaluating or rewriting the predicate.
pub fn check_predicate<E: TypeEnvironment>(
    environment: &E,
    predicate: &Predicate,
    owner: &str,
) -> Checked<E::Type> {
    let mut checker = Checker {
        environment,
        owner,
        bindings: Vec::new(),
        checked: Checked {
            errors: Vec::new(),
            reads: Vec::new(),
            parameters: BTreeSet::new(),
            current_time: Vec::new(),
        },
        coalescing: None,
    };
    checker.predicate(predicate);
    checker.checked
}

struct Checker<'a, E: TypeEnvironment> {
    environment: &'a E,
    owner: &'a str,
    bindings: Vec<Binding<E::Type>>,
    checked: Checked<E::Type>,
    /// While the left of `coalesce(<field>, <literal>) <op> <literal>` is checked in a selector's
    /// `where:`, whether the format admits it there ([`TypeEnvironment::coalesces_candidate`]).
    coalescing: Option<bool>,
}

// Each flag is one question the environment answers of the terminal type, asked by a different
// comparison rule; `command.rs` keeps its outcome flags the same way.
#[allow(clippy::struct_excessive_bools)]
struct ValueType {
    declared: String,
    /// The type that declares `variants`, which is not always `declared`.
    ///
    /// `declared` is the fact's *declared* type; through a newtype that is the wrapper, and the
    /// variants belong to the enum the wrapper transparently aliases. Naming only the wrapper
    /// leaves the reader to open it, read its `of:`, and open the enum — and the enum is the
    /// declaration they have to edit to make the literal legal.
    declaring_variants: Option<String>,
    scalar: Option<ScalarKind>,
    variants: Option<Vec<String>>,
    /// Whether the terminal type is `Timestamp`, ordered by the RFC 3339 instant it names.
    instant: bool,
    /// Whether the terminal type is `Duration`, which has no ordering.
    duration: bool,
    /// Whether the terminal type is `String`, which a string operator applies to.
    string: bool,
    /// Whether the terminal type is `Integer`, which an Integer offset moves (A2).
    integer: bool,
    /// What a function of a fact computes (`ess/27`, beyond10x/ess#584); `None` for every other
    /// operand, whose type the flags above say.
    computes: Option<ess_primitives::expr::Kind>,
}

impl<E: TypeEnvironment> Checker<'_, E> {
    fn read(&mut self, path: &FactPath, collection_target: bool) -> Option<Resolution<E::Type>> {
        let binder = self
            .bindings
            .iter()
            .rev()
            .find(|binding| binding.name == path.namespace());
        let free = binder.is_none();
        if binder.is_some_and(|binding| binding.reference.is_none()) {
            return None;
        }
        if free
            && self.environment.has_parameters()
            && path.namespace() == self.environment.parameter_namespace()
        {
            if let Some(name) = path.segments().get(1) {
                self.checked.parameters.insert(name.clone());
            }
        }
        match resolve(self.environment, path, self.owner, &self.bindings) {
            Ok(resolution) => {
                self.checked.reads.push(Read {
                    path: path.clone(),
                    free,
                    collection_target,
                    resolution: resolution.clone(),
                });
                Some(resolution)
            }
            Err(error) => {
                self.checked.errors.push(error);
                None
            }
        }
    }

    /// What a resolved read is, as an operand.
    fn typed(&self, resolved: Resolution<E::Type>) -> ValueType {
        ValueType {
            instant: self.environment.is_instant(&resolved.terminal),
            duration: self.environment.is_duration(&resolved.terminal),
            string: self.environment.is_string(&resolved.terminal),
            integer: self.environment.is_integer(&resolved.terminal),
            declaring_variants: resolved
                .variants
                .is_some()
                .then(|| resolved.terminal.to_string()),
            declared: resolved.declared,
            scalar: resolved.scalar,
            variants: resolved.variants,
            computes: None,
        }
    }

    fn operand(&mut self, operand: &Operand) -> Option<ValueType> {
        match operand {
            Operand::Fact(path) => self.read(path, false).map(|resolved| self.typed(resolved)),
            // An offset is a value of its base's type, which `offset` holds to the magnitude.
            Operand::Offset(offset) => self
                .read(&offset.base, false)
                .map(|resolved| self.typed(resolved)),
            Operand::Derived(derived) => self.derived(derived),
            Operand::Literal(value) => {
                let scalar = ScalarKind::literal(value);
                Some(ValueType {
                    declared: format!("{scalar} literal `{value}`"),
                    declaring_variants: None,
                    scalar: Some(scalar),
                    variants: None,
                    instant: false,
                    duration: false,
                    string: false,
                    integer: false,
                    computes: None,
                })
            }
        }
    }

    /// A derived operand (`docs/design/expression-family-source22.md`, decision 11): from `ess/22`,
    /// the UTF-8 byte length of a `String` — through newtypes and `Optional` — which is an
    /// `Integer`. The parent is read like any fact, so a producer publishes the text it measures.
    fn derived(&mut self, derived: &Derived) -> Option<ValueType> {
        if let Derived::Call(expr) = derived {
            return self.call(derived, expr);
        }
        let parent = derived.parent();
        if !self.environment.admits_root_facts() {
            self.checked.errors.push(
                error(
                    self.owner,
                    ValidationCode::UnsupportedFormatVersion,
                    Some(parent),
                    None,
                    format!(
                        "`{derived}`, the UTF-8 byte length of `{parent}`, requires specification \
                     format ess/22"
                    ),
                )
                .with_hint(crate::system::FormatVersion::V22.declaration_hint()),
            );
            return None;
        }
        let resolved = self.read(parent, false)?;
        if resolved.scalar != Some(ScalarKind::Text)
            || !self.environment.is_string(&resolved.terminal)
        {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(parent),
                None,
                format!(
                    "`{derived}` measures the UTF-8 bytes of a String, and `{parent}` is `{}`; \
                     Bytes, Timestamp, Uuid, enums, numbers and collections have no UTF-8 byte \
                     length",
                    resolved.declared
                ),
            ));
            return None;
        }
        Some(ValueType {
            declared: format!("{derived} (Integer)"),
            declaring_variants: None,
            scalar: Some(ScalarKind::Number),
            variants: None,
            instant: false,
            duration: false,
            string: false,
            integer: true,
            computes: None,
        })
    }

    /// Whether the declared format is below what `expr` needs, refused naming the format: any
    /// function needs `ess/27`, and a function added later the format that added it (`split_part`,
    /// `ess/40`).
    fn call_below_format(&mut self, parent: &FactPath, expr: &ess_primitives::expr::Expr) -> bool {
        let (message, since) = if !self.environment.admits_calls() {
            (
                format!(
                    "`{expr}` reads `{parent}` through a function, which requires specification \
                     format ess/27; below it, quote the text to compare with it"
                ),
                crate::system::FormatVersion::V27,
            )
        } else if let Some((function, since)) = self.environment.function_below(expr) {
            (
                format!(
                    "`{expr}` calls `{}`, which requires specification format {since}",
                    function.name()
                ),
                since,
            )
        } else {
            return false;
        };
        self.checked.errors.push(
            error(
                self.owner,
                ValidationCode::UnsupportedFormatVersion,
                Some(parent),
                None,
                message,
            )
            .with_hint(since.declaration_hint()),
        );
        true
    }

    /// A function of one fact (`ess/27`, beyond10x/ess#584): admitted in a command outcome's
    /// guards from `ess/27`, its one read typed as any fact is, and the expression typed over it by
    /// the shared rules ([`ess_primitives::expr::Expr::infer`]), each misuse refused naming the
    /// function and the type it takes.
    fn call(&mut self, derived: &Derived, expr: &ess_primitives::expr::Expr) -> Option<ValueType> {
        use ess_primitives::expr::Kind;
        let parent = derived.parent();
        if self.call_below_format(parent, expr) {
            return None;
        }
        // A selector's `where:` compares `coalesce(<field>, <literal>)` with a literal from
        // `ess/30` (beyond10x/ess#627); below it the refusal stands, its hint naming the format.
        let coalescing = self.coalescing.take();
        if !self.environment.calls_here() && coalescing != Some(true) {
            let mut refused = error(
                self.owner,
                ValidationCode::UnsupportedConstruct,
                Some(parent),
                None,
                format!(
                    "`{expr}` computes a value from `{parent}`, and a function of a fact is \
                     admitted only in a command outcome's guards (`when:`, `when_subject:`, \
                     `when_related:`); compare stored values here, or move the rule into the \
                     command's guard"
                ),
            );
            if coalescing == Some(false) {
                let raise = crate::system::FormatVersion::V30.declaration_hint();
                refused.detail_mut().hint = Some(format!(
                    "{raise}, where a selector's `where:` compares `{expr}` with a literal, an \
                     absent `{parent}` reading as the default"
                ));
            }
            self.checked.errors.push(refused);
            return None;
        }
        let resolved = self.read(parent, false)?;
        let primitive = self.environment.function_primitive(&resolved.terminal);
        let kind = match primitive {
            Some(Primitive::Integer) => Some(Kind::Integer),
            Some(Primitive::Decimal) => Some(Kind::Decimal),
            Some(Primitive::Timestamp) => Some(Kind::Timestamp),
            Some(Primitive::Duration) => Some(Kind::Duration),
            Some(Primitive::String) => Some(Kind::String),
            Some(Primitive::Bytes) => Some(Kind::Bytes),
            Some(Primitive::Boolean) => Some(Kind::Boolean),
            _ => None,
        };
        let Some(kind) = kind else {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(parent),
                None,
                format!(
                    "`{expr}` reads `{parent}`, which is `{}`; a function reads an Integer, a \
                     Decimal, a Timestamp, a Duration, a String, Bytes or a Boolean",
                    resolved.declared
                ),
            ));
            return None;
        };
        let read = ess_primitives::expr::ExprType {
            kind,
            optional: resolved.optional,
        };
        let typed = match expr.infer(&|_| Ok(read)) {
            Ok(typed) => typed,
            Err(refused) => {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(parent),
                    None,
                    format!("{refused}; `{parent}` is `{}`", resolved.declared),
                ));
                return None;
            }
        };
        Some(ValueType {
            declared: format!("{expr} ({})", typed.kind),
            declaring_variants: None,
            scalar: Some(match typed.kind {
                Kind::Integer | Kind::Decimal => ScalarKind::Number,
                Kind::Boolean => ScalarKind::Bool,
                Kind::Timestamp | Kind::Duration | Kind::String | Kind::Bytes => ScalarKind::Text,
            }),
            variants: None,
            instant: typed.kind == Kind::Timestamp,
            duration: typed.kind == Kind::Duration,
            string: typed.kind == Kind::String,
            integer: typed.kind == Kind::Integer,
            computes: Some(typed.kind),
        })
    }

    fn mismatch(
        &mut self,
        expression: &Predicate,
        operator: &str,
        left: &ValueType,
        right: Option<&ValueType>,
    ) {
        let describe = |value: &ValueType| {
            format!(
                "`{}` ({})",
                value.declared,
                value
                    .scalar
                    .map_or_else(|| "aggregate".to_owned(), |kind| kind.to_string())
            )
        };
        let operands = right.map_or_else(
            || describe(left),
            |right| format!("{} and {}", describe(left), describe(right)),
        );
        let unreadable = match expression {
            Predicate::Truthy(path) | Predicate::Defined(path) => Some(path),
            Predicate::AnyOf { path, .. }
            | Predicate::NoneOf { path, .. }
            | Predicate::TextMatch { path, .. }
            | Predicate::FoldMatch { path, .. }
                if left.scalar.is_none() =>
            {
                Some(path)
            }
            Predicate::Trimmed(inner) if left.scalar.is_none() => inner.trimmed_subject(),
            Predicate::Compare {
                left: Operand::Fact(path),
                ..
            } if left.scalar.is_none() => Some(path),
            Predicate::Compare {
                right: Operand::Fact(path),
                ..
            } if right.is_some_and(|value| value.scalar.is_none()) => Some(path),
            _ => None,
        };
        let hint = match expression {
            Predicate::Compare { left, right, .. } => [left, right]
                .into_iter()
                .find_map(|operand| match operand {
                    Operand::Literal(FactValue::Text(text)) => scaled_parameter(text),
                    _ => None,
                })
                .map(|hint| format!("; {hint}"))
                .unwrap_or_default(),
            _ => String::new(),
        };
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            unreadable,
            None,
            format!("`{expression}`: operator `{operator}` does not admit {operands}{hint}"),
        ));
    }

    /// A membership operand spelled as one dotted word naming a view parameter or a command input
    /// (`queue_id: {in: param.queues}`, beyond10x/ess#438): a membership list — `in`, `not_in` and
    /// their aliases, and `in_ignore_case` — holds literal values only, so the word is the text it
    /// spells and the list never reads what the caller sent. Refused in every format and against
    /// every field type — a `String` field would otherwise admit the text silently — naming the
    /// form that asks the question of what the word names ([`Self::membership_hint`]). `true` when
    /// refused.
    fn membership_parameter(
        &mut self,
        expression: &Predicate,
        path: &FactPath,
        value: &FactValue,
        membership: Membership,
    ) -> bool {
        let FactValue::Text(text) = value else {
            return false;
        };
        let Some((word, "")) = parameter_spelling(text) else {
            return false;
        };
        let hint = self.membership_hint(path, word, membership);
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            Some(path),
            None,
            format!(
                "`{expression}` reads `{word}` as the text literal \"{word}\", not what it names: \
                 a membership list holds literal values only. {hint}"
            ),
        ));
        true
    }

    /// The rewrite of `path` in, or not in, what `word` names: membership in a `List` or a `Map`
    /// through `exists:`, which is refused over anything else; equality with a single value; and,
    /// where `word` names nothing here, no rewrite. `in_ignore_case` loses its case folding in
    /// either rewrite, and the hint says so.
    fn membership_hint(&self, path: &FactPath, word: &str, membership: Membership) -> String {
        let negated = membership == Membership::NoneOf;
        let exact = if membership == Membership::Folded {
            ", which compares exactly rather than ignoring case"
        } else {
            ""
        };
        match self.named(word) {
            Some(Named::Collection) => {
                let exists = format!("exists: {{in: {word}, as: x, that: {path} == x}}");
                let form = if negated {
                    format!("not: {{{exists}}}")
                } else {
                    exists
                };
                format!(
                    "To ask whether `{path}` is {}one of the values `{word}` holds, write \
                     `{form}`{exact}",
                    if negated { "not " } else { "" }
                )
            }
            Some(Named::Value) => format!(
                "`{word}` is one value, not a list: write `{path} {} {word}`{exact}",
                if negated { "!=" } else { "==" }
            ),
            None => format!(
                "`{word}` names no list or value here; membership in a list the caller sends is \
                 written `exists: {{in: <list>, as: x, that: {path} == x}}`"
            ),
        }
    }

    /// What a `param.<name>` or `input.<name>` word names here, read without recording a read or
    /// an error: an `input.<path>` also names the input `<path>` where the place reads its input
    /// fields bare.
    fn named(&self, word: &str) -> Option<Named> {
        let path = FactPath::new(word).ok()?;
        let namespace = crate::command::subject_fact::INPUT_NAMESPACE;
        let resolved = resolve(self.environment, &path, self.owner, &self.bindings)
            .ok()
            .or_else(|| {
                (path.namespace() == namespace && path.segments().len() > 1)
                    .then(|| {
                        resolve(
                            self.environment,
                            &FactPath::from_segments(&path.segments()[1..]),
                            self.owner,
                            &self.bindings,
                        )
                        .ok()
                    })
                    .flatten()
            })?;
        if resolved.scalar.is_some() {
            return Some(Named::Value);
        }
        matches!(
            self.environment.shape(&resolved.terminal),
            Ok(Shape::List(_) | Shape::Map(_))
        )
        .then_some(Named::Collection)
    }

    fn enum_literal(&mut self, expression: &Predicate, typed: &ValueType, literal: &FactValue) {
        let (Some(variants), FactValue::Text(text)) = (&typed.variants, literal) else {
            return;
        };
        if !variants.contains(text) {
            let path = match expression {
                Predicate::Compare {
                    left: Operand::Fact(path),
                    ..
                }
                | Predicate::Compare {
                    right: Operand::Fact(path),
                    ..
                }
                | Predicate::AnyOf { path, .. }
                | Predicate::NoneOf { path, .. } => path.to_string(),
                _ => typed.declared.clone(),
            };
            let names = variants
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ");
            // The enum, not the field's declared type: `story:enum-variant-in-an-entity-invariant`
            // asks that the refusal name the declaration the author has to edit, so the fix is one
            // lookup away. Through a newtype those differ, and the wrapper is kept beside the enum
            // rather than in place of it — the reader still needs to know how the field reached it.
            let declaring = typed
                .declaring_variants
                .as_deref()
                .unwrap_or(&typed.declared);
            let reached = if declaring == typed.declared {
                String::new()
            } else {
                format!(", reached through `{}`", typed.declared)
            };
            self.checked.errors.push(error(self.owner, ValidationCode::UndeclaredReference, None, None,
                format!("`{expression}` compares `{path}` to `{text}`, which `{declaring}` (Text{reached}) does not declare as an enum variant; values: {names}")));
        }
    }

    /// A text literal compared with a fact, held to what the evaluator will actually do with it.
    ///
    /// A right-hand side without a dot is a literal, so `ends_at > starts_at` compares `ends_at`
    /// with the text `"starts_at"`. Validation accepted that and synthesis could not decide it
    /// (beyond10x/ess#74), so a bare word naming a declared field — and not a variant of the enum
    /// it is compared with — is refused with the spelling that reads the field. An ordering against
    /// a `Timestamp` needs an RFC 3339 instant, which is the only text synthesis can order.
    fn text_literal(
        &mut self,
        expression: &Predicate,
        fact: &Operand,
        op: CompareOp,
        literal: &Operand,
        typed: &ValueType,
    ) {
        let (Operand::Fact(path), Operand::Literal(FactValue::Text(text))) = (fact, literal) else {
            return;
        };
        let enum_variant = typed
            .variants
            .as_ref()
            .is_some_and(|variants| variants.contains(text));
        if !enum_variant && self.environment.root(text).is_some() {
            let message = if self.environment.resolves_bare_words() {
                format!(
                    "`{expression}` reads `{text}` as the text literal \"{text}\", not the field \
                     `{text}`: a quoted word, like the equality shorthand, is always text. To \
                     compare with the field, write it unquoted, such as `{path} {op} {text}`"
                )
            } else {
                format!(
                    "`{expression}` reads `{text}` as the text literal \"{text}\", not the field \
                     `{text}`: a right-hand side without a dot is a literal. To compare two fields, \
                     declare them in one struct and compare its members, such as \
                     `window.{path} {op} window.{text}`"
                )
            };
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                message,
            ));
            return;
        }
        // An unquoted bare word naming a binder in scope already reads the binder
        // (beyond10x/ess#289). What is still text here was quoted or written in the equality
        // shorthand, which is always a literal: the same misread, refused the same way.
        if !enum_variant && self.bindings.iter().any(|binding| binding.name == *text) {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                format!(
                    "`{expression}` reads `{text}` as the text literal \"{text}\", not the binder \
                     `{text}`: the equality shorthand and a quoted word are always text. To compare \
                     with the binder, write it bare in a comparison, such as `{path} {op} {text}`"
                ),
            ));
            return;
        }
        // Only where text is no value of the fact anyway: a `String` compared with `read-only` beside
        // a field named `read` keeps its text, quoted or not (rule 3a reads only a magnitude).
        let offset_typed = typed.instant || typed.scalar == Some(ScalarKind::Number);
        if !enum_variant && offset_typed && self.malformed_offset(expression, path, text) {
            return;
        }
        if typed.instant && self.current_time_literal(expression, path, op, text) {
            return;
        }
        // Under `==` and `!=` too: text that is no instant equals no Timestamp, and synthesis
        // sent it as one (`now + <a field>`, whose magnitude no offset reads, was kept as text).
        if typed.instant && ess_primitives::time::Rfc3339Instant::parse_rfc3339(text).is_none() {
            let compares = if op.needs_ordering() {
                "orders the Timestamp"
            } else {
                "compares the Timestamp"
            };
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                format!(
                    "`{expression}` {compares} `{path}` against \"{text}\", which is not an RFC \
                     3339 instant; write one such as \"2020-01-01T00:00:00Z\""
                ),
            ));
        }
    }

    /// A well-formed ordering against the current time in a stored row's predicate below the
    /// format that admits it there (`ess/22`, A3), refused naming that format; `false` where the
    /// site has no later format to name, and every other use keeps what it had.
    fn stored_current_time_later(
        &mut self,
        expression: &Predicate,
        path: &FactPath,
        text: &str,
    ) -> bool {
        let Some(required) = self.environment.current_time_later() else {
            return false;
        };
        self.checked.errors.push(
            error(
                self.owner,
                ValidationCode::UnsupportedFormatVersion,
                Some(path),
                None,
                format!(
                    "`{expression}` orders the stored Timestamp `{path}` against the current \
                     time, `{text}`, which a `when_subject:` or `when_related:` predicate \
                     requires specification format {required} for"
                ),
            )
            .with_hint(required.declaration_hint()),
        );
        true
    }

    /// A text literal written as the current-time operand against the `Timestamp` `path`
    /// (beyond10x/ess#171, `ess/16`): recorded where it is admitted, refused by what it lacks
    /// elsewhere. `true` when this decided the literal; `false` leaves it to the rules every other
    /// text literal meets, which is what a format before `ess/16` keeps for everything but an
    /// ordering in a `when:` — so an equality with the word `now` means what it meant there.
    #[allow(
        clippy::too_many_lines,
        reason = "one arm per admission of the current time, each with its own refusal"
    )]
    fn current_time_literal(
        &mut self,
        expression: &Predicate,
        path: &FactPath,
        op: CompareOp,
        text: &str,
    ) -> bool {
        use ess_primitives::time::CurrentTime;
        if !CurrentTime::mentions(text) {
            return false;
        }
        let admission = self.environment.current_time();
        let parsed = CurrentTime::parse(text).is_some();
        if op.needs_ordering() && parsed && self.stored_current_time_later(expression, path, text) {
            return true;
        }
        let (code, message, hint) = match (op.needs_ordering(), parsed, admission) {
            (
                true,
                true,
                CurrentTimeAdmission {
                    site: true,
                    format: true,
                },
            ) => {
                self.checked.current_time.push(path.clone());
                return true;
            }
            (
                true,
                true,
                CurrentTimeAdmission {
                    site: true,
                    format: false,
                },
            ) => (
                ValidationCode::UnsupportedFormatVersion,
                format!(
                    "`{expression}` orders the Timestamp `{path}` against the current time, \
                     `{text}`, which requires specification format ess/16"
                ),
                crate::system::FormatVersion::V16.declaration_hint(),
            ),
            // A view filter below ess/30: no suite sets a clock for a read there, so the bound is
            // the caller's parameters, which keep it in the specification and checked.
            (
                ordering,
                parsed,
                CurrentTimeAdmission {
                    site: false,
                    format: true,
                },
            ) if (ordering || parsed) && self.environment.is_view_filter() => (
                ValidationCode::TypeMismatch,
                format!(
                    "`{expression}` compares the Timestamp `{path}` with the current time, \
                     `{text}`, which is admitted only in a command outcome's `when:` over its \
                     input and, from ess/22, in its `when_subject:` and `when_related:` \
                     predicates; below ess/30 a view filter's read has no clock a suite can \
                     fix, so no scenario could check the rows either side of the bound"
                ),
                format!(
                    "declare the bounds as view parameters and filter on them, such as \
                     `params: [{{name: from, type: Timestamp}}, {{name: to, type: Timestamp}}]` \
                     with `{path} >= param.from` and `{path} < param.to`, so the caller sends the \
                     window it means; or {raise}, from which a view filter reads `now` at the \
                     instant of the read",
                    raise = crate::system::FormatVersion::V30.declaration_hint()
                ),
            ),
            // A site that refuses the operand names where it is admitted, whatever else is wrong
            // with the comparison, and never suggests writing it again here.
            (
                ordering,
                parsed,
                CurrentTimeAdmission {
                    site: false,
                    format: true,
                },
            ) if ordering || parsed => (
                ValidationCode::TypeMismatch,
                format!(
                    "`{expression}` compares the Timestamp `{path}` with the current time, \
                     `{text}`, which is admitted only in a command outcome's `when:` over its \
                     input and, from ess/22, in its `when_subject:` and `when_related:` \
                     predicates: those are read while a request is being handled, and an \
                     invariant, a view filter, a selection or a set-effect filter is not"
                ),
                "compare with a fixed RFC 3339 instant here, such as \"2020-01-01T00:00:00Z\", \
                 or move the rule into the command's `when:`"
                    .to_owned(),
            ),
            (true, false, CurrentTimeAdmission { format: true, .. }) => (
                ValidationCode::TypeMismatch,
                format!(
                    "`{expression}` orders the Timestamp `{path}` against \"{text}\", which is \
                     neither an RFC 3339 instant nor the current time; write {} (a whole number \
                     of seconds, minutes or hours, at most {} seconds either way)",
                    CurrentTime::SPELLINGS,
                    CurrentTime::MAX_OFFSET_SECONDS
                ),
                "a day is written `24h`: the offset has no calendar".to_owned(),
            ),
            (false, true, CurrentTimeAdmission { format: true, .. }) => (
                ValidationCode::TypeMismatch,
                format!(
                    "`{expression}` compares the Timestamp `{path}` with the current time by \
                     `{op}`; an instant is ordered against now, never equated with it, because \
                     no request arrives at exactly the moment it names"
                ),
                format!("order it, such as `{path} >= {text}`"),
            ),
            _ => return false,
        };
        let refused = if code == ValidationCode::UnsupportedFormatVersion {
            error(self.owner, code, Some(path), None, message).with_hint(hint)
        } else {
            error(
                self.owner,
                code,
                Some(path),
                None,
                format!("{message}; {hint}"),
            )
        };
        self.checked.errors.push(refused);
        true
    }

    /// Refuses an ordering over a `Duration`, which has none: its ISO 8601 text would put `PT10M`
    /// below `PT5M` under the byte order text is compared by. One refusal per comparison.
    fn duration_ordering(&mut self, predicate: &Predicate, operands: [(&Operand, &ValueType); 2]) {
        let Some((operand, _)) = operands.into_iter().find(|(_, typed)| typed.duration) else {
            return;
        };
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            operand.fact_path(),
            None,
            format!(
                "`{predicate}`: a Duration has no ordering, because its ISO 8601 text would put \
                 `PT10M` below `PT5M`; compare it with `==` or `!=`, or declare the length as a \
                 number, such as whole seconds in an Integer, to order it"
            ),
        ));
    }

    /// Refuses an ordering over an enum, ordered or not: every evaluator would compare the variant
    /// names as text by bytes, so `medium > high` would hold. Comparing by declared order is not in
    /// the language. One refusal per comparison, naming the enum that declares the variants.
    fn enum_ordering(&mut self, predicate: &Predicate, operands: [(&Operand, &ValueType); 2]) {
        let Some((operand, typed)) = operands
            .into_iter()
            .find(|(_, typed)| typed.variants.is_some())
        else {
            return;
        };
        let enum_name = typed
            .declaring_variants
            .as_deref()
            .unwrap_or(&typed.declared);
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            operand.fact_path(),
            None,
            format!(
                "`{predicate}`: `{enum_name}` is an enum, and an enum has no ordering, because its \
                 variant names would be compared as text by bytes; comparing by declared order, \
                 with or without `ordered: true`, is not in the language yet, so list the admitted \
                 variants with `in: [...]`, or compare with `==` or `!=`"
            ),
        ));
    }

    /// A refusal of a form below `version`, at `path`, with the hint that raises the format.
    fn format_refusal(
        &mut self,
        path: &FactPath,
        message: String,
        version: crate::system::FormatVersion,
    ) {
        self.checked.errors.push(
            error(
                self.owner,
                ValidationCode::UnsupportedFormatVersion,
                Some(path),
                None,
                message,
            )
            .with_hint(version.declaration_hint()),
        );
    }

    /// `distinct: {in, as, by}` (`docs/design/expression-family-source22.md`, `distinct`): from
    /// `ess/22`, over a `List` — a `Map` has no order to be distinct in, and a scalar nothing to
    /// walk — whose key, the element or the member `by` names under the binder, resolves to one
    /// scalar with key equality. The key kind is the one the declarations give it: the resolver
    /// writes it into a source that left it out, and a kind written otherwise is refused.
    fn distinct(&mut self, predicate: &Predicate, distinct: &Distinct) {
        if !self.environment.admits_root_facts() {
            self.format_refusal(
                &distinct.over,
                format!(
                    "`{predicate}`: `distinct: {{in, as, by}}` requires specification format \
                     ess/22"
                ),
                crate::system::FormatVersion::V22,
            );
            return;
        }
        let Some(target) = self.read(&distinct.over, true) else {
            return;
        };
        let element = match self.environment.shape(&target.terminal) {
            Ok(Shape::List(element)) if target.scalar.is_none() => element,
            _ => {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(&distinct.over),
                    None,
                    format!(
                        "`{predicate}`: `distinct` reads a List, and `{}` is `{}` ({}); a Map has \
                         no order to be distinct in",
                        distinct.over,
                        target.declared,
                        target
                            .scalar
                            .map_or_else(|| "aggregate".to_owned(), |kind| kind.to_string())
                    ),
                ));
                return;
            }
        };
        self.bindings.push(Binding {
            name: distinct.bind.clone(),
            reference: Some(element),
            access: Access {
                collection: true,
                text_length: false,
                depth: target.access.depth + 1,
            },
            optional: target.optional,
        });
        let key = distinct.key_path();
        let resolved = self.read(&key, false);
        self.bindings.pop();
        let Some(resolved) = resolved else {
            return;
        };
        let Some(kind) = distinct_key_kind(self.environment, &resolved) else {
            let repair = if distinct.key.is_none() && resolved.scalar.is_none() {
                format!(
                    "; a list of structs names the one member that is its key with `by`, such as \
                     `by: {}.<member>`",
                    distinct.bind
                )
            } else {
                String::new()
            };
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(&key),
                None,
                format!(
                    "`{predicate}`: the key `{key}` is `{}`, which has no key equality; a key is a \
                     Boolean, Integer, Decimal, String, Uuid, Timestamp or enum{repair}",
                    resolved.declared
                ),
            ));
            return;
        };
        match distinct.key_kind {
            Some(written) if written == kind => {}
            Some(written) => self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(&key),
                None,
                format!(
                    "`{predicate}` names the key kind `{written}`, and `{key}` is `{}`, whose keys \
                     compare as `{kind}`",
                    resolved.declared
                ),
            )),
            None => self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(&key),
                None,
                format!(
                    "`{predicate}` names no key kind: an authored source has it read off the \
                     declarations, and a canonical document writes it, here `kind: {kind}`"
                ),
            )),
        }
    }

    fn quantified(&mut self, predicate: &Predicate, quantified: &Quantified) {
        let over = match &quantified.over {
            Collection::Fact(over) => over,
            Collection::Rows { entity } => {
                self.rows(predicate, quantified, entity);
                return;
            }
        };
        let target = self.read(over, true);
        let mut reference = None;
        let mut access = Access {
            collection: true,
            text_length: false,
            depth: 0,
        };
        let mut optional = false;
        if let Some(target) = target {
            access.depth = target.access.depth + 1;
            optional = target.optional;
            match self.environment.shape(&target.terminal) {
                Ok(Shape::List(element) | Shape::Map(element)) if target.scalar.is_none() => {
                    reference = Some(element);
                }
                _ => {
                    // No `ValueType` is built here. This message names the type the author *wrote*
                    // and its scalar kind, and nothing on this path reads `variants` or
                    // `declaring_variants`: `enum_literal` is reached only from
                    // `Predicate::Compare`, never from a quantifier target. Computing the enum's
                    // own name for a field no consumer reads is what adversary pass 2, A6, found —
                    // a value written and never read reads as a promise this message keeps, and it
                    // does not keep it.
                    self.checked.errors.push(error(self.owner, ValidationCode::TypeMismatch, None, None,
                                format!("`{predicate}`: quantifier target `{}` is `{}` ({}) and not a collection; Forall/Exists require List or Map",
                                    quantified.over, target.declared, target.scalar.map_or_else(|| "aggregate".to_owned(), |kind| kind.to_string()))));
                }
            }
        }
        self.bindings.push(Binding {
            name: quantified.bind.clone(),
            reference,
            access,
            optional,
        });
        self.predicate(&quantified.body);
        self.bindings.pop();
    }

    /// A quantifier over the rows of `entity` (`ess/27`, beyond10x/ess#551): where the site admits
    /// rows, the binder reads a row of the entity and the body is checked as any body is; where it
    /// does not, the refusal names the two sites that do. The body's free paths are checked either
    /// way.
    fn rows(&mut self, predicate: &Predicate, quantified: &Quantified, entity: &str) {
        let reference = match self.environment.related_rows(entity) {
            RelatedRows::Admitted(row) => Some(row),
            RelatedRows::Reported => None,
            RelatedRows::NotHere => {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::UnsupportedConstruct,
                    None,
                    None,
                    format!(
                        "`{predicate}` walks the rows of `{entity}`, which a quantifier does only \
                         in the `where:` of a `{{related: …}}` read and of a row-set \
                         `when_related:`; to test the rows related to the subject or the input, \
                         guard with `when_related: {{entity: {entity}, where: <its tie to \
                         subject. or input.>, exists: true}}`"
                    ),
                ));
                None
            }
        };
        self.bindings.push(Binding {
            name: quantified.bind.clone(),
            reference,
            access: Access {
                collection: true,
                text_length: false,
                depth: 1,
            },
            optional: false,
        });
        self.predicate(&quantified.body);
        self.bindings.pop();
    }

    /// One comparison: its operands agree in kind, and every ordering, enum and text-literal rule
    /// that applies to them holds.
    /// The format gate and the operand rule of a comparison tagged to compare instants
    /// (`docs/design/expression-family-source22.md`, final review decision 2): from `ess/22`, and
    /// only between two facts that both resolve to `Timestamp`. `false` when the format refuses
    /// it, so it is not checked a second time.
    fn tagged_instants(
        &mut self,
        predicate: &Predicate,
        left: &Operand,
        right: &Operand,
        kind: CompareKind,
    ) -> bool {
        if kind != CompareKind::Instant {
            return true;
        }
        if !self.environment.admits_root_facts() {
            self.checked.errors.push(
                error(
                    self.owner,
                    ValidationCode::UnsupportedFormatVersion,
                    left.fact_path(),
                    None,
                    format!(
                        "`{predicate}` is tagged to compare instants, written `as: timestamp`, \
                         which requires specification format ess/22"
                    ),
                )
                .with_hint(crate::system::FormatVersion::V22.declaration_hint()),
            );
            return false;
        }
        for operand in [left, right] {
            let instant = match operand {
                Operand::Fact(path) => {
                    let bindings = self.bindings.clone();
                    resolve(self.environment, path, self.owner, &bindings).is_ok_and(|resolved| {
                        resolved.scalar.is_some() && self.environment.is_instant(&resolved.terminal)
                    })
                }
                Operand::Literal(_) | Operand::Offset(_) | Operand::Derived(_) => false,
            };
            if !instant {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    operand.fact_path(),
                    None,
                    format!(
                        "`{predicate}` is tagged to compare instants, and `{operand}` is not a \
                         Timestamp fact; only two Timestamp facts compare `as: timestamp`"
                    ),
                ));
            }
        }
        true
    }

    fn compare(&mut self, predicate: &Predicate, left: &Operand, op: CompareOp, right: &Operand) {
        if let Operand::Literal(FactValue::Text(text)) = left {
            if Operand::is_call_spelling(text) {
                return self.left_text(text, op);
            }
        }
        match (left, right) {
            (_, Operand::Offset(offset)) => return self.offset(predicate, left, offset),
            (Operand::Offset(offset), _) => {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(&offset.base),
                    None,
                    format!(
                        "`{predicate}` puts the offset `{offset}` on the left; one constant offset \
                         of a fact stands on the right of a comparison only, such as \
                         `upper == lower + 5`"
                    ),
                ));
                return;
            }
            _ => {}
        }
        for (read, literal) in [(left, right), (right, left)] {
            let path = match read {
                Operand::Fact(path) => path,
                Operand::Derived(derived) => derived.parent(),
                Operand::Literal(_) | Operand::Offset(_) => continue,
            };
            if let Operand::Literal(FactValue::Text(text)) = literal {
                if self.respelled_literal(predicate, path, text) {
                    return;
                }
            }
        }
        if !self.root_fact_operand(predicate, right) {
            return;
        }
        self.coalescing = self.coalesced_selector(left, right);
        let left_type = self.operand(left);
        self.coalescing = None;
        let right_type = self.operand(right);
        if let (Some(left_type), Some(right_type)) = (left_type, right_type) {
            let compatible = left_type.scalar.is_some()
                && left_type.scalar == right_type.scalar
                && (matches!(op, CompareOp::Eq | CompareOp::Ne)
                    || left_type.scalar != Some(ScalarKind::Bool));
            if !compatible {
                self.mismatch(predicate, &op.to_string(), &left_type, Some(&right_type));
            } else if let Some((computed, other)) = computed_against(&left_type, &right_type) {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    left.fact_path().or_else(|| right.fact_path()),
                    None,
                    format!(
                        "`{predicate}` compares {computed} with `{}`, which is no {computed}; a \
                         function's value compares with a value of the type it computes, such as \
                         `base64url(…)`'s String",
                        other.declared
                    ),
                ));
            }
            if op.needs_ordering() {
                self.duration_ordering(predicate, [(left, &left_type), (right, &right_type)]);
                self.enum_ordering(predicate, [(left, &left_type), (right, &right_type)]);
            }
            if let Operand::Literal(value) = right {
                self.enum_literal(predicate, &left_type, value);
            }
            if let Operand::Literal(value) = left {
                self.enum_literal(predicate, &right_type, value);
            }
            self.text_literal(predicate, left, op, right, &left_type);
            self.text_literal(predicate, right, op, left, &right_type);
            if let (Operand::Fact(left_path), Operand::Fact(right_path)) = (left, right) {
                if compatible && op.needs_ordering() && left_type.instant != right_type.instant {
                    let (instant, text) = if left_type.instant {
                        (left_path, right_path)
                    } else {
                        (right_path, left_path)
                    };
                    self.checked.errors.push(error(
                        self.owner,
                        ValidationCode::TypeMismatch,
                        Some(text),
                        None,
                        format!(
                            "`{predicate}`: cannot order the Timestamp `{instant}` against \
                             `{text}`, which is not a Timestamp; a Timestamp is ordered only \
                             against another Timestamp or an RFC 3339 instant literal"
                        ),
                    ));
                }
            }
        }
    }

    /// For `coalesce(<field>, <literal>) <op> <literal>`, whether the site is a selector's `where:`
    /// over a candidate row declaring `<field>`, and whether its format admits the comparison
    /// there ([`TypeEnvironment::coalesces_candidate`]); `None` for every other comparison, and
    /// where a binder of that name shadows the field.
    fn coalesced_selector(&self, left: &Operand, right: &Operand) -> Option<bool> {
        let (Operand::Derived(derived), Operand::Literal(_)) = (left, right) else {
            return None;
        };
        let (parent, _) = derived.coalesced()?;
        let [field] = parent.segments() else {
            return None;
        };
        if self.bindings.iter().any(|binding| binding.name == *field) {
            return None;
        }
        self.environment.coalesces_candidate(field)
    }

    /// A comparison whose left side the compact reader kept as text: a function call that is no
    /// function of one fact, or one written below `ess/29`, which reads a call on the left as an
    /// expression (beyond10x/ess#620). Never a comparison of a constant: the text is refused.
    fn left_text(&mut self, text: &str, op: CompareOp) {
        let parsed = ess_primitives::expr::Expr::parse(text);
        // Why the text is no expression, where it is none: a call the reader keeps as text for a
        // reason of its own, such as a `split_part` separator that is not a quoted text.
        let unparsed = parsed
            .as_ref()
            .err()
            .map_or_else(String::new, |error| format!(": {error}"));
        let call = parsed.ok().and_then(Derived::call);
        let (code, message, hint) = match call {
            Some(_) if !self.environment.admits_left_calls() => (
                ValidationCode::UnsupportedFormatVersion,
                format!(
                    "`{text} {op} …` calls a function on the left of a comparison, which requires \
                     specification format ess/29; below it, write the structured form \
                     `{{compare: {{left: {{expr: \"{text}\"}}, op: …, right: …}}}}`"
                ),
                Some(crate::system::FormatVersion::V29.declaration_hint()),
            ),
            Some(_) => (
                ValidationCode::UnsupportedConstruct,
                format!(
                    "`{text} {op} …` computes a value with a function, and a function of a fact is \
                     admitted only in a command outcome's guards (`when:`, `when_subject:`, \
                     `when_related:`)"
                ),
                None,
            ),
            None => (
                ValidationCode::TypeMismatch,
                format!(
                    "`{text} {op} …`: the left side of a comparison is a fact path or a function \
                     of exactly one fact, such as `coalesce(retries, 0)`; `{text}` is \
                     neither{unparsed}"
                ),
                None,
            ),
        };
        let refused = error(self.owner, code, None, None, message);
        self.checked.errors.push(match hint {
            Some(hint) => refused.with_hint(hint),
            None => refused,
        });
    }

    /// One constant offset on the right (`docs/design/expression-family-source22.md`, A2): from
    /// `ess/22`; an Integer magnitude between an `Integer` fact on the left and an `Integer` base,
    /// an elapsed one between two `Timestamp` facts, each through newtypes and `Optional`. All six
    /// operators are admitted. `Decimal` and `Binary64` are refused rather than coerced.
    fn offset(&mut self, predicate: &Predicate, left: &Operand, offset: &OffsetOperand) {
        if !self.environment.admits_root_facts() {
            self.checked.errors.push(
                error(
                    self.owner,
                    ValidationCode::UnsupportedFormatVersion,
                    Some(&offset.base),
                    None,
                    format!(
                        "`{predicate}` compares with one constant offset of `{}`, written \
                         `{offset}`, which requires specification format ess/22",
                        offset.base
                    ),
                )
                .with_hint(crate::system::FormatVersion::V22.declaration_hint()),
            );
            return;
        }
        let Operand::Fact(_) = left else {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(&offset.base),
                None,
                format!(
                    "`{predicate}` compares {} with an offset; the left of an offset comparison \
                     is a fact",
                    if matches!(left, Operand::Derived(_)) {
                        "a derived value"
                    } else {
                        "a literal"
                    }
                ),
            ));
            return;
        };
        let left_type = self.operand(left);
        let base_type = self.operand(&Operand::Fact(offset.base.clone()));
        let (Some(left_type), Some(base_type)) = (left_type, base_type) else {
            return;
        };
        let describe = |value: &ValueType| {
            format!(
                "`{}` ({})",
                value.declared,
                value
                    .scalar
                    .map_or_else(|| "aggregate".to_owned(), |kind| kind.to_string())
            )
        };
        let (fits, wanted) = match offset.magnitude {
            OffsetMagnitude::Integer(_) => (
                left_type.integer
                    && base_type.integer
                    && left_type.scalar.is_some()
                    && base_type.scalar.is_some()
                    && offset.magnitude.integer().is_some(),
                "an Integer offset — a whole number from 0 to 9223372036854775807 — compares two \
                 Integer facts; Decimal and Binary64 are refused rather than coerced",
            ),
            OffsetMagnitude::ElapsedSeconds { seconds, .. } => (
                left_type.instant
                    && base_type.instant
                    && left_type.scalar.is_some()
                    && base_type.scalar.is_some()
                    && (0..=ess_primitives::time::CurrentTime::MAX_OFFSET_SECONDS)
                        .contains(&seconds),
                "an elapsed offset — a whole number of `s`, `m` or `h` — compares two Timestamp \
                 facts",
            ),
        };
        if !fits {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(&offset.base),
                None,
                format!(
                    "`{predicate}`: {wanted}, and it reads {} against {}",
                    describe(&left_type),
                    describe(&base_type)
                ),
            ));
        }
    }

    /// From `ess/22`, a text literal spelled `<fact> ± <something>` whose base names a fact here,
    /// compared with an `Integer` or a `Timestamp` (`docs/design/expression-family-source22.md`, A2,
    /// rule 3a): what reaches the checker as text is either quoted or a magnitude that does not read
    /// — `lower + 05`, `lower + 5 + 3`, `issued_at - 1d` — and is refused naming the offset grammar
    /// rather than as a mere text against a number. Against a `String` such text is the text it
    /// always was; the caller asks only where text is no value of the fact. `true` when refused.
    fn malformed_offset(&mut self, expression: &Predicate, path: &FactPath, text: &str) -> bool {
        if !self.environment.resolves_bare_words() {
            return false;
        }
        let bindings = self.bindings.clone();
        let Some((base, _, magnitude)) = OffsetOperand::spellings(text)
            .into_iter()
            .find(|(base, _, _)| base_resolves(self.environment, &bindings, base, false))
        else {
            return false;
        };
        let reason = if OffsetMagnitude::parse(magnitude).is_some() {
            "quoted, it is the text, which would compare with the spelling rather than the fact; \
             write it unquoted"
                .to_owned()
        } else {
            format!(
                "`{magnitude}` is no offset magnitude: an Integer offset is a whole number without \
                 a sign, a fraction or a leading zero, and a Timestamp offset a whole number of \
                 `s`, `m` or `h` (a day is `24h`), at most {} seconds; one offset per comparison",
                ess_primitives::time::CurrentTime::MAX_OFFSET_SECONDS
            )
        };
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            Some(path),
            None,
            format!(
                "`{expression}` reads \"{text}\" as text, but it is spelled as an offset of the fact \
                 `{base}`: {reason}"
            ),
        ));
        true
    }

    /// The format gate and the shadowing rule for a one-segment fact on the right
    /// (`docs/design/expression-family-source22.md`, A1, decision 5). `false` when refused here,
    /// so the comparison is not checked a second time.
    fn root_fact_operand(&mut self, predicate: &Predicate, right: &Operand) -> bool {
        let Operand::Fact(path) = right else {
            return true;
        };
        if path.segments().len() != 1 {
            return true;
        }
        let name = path.namespace();
        let bound = self.bindings.iter().any(|binding| binding.name == name);
        if !bound && !self.environment.admits_root_facts() {
            self.checked.errors.push(
                error(
                    self.owner,
                    ValidationCode::UnsupportedFormatVersion,
                    Some(path),
                    None,
                    format!(
                        "`{predicate}` compares with the fact `{name}` on its right, written \
                         `{{fact: {name}}}`, which requires specification format ess/22"
                    ),
                )
                .with_hint(crate::system::FormatVersion::V22.declaration_hint()),
            );
            return false;
        }
        if bound && self.environment.resolves_bare_words() && self.environment.root(name).is_some()
        {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                format!(
                    "`{predicate}` reads `{name}` as the binder in scope, which shadows the field \
                     `{name}`: from ess/22 a bare word on the right names a field, so a binder of \
                     the same name would make one spelling mean two things; rename the binder"
                ),
            ));
            return false;
        }
        true
    }

    /// A string operator (beyond10x/ess#95): a `String` fact, or a newtype of one at any depth,
    /// against a text literal that is not empty and does not name a field — or, from `ess/22`,
    /// against a parameter or an input of the place it is written in (beyond10x/ess#200).
    fn text_match(
        &mut self,
        predicate: &Predicate,
        path: &FactPath,
        op: TextOp,
        value: &TextOperand,
    ) {
        if let Some(typed) = self.operand(&Operand::Fact(path.clone())) {
            if !typed.string {
                self.mismatch(predicate, op.keyword(), &typed, None);
            }
        }
        let value = match value {
            TextOperand::Literal(value) => value,
            TextOperand::Fact {
                namespace,
                name,
                path: read,
            } => {
                self.text_operand(predicate, path, op, *namespace, name, read);
                return;
            }
        };
        let text = match value {
            FactValue::Text(text) => text,
            other => {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(path),
                    None,
                    format!(
                        "`{predicate}`: the operand is a {}, not text; `{op}` compares with a text \
                         literal. YAML reads an unquoted scalar such as `+44` as a number and \
                         `true` as a Boolean before ESS sees it, so the spelling it had is gone: \
                         quote the literal exactly as written",
                        other.type_name()
                    ),
                ));
                return;
            }
        };
        if text.is_empty() {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::EmptyDeclaration,
                Some(path),
                None,
                format!(
                    "`{predicate}` holds for every text, and its negation for none; write \
                     `defined({path})` if presence is meant"
                ),
            ));
            return;
        }
        // The #74 refusal, as for `==`: a bare word naming a declared field reads as that text.
        if self.environment.root(text).is_some() {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                format!(
                    "`{predicate}` reads `{text}` as the text literal \"{text}\", not the field \
                     `{text}`: a string operator compares with a literal only"
                ),
            ));
            return;
        }
        if self.respelled_literal(predicate, path, text) {
            return;
        }
        if self.binder_literal(predicate, path, op.keyword(), text) {
            return;
        }
        self.namespace_spelling(predicate, path, text);
    }

    /// A text literal compared with `path` that spells what this site reads under another
    /// spelling ([`TypeEnvironment::respelled`]): the text it always was, never what was meant, as
    /// a word naming a stored field is (beyond10x/ess#74). `true` when refused.
    fn respelled_literal(&mut self, predicate: &Predicate, path: &FactPath, text: &str) -> bool {
        let Some(respelling) = self.environment.respelled(text) else {
            return false;
        };
        let message = format!(
            "`{predicate}` reads `{text}` as the text literal \"{text}\", not {}: this site reads \
             it as `{}`",
            respelling.names, respelling.repair
        );
        let refused = error(
            self.owner,
            ValidationCode::TypeMismatch,
            Some(path),
            None,
            message,
        )
        .with_hint(format!(
            "write `{}` in place of `{text}`",
            respelling.repair
        ));
        self.checked.errors.push(refused);
        true
    }

    /// A text operator's literal that names a binder in scope: the operator compares with the
    /// text of the binder's name, never with the element it binds, so `{path: {starts_with: p}}`
    /// under `as: p` held for a path starting with the letter `p`. Refused as a quoted binder
    /// under `==` is; `true` when it was.
    fn binder_literal(
        &mut self,
        predicate: &Predicate,
        path: &FactPath,
        op: &str,
        text: &str,
    ) -> bool {
        if !self.bindings.iter().any(|binding| binding.name == text) {
            return false;
        }
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            Some(path),
            None,
            format!(
                "`{predicate}` reads `{text}` as the text literal \"{text}\", not the binder \
                 `{text}`: `{op}` compares with a text literal only, so it never reads the element \
                 the binder names. Compare with the binder by `==`, such as `{path} == {text}`, or \
                 write the literal text"
            ),
        ));
        true
    }

    /// From `ess/22`, a string operator's literal spelled `param.<name>` or `input.<name>` where
    /// that names a declared parameter or input of this place (beyond10x/ess#200): the text it
    /// always was, which is never what was meant, refused with the operand that reads the value.
    /// Below `ess/22` it keeps its meaning, and a spelling naming nothing declared stays text.
    fn namespace_spelling(&mut self, predicate: &Predicate, path: &FactPath, text: &str) {
        if !self.environment.resolves_bare_words() {
            return;
        }
        let Some((namespace, name)) = text.split_once('.') else {
            return;
        };
        let Some(namespace) = TextNamespace::from_keyword(namespace) else {
            return;
        };
        let declared = match namespace {
            TextNamespace::Param => {
                self.environment.has_parameters()
                    && self.environment.parameter_namespace() == TextNamespace::Param.keyword()
                    && self.environment.parameter(name).is_some()
            }
            TextNamespace::Input => {
                (self.environment.has_parameters()
                    && self.environment.parameter_namespace() == TextNamespace::Input.keyword()
                    && self.environment.admits_input_operands()
                    && self.environment.parameter(name).is_some())
                    || (self.environment.reads_input_roots()
                        && self
                            .environment
                            .root(TextNamespace::Input.keyword())
                            .is_none()
                        && self.environment.root(name).is_some())
            }
        };
        if !declared {
            return;
        }
        let noun = match namespace {
            TextNamespace::Param => "parameter",
            TextNamespace::Input => "input",
        };
        self.checked.errors.push(error(
            self.owner,
            ValidationCode::TypeMismatch,
            Some(path),
            None,
            format!(
                "`{predicate}` reads \"{text}\" as the text literal \"{text}\", not the {noun} \
                 `{name}`: a string operator compares with the {noun} written \
                 `{{{namespace}: {name}}}`"
            ),
        ));
    }

    /// A string operator's typed operand (beyond10x/ess#200): `{param: <name>}` in a view's filter
    /// or a measure's condition, `{input: <name>}` in a command's guards — its plain `when:`, or
    /// a stored row's predicate, which reads the input under `input.` — naming one declared
    /// `String`, or newtype of one, `Optional` admitted. An invariant reads neither.
    fn text_operand(
        &mut self,
        predicate: &Predicate,
        path: &FactPath,
        op: TextOp,
        namespace: TextNamespace,
        name: &str,
        read: &FactPath,
    ) {
        let written = format!("{{{namespace}: {name}}}");
        if !self.environment.admits_root_facts() {
            self.checked.errors.push(
                error(
                    self.owner,
                    ValidationCode::UnsupportedFormatVersion,
                    Some(path),
                    None,
                    format!(
                        "`{predicate}` compares with `{written}`, which requires specification \
                         format ess/22"
                    ),
                )
                .with_hint(crate::system::FormatVersion::V22.declaration_hint()),
            );
            return;
        }
        let rooted = |root: &str| {
            read.segments().len() == 2 && read.namespace() == root && read.segments()[1] == name
        };
        let namespaced = self.environment.has_parameters()
            && self.environment.parameter_namespace() == namespace.keyword()
            && rooted(namespace.keyword())
            && (namespace == TextNamespace::Param || self.environment.admits_input_operands());
        let input_root = namespace == TextNamespace::Input
            && self.environment.reads_input_roots()
            && read.segments().len() == 1
            && read.namespace() == name;
        if !namespaced && !input_root {
            let site = match namespace {
                TextNamespace::Param => {
                    "only a view's `filter:` or a measure's `where:` has parameters"
                }
                TextNamespace::Input => {
                    "only a command's guards — its `when:`, `when_subject:` and `when_related:` \
                     predicates — read its input"
                }
            };
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::UnobservableFact,
                Some(path),
                None,
                format!(
                    "`{predicate}` compares with `{written}`, which names nothing here: {site}; a \
                     view's filter reads `{{param: <name>}}`, a command's guard \
                     `{{input: <name>}}`, and an invariant reads neither"
                ),
            ));
            return;
        }
        if input_root && self.environment.root(name).is_none() {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::UndeclaredReference,
                Some(path),
                Some(name),
                format!("`{predicate}` compares with `{written}`, an undeclared input `{name}`"),
            ));
            return;
        }
        let Some(resolved) = self.read(read, false) else {
            return;
        };
        let typed = self.typed(resolved);
        if !typed.string || typed.scalar.is_none() {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                Some(path),
                None,
                format!(
                    "`{predicate}`: `{written}` is `{}`, not text; `{op}` compares a text with a \
                     `String`, or a newtype of one, `Optional` admitted",
                    typed.declared
                ),
            ));
        }
    }

    /// A case-insensitive operator (beyond10x/ess#140): a `String` fact, or a newtype of one at any
    /// depth, against text literals — at least one of them, none naming a field. The empty text is a
    /// literal like any other here: `equals_ignore_case: ""` is the empty text, which folding does
    /// not change.
    fn fold_match(
        &mut self,
        predicate: &Predicate,
        path: &FactPath,
        op: FoldOp,
        values: &[FactValue],
    ) {
        if let Some(typed) = self.operand(&Operand::Fact(path.clone())) {
            if !typed.string {
                self.mismatch(predicate, op.keyword(), &typed, None);
            }
        }
        if values.is_empty() {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::EmptyDeclaration,
                Some(path),
                None,
                format!("`{predicate}` lists no literal, so it holds for no text"),
            ));
            return;
        }
        for value in values {
            let FactValue::Text(text) = value else {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(path),
                    None,
                    format!(
                        "`{predicate}`: the operand {value} is a {}, not text; `{op}` compares with \
                         text literals. YAML reads an unquoted scalar such as `44` as a number and \
                         `true` as a Boolean before ESS sees it: quote the literal exactly as \
                         written",
                        value.type_name()
                    ),
                ));
                continue;
            };
            // `in_ignore_case` is a membership list too (beyond10x/ess#438).
            if op == FoldOp::InIgnoreCase
                && self.membership_parameter(predicate, path, value, Membership::Folded)
            {
                continue;
            }
            // The #74 refusal, as for `==`: a bare word naming a declared field reads as that text.
            if self.environment.root(text).is_some() {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(path),
                    None,
                    format!(
                        "`{predicate}` reads `{text}` as the text literal \"{text}\", not the field \
                         `{text}`: `{op}` compares with literals only"
                    ),
                ));
                continue;
            }
            if self.respelled_literal(predicate, path, text) {
                continue;
            }
            self.binder_literal(predicate, path, op.keyword(), text);
        }
    }

    /// A `trimmed:` text operator (beyond10x/ess#532, `docs/design/value-expressions.md` § E10):
    /// admitted only where a command outcome decides a request — its `when:`, `when_subject:` and
    /// `when_related:` guards — over a `String` fact or a newtype of one, `Optional` admitted. The
    /// wrapped operator is then checked as it would be unwrapped, and its literals are text.
    fn trimmed(&mut self, predicate: &Predicate, inner: &Predicate) {
        // Below ess/25 the format gate refuses it by name, and nothing more is said of it.
        if !self.environment.admits_trimmed() {
            return;
        }
        let Some(path) = inner.trimmed_subject() else {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::UnsupportedConstruct,
                None,
                None,
                format!("`{predicate}`: `trimmed` wraps one text operator"),
            ));
            return;
        };
        if !self.environment.current_time().site {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::UnsupportedConstruct,
                Some(path),
                None,
                format!(
                    "`{predicate}`: `trimmed` is admitted only in a command outcome's guard: its \
                     `when:` over the input, and its `when_subject:` and `when_related:` predicates \
                     over a stored row. An invariant, a view filter, a selection and a set-effect \
                     filter do not read it"
                ),
            ));
            return;
        }
        if let Some(typed) = self.operand(&Operand::Fact(path.clone())) {
            if !typed.string {
                self.mismatch(predicate, TRIMMED, &typed, None);
                return;
            }
        }
        if let Predicate::AnyOf { values, .. } = inner {
            if values.is_empty() {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::EmptyDeclaration,
                    Some(path),
                    None,
                    format!("`{predicate}` lists no literal, so it holds for no text"),
                ));
                return;
            }
            if let Some(value) = values.iter().find(|value| value.as_text().is_none()) {
                self.checked.errors.push(error(
                    self.owner,
                    ValidationCode::TypeMismatch,
                    Some(path),
                    None,
                    format!(
                        "`{predicate}`: the operand {value} is a {}, not text; `trimmed` compares \
                         with text literals. YAML reads an unquoted scalar such as `44` as a number \
                         and `true` as a Boolean before ESS sees it: quote the literal exactly as \
                         written",
                        value.type_name()
                    ),
                ));
                return;
            }
        }
        self.untrimmed_literals(predicate, path, inner);
        self.predicate(inner);
    }

    /// A `trimmed:` literal compared at an end that carries ASCII whitespace holds for no text: a
    /// trimmed text never starts or ends with one of [`TRIMMED_WHITESPACE`]. So an `equals` or `in`
    /// literal, case-folded or not, with one at either end, a `starts_with` literal with one at its
    /// start and an `ends_with` literal with one at its end are each refused as
    /// `empty_declaration`, as an `in` listing no literal is. `contains` compares no end.
    fn untrimmed_literals(&mut self, predicate: &Predicate, path: &FactPath, inner: &Predicate) {
        let padded_start = |text: &str| text.starts_with(TRIMMED_WHITESPACE.as_slice());
        let padded_end = |text: &str| text.ends_with(TRIMMED_WHITESPACE.as_slice());
        let either = |text: &str| padded_start(text) || padded_end(text);
        let never: Vec<&str> = match inner {
            Predicate::AnyOf { values, .. } | Predicate::FoldMatch { values, .. } => values
                .iter()
                .filter_map(FactValue::as_text)
                .filter(|text| either(text))
                .collect(),
            Predicate::TextMatch { op, value, .. } => value
                .as_literal()
                .and_then(FactValue::as_text)
                .filter(|text| match op {
                    TextOp::StartsWith => padded_start(text),
                    TextOp::EndsWith => padded_end(text),
                    TextOp::Contains => false,
                })
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        for text in never {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::EmptyDeclaration,
                Some(path),
                None,
                format!(
                    "`{predicate}`: the literal {text:?} is not trimmed: it has ASCII whitespace at \
                     an end it is compared at, which a trimmed text never has, so it holds for no \
                     text. Write the literal without that whitespace"
                ),
            ));
        }
    }

    fn predicate(&mut self, predicate: &Predicate) {
        match predicate {
            Predicate::Always | Predicate::Never => {}
            Predicate::TextMatch { path, op, value } => {
                self.text_match(predicate, path, *op, value);
            }
            Predicate::FoldMatch { path, op, values } => {
                self.fold_match(predicate, path, *op, values);
            }
            Predicate::Trimmed(inner) => self.trimmed(predicate, inner),
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    self.predicate(child);
                }
            }
            Predicate::Not(inner) => self.predicate(inner),
            Predicate::Compare {
                left,
                op,
                right,
                kind,
            } => {
                if self.tagged_instants(predicate, left, right, *kind) {
                    self.compare(predicate, left, *op, right);
                }
            }
            Predicate::Truthy(path) | Predicate::Defined(path) => {
                let Some(resolved) = self.read(path, false) else {
                    return;
                };
                if resolved.scalar.is_some() {
                    return;
                }
                let optional = resolved.optional;
                let value = self.typed(resolved);
                let defined = matches!(predicate, Predicate::Defined(_));
                // Presence is a property of the `Optional`, not of what it holds (beyond10x/ess#176):
                // an `Optional` aggregate is present or absent like an `Optional` scalar is.
                if defined && optional {
                    if !self.environment.admits_aggregate_presence() {
                        self.format_refusal(
                            path,
                            format!(
                                "`{predicate}`: `defined()` over an Optional aggregate (`{}`) \
                                 requires specification format ess/16",
                                value.declared
                            ),
                            crate::system::FormatVersion::V16,
                        );
                    }
                    return;
                }
                self.mismatch(
                    predicate,
                    if defined { "Defined" } else { "Truthy" },
                    &value,
                    None,
                );
            }
            Predicate::AnyOf { path, values } | Predicate::NoneOf { path, values } => {
                let Some(typed) = self.operand(&Operand::Fact(path.clone())) else {
                    return;
                };
                let (op, membership) = if matches!(predicate, Predicate::AnyOf { .. }) {
                    ("AnyOf", Membership::AnyOf)
                } else {
                    ("NoneOf", Membership::NoneOf)
                };
                if typed.scalar.is_none() {
                    self.mismatch(predicate, op, &typed, None);
                    return;
                }
                for value in values {
                    if self.membership_parameter(predicate, path, value, membership) {
                        continue;
                    }
                    let kind = ScalarKind::literal(value);
                    if typed.scalar != Some(kind) {
                        let literal = ValueType {
                            declared: format!("{kind} literal `{value}`"),
                            declaring_variants: None,
                            scalar: Some(kind),
                            variants: None,
                            instant: false,
                            duration: false,
                            string: false,
                            integer: false,
                            computes: None,
                        };
                        self.mismatch(predicate, op, &typed, Some(&literal));
                    }
                    self.enum_literal(predicate, &typed, value);
                }
            }
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                self.quantified(predicate, quantified);
            }
            Predicate::Distinct(distinct) => self.distinct(predicate, distinct),
            Predicate::Window(window) => self.window(predicate, window),
        }
    }

    /// A calendar window (`docs/design/calendar-window-guards.md`): from `ess/22`, only where the
    /// current time is admitted — a command outcome's guard — over `now` or a `Timestamp` fact, and
    /// never `now` where the word also names a field or a binder.
    fn window(&mut self, predicate: &Predicate, window: &CalendarWindow) {
        let path = window.at.fact_path();
        if !self.environment.admits_root_facts() {
            self.checked.errors.push(
                error(
                    self.owner,
                    ValidationCode::UnsupportedFormatVersion,
                    path,
                    None,
                    format!(
                        "`{predicate}` is a calendar window, which requires specification format \
                         ess/22"
                    ),
                )
                .with_hint(crate::system::FormatVersion::V22.declaration_hint()),
            );
            return;
        }
        if !self.environment.current_time().site {
            self.checked.errors.push(error(
                self.owner,
                ValidationCode::TypeMismatch,
                path,
                None,
                format!(
                    "`{predicate}` is a calendar window, which is admitted only in a command \
                     outcome's guard: its `when:` over the input, and its `when_subject:` and \
                     `when_related:` predicates over a stored row. An invariant, a view filter, a \
                     selection and a set-effect filter are not read while a request is decided"
                ),
            ));
            return;
        }
        match &window.at {
            WindowInstant::Now => {
                let word = WindowInstant::NOW;
                if self.environment.root(word).is_some()
                    || self.bindings.iter().any(|binding| binding.name == word)
                {
                    self.checked.errors.push(error(
                        self.owner,
                        ValidationCode::TypeMismatch,
                        None,
                        None,
                        format!(
                            "`{predicate}` reads `at: now` as the current time, and `now` here also \
                             names a field or a binder; rename it, so the window says which one it \
                             means"
                        ),
                    ));
                }
            }
            WindowInstant::Fact(path) => {
                let Some(resolved) = self.read(path, false) else {
                    return;
                };
                let typed = self.typed(resolved);
                if !(typed.instant && typed.scalar.is_some()) {
                    self.checked.errors.push(error(
                        self.owner,
                        ValidationCode::TypeMismatch,
                        Some(path),
                        None,
                        format!(
                            "`{predicate}` places `{path}` in a calendar window, and `{path}` is \
                             `{}`, not a Timestamp",
                            typed.declared
                        ),
                    ));
                }
            }
        }
    }
}

/// The scalar a predicate reads an enum attribute of type `type_ref` as (`ess/23`,
/// beyond10x/ess#450): through `Optional` and newtypes, a `Boolean` is a truth value, an `Integer`
/// or a `Decimal` a number, and text or an enum text.
fn attribute_scalar(registry: &TypeRegistry, type_ref: &TypeRef) -> ScalarKind {
    let mut current = type_ref;
    for _ in 0..=crate::types::MAX_TYPE_DEPTH {
        match current {
            TypeRef::Optional(inner) => current = inner,
            TypeRef::Primitive(primitive) => {
                return ScalarKind::of(*primitive).unwrap_or(ScalarKind::Text)
            }
            TypeRef::Named(name) => match registry.get(name).map(|declared| &declared.body) {
                Some(TypeBody::Newtype { of, .. }) => current = of,
                _ => return ScalarKind::Text,
            },
            TypeRef::List(_) | TypeRef::Map(..) => return ScalarKind::Text,
        }
    }
    ScalarKind::Text
}

/// The variants of the enum an attribute of type `type_ref` is, through `Optional` and newtypes;
/// `None` for any other type (`ess/23`, beyond10x/ess#450).
fn attribute_words(registry: &TypeRegistry, type_ref: &TypeRef) -> Option<Vec<String>> {
    let mut current = type_ref;
    for _ in 0..=crate::types::MAX_TYPE_DEPTH {
        match current {
            TypeRef::Optional(inner) => current = inner,
            TypeRef::Named(name) => match &registry.get(name)?.body {
                TypeBody::Newtype { of, .. } => current = of,
                TypeBody::Enum { variants, .. } => {
                    return Some(
                        variants
                            .iter()
                            .map(|variant| variant.name().to_owned())
                            .collect(),
                    )
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    None
}

/// The refusal of an enum attribute a predicate reads where no comparison lowered it to
/// membership (`ess/23`, beyond10x/ess#450): refused once, here, saying where an attribute is read.
fn attribute_read<E: TypeEnvironment>(
    environment: &E,
    current: &E::Type,
    variants: usize,
    (path, segment): (&FactPath, &str),
    owner: &str,
    context: &str,
) -> Option<ExpressionError> {
    let attributes = environment.enum_attributes(current)?;
    let (name, _, written) = attributes.attribute(segment)?;
    Some(error(
        owner,
        ValidationCode::UnsupportedConstruct,
        Some(path),
        Some(segment),
        format!(
            "`{path}` reads the attribute `{name}` of `{}`, which is `{written}`; an attribute is \
             read only where it is lowered to membership over the variants: compared with a \
             literal of its type, in `any_of`, `none_of`, `defined(…)` or truthiness, or compared \
             with another fact within {} predicate nodes, three per variant (`{}` has \
             {variants}){context}",
            attributes.name,
            crate::command::finite::MAX_PREDICATE_NODES,
            attributes.name,
        ),
    ))
}
