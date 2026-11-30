//! Explicit generated context answers and named startup refusals.
use super::{behaviour::Uses, Emit};
use ess_compiler::ir::{ResolvedBody, ResolvedTypeRef};
use ess_domain::types::Primitive;
use std::{collections::BTreeSet, fmt::Write as _};

/// The context answers a served entry still owes that the plan does not list: caller attributes
/// and external branches. An assigned value the generated context cannot supply is a plan
/// obligation, named by its place among the entry's planned obligations.
pub(super) fn unmet(uses: &Uses) -> BTreeSet<String> {
    let mut unmet: BTreeSet<_> = uses
        .callers
        .values()
        .map(|(_, attribute)| format!("caller attribute: {attribute}"))
        .collect();
    unmet.extend(
        uses.externals
            .iter()
            .map(|branch| format!("external branch answer: {branch}")),
    );
    unmet
}

pub(super) fn implementation(emit: &Emit<'_>, uses: &Uses) -> String {
    let mut out = String::from("\n// MemoryContext supplies UUIDs and clock timestamps only.\ntype MemoryContext struct{}\n");
    if uses.attributes.is_empty() && uses.assigned.is_empty() && !uses.external && !uses.clock {
        return out;
    }
    let unmet = emit.unmet();
    let unavailable = emit.qualify(emit.layout.behaviour(), "UnmetContext");
    for (method, reference) in &uses.attributes {
        let ty = emit.go_type(reference);
        let message = format!("caller attribute: {}", uses.callers[method].1);
        let _ = writeln!(out, "\nfunc (*MemoryContext) Try{method}() ({ty}, bool, {unmet}) {{\n\tvar zero {ty}\n\treturn zero, false, {unavailable}({message:?})\n}}");
    }
    for (method, reference) in &uses.assigned {
        let ty = emit.go_type(reference);
        let body = if reference.is_optional() {
            "return nil, nil".to_owned()
        } else if crate::served::supported(emit.ir, reference) {
            let value = value(emit, reference, "assigned");
            if crate::served::primitive(emit.ir, reference) == Some(Primitive::Uuid) {
                format!("assigned, err := memoryUUID()\n\tif err != nil {{\n\t\tvar zero {ty}\n\t\treturn zero, err\n\t}}\n\treturn {value}, nil")
            } else {
                format!("return {value}, nil")
            }
        } else {
            format!(
                "var zero {ty}\n\treturn zero, {unavailable}({:?})",
                format!("assigned value: {reference}")
            )
        };
        let _ = writeln!(
            out,
            "\nfunc (*MemoryContext) Try{method}() ({ty}, {unmet}) {{\n\t{body}\n}}"
        );
    }
    if uses.external {
        let command = emit.qualify(emit.layout.behaviour(), "ExternalCommand");
        let _ = writeln!(out, "\nfunc (*MemoryContext) TryExternal(_ {command}, _ string) (bool, {unmet}) {{\n\treturn false, {unavailable}(\"external branch answer\")\n}}");
    }
    if uses.clock {
        // The network entry is the deployment's host, and this is its explicit command clock: the
        // host's UTC clock, read once per decision by the behaviour (ess/22, family F A3).
        let timestamp = ResolvedTypeRef::Primitive {
            name: Primitive::Timestamp,
        };
        let ty = emit.go_type(&timestamp);
        let now = value(emit, &timestamp, "");
        let _ = writeln!(out, "\n// TryCommandClock is the host's UTC clock, the command clock this network entry supplies:\n// read once per decision.\nfunc (*MemoryContext) TryCommandClock() ({ty}, bool, {unmet}) {{\n\treturn {now}, true, nil\n}}");
    }
    if uses
        .assigned
        .values()
        .any(|reference| crate::served::primitive(emit.ir, reference) == Some(Primitive::Uuid))
    {
        emit.import("crypto/rand");
        emit.import("fmt");
        let _ = writeln!(out, "\nfunc memoryUUID() (string, {unmet}) {{\n\tvar bytes [16]byte\n\tif _, err := rand.Read(bytes[:]); err != nil {{\n\t\treturn \"\", {unavailable}(\"UUID entropy\")\n\t}}\n\tbytes[6] = (bytes[6] & 15) | 64\n\tbytes[8] = (bytes[8] & 63) | 128\n\treturn fmt.Sprintf(\"%x-%x-%x-%x-%x\", bytes[0:4], bytes[4:6], bytes[6:8], bytes[8:10], bytes[10:16]), nil\n}}");
    }
    out
}

fn value(emit: &Emit<'_>, reference: &ResolvedTypeRef, uuid: &str) -> String {
    match reference {
        ResolvedTypeRef::Declared { name } => match &emit.ir.named_type(name).body {
            ResolvedBody::Newtype { of, .. } => {
                format!(
                    "{}({})",
                    emit.reference_ctor(name.name()),
                    value(emit, of, uuid)
                )
            }
            _ => unreachable!("supported context values are transparent"),
        },
        ResolvedTypeRef::Primitive {
            name: Primitive::Uuid,
        } => format!("{}({uuid})", emit.primitive_ctor(Primitive::Uuid)),
        ResolvedTypeRef::Primitive {
            name: Primitive::Timestamp,
        } => {
            emit.import("time");
            format!(
                "{}(time.Now().UTC().Format(time.RFC3339Nano))",
                emit.primitive_ctor(Primitive::Timestamp)
            )
        }
        _ => unreachable!("only UUID and timestamp are supplied"),
    }
}
