//! Renderers for the declarations that are types all the way down: named types, command
//! contracts, events, errors, views, and the mechanical conversions.
//!
//! Every renderer appends complete items to a module buffer and nothing else — no file decisions,
//! no plan decisions, both of which were taken before it was called. Doc comments are rendered for
//! every public item because the generated crate holds itself to `deny(missing_docs)`: a public
//! item the emitter cannot say anything about is an emitter defect, and the generated gate is
//! where it fails.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ess_compiler::ir::{
    EssIr, ResolvedBody, ResolvedCommand, ResolvedConversion, ResolvedError, ResolvedEvent,
    ResolvedField, ResolvedOutcome, ResolvedType, ResolvedTypeRef, ResolvedView,
};
use ess_domain::entity::Invariant;
use ess_domain::name::QualifiedName;

use super::{name, Emit};
use crate::plan::{condition_phrase, MechanicalConversion};

/// A named type: newtype, struct, enum or tagged union.
pub(super) fn named_type(out: &mut String, emit: &Emit<'_>, declared: &ResolvedType) {
    match &declared.body {
        ResolvedBody::Newtype {
            of,
            alphabet,
            prefix,
            invariants,
        } => newtype(
            out,
            emit,
            declared,
            of,
            [alphabet.as_deref(), prefix.as_deref()],
            invariants,
        ),
        ResolvedBody::Struct { fields, invariants } => {
            structure(out, emit, declared, fields, invariants);
        }
        ResolvedBody::Enum { variants } => enumeration(out, emit, declared, variants),
        ResolvedBody::Union { tag, variants } => union(out, emit, declared, tag, variants),
    }
}

/// A wrapper distinct from its representation — the reason it exists is that it does not coerce.
fn newtype(
    out: &mut String,
    emit: &Emit<'_>,
    declared: &ResolvedType,
    of: &ResolvedTypeRef,
    text: [Option<&str>; 2],
    invariants: &[Invariant],
) {
    let _ = writeln!(
        out,
        "\n/// {} — `{}`: a distinct wrapper around `{of}`.",
        super::doc_text(declared.naming.display_or(&declared.name), "///"),
        declared.name
    );
    summary_doc(out, declared.naming.summary.as_deref());
    alphabet_doc(out, text[0]);
    prefix_doc(out, text[1]);
    invariant_doc(out, invariants);
    if declared.body.is_constrained() {
        let _ = writeln!(
            out,
            "///\n/// Checked by [`{}::broken_constraint`]; the generated decoder refuses a value that \
             breaks one.",
            emit.layout.type_name(&declared.name)
        );
    }
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, PartialEq, Eq)]\npub struct {}(pub {});",
        emit.layout.type_name(&declared.name),
        emit.rust_type(of)
    );
    super::invariant::newtype_check(out, emit, declared);
    super::reading::wrapper(out, emit, declared);
}

/// A struct with named fields.
fn structure(
    out: &mut String,
    emit: &Emit<'_>,
    declared: &ResolvedType,
    fields: &[ResolvedField],
    invariants: &[Invariant],
) {
    let _ = writeln!(
        out,
        "\n/// {} — `{}`.",
        super::doc_text(declared.naming.display_or(&declared.name), "///"),
        declared.name
    );
    summary_doc(out, declared.naming.summary.as_deref());
    if invariants.is_empty() {
        invariant_doc(out, invariants);
    } else {
        out.push_str("///\n");
        for invariant in invariants {
            let _ = writeln!(
                out,
                "/// Every value satisfies `{}` — checked by [`{}::broken_constraint`]; the \
                 generated decoder refuses a value that breaks it.",
                super::doc_text(&invariant.statement, "///"),
                emit.layout.type_name(&declared.name)
            );
        }
    }
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, PartialEq, Eq)]\npub struct {} {{",
        emit.layout.type_name(&declared.name)
    );
    for field in fields {
        field_line(out, emit, field);
    }
    out.push_str("}\n");
    super::invariant::newtype_check(out, emit, declared);
}

/// A closed set of names. The synthesised state enums arrive here too, and get the doc that says
/// where their variants come from.
fn enumeration(
    out: &mut String,
    emit: &Emit<'_>,
    declared: &ResolvedType,
    variants: &[ess_domain::types::EnumVariant],
) {
    if let Some(entity) = state_owner(emit.ir, &declared.name) {
        let _ = writeln!(
            out,
            "\n/// The states of `{entity}`, as runtime values.\n///\n/// Synthesised from the \
             lifecycle, so the two cannot disagree. Which *moves* are legal is not\n/// carried \
             here — it is carried by `{}<S>`, where an undeclared move does not compile.",
            emit.layout.type_name(entity)
        );
    } else {
        let _ = writeln!(
            out,
            "\n/// {} — `{}`: one of a closed set of names.",
            super::doc_text(declared.naming.display_or(&declared.name), "///"),
            declared.name
        );
        summary_doc(out, declared.naming.summary.as_deref());
    }
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum {} {{",
        emit.layout.type_name(&declared.name)
    );
    for variant in variants {
        let _ = writeln!(
            out,
            "    /// `{variant}`.\n    {},",
            emit.layout.variant(&declared.name, variant)
        );
    }
    out.push_str("}\n");
}

/// The entity whose synthesised state enum this is, when it is one.
fn state_owner<'a>(ir: &'a EssIr, type_name: &QualifiedName) -> Option<&'a QualifiedName> {
    ir.entities()
        .values()
        .find(|entity| entity.state_type.name() == type_name)
        .map(|entity| &entity.name)
}

/// A tagged union: one variant per shape, the tag recorded in the docs because the wire needs it
/// and the Rust enum does not.
fn union(
    out: &mut String,
    emit: &Emit<'_>,
    declared: &ResolvedType,
    tag: &str,
    variants: &BTreeMap<String, Option<ResolvedTypeRef>>,
) {
    let _ = writeln!(
        out,
        "\n/// {} — `{}`: one of a fixed set of shapes, tagged on the wire by `{tag}`.",
        super::doc_text(declared.naming.display_or(&declared.name), "///"),
        declared.name
    );
    summary_doc(out, declared.naming.summary.as_deref());
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, PartialEq, Eq)]\npub enum {} {{",
        emit.layout.type_name(&declared.name)
    );
    for (tag_value, type_ref) in variants {
        match type_ref {
            Some(type_ref) => {
                let _ = writeln!(
                    out,
                    "    /// Tagged `{tag_value}` — `{type_ref}`.\n    {}({}),",
                    emit.layout.variant(&declared.name, tag_value),
                    emit.rust_type(type_ref)
                );
            }
            // A unit variant (ess/22): the tag alone, carrying nothing.
            None => {
                let _ = writeln!(
                    out,
                    "    /// Tagged `{tag_value}`, carrying nothing.\n    {},",
                    emit.layout.variant(&declared.name, tag_value)
                );
            }
        }
    }
    out.push_str("}\n");
}

/// A command's contract: its input type, and one outcome enum holding every declared result —
/// refusals beside successes, because a consumer that cannot see the refusal branch handles only
/// the happy path (design §8).
pub(super) fn command_contract(out: &mut String, emit: &Emit<'_>, command: &ResolvedCommand) {
    let type_name = emit.layout.type_name(&command.name);
    let _ = writeln!(
        out,
        "\n/// {} — the input of `{}`.",
        super::doc_text(command.naming.display_or(&command.name), "///"),
        command.name
    );
    summary_doc(out, command.naming.summary.as_deref());
    let _ = writeln!(
        out,
        "///\n/// Everything it can result in is [`{type_name}Outcome`].\n#[derive(Debug, Clone, \
         PartialEq, Eq)]\npub struct {type_name} {{"
    );
    for field in &command.input {
        field_line(out, emit, field);
    }
    out.push_str("}\n");

    if !command.response.is_empty() {
        let _ = writeln!(out, "\n/// Actual typed response of `{}`.\n#[derive(Debug, Clone, PartialEq, Eq)]\npub struct {type_name}Response {{", command.name);
        for field in &command.response {
            field_line(out, emit, field);
        }
        out.push_str("}\n");
    }
    let _ = writeln!(
        out,
        "\n/// Everything `{}` can result in — one variant per declared outcome.\n///\n/// An \
         infrastructure failure is deliberately not in here: a refusal is a fact about the \
         domain,\n/// a transport fault is a fact about the run, and conflating the two is what \
         the declared\n/// outcomes exist to prevent.\n#[derive(Debug, Clone, PartialEq, \
         Eq)]\npub enum {type_name}Outcome {{",
        command.name
    );
    for outcome in &command.outcomes {
        outcome_variant(out, emit, command, outcome);
    }
    if let Some(declared) = ess_gen::unknown_instance::unknown_instance_answer(emit.ir, command) {
        let _ = writeln!(
            out,
            "    /// `{}` — for an instance no record carries.\n    ///\n    /// The same declared \
             branch and error as [`Self::{}`], without the error's fields: an instance\n    /// \
             that does not exist has nothing for them to describe \
             (`docs/design/unknown-instance-seams.md`).\n    {},",
            declared.name,
            name::pascal(declared.name.as_str()),
            unknown_instance_variant(declared)
        );
    }
    out.push_str("}\n");
    response_checks(out, emit, command);
}

/// The Rust variant answering a command's `wrong_state` branch for an instance no record carries:
/// that branch's own variant name, followed by `UnknownInstance`.
pub(crate) fn unknown_instance_variant(declared: &ResolvedOutcome) -> String {
    format!("{}UnknownInstance", name::spell(declared.name.as_str()))
}

/// One emitted event's field on an outcome's enum variant: the field identifier and the event it
/// carries.
pub(crate) struct OutcomeEventField<'a> {
    /// The variant field's identifier.
    pub field: String,
    /// The event the field carries.
    pub event: &'a ess_compiler::ir::EventHandle,
}

/// The event fields one outcome's variant carries, in emission order.
///
/// Computed once and shared: the outcome enum declares these fields and a component's port
/// matches on them to publish, and two renderers numbering duplicate events independently is how
/// a pattern comes to name a field the variant does not have.
pub(crate) fn outcome_event_fields<'a>(
    emit: &Emit<'_>,
    outcome: &'a ResolvedOutcome,
) -> Vec<OutcomeEventField<'a>> {
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    if carries_response(emit.ir, outcome) {
        used.insert("response".into(), 1);
    }
    let mut fields = Vec::new();
    for event in &outcome.emits {
        let mut field = name::value_ident(&emit.layout.type_name(event.name()));
        let repeats = used.entry(field.clone()).or_insert(0);
        *repeats += 1;
        if *repeats > 1 {
            // The same event emitted twice on one branch is legal in the model; two fields with
            // one name are not legal here, so the copies are numbered in emission order.
            let _ = write!(field, "_{repeats}");
        }
        fields.push(OutcomeEventField { field, event });
    }
    fields
}

/// One variant of a command's outcome enum: what it publishes and what it reports.
fn outcome_variant(
    out: &mut String,
    emit: &Emit<'_>,
    command: &ResolvedCommand,
    outcome: &ResolvedOutcome,
) {
    let _ = writeln!(
        out,
        "    /// `{}` — {}.",
        outcome.name,
        super::doc_text(&condition_phrase(&outcome.condition), "    ///")
    );
    if let Some(summary) = &outcome.summary {
        let _ = writeln!(
            out,
            "    ///\n    /// {}",
            super::doc_text(summary.trim(), "    ///")
        );
    }
    let variant = name::pascal(outcome.name.as_str());
    if outcome.emits.is_empty() && outcome.error.is_none() && !carries_response(emit.ir, outcome) {
        let _ = writeln!(out, "    {variant},");
        return;
    }
    let _ = writeln!(out, "    {variant} {{");
    if carries_response(emit.ir, outcome) {
        let response = format!("{}Response", emit.layout.type_name(&command.name));
        let _ = writeln!(
            out,
            "        /// Actual response returned by this branch.\n        response: {response},"
        );
    }
    for carried in outcome_event_fields(emit, outcome) {
        let _ = writeln!(
            out,
            "        /// The `{}` this outcome publishes.\n        {}: {},",
            carried.event,
            carried.field,
            emit.reference_name(carried.event.name())
        );
    }
    if let Some(error) = &outcome.error {
        let _ = writeln!(
            out,
            "        /// Why it was refused: `{error}`.\n        error: {},",
            emit.reference_name(error.name())
        );
    }
    out.push_str("    },\n");
}

/// An event: a semantic value that knows nothing about any transport (design §9).
pub(super) fn event(out: &mut String, emit: &Emit<'_>, event: &ResolvedEvent) {
    let _ = writeln!(
        out,
        "\n/// {} — the event `{}`.",
        super::doc_text(event.naming.display_or(&event.name), "///"),
        event.name
    );
    summary_doc(out, event.naming.summary.as_deref());
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    let type_name = emit.layout.type_name(&event.name);
    if event.fields.is_empty() {
        let _ = writeln!(out, "pub struct {type_name};");
        return;
    }
    let _ = writeln!(out, "pub struct {type_name} {{");
    for field in &event.fields {
        field_line(out, emit, field);
    }
    out.push_str("}\n");
}

/// A declared error: what a refusal carries beyond its name, so a caller can react rather than
/// guess.
pub(super) fn error(out: &mut String, emit: &Emit<'_>, error: &ResolvedError) {
    let _ = writeln!(out, "\n/// The declared error `{}`.", error.name);
    summary_doc(out, error.summary.as_deref());
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    let type_name = emit.layout.type_name(&error.name);
    if error.fields.is_empty() {
        let _ = writeln!(out, "pub struct {type_name};");
        return;
    }
    let _ = writeln!(out, "pub struct {type_name} {{");
    for field in &error.fields {
        field_line(out, emit, field);
    }
    out.push_str("}\n");
}

/// A view's row type. The *query* that serves it is an obligation in the plan, not code in here.
pub(super) fn view(out: &mut String, emit: &Emit<'_>, view: &ResolvedView) {
    let _ = write!(
        out,
        "\n/// {} — one row of the view `{}`.\n///\n/// Projects `{}` at `{}` consistency",
        super::doc_text(view.naming.display_or(&view.name), "///"),
        view.name,
        view.source,
        view.consistency.as_str()
    );
    if let Some(filter) = &view.filter {
        let _ = write!(out, ", containing instances where `{filter}`");
    }
    if let Some(aggregation) = &view.aggregation {
        let _ = write!(
            out,
            ".\n///\n/// {}",
            aggregation.grouping_sentence().trim_end_matches('.')
        );
    }
    if crate::view_query::generated(emit.ir, view) {
        out.push_str(
            ".\n/// The specification fully determines every row, so its query is generated over \
             the storage port —\n/// see the plan.\n",
        );
    } else {
        out.push_str(
            ".\n/// Serving it is an implementation obligation — see the plan — because how a \
             projection is kept\n/// current is a storage decision the specification does not \
             take.\n",
        );
    }
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, PartialEq, Eq)]\npub struct {} {{",
        emit.layout.type_name(&view.name)
    );
    for field in &view.fields {
        field_line(out, emit, field);
    }
    out.push_str("}\n");
}

/// A mechanical conversion: the declared crossing out of a newtype whose representation crosses
/// unchanged — re-wrapped into another newtype over it, or unwrapped to it, and filled present
/// where the target is `Optional` — the kind of conversion the specification fully determines.
pub(super) fn conversion(
    out: &mut String,
    emit: &Emit<'_>,
    declared: &ResolvedConversion,
    mechanical: MechanicalConversion<'_>,
) {
    let from_type = emit.reference(mechanical.from);
    let body = match (mechanical.into, mechanical.present) {
        (Some(_), false) => "Self(value.0)".to_owned(),
        (Some(into), true) => format!("Some({}(value.0))", emit.reference(into)),
        (None, false) => "value.0".to_owned(),
        (None, true) => "Some(value.0)".to_owned(),
    };
    let _ = writeln!(
        out,
        "\n/// The declared crossing `{}` → `{}`.\n///\n/// Permitted by the specification \
         because: {}\nimpl From<{from_type}> for {} {{\n    fn from(value: {from_type}) -> Self \
         {{\n        {body}\n    }}\n}}",
        declared.from,
        declared.to,
        super::doc_text(declared.because.trim(), "///"),
        emit.rust_type(&declared.to)
    );
}

/// One struct field, with the specification's own spelling of its type in the docs.
fn field_line(out: &mut String, emit: &Emit<'_>, field: &ResolvedField) {
    let _ = writeln!(
        out,
        "    /// `{}` — `{}`.\n    pub {}: {},",
        field.name,
        field.type_ref,
        name::value_ident(&field.name),
        emit.rust_type(&field.type_ref)
    );
}

/// The optional summary, with every authored line kept inside its doc paragraph.
pub(super) fn summary_doc(out: &mut String, summary: Option<&str>) {
    if let Some(summary) = summary {
        let _ = writeln!(out, "///\n/// {}", super::doc_text(summary.trim(), "///"));
    }
}

/// A declared alphabet, documented as an invariant is: the type carries it in its documentation
/// and does not check it.
fn alphabet_doc(out: &mut String, alphabet: Option<&str>) {
    if let Some(alphabet) = alphabet {
        let alphabet = super::doc_text(alphabet, "///");
        let _ = writeln!(out, "///\n/// Every character is one of `{alphabet}`.");
    }
}

/// The declared invariants, documented rather than silently dropped. The type does not check
/// them; a behaviour that constructs a value does.
pub(super) fn invariant_doc(out: &mut String, invariants: &[Invariant]) {
    if invariants.is_empty() {
        return;
    }
    out.push_str("///\n");
    for invariant in invariants {
        let _ = writeln!(
            out,
            "/// Every value satisfies `{}` — declared here, enforced by whatever behaviour \
             constructs one.",
            super::doc_text(&invariant.statement, "///")
        );
    }
}

/// Whether this branch's variant carries the command's actual response: a retained result, a
/// response-mapped event, or a branch that answers its caller with it (`returns: true`, from
/// `ess/22`, beyond10x/ess#423) — which is what lets a served surface write it.
pub(crate) fn carries_response(ir: &ess_compiler::EssIr, outcome: &ResolvedOutcome) -> bool {
    response_bearing(outcome) || ess_gen::http::answers_with_response(ir, outcome)
}

/// Whether this branch reads the returned response into an event.
pub(crate) fn response_bearing(outcome: &ResolvedOutcome) -> bool {
    outcome.retains_result || response_mapped(outcome)
}

pub(crate) fn response_mapped(outcome: &ResolvedOutcome) -> bool {
    outcome.payload.iter().flat_map(|p| &p.fields).any(|f| {
        matches!(
            f.value,
            ess_compiler::ir::ResolvedPayloadValue::ResponseField { .. }
        )
    })
}

fn response_checks(out: &mut String, emit: &Emit<'_>, command: &ResolvedCommand) {
    if !command.outcomes.iter().any(response_mapped) {
        return;
    }
    let ty = emit.layout.type_name(&command.name);
    let _=writeln!(out,"\nimpl {ty}Outcome {{\n    /// Compare the actual returned response with response-mapped emitted fields.\n    pub fn response_payload_matches(&self) -> bool {{\n        match self {{");
    for outcome in &command.outcomes {
        let variant = name::pascal(outcome.name.as_str());
        if !response_mapped(outcome) {
            let _ = writeln!(out, "            Self::{variant} {{ .. }} => true,");
            continue;
        }
        let carried = outcome_event_fields(emit, outcome);
        let mut names = vec!["response".to_owned()];
        let mut checks = Vec::new();
        for event in &carried {
            let Some(payload) = outcome.payload.iter().find(|p| p.event == *event.event) else {
                continue;
            };
            for field in &payload.fields {
                if let ess_compiler::ir::ResolvedPayloadValue::ResponseField {
                    field: source,
                    type_ref,
                } = &field.value
                {
                    if !names.contains(&event.field) {
                        names.push(event.field.clone());
                    }
                    let actual = format!("{}.{}", event.field, name::value_ident(&field.target));
                    let mut expected = format!("response.{}.clone()", name::value_ident(source));
                    let mut target = &field.target_type;
                    while target != type_ref {
                        if let ResolvedTypeRef::Optional { of } = target {
                            expected = format!("Some({expected})");
                            target = of;
                        } else {
                            break;
                        }
                    }
                    checks.push(if target == type_ref && field.conversion.is_none() {
                        format!("{actual} == {expected}")
                    } else {
                        "false".into()
                    });
                }
            }
        }
        let _ = writeln!(
            out,
            "            Self::{variant} {{ {}, .. }} => {},",
            names.join(", "),
            checks.join(" && ")
        );
    }
    if let Some(declared) = ess_gen::unknown_instance::unknown_instance_answer(emit.ir, command) {
        let _ = writeln!(
            out,
            "            Self::{} => true,",
            unknown_instance_variant(declared)
        );
    }
    out.push_str("        }\n    }\n}\n");
}

/// A declared prefix, documented as an alphabet is and for the same reason.
fn prefix_doc(out: &mut String, prefix: Option<&str>) {
    if let Some(prefix) = prefix {
        let prefix = super::doc_text(prefix, "///");
        let _ = writeln!(out, "///\n/// Every value starts with `{prefix}`.");
    }
}
