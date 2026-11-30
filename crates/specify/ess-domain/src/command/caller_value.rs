//! The authenticated caller as a value source and a guard operand (source format `ess/16`,
//! beyond10x/ess#168, `docs/design/caller-values.md`).
//!
//! An actor declares `attributes:` — typed fields its credential carries, such as the account it
//! acts for. A command reads one as `{caller: <attribute>}` in `payload:` and `sets:`, and as
//! `caller.<attribute>` in a guard: compared with an input field in `when:`, or with a stored field
//! (or an input) in `when_subject:`.
//!
//! Which actor runs a command is not known when the document is read, so an attribute is readable
//! only where **every** actor that may invoke the command declares it, at one type. A command
//! whose actors disagree is refused where it reads the attribute, naming the actor that lacks it.
//!
//! A guard compares a caller attribute with `==` or `!=` against a field and nothing else: the
//! comparison the issue asks for — "the caller is the record's agent" — and the only one a
//! conformance suite can witness from both sides by choosing which of two callers sends the
//! command.

use std::collections::BTreeMap;

use ess_primitives::error::{
    ConstructKind, ConstructRef, ValidationCode, ValidationError, ValidationErrors,
};
use ess_primitives::facts::FactPath;
use ess_primitives::predicate::{CompareOp, Operand, Predicate};

use super::{CommandSpec, OutcomeCondition, PayloadField, PayloadSource, RawPayloadSource};
use crate::actor::ActorSpec;
use crate::expression::{DomainEnvironment, TypeEnvironment};
use crate::name::QualifiedName;
use crate::system::FormatVersion;
use crate::types::Field;
use crate::Specification;

/// The root a guard reads a caller attribute under: `caller.account_id`.
pub const CALLER_NAMESPACE: &str = "caller";

/// `{caller: <attribute>}` (ess/16, #168), written alone.
///
/// Recognised by its exact shape — one key, `caller`, holding a text — so `caller` is no source
/// keyword: any other mapping under a `caller` key is a nested mapping, as it was before `ess/16`.
/// A document below `ess/16` whose struct happens to have this shape is read back as that nested
/// mapping by [`read_below_ess_16`].
#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RawCallerSource {
    /// An attribute every actor that may invoke the command declares.
    caller: String,
}

impl RawCallerSource {
    /// The mapping `{caller: <text>}`, and nothing else.
    pub(super) fn recognise(entries: &[(String, RawPayloadSource)]) -> Option<Self> {
        match entries {
            [(key, RawPayloadSource::Text(attribute))] if key == CALLER_NAMESPACE => Some(Self {
                caller: attribute.clone(),
            }),
            _ => None,
        }
    }

    /// The written form of a caller source.
    pub(super) fn of(attribute: &str) -> Self {
        Self {
            caller: attribute.to_owned(),
        }
    }

    /// The source it is.
    pub(super) fn into_source(self) -> PayloadSource {
        PayloadSource::CallerAttribute {
            attribute: self.caller,
        }
    }
}

/// Reads every `{caller: <text>}` of a document below `ess/16` back as the nested mapping it was
/// before that format existed: a struct field `caller` holding the text as a bare text is read.
pub fn read_below_ess_16(
    format: FormatVersion,
    commands: &mut BTreeMap<QualifiedName, CommandSpec>,
) {
    if format.major() >= FormatVersion::V16.major() {
        return;
    }
    for outcome in commands
        .values_mut()
        .flat_map(|command| command.outcomes.iter_mut())
    {
        for source in outcome
            .payload
            .values_mut()
            .flat_map(|fields| fields.values_mut())
            .chain(outcome.sets.values_mut())
        {
            nested(source);
        }
    }
}

fn nested(source: &mut PayloadSource) {
    match source {
        PayloadSource::CallerAttribute { attribute } => {
            *source = PayloadSource::Struct {
                fields: vec![PayloadField {
                    target: CALLER_NAMESPACE.to_owned(),
                    source: PayloadSource::parse(attribute),
                }],
            };
        }
        PayloadSource::Struct { fields } => {
            for leaf in fields {
                nested(&mut leaf.source);
            }
        }
        _ => {}
    }
}

/// The actors that may invoke `command`, in name order.
pub fn callers<'a>(spec: &'a Specification, command: &QualifiedName) -> Vec<&'a ActorSpec> {
    spec.actors()
        .values()
        .filter(|actor| actor.may_invoke(command))
        .collect()
}

/// The attributes every actor that may invoke `command` declares, at one type: what a command
/// can read of its caller.
pub fn common_attributes(spec: &Specification, command: &QualifiedName) -> Vec<Field> {
    Senders::of_command(spec, command).common_attributes()
}

/// The actors a caller read is read from, and what each may do with the construct that reads it:
/// invoke a command, or, from `ess/39`, read a view whose filter reads the caller.
struct Senders<'a> {
    /// The command or view that reads the caller.
    construct: &'a QualifiedName,
    /// The actors that may invoke or read it, in name order.
    actors: Vec<&'a ActorSpec>,
    /// What they may do with it, as a refusal says it: `invoke` or `read`.
    verb: &'static str,
}

impl<'a> Senders<'a> {
    /// The actors that may invoke `command`.
    fn of_command(spec: &'a Specification, command: &'a QualifiedName) -> Self {
        Self {
            construct: command,
            actors: callers(spec, command),
            verb: "invoke",
        }
    }

    /// The actors whose `may:` names `view` (ess/22): the only callers a read-granted view is
    /// answered to.
    fn of_view(spec: &'a Specification, view: &'a QualifiedName) -> Self {
        Self {
            construct: view,
            actors: spec
                .actors()
                .values()
                .filter(|actor| actor.may_read(view))
                .collect(),
            verb: "read",
        }
    }

    /// The attributes every one of the actors declares, at one type.
    fn common_attributes(&self) -> Vec<Field> {
        let Some((first, rest)) = self.actors.split_first() else {
            return Vec::new();
        };
        first
            .attributes
            .iter()
            .filter(|attribute| {
                rest.iter().all(|actor| {
                    actor
                        .attribute(&attribute.name)
                        .is_some_and(|other| other.type_ref == attribute.type_ref)
                })
            })
            .cloned()
            .collect()
    }
}

/// Whether `path` reads the caller: `caller.<attribute>`, where no root field the predicate is
/// read over is itself named `caller`.
pub fn is_caller_path(path: &FactPath, roots: &[Field]) -> bool {
    path.namespace() == CALLER_NAMESPACE
        && path.segments().len() > 1
        && !roots.iter().any(|field| field.name == CALLER_NAMESPACE)
}

/// Whether a predicate over `roots` reads the caller anywhere.
pub fn reads_caller(predicate: &Predicate, roots: &[Field]) -> bool {
    predicate
        .fact_paths()
        .into_iter()
        .any(|path| is_caller_path(path, roots))
}

/// Whether who sent the command decides `outcome`: its own guard reads the caller (its `when:`
/// over the input, or its `when_subject:` over the stored fields of the subject it reads), or it
/// is an unguarded refusal reached only because an earlier accepting branch guarded on the caller
/// did not hold — "the edit is permitted only to the note's agent", with the refusal as the rest.
pub fn decides(spec: &Specification, command: &CommandSpec, outcome: &super::Outcome) -> bool {
    if guard_reads_caller(spec, command, outcome) {
        return true;
    }
    outcome.error.is_some()
        && outcome.condition == OutcomeCondition::Otherwise
        && command
            .outcomes
            .iter()
            .take_while(|earlier| earlier.name != outcome.name)
            .any(|earlier| earlier.error.is_none() && guard_reads_caller(spec, command, earlier))
}

/// Whether `outcome`'s own guard reads the caller: its input guard, its `when_subject:` predicate,
/// or from `ess/39` a predicate over a related row or over the rows a selector selects.
fn guard_reads_caller(
    spec: &Specification,
    command: &CommandSpec,
    outcome: &super::Outcome,
) -> bool {
    if outcome
        .condition
        .predicate()
        .is_some_and(|predicate| reads_caller(predicate, &command.input))
    {
        return true;
    }
    match &outcome.condition {
        OutcomeCondition::SubjectPredicate { predicate, .. }
        | OutcomeCondition::ExternalSubject { predicate, .. } => {
            let fields = super::subject_fact::reading_subject(command, outcome)
                .and_then(|subject| spec.entities().get(&subject.entity))
                .map_or(&[][..], |entity| entity.fields.as_slice());
            reads_caller(predicate, fields)
        }
        OutcomeCondition::Related {
            via, test, also, ..
        } => std::iter::once((via, test.predicate()))
            .chain(also.iter().map(|row| (&row.via, Some(&row.predicate))))
            .any(|(via, predicate)| {
                predicate.is_some_and(|predicate| {
                    let fields = match super::related_guard::related_entity_via(spec, command, via)
                    {
                        super::related_value::Referenced::Entity(entity) => {
                            entity.fields.as_slice()
                        }
                        super::related_value::Referenced::NoEntity
                        | super::related_value::Referenced::Ambiguous(_) => &[],
                    };
                    reads_caller(predicate, fields)
                })
            }),
        OutcomeCondition::RelatedSet {
            selection, test, ..
        } => {
            let fields = spec
                .entities()
                .get(&selection.entity)
                .map(super::row_set::candidate_fields)
                .unwrap_or_default();
            reads_caller(&selection.filter, &fields)
                || matches!(test, super::row_set::RowSetTest::Forall(predicate)
                    if reads_caller(predicate, &fields))
        }
        _ => false,
    }
}

fn paths_read(
    predicate: &Predicate,
    roots: &[Field],
    read: &mut std::collections::BTreeSet<String>,
) {
    for path in predicate.fact_paths() {
        if is_caller_path(path, roots) {
            read.insert(path.segments()[1].clone());
        }
    }
}

impl Senders<'_> {
    /// Why `attribute` cannot be read, where it cannot: no actor may invoke or read the construct,
    /// or one that may does not declare the attribute, or two declare it at different types.
    fn unreadable(&self, attribute: &str) -> Option<String> {
        let (construct, verb) = (self.construct, self.verb);
        if self.actors.is_empty() {
            return Some(format!(
                "no actor may {verb} `{construct}`, so there is no caller to read `{attribute}` \
                 from"
            ));
        }
        let lacking: Vec<String> = self
            .actors
            .iter()
            .filter(|actor| actor.attribute(attribute).is_none())
            .map(|actor| format!("`{}`", actor.name))
            .collect();
        if !lacking.is_empty() {
            let declaring: Vec<String> = self
                .actors
                .iter()
                .filter(|actor| actor.attribute(attribute).is_some())
                .map(|actor| format!("`{}`", actor.name))
                .collect();
            return Some(if declaring.is_empty() {
                format!(
                    "`{construct}` reads the caller's `{attribute}`, and {} may {verb} it without \
                     declaring that attribute",
                    lacking.join(" and ")
                )
            } else {
                format!(
                    "`{construct}` reads the caller's `{attribute}`, which {} declare{}, and {} \
                     may {verb} it without declaring it",
                    declaring.join(" and "),
                    if declaring.len() == 1 { "s" } else { "" },
                    lacking.join(" and ")
                )
            });
        }
        let types = self
            .actors
            .iter()
            .filter_map(|actor| actor.attribute(attribute))
            .map(|field| field.type_ref.to_string())
            .collect::<std::collections::BTreeSet<_>>();
        (types.len() > 1).then(|| {
            format!(
                "the actors that may {verb} `{construct}` declare `{attribute}` at different \
                 types: {}",
                types.into_iter().collect::<Vec<_>>().join(", ")
            )
        })
    }

    /// The code a refusal from [`Self::unreadable`] carries: nobody to read from is a reference
    /// with nothing behind it; actors that disagree are a conflict between declarations.
    fn unreadable_code(&self, attribute: &str) -> ValidationCode {
        if self
            .actors
            .iter()
            .all(|actor| actor.attribute(attribute).is_none())
        {
            ValidationCode::UndeclaredReference
        } else {
            ValidationCode::ConflictingDeclaration
        }
    }

    /// The repair of a refusal from [`Self::unreadable`], naming the actors it concerns: the ones
    /// that may invoke or read the construct without declaring the attribute, or, where they
    /// disagree on its type, every one of them.
    fn unreadable_hint(&self, attribute: &str) -> String {
        let construct = self.construct;
        if self.actors.is_empty() {
            return format!(
                "name `{construct}` under `may` of an actor that declares `{attribute}` under \
                 `attributes:`"
            );
        }
        let named = |actors: Vec<&&ActorSpec>| {
            actors
                .iter()
                .map(|actor| format!("`{}`", actor.name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let lacking: Vec<&&ActorSpec> = self
            .actors
            .iter()
            .filter(|actor| actor.attribute(attribute).is_none())
            .collect();
        if lacking.is_empty() {
            format!(
                "declare `{attribute}` at one type on {}",
                named(self.actors.iter().collect())
            )
        } else {
            format!(
                "declare `{attribute}` under `attributes:` on {}, or take `{construct}` out of \
                 its `may`",
                named(lacking)
            )
        }
    }

    /// The refusal of reading `attribute`, at `at`, where it cannot be read.
    fn refusal(&self, at: &ConstructRef, attribute: &str) -> Option<ValidationError> {
        let reason = self.unreadable(attribute)?;
        Some(
            ValidationError::at(at.clone(), self.unreadable_code(attribute), reason)
                .with_hint(self.unreadable_hint(attribute)),
        )
    }
}

/// From `ess/39` (beyond10x/ess#636) the guards that read rows read the caller too: a
/// `when_related` predicate and each element of its `all:`, a row set's `where:` and `forall:`, and
/// the `where:` of a set effect. `what` names the position, `roots` the fields the predicate reads
/// bare there.
///
/// The caller's own rules come before the position's typed check, which would only bury them:
/// below `ess/39` the read is refused naming the format, an attribute some actor that may invoke
/// the command lacks is refused as in `when_subject:`, and a caller read that is not one side of an
/// `==` or `!=` against a field is `unobservable_fact`. `Ok(None)` where the predicate reads no
/// caller; otherwise the attributes the position checks the predicate with, beside
/// [`row_mismatches`].
pub(super) fn row_guard(
    spec: &Specification,
    command: &CommandSpec,
    (at, what): (&ConstructRef, &str),
    predicate: &Predicate,
    roots: &[Field],
) -> Result<Option<Vec<Field>>, ValidationErrors> {
    reading_rows(
        spec,
        &Senders::of_command(spec, &command.name),
        (at, what),
        (predicate, roots),
        "compare it with a field of the row (`account_id != caller.account_id`) or an input \
         field (`input.account_id == caller.account_id`)",
    )
}

/// From `ess/39` a view's `filter:` reads the caller the view is read as
/// (story:a-view-selects-rows-by-a-caller-attribute): `filter: account_id == caller.account_id`
/// answers each caller the rows of its own account. `roots` are the source's fields.
///
/// The rules are a row-reading guard's, with the actors whose `may:` names the view in place of
/// the ones that may invoke a command: a view no actor may read has no caller to read, and every
/// actor that may read it declares each attribute the filter reads, at one type. `Ok(None)` where
/// the filter reads no caller; otherwise the attributes the filter is checked with, every caller
/// attribute compared with a field of its own type.
pub(crate) fn view_filter(
    spec: &Specification,
    view: &QualifiedName,
    filter: &Predicate,
    roots: &[Field],
) -> Result<Option<Vec<Field>>, ValidationErrors> {
    let at = ConstructRef::new(ConstructKind::View, view.to_string()).key("filter");
    let attributes = reading_rows(
        spec,
        &Senders::of_view(spec, view),
        (&at, "a view filter"),
        (filter, roots),
        "compare it with a field of the row (`account_id == caller.account_id`)",
    )?;
    if let Some(attributes) = &attributes {
        let environment =
            DomainEnvironment::new(&spec.system().types, roots).with_caller(attributes);
        let mismatches = row_mismatches(filter, roots, &environment, &at);
        if !mismatches.is_empty() {
            return Err(mismatches);
        }
    }
    Ok(attributes)
}

/// The caller's rules for a predicate over rows, read as one of `senders`: the format, the
/// attributes and the shape of each comparison. The attributes they all declare where the rules
/// hold, `None` where the predicate reads no caller.
fn reading_rows(
    spec: &Specification,
    senders: &Senders<'_>,
    (at, what): (&ConstructRef, &str),
    (predicate, roots): (&Predicate, &[Field]),
    compare: &str,
) -> Result<Option<Vec<Field>>, ValidationErrors> {
    if !reads_caller(predicate, roots) {
        return Ok(None);
    }
    let mut errors = ValidationErrors::new();
    if spec.system().format.major() < FormatVersion::V39.major() {
        errors.push(
            ValidationError::at(
                at.clone(),
                ValidationCode::UnsupportedFormatVersion,
                format!("a `caller.` operand in {what} requires specification format ess/39"),
            )
            .with_hint(FormatVersion::V39.declaration_hint()),
        );
        return Err(errors);
    }
    let (unreadable, misplaced) = rules(senders, at, predicate, roots, compare);
    errors.extend(unreadable);
    if let Some(misplaced) = misplaced {
        errors.push(misplaced);
    }
    if errors.is_empty() {
        Ok(Some(senders.common_attributes()))
    } else {
        Err(errors)
    }
}

/// The caller's rules for a guard over `roots`, in every position that reads it: one refusal per
/// attribute that some actor able to send the read cannot supply, and the refusal of the first
/// caller read that is not one side of an `==` or `!=` against a field, its hint `compare`.
fn rules(
    senders: &Senders<'_>,
    at: &ConstructRef,
    predicate: &Predicate,
    roots: &[Field],
    compare: &str,
) -> (ValidationErrors, Option<ValidationError>) {
    let mut attributes = std::collections::BTreeSet::new();
    paths_read(predicate, roots, &mut attributes);
    let mut unreadable_reads = ValidationErrors::new();
    for attribute in &attributes {
        if let Some(refusal) = senders.refusal(at, attribute) {
            unreadable_reads.push(refusal);
        }
    }
    let misplaced = misplaced(predicate, roots).map(|misplaced| {
        ValidationError::at(
            at.clone(),
            ValidationCode::UnobservableFact,
            format!(
                "`{misplaced}` reads the caller, and a caller attribute is compared with `==` or \
                 `!=` against a field and nothing else"
            ),
        )
        .with_hint(compare.to_owned())
    });
    (unreadable_reads, misplaced)
}

/// The comparisons of a caller attribute with a field declared at another type, in a guard that
/// reads rows, checked in the environment [`row_guard`]'s attributes were added to.
pub(super) fn row_mismatches<E: TypeEnvironment>(
    predicate: &Predicate,
    roots: &[Field],
    environment: &E,
    at: &ConstructRef,
) -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    for mismatch in nominal_mismatches(predicate, roots, environment, &at.render()) {
        errors.push(ValidationError::at(
            at.clone(),
            ValidationCode::TypeMismatch,
            mismatch,
        ));
    }
    errors
}

/// `{caller: <attribute>}` in `payload:` or `sets:`, filling `target`: an attribute the command's
/// every actor declares, of a type the target accepts.
pub(super) fn check_source(
    spec: &Specification,
    command: &CommandSpec,
    at: &ConstructRef,
    target: &Field,
    attribute: &str,
    errors: &mut ValidationErrors,
) {
    if spec.system().format.major() < FormatVersion::V16.major() {
        errors.push(
            ValidationError::at(
                at.clone(),
                ValidationCode::UnsupportedFormatVersion,
                "a `{caller: …}` source requires specification format ess/16",
            )
            .with_hint(FormatVersion::V16.declaration_hint()),
        );
        return;
    }
    if let Some(refusal) = Senders::of_command(spec, &command.name).refusal(at, attribute) {
        errors.push(refusal);
        return;
    }
    let Some(declared) = callers(spec, &command.name)
        .into_iter()
        .find_map(|actor| actor.attribute(attribute))
    else {
        return;
    };
    if !spec
        .conversions()
        .permits(&declared.type_ref, &target.type_ref)
    {
        errors.push(
            ValidationError::at(
                at.clone(),
                ValidationCode::TypeMismatch,
                format!(
                    "the caller's `{attribute}` has type `{}`, and `{}` requires `{}`; no \
                     conversion is declared",
                    declared.type_ref, target.name, target.type_ref
                ),
            )
            .with_hint(format!(
                "declare the crossing — `conversions: [{{from: {}, to: {}, because: …}}]` — or \
                 make the two types agree",
                declared.type_ref, target.type_ref
            )),
        );
    }
}

/// Every guard that reads the caller: the format, the attributes, the shape of the comparison and
/// the types on both sides.
///
/// The command's own guard checks leave a `caller.` read to this pass, because only here are the
/// actors in hand.
pub(crate) fn validate(spec: &Specification) -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    let types = &spec.system().types;
    for actor in spec.actors().values() {
        errors.extend(actor.validate_attributes(spec.system().format, types));
    }
    for command in spec.commands().values() {
        let attributes = common_attributes(spec, &command.name);
        for outcome in &command.outcomes {
            let site = command.site().key("outcomes").named(outcome.name.as_str());
            if let Some(predicate) = outcome.condition.predicate() {
                if reads_caller(predicate, &command.input) {
                    let at = site.clone().key("when");
                    let environment =
                        DomainEnvironment::new(types, &command.input).with_caller(&attributes);
                    check_guard(
                        spec,
                        command,
                        (&at, false),
                        predicate,
                        &command.input,
                        &environment,
                        &mut errors,
                    );
                }
            }
            if let OutcomeCondition::SubjectPredicate { predicate, .. }
            | OutcomeCondition::ExternalSubject { predicate, .. } = &outcome.condition
            {
                let Some(entity) = super::subject_fact::reading_subject(command, outcome)
                    .and_then(|subject| spec.entities().get(&subject.entity))
                else {
                    continue;
                };
                if reads_caller(predicate, &entity.fields) {
                    let at = site.clone().key("when_subject");
                    let mut environment =
                        DomainEnvironment::new(types, &entity.fields).with_stored_current_time();
                    if !entity
                        .fields
                        .iter()
                        .any(|field| field.name == super::subject_fact::INPUT_NAMESPACE)
                    {
                        environment = environment.with_input(&command.input);
                    }
                    let environment = environment.with_caller(&attributes);
                    check_guard(
                        spec,
                        command,
                        (&at, true),
                        predicate,
                        &entity.fields,
                        &environment,
                        &mut errors,
                    );
                }
            }
        }
    }
    errors
}

/// One guard reading the caller. `whole` reports every finding of the typed check: a
/// `when_subject:` predicate reading the caller is checked here and nowhere else, where a `when:`
/// guard's other reads are checked by the command itself.
fn check_guard(
    spec: &Specification,
    command: &CommandSpec,
    (at, whole): (&ConstructRef, bool),
    predicate: &Predicate,
    roots: &[Field],
    environment: &DomainEnvironment<'_>,
    errors: &mut ValidationErrors,
) {
    if spec.system().format.major() < FormatVersion::V16.major() {
        errors.push(
            ValidationError::at(
                at.clone(),
                ValidationCode::UnsupportedFormatVersion,
                "a `caller.` operand requires specification format ess/16",
            )
            .with_hint(FormatVersion::V16.declaration_hint()),
        );
        return;
    }
    let (unreadable, misplaced) = rules(
        &Senders::of_command(spec, &command.name),
        at,
        predicate,
        roots,
        "compare it with an input field (`when: account_id == caller.account_id`) or a stored \
         field (`when_subject: agent_id != caller.agent_id`)",
    );
    let readable = unreadable.is_empty();
    errors.extend(unreadable);
    if let Some(misplaced) = misplaced {
        errors.push(misplaced);
        return;
    }
    if !readable {
        return;
    }
    for mismatch in nominal_mismatches(predicate, roots, environment, &at.render()) {
        errors.push(ValidationError::at(
            at.clone(),
            ValidationCode::TypeMismatch,
            mismatch,
        ));
    }
    let checked = crate::expression::check_predicate(environment, predicate, &at.render());
    for error in &checked.errors {
        // A read of anything but the caller is reported by the guard's own check, which has no
        // caller in hand and leaves every caller read, and the comparison it sits in, to this one.
        let other_read = error
            .path
            .as_ref()
            .is_some_and(|path| !is_caller_path(path, roots));
        if !whole && other_read && error.code != ValidationCode::TypeMismatch {
            continue;
        }
        errors.push(ValidationError::at(
            at.clone(),
            error.code,
            error.message.clone(),
        ));
    }
}

/// Every comparison of a caller attribute with a field declared at another type.
///
/// The expression checker compares representations — an account id and a note's text are both
/// text — and a caller is compared with the field that holds the same kind of identity, so the
/// declared types must agree, `Optional` aside.
fn nominal_mismatches<E: TypeEnvironment>(
    predicate: &Predicate,
    roots: &[Field],
    environment: &E,
    owner: &str,
) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![predicate];
    while let Some(predicate) = pending.pop() {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => pending.extend(children),
            Predicate::Not(child) => pending.push(child),
            Predicate::Compare {
                left: Operand::Fact(left),
                right: Operand::Fact(right),
                ..
            } if is_caller_path(left, roots) != is_caller_path(right, roots) => {
                let declared = |path: &FactPath| {
                    crate::expression::resolve_path(environment, path, owner)
                        .ok()
                        .map(|resolved| {
                            let declared = resolved.declared;
                            declared
                                .strip_prefix("Optional<")
                                .and_then(|rest| rest.strip_suffix('>'))
                                .map_or(declared.clone(), str::to_owned)
                        })
                };
                if let (Some(left_type), Some(right_type)) = (declared(left), declared(right)) {
                    if left_type != right_type {
                        found.push(format!(
                            "`{predicate}` compares `{left}` (`{left_type}`) with `{right}` \
                             (`{right_type}`); a caller attribute is compared with a field of \
                             its own type"
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// The first caller read that is not one side of an `==` or `!=` whose other side is a field
/// other than the caller.
fn misplaced(predicate: &Predicate, roots: &[Field]) -> Option<FactPath> {
    let caller = |operand: &Operand| match operand {
        Operand::Fact(path) if is_caller_path(path, roots) => Some(path.clone()),
        _ => None,
    };
    match predicate {
        Predicate::Always | Predicate::Never => None,
        Predicate::All(children) | Predicate::Any(children) => {
            children.iter().find_map(|child| misplaced(child, roots))
        }
        Predicate::Not(child) => misplaced(child, roots),
        // A caller moved by a constant (A2) is no caller equality, whatever the operator.
        Predicate::Compare {
            right: Operand::Offset(offset),
            ..
        } if is_caller_path(&offset.base, roots) => Some(offset.base.clone()),
        // Nor is a caller's byte length (decision 11), on either side.
        Predicate::Compare { left, right, .. } if [left, right].into_iter().any(|operand| {
            matches!(operand, Operand::Derived(derived) if is_caller_path(derived.parent(), roots))
        }) =>
        {
            [left, right].into_iter().find_map(|operand| match operand {
                Operand::Derived(derived) if is_caller_path(derived.parent(), roots) => {
                    Some(derived.parent().clone())
                }
                _ => None,
            })
        }
        Predicate::Compare {
            left, op, right, ..
        } => match (caller(left), caller(right)) {
            (None, None) => None,
            (Some(path), None) | (None, Some(path)) => {
                let other = if caller(left).is_some() { right } else { left };
                (!matches!(op, CompareOp::Eq | CompareOp::Ne) || !matches!(other, Operand::Fact(_)))
                    .then_some(path)
            }
            (Some(path), Some(_)) => Some(path),
        },
        other => other
            .fact_paths()
            .into_iter()
            .find(|path| is_caller_path(path, roots))
            .cloned(),
    }
}
