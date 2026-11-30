//! What a generated entry point can reach, independent of its target language.
use std::collections::{BTreeMap, BTreeSet};

use ess_compiler::ir::{
    EssIr, ResolvedBody, ResolvedCommand, ResolvedComponent, ResolvedEffect, ResolvedInstance,
    ResolvedOutcome, ResolvedPayloadField, ResolvedPayloadValue, ResolvedTypeRef,
};
use ess_domain::{name::QualifiedName, types::Primitive};
use ess_gen::http::{routes, Served};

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
                    CapabilityKind::AssignedValue => self.reaches_assigned(&capability.source),
                    _ => false,
                };
                reached.then(|| format!("{}: {}", capability.kind.describes(), capability.source))
            })
            .collect()
    }

    /// The plan's assigned-value obligations on a command this surface reaches: the entry's
    /// startup refusal names each one, and is the stub that owes it.
    pub fn assigned<'p>(
        &'p self,
        plan: &'p SynthesisPlan,
    ) -> impl Iterator<Item = (&'p Capability, &'p ImplementationObligation)> {
        plan.obligations().filter(|(capability, _)| {
            capability.kind == CapabilityKind::AssignedValue
                && self.reaches_assigned(&capability.source)
        })
    }

    /// Whether this surface reaches the command an assigned-value obligation names: the part of
    /// its source before the first `/`.
    fn reaches_assigned(&self, source: &str) -> bool {
        let command = source
            .split_once('/')
            .map_or(source, |(command, _)| command);
        self.commands.iter().any(|name| name.to_string() == command)
    }

    /// Holds an emitter's context to the plan: every value a generated behaviour on this surface
    /// asks its context to assign and the generated context does not is one of the surface's
    /// planned obligations, of the same type. `asked` is what the emitter's behaviours ask for.
    pub fn assert_planned<'a>(
        &self,
        ir: &EssIr,
        plan: &SynthesisPlan,
        asked: impl IntoIterator<Item = &'a ResolvedTypeRef>,
    ) {
        let planned: BTreeSet<&str> = self
            .assigned(plan)
            .filter_map(|(_, obligation)| match &obligation.reason {
                ObligationReason::Assigned { type_ref } => Some(type_ref.as_str()),
                _ => None,
            })
            .collect();
        for reference in asked {
            assert!(
                answered(ir, reference) || planned.contains(reference.to_string().as_str()),
                "a generated behaviour asks its context to assign a `{reference}` that no planned \
                 obligation names; that is a defect in ess-synth, and shipping it would make the \
                 server refuse to start over a value PLAN.md does not list"
            );
        }
    }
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
