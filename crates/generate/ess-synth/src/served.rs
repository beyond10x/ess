//! What a generated entry point can reach, independent of its target language.
use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{
    EssIr, ResolvedBody, ResolvedCommand, ResolvedComponent, ResolvedCondition, ResolvedEffect,
    ResolvedInstance, ResolvedOutcome, ResolvedPayloadField, ResolvedPayloadValue,
    ResolvedRelatedTest, ResolvedRowSetTest, ResolvedTypeRef,
};
use ess_domain::{name::QualifiedName, types::Primitive};
use ess_gen::http::{routes, Served};
use ess_primitives::predicate::Predicate;

use crate::determined;
use crate::plan::{
    Capability, CapabilityKind, ImplementationObligation, ObligationReason, SynthesisPlan,
};

/// Commands, queries and binding capabilities reachable from one served surface.
pub(crate) struct Reachable {
    pub commands: BTreeSet<QualifiedName>,
    pub views: BTreeSet<QualifiedName>,
    pub bindings: BTreeSet<String>,
}

impl Reachable {
    pub fn of(ir: &EssIr, component: &ResolvedComponent) -> Self {
        let mut this = Self {
            commands: BTreeSet::new(),
            views: BTreeSet::new(),
            bindings: BTreeSet::new(),
        };
        for route in routes(ir, component) {
            match route.serves {
                Served::Command(command) => {
                    this.commands.insert(command.name().clone());
                }
                Served::View(view) => {
                    this.views.insert(view.name().clone());
                }
            }
        }
        let mut events = BTreeSet::new();
        loop {
            let before = (this.commands.len(), this.bindings.len(), events.len());
            for command in &this.commands {
                for outcome in &ir.commands()[command].outcomes {
                    events.extend(outcome.emits.iter().map(|event| event.name().clone()));
                }
            }
            for binding in ir.bindings().values() {
                if binding
                    .cause
                    .event()
                    .is_some_and(|event| events.contains(event.name()))
                {
                    this.bindings.insert(binding.name.to_string());
                    this.commands.insert(binding.command.name().clone());
                    if let Some(event) = &binding.escalation {
                        events.insert(event.name().clone());
                    }
                }
            }
            if before == (this.commands.len(), this.bindings.len(), events.len()) {
                break;
            }
        }
        this
    }

    pub fn obligations(&self, plan: &SynthesisPlan) -> BTreeSet<String> {
        plan.obligations()
            .filter_map(|(capability, _)| {
                let reached = match capability.kind {
                    CapabilityKind::CommandBehavior => self
                        .commands
                        .iter()
                        .any(|name| name.to_string() == capability.source),
                    CapabilityKind::ViewQuery => self
                        .views
                        .iter()
                        .any(|name| name.to_string() == capability.source),
                    CapabilityKind::BindingTransformation
                    | CapabilityKind::BindingDelivery
                    | CapabilityKind::BindingEscalation => {
                        self.bindings.contains(&capability.source)
                    }
                    kind if kind.is_context() => self.reaches_context(&capability.source),
                    _ => false,
                };
                reached.then(|| format!("{}: {}", capability.kind.describes(), capability.source))
            })
            .collect()
    }

    /// The one command `name`, as a surface of its own: what a generated behaviour of that command
    /// alone asks for.
    pub fn command(name: &QualifiedName) -> Self {
        Self {
            commands: BTreeSet::from([name.clone()]),
            views: BTreeSet::new(),
            bindings: BTreeSet::new(),
        }
    }

    /// The plan's context obligations on a command this surface reaches: an assigned value, a
    /// caller attribute or an external branch answer the generated server's context does not
    /// supply. The entry's startup refusal names each one, and is the stub that owes it.
    pub fn context<'p>(
        &'p self,
        plan: &'p SynthesisPlan,
    ) -> impl Iterator<Item = (&'p Capability, &'p ImplementationObligation)> {
        plan.obligations().filter(|(capability, _)| {
            capability.kind.is_context() && self.reaches_context(&capability.source)
        })
    }

    /// Whether this surface reaches the command a context obligation names: the part of its source
    /// before the first `/`.
    fn reaches_context(&self, source: &str) -> bool {
        self.commands
            .iter()
            .any(|name| name.to_string() == context_command(source))
    }

    /// Holds an emitter's context to the plan, one reached command at a time: what a generated
    /// behaviour of the command asks its context for and the generated context does not supply is
    /// exactly the command's planned context obligations. Missing one, the server would refuse to
    /// start over a value `PLAN.md` does not list; one too many, it would refuse to start over a
    /// value nothing asks for. `asks` renders the command's behaviour in the emitter's target, or
    /// answers `None` where the target does not generate it.
    pub fn assert_planned(
        &self,
        ir: &EssIr,
        plan: &SynthesisPlan,
        asks: impl Fn(&QualifiedName) -> Option<ContextAsks>,
    ) {
        for command in &self.commands {
            let Some(asked) = asks(command) else {
                continue;
            };
            let asked = Owed {
                assigned: asked
                    .assigned
                    .iter()
                    .filter(|reference| !answered(ir, reference))
                    .map(ToString::to_string)
                    .collect(),
                callers: asked.callers,
                externals: asked.externals,
            };
            let mut planned = Owed::default();
            let source = command.to_string();
            for (capability, obligation) in self.context(plan) {
                if context_command(&capability.source) != source {
                    continue;
                }
                match &obligation.reason {
                    ObligationReason::Assigned { type_ref } => {
                        planned.assigned.insert(type_ref.clone());
                    }
                    ObligationReason::Caller { attribute, .. } => {
                        planned.callers.insert(attribute.clone());
                    }
                    ObligationReason::External { .. } => {
                        planned.externals.insert(capability.source.clone());
                    }
                    _ => {}
                }
            }
            assert!(
                asked == planned,
                "the context `{command}`'s generated behaviour asks for is not the context the \
                 plan owes for it (asked {asked:?}, planned {planned:?}); that is a defect in \
                 ess-synth, and shipping it would make the server's startup refusal disagree with \
                 PLAN.md"
            );
        }
    }
}

/// The command a context obligation's source names: the part before the first `/`.
fn context_command(source: &str) -> &str {
    source
        .split_once('/')
        .map_or(source, |(command, _)| command)
}

/// What one target's generated behaviour of a command asks its context for.
pub(crate) struct ContextAsks {
    /// The values it asks the context to assign, by type.
    pub assigned: Vec<ResolvedTypeRef>,
    /// The caller attributes it reads.
    pub callers: BTreeSet<String>,
    /// The external branches it asks about, `<command>/<outcome>`.
    pub externals: BTreeSet<String>,
}

/// The context a command owes, as compared: unanswered assigned types in the specification's
/// spelling, caller attributes, and external branches.
#[derive(Debug, Default, PartialEq, Eq)]
struct Owed {
    assigned: BTreeSet<String>,
    callers: BTreeSet<String>,
    externals: BTreeSet<String>,
}

/// One value a generated behaviour asks its context to assign.
pub(crate) struct Asked<'ir> {
    /// The outcome whose effects carry the value.
    pub outcome: &'ir ResolvedOutcome,
    /// The required type asked for.
    pub type_ref: ResolvedTypeRef,
}

/// Every value a generated behaviour of `command` asks its context to assign, keyed by where the
/// specification leaves it to the implementation: `<command>/<outcome>/sets.<field>` or
/// `<command>/<outcome>/payload[<event or error>].<field>`, a struct member's name appended
/// after a `.`.
///
/// The walk the target emitters' value renderings take: a `{generated: true}` source, a
/// `{generated: true}` fallback of a required target, an event field nothing sets, and the
/// identity of a creation whose event leaves it unset. An optional target is answered absent and
/// asks for nothing; a present mint over one asks for the value inside it.
pub(crate) fn assigned<'ir>(
    ir: &'ir EssIr,
    command: &'ir ResolvedCommand,
) -> BTreeMap<String, Asked<'ir>> {
    let mut found = BTreeMap::new();
    for outcome in &command.outcomes {
        for (place, type_ref) in outcome_assigned(ir, outcome) {
            found.insert(
                format!("{}/{}/{place}", command.name, outcome.name),
                Asked { outcome, type_ref },
            );
        }
    }
    found
}

/// What one outcome asks the context to assign, keyed by place within the outcome.
fn outcome_assigned(ir: &EssIr, outcome: &ResolvedOutcome) -> BTreeMap<String, ResolvedTypeRef> {
    let mut found = BTreeMap::new();
    let observed = outcome
        .subject
        .as_ref()
        .filter(|subject| subject.effect == ResolvedEffect::Creates)
        .and_then(|subject| match &subject.instance {
            ResolvedInstance::Observed { event, field } => Some((subject, event, field)),
            ResolvedInstance::Supplied { .. } => None,
        });
    // The created identity is read once, from its event field's source or, where the event leaves
    // the field unset, from the context; the event then carries that identity.
    if let Some((subject, event, field)) = observed {
        let place = format!("payload[{}].{}", event.name(), field.name);
        match determined::identity_source(outcome) {
            Some(source) => value(&mut found, source, place),
            None => {
                found.insert(place, ir.entity(&subject.entity).identity.type_ref.clone());
            }
        }
    }
    for set in &outcome.sets {
        value(&mut found, set, format!("sets.{}", set.target));
    }
    for event in &outcome.emits {
        let sources = outcome
            .payload
            .iter()
            .find(|payload| &payload.event == event);
        for field in &ir.event(event).fields {
            if observed.is_some_and(|(_, published, instance)| {
                published == event && instance.name == field.name
            }) {
                continue;
            }
            let place = format!("payload[{}].{}", event.name(), field.name);
            match sources
                .and_then(|payload| payload.fields.iter().find(|it| it.target == field.name))
            {
                Some(source) => value(&mut found, source, place),
                None if !field.type_ref.is_optional() => {
                    found.insert(place, field.type_ref.clone());
                }
                None => {}
            }
        }
    }
    if let Some(error) = &outcome.error {
        for source in &outcome.error_payload {
            value(
                &mut found,
                source,
                format!("payload[{}].{}", error.name(), source.target),
            );
        }
    }
    found
}

/// The values one source asks the context for, at `place`.
fn value(
    found: &mut BTreeMap<String, ResolvedTypeRef>,
    source: &ResolvedPayloadField,
    place: String,
) {
    let target = &source.target_type;
    match &source.value {
        ResolvedPayloadValue::Generated { present: true } if target.is_optional() => {
            found.insert(place, target.required().clone());
        }
        ResolvedPayloadValue::Generated { .. }
        | ResolvedPayloadValue::InputOrGenerated {
            otherwise: None, ..
        } if !target.is_optional() => {
            found.insert(place, target.clone());
        }
        ResolvedPayloadValue::Struct { fields } => {
            for member in fields {
                value(found, member, format!("{place}.{}", member.target));
            }
        }
        _ => {}
    }
}

/// Every caller attribute a generated behaviour of `command` reads, keyed
/// `<command>/caller.<attribute>`, with the attribute and the type its actor declares: a `{caller: <attribute>}`
/// value, or a `caller.<attribute>` path in a guard over the input or a row the command addresses.
pub(crate) fn callers(
    ir: &EssIr,
    command: &ResolvedCommand,
) -> BTreeMap<String, (String, ResolvedTypeRef)> {
    let mut attributes = BTreeSet::new();
    for outcome in &command.outcomes {
        for predicate in guards(outcome) {
            attributes.extend(predicate.fact_paths().into_iter().filter_map(|path| {
                match path.segments() {
                    [root, attribute, ..] if root == "caller" => Some(attribute.clone()),
                    _ => None,
                }
            }));
        }
        let payloads = outcome
            .payload
            .iter()
            .flat_map(|payload| &payload.fields)
            .chain(&outcome.error_payload);
        let affected = outcome.affects.iter().flat_map(|affect| &affect.sets);
        for source in outcome.sets.iter().chain(payloads).chain(affected) {
            caller_values(source, &mut attributes);
        }
    }
    attributes
        .into_iter()
        .filter_map(|attribute| {
            let declared = ir
                .actors()
                .values()
                .flat_map(|actor| &actor.attributes)
                .find(|declared| declared.name == attribute)?;
            Some((
                format!("{}/caller.{attribute}", command.name),
                (attribute, declared.type_ref.clone()),
            ))
        })
        .collect()
}

/// The predicates a behaviour of `outcome` evaluates: its condition's, and its `affects:` filters.
fn guards(outcome: &ResolvedOutcome) -> Vec<&Predicate> {
    let mut found: Vec<&Predicate> = match &outcome.condition {
        ResolvedCondition::When { predicate }
        | ResolvedCondition::ExternalWhen { predicate, .. }
        | ResolvedCondition::StateChange {
            predicate: Some(predicate),
            ..
        }
        | ResolvedCondition::SubjectState {
            predicate: Some(predicate),
            ..
        }
        | ResolvedCondition::SubjectField {
            predicate: Some(predicate),
            ..
        } => vec![predicate],
        ResolvedCondition::SubjectPredicate { predicate, input }
        | ResolvedCondition::ExternalSubject {
            predicate, input, ..
        } => std::iter::once(predicate).chain(input).collect(),
        ResolvedCondition::Related {
            test, input, also, ..
        } => match test {
            ResolvedRelatedTest::Holds { predicate } => Some(predicate),
            ResolvedRelatedTest::Absent => None,
        }
        .into_iter()
        .chain(input)
        .chain(also.iter().map(|row| &row.predicate))
        .collect(),
        ResolvedCondition::RelatedSet {
            selection,
            test,
            input,
        } => {
            let mut found = vec![&selection.filter];
            if let ResolvedRowSetTest::Forall(predicate) = test {
                found.push(predicate);
            }
            found.extend(input);
            found
        }
        _ => Vec::new(),
    };
    found.extend(
        outcome
            .affects
            .iter()
            .filter_map(|affect| affect.filter.as_ref()),
    );
    found
}

/// The caller attributes one source reads, members of a struct included.
fn caller_values(source: &ResolvedPayloadField, attributes: &mut BTreeSet<String>) {
    match &source.value {
        ResolvedPayloadValue::CallerAttribute { attribute, .. } => {
            attributes.insert(attribute.clone());
        }
        ResolvedPayloadValue::Struct { fields } => {
            for member in fields {
                caller_values(member, attributes);
            }
        }
        _ => {}
    }
}

/// Every external branch of `command`, keyed `<command>/<outcome>`, with the cause the
/// specification names: a generated behaviour asks its context whether the branch is taken.
pub(crate) fn externals(command: &ResolvedCommand) -> BTreeMap<String, (&ResolvedOutcome, &str)> {
    command
        .outcomes
        .iter()
        .filter_map(|outcome| match &outcome.condition {
            ResolvedCondition::External { cause }
            | ResolvedCondition::ExternalWhen { cause, .. }
            | ResolvedCondition::ExternalSubject { cause, .. } => Some((
                format!("{}/{}", command.name, outcome.name),
                (outcome, cause.as_str()),
            )),
            _ => None,
        })
        .collect()
}

/// The primitive beneath transparent nominal wrappers, if there is one.
pub(crate) fn primitive(ir: &EssIr, reference: &ResolvedTypeRef) -> Option<Primitive> {
    match reference {
        ResolvedTypeRef::Primitive { name } => Some(*name),
        ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
            ResolvedBody::Newtype { of, .. } => primitive(ir, of),
            _ => None,
        },
        _ => None,
    }
}

/// A generated context supplies only these two explicitly accepted kinds.
pub(crate) fn supported(ir: &EssIr, reference: &ResolvedTypeRef) -> bool {
    matches!(
        primitive(ir, reference),
        Some(Primitive::Uuid | Primitive::Timestamp)
    )
}

/// Whether a generated context answers this assigned value: a supported kind, or any optional
/// value, which it answers absent — nothing to report, as the interpreter answers it
/// (beyond10x/ess#467).
pub(crate) fn answered(ir: &EssIr, reference: &ResolvedTypeRef) -> bool {
    reference.is_optional() || supported(ir, reference)
}
