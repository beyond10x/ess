//! The comparison itself: eleven walks over two IRs, and one refusal.
//!
//! # Identity, and why nothing here infers a rename
//!
//! Design §6, and it is the single most consequential rule in the slice. Every map compared below is
//! keyed by a [`QualifiedName`] — the model's stable logical identity — so a construct present on
//! one side and absent on the other is an addition or a removal, full stop.
//!
//! `InvoiceCreated` removed and `InvoiceIssued` added is reported as *removed* and *added*, and
//! never as a rename, however similar the two names look. Similarity is not evidence: a rename and a
//! delete-plus-create have different consequences for every deployed consumer, and a heuristic that
//! guesses between them is a report that is wrong in the direction nobody checks. If a later
//! workflow needs to claim continuity across two identities, that claim is an author's to make
//! explicitly, and this engine will not manufacture it.
//!
//! # What is compared, and what identity means inside a construct
//!
//! Within a construct, a field, a variant and a grant are identified by name too, in the scope that
//! declares them. So a field renamed is a field removed and a field added, for the same reason.
//!
//! # No handle crosses
//!
//! Nothing here calls an [`EssIr`] handle accessor. Every walk reads the name-keyed maps directly,
//! and every handle becomes an
//! [`EssSemanticRef`](ess_conformance::scenario::EssSemanticRef) name through the one-way door
//! `From<&Handle>` before it is compared. That matters because a handle minted by the `before` IR is
//! structurally identical to one minted by `after`, freely interchangeable, and fatal: the accessor
//! panics rather than returning `None`. `tests/canonical.rs` reads this crate's sources for the
//! accessor names, because a discipline nothing checks is a discipline that has already been broken
//! somewhere.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ess_compiler::ir::{
    EssIr, ResolvedBinding, ResolvedBody, ResolvedCommand, ResolvedCondition, ResolvedEntity,
    ResolvedField, ResolvedInstance, ResolvedOutcome, ResolvedPayload, ResolvedSubject,
    ResolvedType, ResolvedTypeRef, ResolvedView,
};
use ess_conformance::scenario::{
    ActorRef, BindingRef, CommandRef, ComponentRef, DeclaredTypeRef, DomainRef, EntityRef,
    ErrorRef, EventRef, ViewRef,
};
use ess_domain::entity::StateMachine;
use ess_domain::name::{Naming, QualifiedName};
use ess_domain::types::EnumVariant;

use crate::admits::{Admits, AdmittedValues};
use crate::change::{
    ActorChange, BindingChange, CommandChange, ComponentChange, DomainChange, EntityChange,
    ErrorChange, EventChange, SemanticChange, SystemChange, TypeChange, ViewChange,
};
use crate::delta::{EssDelta, EssRevisionRef};

/// Why a pair of specifications cannot be compared at all.
///
/// One variant, deliberately. Design §5 lists four preconditions and design §63 proposes a refusal
/// for each; three of the four are not refusals this code can reach:
///
/// * *both compile* — an [`EssIr`] exists only because it compiled, so there is nothing to check;
/// * *no handle crosses* — a discipline of this crate, enforced by a source scan rather than by a
///   runtime answer;
/// * *the implementation understands both IR format versions* — the IR carries no format version, so
///   `UnsupportedIrVersion` would be a refusal with nothing to read, and a refusal that cannot fire
///   is the defect class `docs/reviews/2026-08-20-guard-efficacy-review.md` exists about.
///
/// What is left is the one that can happen and matters: two specifications that describe different
/// systems. Everything else design §63 proposes waits until there is a reason for it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "refused", rename_all = "kebab-case")]
pub enum DiffRefusal {
    /// The two specifications name different systems.
    ///
    /// Comparing revisions of one system is what a delta means. Comparing `billing` with `ordering`
    /// is a different feature — every construct would be reported added and removed, which is a
    /// plausible answer to a question nobody asked — so it is refused rather than answered.
    DifferentSystem {
        /// What the `--from` side calls itself.
        before: QualifiedName,
        /// What the `--to` side calls itself.
        after: QualifiedName,
    },
}

impl fmt::Display for DiffRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DifferentSystem { before, after } => write!(
                f,
                "these are two systems, not two revisions: `{before}` and `{after}`. A delta \
                 answers what moved between revisions of one system"
            ),
        }
    }
}

impl std::error::Error for DiffRefusal {}

/// What moved between two revisions of one system.
///
/// Refuses when the two specifications name different systems, and answers otherwise — including
/// with an empty delta, which is the answer when two source trees differ in every byte and mean the
/// same thing.
pub fn diff(before: &EssIr, after: &EssIr) -> Result<EssDelta, DiffRefusal> {
    if before.system() != after.system() {
        return Err(DiffRefusal::DifferentSystem {
            before: before.system().clone(),
            after: after.system().clone(),
        });
    }

    let mut changes = Vec::new();
    system_changes(before, after, &mut changes);
    domain_changes(before, after, &mut changes);
    type_changes(before, after, &mut changes);
    entity_changes(before, after, &mut changes);
    command_changes(before, after, &mut changes);
    event_changes(before, after, &mut changes);
    error_changes(before, after, &mut changes);
    view_changes(before, after, &mut changes);
    actor_changes(before, after, &mut changes);
    component_changes(before, after, &mut changes);
    binding_changes(before, after, &mut changes);

    if residual_differs(before, after) || unclassified_order_moved(before, after) {
        changes.push(SemanticChange::System {
            subject: before.system().clone(),
            changed: SystemChange::UnclassifiedChanged,
        });
    }

    let delta = EssDelta::new(
        EssRevisionRef::of(before),
        EssRevisionRef::of(after),
        changes,
    );
    // A change only `ess-diff/14` or later can carry (a refusal-selected policy or a binding's
    // payload condition, ess/22; a domain added or removed, `/15`) makes the delta `/14` or later,
    // and those are classified by definition, so such a delta carries its classification even when
    // nobody asked; every other delta keeps its format and bytes.
    if delta.format.major() >= crate::compatibility::CLASSIFIED_DELTA_FORMAT {
        return Ok(delta.classify(&crate::compatibility::UseIndex::new(before, after)));
    }
    Ok(delta)
}

/// What moved, and whom each change breaks (beyond10x/ess#290).
///
/// The same changes [`diff`] reports, each carrying a
/// [`ChangeCompatibility`](crate::compatibility::ChangeCompatibility) derived from both revisions,
/// written as `ess-diff/14` or later. Opt-in: [`diff`] keeps its format and bytes.
pub fn classified(before: &EssIr, after: &EssIr) -> Result<EssDelta, DiffRefusal> {
    let delta = diff(before, after)?;
    Ok(delta.classify(&crate::compatibility::UseIndex::new(before, after)))
}

// ---- shared comparisons ----------------------------------------------------------------------

/// Every key either side declares, once, in name order.
fn keys<'a, K: Ord, V>(before: &'a BTreeMap<K, V>, after: &'a BTreeMap<K, V>) -> BTreeSet<&'a K> {
    before.keys().chain(after.keys()).collect()
}

/// What a name is called on the wire, with the model's own fallback applied.
///
/// The fallback is why this exists rather than a comparison of two [`Naming`]s: `wire:` left out and
/// `wire:` written out as the declaration's own name are the *same wire name*, and reporting the
/// second as a change would be a delta that fires when an author makes something explicit.
fn wire_name<'a>(naming: &'a Naming, fallback: &'a str) -> &'a str {
    naming.wire.as_deref().unwrap_or(fallback)
}

/// What a name is shown as, with the model's own fallback applied.
fn display_name<'a>(naming: &'a Naming, fallback: &'a str) -> &'a str {
    naming.display.as_deref().unwrap_or(fallback)
}

/// One difference between two [`Naming`]s, before it is attached to a family.
///
/// A private middle step, so the rule that a written-out default is not a change lives in one place
/// and five families read it, rather than in five places that drift apart one at a time.
enum NamingDelta {
    /// The wire name moved.
    Wire(String, String),
    /// The display name moved.
    Display(String, String),
    /// The one-line summary moved.
    Summary(Option<String>, Option<String>),
}

/// Every difference between two namings of one construct.
fn naming_deltas(before: &Naming, after: &Naming, fallback: &str) -> Vec<NamingDelta> {
    naming_deltas_between(before, after, fallback, fallback)
}

/// [`naming_deltas`] where the two sides fall back to different names.
///
/// One caller: an entity's identity field, whose own name is the fallback and can itself have been
/// renamed. Everything keyed by name shares one fallback, because the key is the same on both
/// sides by construction.
fn naming_deltas_between(
    before: &Naming,
    after: &Naming,
    before_fallback: &str,
    after_fallback: &str,
) -> Vec<NamingDelta> {
    let mut deltas = Vec::new();
    let (was, is) = (
        wire_name(before, before_fallback),
        wire_name(after, after_fallback),
    );
    if was != is {
        deltas.push(NamingDelta::Wire(was.to_owned(), is.to_owned()));
    }
    let (was, is) = (
        display_name(before, before_fallback),
        display_name(after, after_fallback),
    );
    if was != is {
        deltas.push(NamingDelta::Display(was.to_owned(), is.to_owned()));
    }
    if before.summary != after.summary {
        deltas.push(NamingDelta::Summary(
            before.summary.clone(),
            after.summary.clone(),
        ));
    }
    deltas
}

/// One difference between two field lists, before it is attached to a family.
///
/// Shared by types, events and errors, which each declare a `Vec<ResolvedField>` and each need the
/// same six answers about it. Written once because three copies of a field walk are three places for
/// "a field renamed is a rename" to be invented independently.
enum FieldDelta {
    /// A field is declared that was not.
    Added(String, String),
    /// A field is no longer declared.
    Removed(String),
    /// A field's type moved.
    TypeChanged(String, String, String),
    /// A field's wire name moved.
    Wire(String, String, String),
    /// A field's display name moved.
    Display(String, String, String),
    /// A field's summary moved.
    Summary(String, Option<String>, Option<String>),
    /// The fields common to both sides are declared in a different order.
    Reordered(Vec<String>, Vec<String>),
}

/// Every difference between two field lists.
///
/// Order is compared over the fields **both** sides declare, not over the whole lists: inserting a
/// field necessarily changes the whole list, and reporting that as a reordering on top of the
/// addition would be one edit reported twice.
fn field_deltas(
    before: &[ResolvedField],
    after: &[ResolvedField],
    mut push: impl FnMut(FieldDelta),
) {
    let was: BTreeMap<&str, &ResolvedField> = before
        .iter()
        .map(|field| (field.name.as_str(), field))
        .collect();
    let is: BTreeMap<&str, &ResolvedField> = after
        .iter()
        .map(|field| (field.name.as_str(), field))
        .collect();

    for name in keys(&was, &is) {
        match (was.get(name), is.get(name)) {
            (None, Some(field)) => push(FieldDelta::Added(
                (*name).to_owned(),
                field.type_ref.to_string(),
            )),
            (Some(_), None) => push(FieldDelta::Removed((*name).to_owned())),
            (Some(old), Some(new)) => {
                if old.type_ref != new.type_ref {
                    push(FieldDelta::TypeChanged(
                        (*name).to_owned(),
                        old.type_ref.to_string(),
                        new.type_ref.to_string(),
                    ));
                }
                for delta in naming_deltas(&old.naming, &new.naming, name) {
                    match delta {
                        NamingDelta::Wire(a, b) => {
                            push(FieldDelta::Wire((*name).to_owned(), a, b));
                        }
                        NamingDelta::Display(a, b) => {
                            push(FieldDelta::Display((*name).to_owned(), a, b));
                        }
                        NamingDelta::Summary(a, b) => {
                            push(FieldDelta::Summary((*name).to_owned(), a, b));
                        }
                    }
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }

    let common: BTreeSet<&str> = was
        .keys()
        .filter(|name| is.contains_key(*name))
        .copied()
        .collect();
    let order = |fields: &[ResolvedField]| -> Vec<String> {
        fields
            .iter()
            .filter(|field| common.contains(field.name.as_str()))
            .map(|field| field.name.clone())
            .collect()
    };
    let (was_order, is_order) = (order(before), order(after));
    if was_order != is_order {
        push(FieldDelta::Reordered(was_order, is_order));
    }
}

// ---- the eleven families ---------------------------------------------------------------------

/// The specification itself: version, naming, summary.
fn system_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    let subject = after.system().clone();
    let mut push = |changed: SystemChange| {
        changes.push(SemanticChange::System {
            subject: subject.clone(),
            changed,
        });
    };

    if before.version() != after.version() {
        push(SystemChange::VersionChanged {
            before: *before.version(),
            after: *after.version(),
        });
    }
    // `EssIr::naming` is not compared. No document shape an author can write populates it — see
    // `SystemChange` — so comparing it would be a walk that can only ever find nothing, wearing the
    // costume of a check.
    if before.summary() != after.summary() {
        push(SystemChange::SummaryChanged {
            before: before.summary().clone(),
            after: after.summary().clone(),
        });
    }
}

/// Every domain one revision declares and the other does not (beyond10x/ess#469).
///
/// Presence, and for a domain both sides declare its display name and summary (downstream report,
/// 2026-10-19, finding 18): documentation, as every other construct's are. A domain's member sets
/// follow each construct's own `domain`, which that construct's family compares, and its wire name
/// is still read by the residual, since it reaches every path addressed through the domain. The
/// `domains:` list's order is not in the IR, so reordering it is no change.
fn domain_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.domains(), after.domains()) {
        let mut push = |changed| {
            changes.push(SemanticChange::Domain {
                subject: DomainRef::new(name.clone()),
                changed,
            });
        };
        match (before.domains().get(name), after.domains().get(name)) {
            (None, Some(_)) => push(DomainChange::Added),
            (Some(_), None) => push(DomainChange::Removed),
            (Some(was), Some(is)) => {
                let fallback = name.local();
                let (old, new) = (
                    display_name(&was.naming, fallback),
                    display_name(&is.naming, fallback),
                );
                if old != new {
                    push(DomainChange::DisplayNameChanged {
                        before: old.to_owned(),
                        after: new.to_owned(),
                    });
                }
                if was.naming.summary != is.naming.summary {
                    push(DomainChange::SummaryChanged {
                        before: was.naming.summary.clone(),
                        after: is.naming.summary.clone(),
                    });
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// How a type body is written, for a change that says one became another.
fn body_kind(body: &ResolvedBody) -> &'static str {
    match body {
        ResolvedBody::Newtype { .. } => "newtype",
        ResolvedBody::Struct { .. } => "struct",
        ResolvedBody::Enum { .. } => "enum",
        ResolvedBody::Union { .. } => "union",
    }
}

/// The conditions a body states, as the author wrote them.
fn invariants(body: &ResolvedBody) -> &[ess_domain::entity::Invariant] {
    match body {
        ResolvedBody::Newtype { invariants, .. } | ResolvedBody::Struct { invariants, .. } => {
            invariants
        }
        ResolvedBody::Enum { .. } | ResolvedBody::Union { .. } => &[],
    }
}

/// Two lists of invariants that differ, each rendered as the author wrote it — unless the two
/// renderings would then be equal, in which case each is rendered canonically.
///
/// The second case is a change of meaning with no change of spelling: from `ess/22` a bare word on
/// the right of a comparison names a field once one of that name is declared, so `status !=
/// pending` moves from the text to the field without a byte of it moving
/// (`docs/design/expression-family-source22.md`, A1, decision 7). Reporting that with identical
/// before and after would hide the behaviour change it is.
fn written_invariants(
    was: &[ess_domain::entity::Invariant],
    is: &[ess_domain::entity::Invariant],
) -> (Vec<String>, Vec<String>) {
    let statements = |invariants: &[ess_domain::entity::Invariant]| -> Vec<String> {
        invariants
            .iter()
            .map(|invariant| invariant.statement.clone())
            .collect()
    };
    let canonical = |invariants: &[ess_domain::entity::Invariant]| -> Vec<String> {
        invariants
            .iter()
            .map(|invariant| invariant.predicate.to_string())
            .collect()
    };
    let (before, after) = (statements(was), statements(is));
    if before == after {
        (canonical(was), canonical(is))
    } else {
        (before, after)
    }
}

/// Every difference between two enums' variants.
///
/// The set difference decides the two relations; the order of the variants **both** sides declare
/// decides whether anything else moved. Order is compared over the common variants only, for the
/// reason a field list is: inserting one necessarily moves the rest, and reporting that as a
/// reordering on top of the addition is one edit reported twice.
fn enum_changes(was: &[EnumVariant], is: &[EnumVariant], push: &mut impl FnMut(TypeChange)) {
    let names = |variants: &[EnumVariant]| -> BTreeSet<String> {
        variants
            .iter()
            .map(|variant| variant.name().to_owned())
            .collect()
    };
    let (declared, now) = (names(was), names(is));
    for variant in now.difference(&declared) {
        push(TypeChange::VariantAdded {
            variant: variant.clone(),
        });
    }
    for variant in declared.difference(&now) {
        push(TypeChange::VariantRemoved {
            variant: variant.clone(),
        });
    }

    let common = |variants: &[EnumVariant], other: &BTreeSet<String>| -> Vec<String> {
        variants
            .iter()
            .filter(|variant| other.contains(variant.name()))
            .map(|variant| variant.name().to_owned())
            .collect()
    };
    let (was_order, is_order) = (common(was, &now), common(is, &declared));
    if was_order != is_order {
        push(TypeChange::VariantOrderChanged {
            before: was_order,
            after: is_order,
        });
    }

    // Naming, for the variants both revisions declare. A variant renamed on the wire keeps its
    // own name, so the set and the order say nothing about it and nothing else here would report
    // a change a deployed consumer breaks on.
    let before: BTreeMap<&str, &EnumVariant> = was
        .iter()
        .map(|variant| (variant.name(), variant))
        .collect();
    for after in is {
        let Some(earlier) = before.get(after.name()) else {
            continue;
        };
        let variant = after.name().to_owned();
        if earlier.wire() != after.wire() {
            push(TypeChange::VariantWireNameChanged {
                variant: variant.clone(),
                before: earlier.wire().to_owned(),
                after: after.wire().to_owned(),
            });
        }
        let display = |variant: &EnumVariant| {
            variant
                .naming
                .display
                .clone()
                .unwrap_or_else(|| variant.name().to_owned())
        };
        if display(earlier) != display(after) {
            push(TypeChange::VariantDisplayNameChanged {
                variant: variant.clone(),
                before: display(earlier),
                after: display(after),
            });
        }
        let summary = |variant: &EnumVariant| variant.naming.summary.clone().unwrap_or_default();
        if summary(earlier) != summary(after) {
            push(TypeChange::VariantSummaryChanged {
                variant,
                before: summary(earlier),
                after: summary(after),
            });
        }
    }
}

/// What a union variant carries, as a change writes it: its type, or the unit spelling.
fn payload(carried: Option<&ResolvedTypeRef>) -> String {
    carried.map_or_else(
        || crate::change::UNIT_PAYLOAD.to_owned(),
        ToString::to_string,
    )
}

/// Every difference between two unions' variants.
///
/// Keyed by tag value, which is a union's own identity for a variant, so a payload type that moved
/// is reported as a moved payload rather than as one variant removed and another added. A unit
/// variant (ess/22) carries [`UNIT_PAYLOAD`](crate::change::UNIT_PAYLOAD), so one that gains a payload, or a payload variant that
/// loses its own, is a moved payload too.
fn union_changes(
    was: &BTreeMap<String, Option<ResolvedTypeRef>>,
    is: &BTreeMap<String, Option<ResolvedTypeRef>>,
    push: &mut impl FnMut(TypeChange),
) {
    for variant in keys(was, is) {
        match (was.get(variant), is.get(variant)) {
            (None, Some(_)) => push(TypeChange::VariantAdded {
                variant: variant.clone(),
            }),
            (Some(_), None) => push(TypeChange::VariantRemoved {
                variant: variant.clone(),
            }),
            (Some(old), Some(new)) if old != new => push(TypeChange::VariantTypeChanged {
                variant: variant.clone(),
                before: payload(old.as_ref()),
                after: payload(new.as_ref()),
            }),
            _ => {}
        }
    }
}

/// Every difference between two type bodies.
///
/// The one place in the slice where a construct's *insides* are compared arm by arm. It is complete
/// over [`ResolvedBody`]'s four arms, and a fifth arm added to the model stops this function
/// compiling rather than falling into a catch-all — which is design §10's argument for a typed
/// change model, applied to the code that produces one.
///
/// `admits` is what a newtype admits in each revision, when its chains can be compared
/// ([`rewrap_admits`]); it is recorded on the representation change and read nowhere else.
fn body_changes(
    before: &ResolvedBody,
    after: &ResolvedBody,
    admits: Option<Box<Admits>>,
    mut push: impl FnMut(TypeChange),
) {
    if body_kind(before) != body_kind(after) {
        push(TypeChange::KindChanged {
            before: body_kind(before).to_owned(),
            after: body_kind(after).to_owned(),
        });
        return;
    }

    match (before, after) {
        (
            ResolvedBody::Newtype {
                of: was,
                alphabet: was_alphabet,
                prefix: was_prefix,
                ..
            },
            ResolvedBody::Newtype {
                of: is,
                alphabet: is_alphabet,
                prefix: is_prefix,
                ..
            },
        ) => {
            if was != is {
                push(TypeChange::RepresentationChanged {
                    before: was.to_string(),
                    after: is.to_string(),
                    admits,
                });
            }
            if was_alphabet != is_alphabet {
                push(TypeChange::AlphabetChanged {
                    before: was_alphabet.clone(),
                    after: is_alphabet.clone(),
                });
            }
            prefix_changes(was_prefix.as_ref(), is_prefix.as_ref(), &mut push);
        }
        (ResolvedBody::Struct { fields: was, .. }, ResolvedBody::Struct { fields: is, .. }) => {
            field_deltas(was, is, |delta| match delta {
                FieldDelta::Added(field, type_ref) => {
                    push(TypeChange::FieldAdded { field, type_ref });
                }
                FieldDelta::Removed(field) => push(TypeChange::FieldRemoved { field }),
                FieldDelta::TypeChanged(field, a, b) => push(TypeChange::FieldTypeChanged {
                    field,
                    before: a,
                    after: b,
                }),
                FieldDelta::Wire(field, a, b) => push(TypeChange::FieldWireNameChanged {
                    field,
                    before: a,
                    after: b,
                }),
                FieldDelta::Display(field, a, b) => push(TypeChange::FieldDisplayNameChanged {
                    field,
                    before: a,
                    after: b,
                }),
                FieldDelta::Summary(field, a, b) => push(TypeChange::FieldSummaryChanged {
                    field,
                    before: a,
                    after: b,
                }),
                FieldDelta::Reordered(a, b) => push(TypeChange::FieldOrderChanged {
                    before: a,
                    after: b,
                }),
            });
        }
        (ResolvedBody::Enum { variants: was }, ResolvedBody::Enum { variants: is }) => {
            enum_changes(was, is, &mut push);
        }
        (
            ResolvedBody::Union {
                tag: was_tag,
                variants: was,
            },
            ResolvedBody::Union {
                tag: is_tag,
                variants: is,
            },
        ) => {
            if was_tag != is_tag {
                push(TypeChange::UnionTagChanged {
                    before: was_tag.clone(),
                    after: is_tag.clone(),
                });
            }
            union_changes(was, is, &mut push);
        }
        _ => unreachable!("the two bodies are the same kind: it was checked above"),
    }

    let (was, is) = (invariants(before), invariants(after));
    if was != is {
        let (before, after) = written_invariants(was, is);
        push(TypeChange::InvariantsChanged { before, after });
    }
}

/// A newtype's `prefix:` declared, dropped or replaced (beyond10x/ess#219).
fn prefix_changes(
    before: Option<&String>,
    after: Option<&String>,
    push: &mut impl FnMut(TypeChange),
) {
    match (before, after) {
        (None, Some(after)) => push(TypeChange::PrefixAdded {
            after: after.clone(),
        }),
        (Some(before), None) => push(TypeChange::PrefixRemoved {
            before: before.clone(),
        }),
        (Some(before), Some(after)) if before != after => push(TypeChange::PrefixChanged {
            before: before.clone(),
            after: after.clone(),
        }),
        _ => {}
    }
}

/// Every difference between the two revisions' declared types.
fn type_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.types(), after.types()) {
        let subject = DeclaredTypeRef::new(name.clone());
        let mut push = |changed: TypeChange| {
            changes.push(SemanticChange::Type {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.types().get(name), after.types().get(name)) {
            (None, Some(_)) => push(TypeChange::Added),
            (Some(_), None) => push(TypeChange::Removed),
            (Some(was), Some(is)) => {
                compare_types(was, is, name, rewrap_admits(before, after, name), &mut push);
                // Beside the types in the IR rather than in the body (`ess/24`): read by name.
                let (open, opens) = (
                    before.undeclared_fields(name),
                    after.undeclared_fields(name),
                );
                if open != opens {
                    push(TypeChange::UndeclaredFieldsChanged {
                        before: open,
                        after: opens,
                    });
                }
                // Beside the types too (`ess/27`): which field a struct may be written as alone.
                let (was, is) = (before.shorthand(name), after.shorthand(name));
                if was != is {
                    push(TypeChange::ShorthandChanged {
                        before: was.map(str::to_owned),
                        after: is.map(str::to_owned),
                    });
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// What newtype `name` admits in each revision, when it wraps something else in the later one and
/// both chains can be compared (`ess-diff/25`): they end at the same type, and no type along
/// either declares a `reading:`, which decides how a value is written rather than which values
/// there are. `None` anywhere else.
fn rewrap_admits(before: &EssIr, after: &EssIr, name: &QualifiedName) -> Option<Box<Admits>> {
    let wrapped = |ir: &EssIr| match &ir.types().get(name)?.body {
        ResolvedBody::Newtype { of, .. } => Some(of.to_string()),
        _ => None,
    };
    if wrapped(before)? == wrapped(after)? {
        return None;
    }
    let (was_root, was) = admitted(before, name)?;
    let (is_root, is) = admitted(after, name)?;
    (was_root == is_root).then(|| {
        Box::new(Admits {
            before: was,
            after: is,
        })
    })
}

/// What newtype `name` admits in `ir` — its own alphabet, prefix and invariants and those of every
/// newtype it wraps — and the type its chain ends at, written. `None` when it is not a newtype,
/// a type along the chain declares a `reading:`, or the chain is deeper than
/// [`MAX_TYPE_DEPTH`](ess_domain::types::MAX_TYPE_DEPTH), which no compiled model reaches.
fn admitted(ir: &EssIr, name: &QualifiedName) -> Option<(String, AdmittedValues)> {
    let mut values = AdmittedValues::default();
    let mut alphabet: Option<BTreeSet<char>> = None;
    let mut current = ir.types().get(name)?;
    for _ in 0..=ess_domain::types::MAX_TYPE_DEPTH {
        if current.reading.is_some() {
            return None;
        }
        let ResolvedBody::Newtype {
            of,
            alphabet: declared,
            prefix,
            invariants,
        } = &current.body
        else {
            return None;
        };
        if let Some(declared) = declared {
            let declared = declared.chars().collect::<BTreeSet<char>>();
            alphabet = Some(match alphabet {
                Some(held) => held.intersection(&declared).copied().collect(),
                None => declared,
            });
        }
        values.prefixes.extend(prefix.iter().cloned());
        values.invariants.extend(
            invariants
                .iter()
                .map(|invariant| invariant.predicate.to_string()),
        );
        // Through the name and this IR's own map, never a handle accessor.
        let next = match of {
            ResolvedTypeRef::Declared { name } => Some(ir.types().get(name.name())?),
            _ => None,
        };
        match next {
            Some(next) if matches!(next.body, ResolvedBody::Newtype { .. }) => current = next,
            Some(next) if next.reading.is_some() => return None,
            _ => {
                values.alphabet = alphabet.map(|set| set.into_iter().collect());
                return Some((of.to_string(), values));
            }
        }
    }
    None
}

/// One type against its counterpart.
fn compare_types(
    before: &ResolvedType,
    after: &ResolvedType,
    name: &QualifiedName,
    admits: Option<Box<Admits>>,
    push: &mut impl FnMut(TypeChange),
) {
    if before.reading != after.reading {
        push(TypeChange::ReadingContractChanged {
            before: before.reading.clone(),
            after: after.reading.clone(),
        });
    }
    body_changes(&before.body, &after.body, admits, &mut *push);
    if before.ordered != after.ordered {
        push(TypeChange::OrderedChanged {
            before: before.ordered,
            after: after.ordered,
        });
    }
    for delta in naming_deltas(&before.naming, &after.naming, name.local()) {
        match delta {
            NamingDelta::Wire(a, b) => push(TypeChange::WireNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Display(a, b) => push(TypeChange::DisplayNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Summary(a, b) => push(TypeChange::SummaryChanged {
                before: a,
                after: b,
            }),
        }
    }
}

/// Every difference between the two revisions' events.
fn event_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.events(), after.events()) {
        let subject = EventRef::new(name.clone());
        let mut push = |changed: EventChange| {
            changes.push(SemanticChange::Event {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.events().get(name), after.events().get(name)) {
            (None, Some(_)) => push(EventChange::Added),
            (Some(_), None) => push(EventChange::Removed),
            (Some(was), Some(is)) => {
                let (owned, owns) = (DomainRef::from(&was.domain), DomainRef::from(&is.domain));
                if owned != owns {
                    push(EventChange::DomainChanged {
                        before: owned,
                        after: owns,
                    });
                }
                field_deltas(&was.fields, &is.fields, |delta| match delta {
                    FieldDelta::Added(field, type_ref) => {
                        push(EventChange::FieldAdded { field, type_ref });
                    }
                    FieldDelta::Removed(field) => push(EventChange::FieldRemoved { field }),
                    FieldDelta::TypeChanged(field, a, b) => push(EventChange::FieldTypeChanged {
                        field,
                        before: a,
                        after: b,
                    }),
                    FieldDelta::Wire(field, a, b) => push(EventChange::FieldWireNameChanged {
                        field,
                        before: a,
                        after: b,
                    }),
                    FieldDelta::Display(field, a, b) => {
                        push(EventChange::FieldDisplayNameChanged {
                            field,
                            before: a,
                            after: b,
                        });
                    }
                    FieldDelta::Summary(field, a, b) => push(EventChange::FieldSummaryChanged {
                        field,
                        before: a,
                        after: b,
                    }),
                    FieldDelta::Reordered(a, b) => push(EventChange::FieldOrderChanged {
                        before: a,
                        after: b,
                    }),
                });
                for delta in naming_deltas(&was.naming, &is.naming, name.local()) {
                    match delta {
                        NamingDelta::Wire(a, b) => push(EventChange::WireNameChanged {
                            before: a,
                            after: b,
                        }),
                        NamingDelta::Display(a, b) => push(EventChange::DisplayNameChanged {
                            before: a,
                            after: b,
                        }),
                        NamingDelta::Summary(a, b) => push(EventChange::SummaryChanged {
                            before: a,
                            after: b,
                        }),
                    }
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// Every difference between the two revisions' declared errors.
fn error_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.errors(), after.errors()) {
        let subject = ErrorRef::new(name.clone());
        let mut push = |changed: ErrorChange| {
            changes.push(SemanticChange::Error {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.errors().get(name), after.errors().get(name)) {
            (None, Some(_)) => push(ErrorChange::Added),
            (Some(_), None) => push(ErrorChange::Removed),
            (Some(was), Some(is)) => {
                let (owned, owns) = (DomainRef::from(&was.domain), DomainRef::from(&is.domain));
                if owned != owns {
                    push(ErrorChange::DomainChanged {
                        before: owned,
                        after: owns,
                    });
                }
                let old_code = was.wire_code();
                let new_code = is.wire_code();
                if old_code != new_code {
                    push(ErrorChange::WireNameChanged {
                        before: old_code,
                        after: new_code,
                    });
                }
                let old_display = was.naming.display_or(&was.name);
                let new_display = is.naming.display_or(&is.name);
                if old_display != new_display {
                    push(ErrorChange::DisplayNameChanged {
                        before: old_display.to_owned(),
                        after: new_display.to_owned(),
                    });
                }
                if was.naming.summary != is.naming.summary {
                    push(ErrorChange::NamingSummaryChanged {
                        before: was.naming.summary.clone(),
                        after: is.naming.summary.clone(),
                    });
                }
                if was.summary != is.summary {
                    push(ErrorChange::SummaryChanged {
                        before: was.summary.clone(),
                        after: is.summary.clone(),
                    });
                }
                field_deltas(&was.fields, &is.fields, |delta| match delta {
                    FieldDelta::Added(field, type_ref) => {
                        push(ErrorChange::FieldAdded { field, type_ref });
                    }
                    FieldDelta::Removed(field) => push(ErrorChange::FieldRemoved { field }),
                    FieldDelta::TypeChanged(field, a, b) => push(ErrorChange::FieldTypeChanged {
                        field,
                        before: a,
                        after: b,
                    }),
                    FieldDelta::Wire(field, a, b) => push(ErrorChange::FieldWireNameChanged {
                        field,
                        before: a,
                        after: b,
                    }),
                    FieldDelta::Display(field, a, b) => {
                        push(ErrorChange::FieldDisplayNameChanged {
                            field,
                            before: a,
                            after: b,
                        });
                    }
                    FieldDelta::Summary(field, a, b) => push(ErrorChange::FieldSummaryChanged {
                        field,
                        before: a,
                        after: b,
                    }),
                    FieldDelta::Reordered(a, b) => push(ErrorChange::FieldOrderChanged {
                        before: a,
                        after: b,
                    }),
                });
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// Every difference between the two revisions' actors — including the two grant relations.
fn actor_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.actors(), after.actors()) {
        let subject = ActorRef::new(name.clone());
        let mut push = |changed: ActorChange| {
            changes.push(SemanticChange::Actor {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.actors().get(name), after.actors().get(name)) {
            (None, Some(_)) => push(ActorChange::Added),
            (Some(_), None) => push(ActorChange::Removed),
            (Some(was), Some(is)) => {
                let (owned, owns) = (DomainRef::from(&was.domain), DomainRef::from(&is.domain));
                if owned != owns {
                    push(ActorChange::DomainChanged {
                        before: owned,
                        after: owns,
                    });
                }
                // The whole of the authority comparison: two name sets, and set membership decides
                // the direction. Nothing is proved, and nothing has to be.
                let granted: BTreeSet<CommandRef> = was.may.iter().map(CommandRef::from).collect();
                let grants: BTreeSet<CommandRef> = is.may.iter().map(CommandRef::from).collect();
                for command in grants.difference(&granted) {
                    push(ActorChange::GrantAdded {
                        command: command.clone(),
                    });
                }
                for command in granted.difference(&grants) {
                    push(ActorChange::GrantRemoved {
                        command: command.clone(),
                    });
                }
                // Whether the actor is the system itself (ess/27, beyond10x/ess#542). A command
                // becoming system-issued follows from this and the grants, and is not compared.
                if was.system != is.system {
                    push(ActorChange::SystemChanged {
                        before: was.system,
                        after: is.system,
                    });
                }
                for delta in naming_deltas(&was.naming, &is.naming, name.local()) {
                    match delta {
                        NamingDelta::Wire(a, b) => push(ActorChange::WireNameChanged {
                            before: a,
                            after: b,
                        }),
                        NamingDelta::Display(a, b) => push(ActorChange::DisplayNameChanged {
                            before: a,
                            after: b,
                        }),
                        NamingDelta::Summary(a, b) => push(ActorChange::SummaryChanged {
                            before: a,
                            after: b,
                        }),
                    }
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// Every difference between the two revisions' components.
fn component_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.components(), after.components()) {
        let subject = ComponentRef::new(name.clone());
        let mut push = |changed: ComponentChange| {
            changes.push(SemanticChange::Component {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.components().get(name), after.components().get(name)) {
            (None, Some(_)) => push(ComponentChange::Added),
            (Some(_), None) => push(ComponentChange::Removed),
            (Some(was), Some(is)) => {
                let (owned, owns): (BTreeSet<DomainRef>, BTreeSet<DomainRef>) = (
                    was.owns.iter().map(DomainRef::from).collect(),
                    is.owns.iter().map(DomainRef::from).collect(),
                );
                for domain in owns.difference(&owned) {
                    push(ComponentChange::OwnsAdded {
                        domain: domain.clone(),
                    });
                }
                for domain in owned.difference(&owns) {
                    push(ComponentChange::OwnsRemoved {
                        domain: domain.clone(),
                    });
                }

                let (accepted, accepts): (BTreeSet<CommandRef>, BTreeSet<CommandRef>) = (
                    was.accepts.iter().map(CommandRef::from).collect(),
                    is.accepts.iter().map(CommandRef::from).collect(),
                );
                for command in accepts.difference(&accepted) {
                    push(ComponentChange::AcceptsAdded {
                        command: command.clone(),
                    });
                }
                for command in accepted.difference(&accepts) {
                    push(ComponentChange::AcceptsRemoved {
                        command: command.clone(),
                    });
                }

                let (was_events, is_events): (BTreeSet<EventRef>, BTreeSet<EventRef>) = (
                    was.publishes.iter().map(EventRef::from).collect(),
                    is.publishes.iter().map(EventRef::from).collect(),
                );
                for event in is_events.difference(&was_events) {
                    push(ComponentChange::PublishesAdded {
                        event: event.clone(),
                    });
                }
                for event in was_events.difference(&is_events) {
                    push(ComponentChange::PublishesRemoved {
                        event: event.clone(),
                    });
                }

                if was.reached_by != is.reached_by {
                    push(ComponentChange::ReachChanged {
                        before: was.reached_by.as_str().to_owned(),
                        after: is.reached_by.as_str().to_owned(),
                    });
                }
                if was.cli != is.cli {
                    push(ComponentChange::CliChanged {
                        before: was.cli.as_ref().map(cli_contract),
                        after: is.cli.as_ref().map(cli_contract),
                    });
                }
                step_changes(&was.steps, &is.steps, &mut push);

                for delta in naming_deltas(&was.naming, &is.naming, name.as_str()) {
                    match delta {
                        NamingDelta::Wire(a, b) => push(ComponentChange::WireNameChanged {
                            before: a,
                            after: b,
                        }),
                        NamingDelta::Display(a, b) => push(ComponentChange::DisplayNameChanged {
                            before: a,
                            after: b,
                        }),
                        NamingDelta::Summary(a, b) => push(ComponentChange::SummaryChanged {
                            before: a,
                            after: b,
                        }),
                    }
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// A step rendered for a change: `<form> [<view> →] <command> as <actor> [every <period>]`.
fn written_step(step: &ess_compiler::ir::ResolvedComponentStep) -> String {
    let view = step
        .view
        .as_ref()
        .map_or_else(String::new, |view| format!("`{}` → ", view.name()));
    let every = step.every.map_or_else(String::new, |every| {
        format!(" every PT{}S", every.seconds())
    });
    format!(
        "{} {view}`{}` as `{}`{every}",
        step.form.as_str(),
        step.command.name(),
        step.actor.name()
    )
}

/// The steps of one component in two revisions (ess/38). A step is identified by its form, view
/// and command; one of those that runs as another actor or at another period is changed, and
/// every other is added or removed.
fn step_changes(
    was: &[ess_compiler::ir::ResolvedComponentStep],
    is: &[ess_compiler::ir::ResolvedComponentStep],
    push: &mut impl FnMut(ComponentChange),
) {
    type Key<'a> = (&'a str, Option<&'a QualifiedName>, &'a QualifiedName);
    fn key(step: &ess_compiler::ir::ResolvedComponentStep) -> Key<'_> {
        (
            step.form.as_str(),
            step.view.as_ref().map(ess_compiler::ir::ViewHandle::name),
            step.command.name(),
        )
    }
    let before: BTreeMap<Key<'_>, &ess_compiler::ir::ResolvedComponentStep> =
        was.iter().map(|step| (key(step), step)).collect();
    let after: BTreeMap<Key<'_>, &ess_compiler::ir::ResolvedComponentStep> =
        is.iter().map(|step| (key(step), step)).collect();
    for (identity, step) in &after {
        match before.get(identity) {
            None => push(ComponentChange::StepAdded {
                step: written_step(step),
            }),
            Some(old) if old != step => push(ComponentChange::StepChanged {
                before: written_step(old),
                after: written_step(step),
            }),
            Some(_) => {}
        }
    }
    for (identity, step) in &before {
        if !after.contains_key(identity) {
            push(ComponentChange::StepRemoved {
                step: written_step(step),
            });
        }
    }
}

// ---- the four families W7.2 added -------------------------------------------------------------

/// What decides an outcome, rendered canonically.
///
/// A `when:` renders through [`Predicate`](ess_primitives::predicate::Predicate)'s own `Display`, which
/// is the canonical compact form — the IR keeps no author spelling for a guard, so two guards that
/// differ only in formatting are one predicate and never reach a renderer at all. It renders the
/// resolved operand, not the source word: a one-segment fact on the right reads `{fact: …}`, so a
/// literal that became a fact renders differently from the literal it was
/// (`docs/design/expression-family-source22.md`, A1, decision 7).
/// What decides `outcome`, rendered as [`written_condition`] renders its condition, with `; before
/// the row` after an external refusal marked `before_row: true` (ess/25, beyond10x/ess#534). A
/// model without the key renders as it always did.
fn written_outcome_condition(outcome: &ResolvedOutcome) -> String {
    let written = written_condition(&outcome.condition);
    if outcome.before_row {
        format!("{written}; before the row")
    } else {
        written
    }
}

fn written_condition(condition: &ResolvedCondition) -> String {
    match condition {
        ResolvedCondition::When { predicate } => format!("when {predicate}"),
        // The selector, the test and the input guard: a change to any is a change to which rows the
        // branch answers (ess/22, beyond10x/ess#228, #299).
        ResolvedCondition::RelatedSet {
            selection,
            test,
            input,
        } => format!(
            "when, of the {} rows satisfying {}, {test}{}",
            selection.entity.name(),
            selection.filter,
            input
                .as_ref()
                .map_or(String::new(), |guard| format!(" and {guard}")),
        ),
        ResolvedCondition::SubjectPredicate { predicate, input } => format!(
            "when subject fields satisfy {predicate}{}",
            input
                .as_ref()
                .map_or(String::new(), |guard| format!(" and {guard}")),
        ),
        // Every row an `all:` branch lists (ess/28): a row added, dropped or retested moves it.
        ResolvedCondition::Related {
            via,
            entity,
            test,
            input,
            also,
        } => format!(
            "when {}{}{}",
            match test {
                ess_compiler::ir::ResolvedRelatedTest::Absent =>
                    format!("no {} carries {via}", entity.name()),
                ess_compiler::ir::ResolvedRelatedTest::Holds { predicate } =>
                    format!("the {} {via} names satisfies {predicate}", entity.name()),
            },
            also.iter().fold(String::new(), |mut rows, row| {
                use std::fmt::Write as _;
                let _ = write!(
                    rows,
                    " and the {} {} names satisfies {}",
                    row.entity.name(),
                    row.via,
                    row.predicate
                );
                rows
            }),
            input
                .as_ref()
                .map_or(String::new(), |guard| format!(" and {guard}")),
        ),
        ResolvedCondition::SubjectState { state, predicate } => format!(
            "when subject state is {state}{}",
            predicate
                .as_ref()
                .map_or(String::new(), |guard| format!(" and {guard}")),
        ),
        // Both halves, because both can move without the other: an author flipping the answer and
        // a lifecycle gaining a state each change which rows this branch answers, and a rendering
        // that carried only the word would report the second as no change at all.
        ResolvedCondition::StateChange {
            changes,
            states,
            predicate,
        } => format!(
            "when the move {} the held state, which is {}{}",
            if *changes { "changes" } else { "restates" },
            states
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            predicate
                .as_ref()
                .map_or(String::new(), |guard| format!(" and {guard}")),
        ),
        ResolvedCondition::SubjectField {
            field,
            equals,
            predicate,
        } => format!("subject {field} == {equals}; input {predicate:?}"),
        ResolvedCondition::Otherwise => "otherwise".to_owned(),
        ResolvedCondition::ExternalWhen { cause, predicate } => {
            format!("external: {cause}; eligible: {predicate}")
        }
        ResolvedCondition::External { cause } => format!("external: {cause}"),
        // ess/29: the rows the cause applies to are part of what the branch answers.
        ResolvedCondition::ExternalSubject {
            cause,
            predicate,
            input,
        } => format!(
            "external: {cause}; when the subject satisfies {predicate}{}",
            input
                .as_ref()
                .map_or(String::new(), |guard| format!("; eligible: {guard}")),
        ),
        ResolvedCondition::WrongState => "wrong-state".to_owned(),
        ResolvedCondition::UnknownInstance => "unknown-instance".to_owned(),
        ResolvedCondition::InputAbsent => "input-absent".to_owned(),
        ResolvedCondition::ExistingInstance => "existing-instance".to_owned(),
    }
}

/// What an outcome does to which entity, rendered with every part that decides equality.
fn written_subject(subject: &ResolvedSubject) -> String {
    let entity = EntityRef::from(&subject.entity);
    let effect = match &subject.effect {
        // The state a creation lands in is part of what it does (ess/15, `into:`); a creation into
        // `initial` renders as it always did.
        ess_compiler::ir::ResolvedEffect::Creates => match &subject.into {
            Some(state) => format!("creates {entity} into {state}"),
            None => format!("creates {entity}"),
        },
        ess_compiler::ir::ResolvedEffect::Moves { transition } => {
            format!(
                "moves {entity} via {} ({})",
                transition.name,
                written_route(transition)
            )
        }
        ess_compiler::ir::ResolvedEffect::Updates => format!("updates {entity}"),
        ess_compiler::ir::ResolvedEffect::Preserves => format!("preserves {entity}"),
        ess_compiler::ir::ResolvedEffect::Deletes => format!("deletes {entity}"),
    };
    let instance = match &subject.instance {
        ResolvedInstance::Supplied { field } => {
            format!("instance from input `{}`", field.name)
        }
        ResolvedInstance::Observed { event, field } => {
            format!(
                "instance observed in {}.{}",
                EventRef::from(event),
                field.name
            )
        }
    };
    format!("{effect}, {instance}")
}

/// One determined payload field per line: which event field, and where its value comes from.
fn written_payload(payload: &[ResolvedPayload]) -> Vec<String> {
    payload
        .iter()
        .flat_map(|entry| written_fields(&EventRef::from(&entry.event).to_string(), &entry.fields))
        .collect()
}

/// One determined field per line, under the construct it fills: which field, and where its value
/// comes from.
fn written_fields(owner: &str, fields: &[ess_compiler::ir::ResolvedPayloadField]) -> Vec<String> {
    fields
        .iter()
        .map(|field| {
            let source = match &field.value {
                ess_compiler::ir::ResolvedPayloadValue::ResponseField { field, .. } => {
                    format!("response field `{field}`")
                }
                ess_compiler::ir::ResolvedPayloadValue::InputField { field: name, .. } => {
                    format!("input.{name}")
                }
                ess_compiler::ir::ResolvedPayloadValue::Literal { value } => {
                    format!("literal `{value}`")
                }
                ess_compiler::ir::ResolvedPayloadValue::Cleared => "cleared".to_owned(),
                ess_compiler::ir::ResolvedPayloadValue::EmptyList => "the empty list `[]`".to_owned(),
                other @ (ess_compiler::ir::ResolvedPayloadValue::SubjectField { .. }
                | ess_compiler::ir::ResolvedPayloadValue::SubjectState { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Increment { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Append { .. }
                | ess_compiler::ir::ResolvedPayloadValue::InputOrGenerated { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Struct { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedField { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedState { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedSelection { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedHead { .. }
                | ess_compiler::ir::ResolvedPayloadValue::CallerAttribute { .. }
                // `implementation-generated`, and `…, present` for an ess/27 present mint.
                | ess_compiler::ir::ResolvedPayloadValue::Generated { .. }
                | ess_compiler::ir::ResolvedPayloadValue::PayloadRead { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Expression { .. }
                | ess_compiler::ir::ResolvedPayloadValue::ChangedField { .. }
                | ess_compiler::ir::ResolvedPayloadValue::ChangedState { .. }
                | ess_compiler::ir::ResolvedPayloadValue::MissingElement { .. }
                | ess_compiler::ir::ResolvedPayloadValue::ChangedCount) => other.describe(),
            };
            let conversion = field
                .conversion
                .as_ref()
                .map(|reason| format!(" via `{reason}`"))
                .unwrap_or_default();
            format!("{owner}.{} <- {source}{conversion}", field.target)
        })
        .collect()
}

/// The delivery context a binding declares, as the part of its cause a host binds (ess/18): the
/// channel, and each field's name, type and the wire name the channel binds it under.
///
/// A wire name written out as the field's own name is the same wire name, so it is left out.
/// `display` and `summary` are documentation, reported by their own kinds
/// ([`BindingChange::ContextFieldDisplayChanged`], [`BindingChange::ContextFieldSummaryChanged`]),
/// and are not part of the cause.
fn written_context(
    binding: &ResolvedBinding,
) -> Option<(ess_domain::binding::BindingName, Vec<ess_domain::Field>)> {
    let context = binding.context.as_ref()?;
    let fields = context
        .fields
        .iter()
        .map(|field| {
            let mut written = ess_domain::Field::new(&field.name, field.type_ref.written());
            let wire = wire_name(&field.naming, &field.name);
            if wire != field.name {
                written.naming.wire = Some(wire.to_owned());
            }
            written
        })
        .collect();
    Some((context.authority.clone(), fields))
}

fn written_cause(binding: &ResolvedBinding) -> ess_domain::binding::BindingCause {
    match &binding.cause {
        ess_compiler::ir::ResolvedBindingCause::Event(event) => match written_context(binding) {
            None => ess_domain::binding::BindingCause::Event(event.name().clone()),
            Some((authority, context_fields)) => ess_domain::binding::BindingCause::External(
                ess_domain::binding::context::ExternalEvent {
                    event: event.name().clone(),
                    authority,
                    context_fields,
                },
            ),
        },
        ess_compiler::ir::ResolvedBindingCause::Periodic(periodic) => {
            ess_domain::binding::BindingCause::Periodic(periodic.contract.clone())
        }
    }
}

/// Where a binding fills one command input from, rendered with the conversion when one is crossed.
fn written_mapping(mapping: &ess_compiler::ir::ResolvedMapping) -> String {
    let source = match &mapping.value {
        ess_compiler::ir::ResolvedMappingValue::Selection {
            selector,
            projection,
            ..
        } => format!(
            "selector {selector} [{}]",
            projection.0.segments[1..].join(".")
        ),
        ess_compiler::ir::ResolvedMappingValue::EventField { field, .. } => {
            format!("event.{field}")
        }
        ess_compiler::ir::ResolvedMappingValue::EventAccessor { plan, .. } => format!(
            "{} : {} ({})",
            plan.path(),
            plan.leaf(),
            if plan.may_miss() {
                "possibly unavailable"
            } else {
                "total"
            }
        ),
        ess_compiler::ir::ResolvedMappingValue::DeliveryContext { field, type_ref } => {
            format!("context.{field} : {type_ref}")
        }
        ess_compiler::ir::ResolvedMappingValue::HostContext { field, type_ref } => {
            format!("host_context.{field} : {type_ref}")
        }
        ess_compiler::ir::ResolvedMappingValue::HostRead { field, type_ref } => {
            format!("host_read.{field} : {type_ref}")
        }
        ess_compiler::ir::ResolvedMappingValue::Literal { value } => format!("literal `{value}`"),
    };
    let conversion = mapping
        .conversion
        .as_ref()
        .map(|reason| format!(" via `{reason}`"))
        .unwrap_or_default();
    format!("{source}{conversion}")
}

/// A binding's failure policy in one word, with the event an escalation publishes beside it.
fn written_failure(binding: &ResolvedBinding) -> String {
    match binding.on_failure() {
        ess_compiler::ir::ResolvedFailure::ByRefusal { policy } => format!(
            "selected per refusal, otherwise {}",
            crate::refusal_policy::RefusalPolicyContent::of(policy)
                .fallback
                .describe()
        ),
        ess_compiler::ir::ResolvedFailure::Retry => "retry".to_owned(),
        ess_compiler::ir::ResolvedFailure::Drop => "drop".to_owned(),
        ess_compiler::ir::ResolvedFailure::Escalate { emits } => {
            format!("escalate, publishing `{}`", EventRef::from(emits))
        }
        ess_compiler::ir::ResolvedFailure::BoundedRetry { bound } => {
            let finals: Vec<String> = bound
                .final_outcomes
                .iter()
                .map(|outcome| format!("`{outcome}`"))
                .collect();
            if finals.is_empty() {
                format!("retry, {} attempts", bound.attempts)
            } else {
                format!(
                    "retry, {} attempts, final {}",
                    bound.attempts,
                    finals.join(", ")
                )
            }
        }
    }
}

/// `transition` with its summary (`ess/33`) cleared.
///
/// An outcome embeds the whole [`Transition`](ess_domain::entity::Transition) it takes, in its
/// subject's `moves:`, its `instances:` and its `affects:` entries. A transition's summary is
/// documentation reported once, as the entity's `transition-summary-changed`; compared with it,
/// every outcome taking the move would report the same edit again as a subject or set-effect
/// change whose two sides read alike. The three readers below are every place an outcome holds one.
fn summary_blind(transition: &mut ess_domain::entity::Transition) {
    transition.summary = None;
}

/// [`summary_blind`] over an effect that may take a move.
fn summary_blind_effect(effect: &mut ess_compiler::ir::ResolvedEffect) {
    if let ess_compiler::ir::ResolvedEffect::Moves { transition } = effect {
        summary_blind(transition);
    }
}

/// An outcome's subject as the comparison reads it: [`summary_blind`].
fn summary_blind_subject(subject: Option<&ResolvedSubject>) -> Option<ResolvedSubject> {
    subject.cloned().map(|mut subject| {
        summary_blind_effect(&mut subject.effect);
        subject
    })
}

/// An outcome's `instances:` and `affects:` as the comparison reads them: [`summary_blind`].
fn summary_blind_set_effects(
    outcome: &ResolvedOutcome,
) -> (
    Option<ess_compiler::ir::ResolvedSetSubject>,
    Vec<ess_compiler::ir::ResolvedAffect>,
) {
    let mut instances = outcome.instances.clone();
    if let Some(set) = &mut instances {
        summary_blind_effect(&mut set.effect);
    }
    let mut affects = outcome.affects.clone();
    for entry in &mut affects {
        if let Some(transition) = &mut entry.moves {
            summary_blind(transition);
        }
    }
    (instances, affects)
}

/// A transition's route: every state it may start in, and the one it ends in.
fn written_route(transition: &ess_domain::entity::Transition) -> String {
    let from: Vec<String> = transition.from.iter().map(ToString::to_string).collect();
    format!("{} -> {}", from.join(", "), transition.to)
}

/// Every difference between two lifecycles, except the state set.
///
/// The state set is deliberately not compared here: it is exactly the variant set of the
/// synthesised `<Entity>.State` enum, which lives in the IR's type map and is compared by the type
/// family — `type/<Entity>.State/variant-added` already names a state that arrived, and a second
/// report here would be one edit reported twice.
fn lifecycle_changes(was: &StateMachine, is: &StateMachine, push: &mut impl FnMut(EntityChange)) {
    if was.initial != is.initial {
        push(EntityChange::InitialStateChanged {
            before: was.initial.to_string(),
            after: is.initial.to_string(),
        });
    }
    for state in is.terminal.difference(&was.terminal) {
        push(EntityChange::TerminalAdded {
            state: state.to_string(),
        });
    }
    for state in was.terminal.difference(&is.terminal) {
        push(EntityChange::TerminalRemoved {
            state: state.to_string(),
        });
    }

    let declared: BTreeMap<&str, &ess_domain::entity::Transition> = was
        .transitions
        .iter()
        .map(|transition| (transition.name.as_str(), transition))
        .collect();
    let now: BTreeMap<&str, &ess_domain::entity::Transition> = is
        .transitions
        .iter()
        .map(|transition| (transition.name.as_str(), transition))
        .collect();
    for name in keys(&declared, &now) {
        match (declared.get(name), now.get(name)) {
            (None, Some(_)) => push(EntityChange::TransitionAdded {
                transition: (*name).to_owned(),
            }),
            (Some(_), None) => push(EntityChange::TransitionRemoved {
                transition: (*name).to_owned(),
            }),
            (Some(old), Some(new)) => {
                if old.from != new.from || old.to != new.to {
                    push(EntityChange::TransitionRouteChanged {
                        transition: (*name).to_owned(),
                        before: written_route(old),
                        after: written_route(new),
                    });
                }
                if old.summary != new.summary {
                    push(EntityChange::TransitionSummaryChanged {
                        transition: (*name).to_owned(),
                        before: old.summary.clone(),
                        after: new.summary.clone(),
                    });
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// Every difference between the two revisions' entities.
fn entity_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.entities(), after.entities()) {
        let subject = EntityRef::new(name.clone());
        let mut push = |changed: EntityChange| {
            changes.push(SemanticChange::Entity {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.entities().get(name), after.entities().get(name)) {
            (None, Some(_)) => push(EntityChange::Added),
            (Some(_), None) => push(EntityChange::Removed),
            (Some(was), Some(is)) => compare_entities(was, is, name, &mut push),
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// One entity against its counterpart.
fn compare_entities(
    was: &ResolvedEntity,
    is: &ResolvedEntity,
    name: &QualifiedName,
    push: &mut impl FnMut(EntityChange),
) {
    let (owned, owns) = (DomainRef::from(&was.domain), DomainRef::from(&is.domain));
    if owned != owns {
        push(EntityChange::DomainChanged {
            before: owned,
            after: owns,
        });
    }

    compare_identity(&was.identity, &is.identity, push);

    field_deltas(&was.fields, &is.fields, |delta| match delta {
        FieldDelta::Added(field, type_ref) => push(EntityChange::FieldAdded { field, type_ref }),
        FieldDelta::Removed(field) => push(EntityChange::FieldRemoved { field }),
        FieldDelta::TypeChanged(field, a, b) => push(EntityChange::FieldTypeChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Wire(field, a, b) => push(EntityChange::FieldWireNameChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Display(field, a, b) => push(EntityChange::FieldDisplayNameChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Summary(field, a, b) => push(EntityChange::FieldSummaryChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Reordered(a, b) => push(EntityChange::FieldOrderChanged {
            before: a,
            after: b,
        }),
    });

    if was.relations != is.relations {
        push(EntityChange::RelationsChanged {
            before: relation_contracts(&was.relations),
            after: relation_contracts(&is.relations),
        });
    }

    lifecycle_changes(&was.lifecycle, &is.lifecycle, push);

    // Canonical equality over the whole `Invariant` — the parsed predicate *and* the statement the
    // author wrote. The model keeps both and a documentation projection quotes the statement, so a
    // reworded statement over an unchanged predicate is a model that moved, reported as changed —
    // the cheap error. The comparison never reads the predicates' content beyond equality, so no
    // direction can come out of it (gap register D-1).
    if was.invariants != is.invariants {
        let (before, after) = written_invariants(&was.invariants, &is.invariants);
        push(EntityChange::InvariantsChanged { before, after });
    }

    for delta in naming_deltas(&was.naming, &is.naming, name.local()) {
        match delta {
            NamingDelta::Wire(a, b) => push(EntityChange::WireNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Display(a, b) => push(EntityChange::DisplayNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Summary(a, b) => push(EntityChange::SummaryChanged {
                before: a,
                after: b,
            }),
        }
    }
}

/// Every difference between the two revisions' commands.
fn command_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.commands(), after.commands()) {
        let subject = CommandRef::new(name.clone());
        let mut push = |changed: CommandChange| {
            changes.push(SemanticChange::Command {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.commands().get(name), after.commands().get(name)) {
            (None, Some(_)) => push(CommandChange::Added),
            (Some(_), None) => push(CommandChange::Removed),
            (Some(was), Some(is)) => compare_commands(was, is, name, (before, after), &mut push),
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// One command against its counterpart.
fn compare_commands(
    was: &ResolvedCommand,
    is: &ResolvedCommand,
    name: &QualifiedName,
    irs: (&EssIr, &EssIr),
    push: &mut impl FnMut(CommandChange),
) {
    if was.response != is.response {
        push(CommandChange::ResponseChanged {
            before: parameter_contracts(&was.response),
            after: parameter_contracts(&is.response),
        });
    }
    if was.await_within != is.await_within {
        push(CommandChange::AwaitWithinChanged {
            before: was.await_within,
            after: is.await_within,
        });
    }
    if was.undeclared_fields != is.undeclared_fields {
        push(CommandChange::ResponseUndeclaredFieldsChanged {
            before: was.undeclared_fields,
            after: is.undeclared_fields,
        });
    }
    let (owned, owns) = (DomainRef::from(&was.domain), DomainRef::from(&is.domain));
    if owned != owns {
        push(CommandChange::DomainChanged {
            before: owned,
            after: owns,
        });
    }
    // An example on an input both revisions declare; an added or removed input already says so.
    let example = |value: Option<&ess_primitives::node::Node>| {
        value.map(|node| serde_json::to_string(node).expect("a node serializes"))
    };
    for field in &is.input {
        if !was.input.iter().any(|kept| kept.name == field.name) {
            continue;
        }
        let (before, after) = (
            example(was.examples.get(&field.name)),
            example(is.examples.get(&field.name)),
        );
        if before != after {
            push(CommandChange::InputExampleChanged {
                field: field.name.clone(),
                before,
                after,
            });
        }
    }

    field_deltas(&was.input, &is.input, |delta| match delta {
        FieldDelta::Added(field, type_ref) => push(CommandChange::InputAdded { field, type_ref }),
        FieldDelta::Removed(field) => push(CommandChange::InputRemoved { field }),
        FieldDelta::TypeChanged(field, a, b) => push(CommandChange::InputTypeChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Wire(field, a, b) => push(CommandChange::InputWireNameChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Display(field, a, b) => push(CommandChange::InputDisplayNameChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Summary(field, a, b) => push(CommandChange::InputSummaryChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Reordered(a, b) => push(CommandChange::InputOrderChanged {
            before: a,
            after: b,
        }),
    });

    outcome_changes(&was.outcomes, &is.outcomes, irs, push);

    for delta in naming_deltas(&was.naming, &is.naming, name.local()) {
        match delta {
            NamingDelta::Wire(a, b) => push(CommandChange::WireNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Display(a, b) => push(CommandChange::DisplayNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Summary(a, b) => push(CommandChange::SummaryChanged {
                before: a,
                after: b,
            }),
        }
    }
}

/// Every difference between two outcome lists, keyed by the outcome's name.
///
/// `test_strategy` is deliberately not compared: it is a pure function of the condition
/// ([`OutcomeCondition::test_strategy`](ess_domain::command::OutcomeCondition::test_strategy),
/// applied once by the resolver), so a strategy that moved is a condition that moved, already
/// reported — and two reports of one edit is the `Modified`-beside-the-detail defect this crate's
/// change model refuses.
fn outcome_changes(
    was: &[ResolvedOutcome],
    is: &[ResolvedOutcome],
    irs: (&EssIr, &EssIr),
    push: &mut impl FnMut(CommandChange),
) {
    let declared: BTreeMap<&str, &ResolvedOutcome> = was
        .iter()
        .map(|outcome| (outcome.name.as_str(), outcome))
        .collect();
    let now: BTreeMap<&str, &ResolvedOutcome> = is
        .iter()
        .map(|outcome| (outcome.name.as_str(), outcome))
        .collect();

    for name in keys(&declared, &now) {
        match (declared.get(name), now.get(name)) {
            (None, Some(_)) => push(CommandChange::OutcomeAdded {
                outcome: (*name).to_owned(),
            }),
            (Some(_), None) => push(CommandChange::OutcomeRemoved {
                outcome: (*name).to_owned(),
            }),
            (Some(old), Some(new)) => {
                // Canonical equality, per D-1: a `when:` rewritten with different spacing resolves
                // to the same predicate and is silent here; anything canonically different is
                // *changed*, and nothing below reads a predicate's content beyond `==`.
                outcome_observations(old, new, name, push);
                // An external refusal marked `before_row:` (ess/25, beyond10x/ess#534) answers at
                // step 2 rather than step 6: which requests it answers moved, as a condition's do.
                if old.condition != new.condition || old.before_row != new.before_row {
                    push(CommandChange::OutcomeConditionChanged {
                        outcome: (*name).to_owned(),
                        before: written_outcome_condition(old),
                        after: written_outcome_condition(new),
                    });
                }
                if summary_blind_subject(old.subject.as_ref())
                    != summary_blind_subject(new.subject.as_ref())
                {
                    push(CommandChange::OutcomeSubjectChanged {
                        outcome: (*name).to_owned(),
                        before: old.subject.as_ref().map(written_subject),
                        after: new.subject.as_ref().map(written_subject),
                    });
                }
                if old.emits != new.emits {
                    let written = |handles: &[ess_compiler::ir::EventHandle]| -> Vec<String> {
                        handles
                            .iter()
                            .map(|handle| EventRef::from(handle).to_string())
                            .collect()
                    };
                    push(CommandChange::OutcomeEmitsChanged {
                        outcome: (*name).to_owned(),
                        before: written(&old.emits),
                        after: written(&new.emits),
                    });
                }
                if old.payload != new.payload {
                    push(outcome_payload_change(old, new, name));
                }
                if old.error != new.error {
                    let written = |handle: &Option<ess_compiler::ir::ErrorHandle>| {
                        handle
                            .as_ref()
                            .map(|handle| ErrorRef::from(handle).to_string())
                    };
                    push(CommandChange::OutcomeErrorChanged {
                        outcome: (*name).to_owned(),
                        before: written(&old.error),
                        after: written(&new.error),
                    });
                }
                if let Some(changed) = outcome_error_payload_change(old, new, name) {
                    push(changed);
                }
                outcome_state_changes(old, new, name, irs, push);
                if old.summary != new.summary {
                    push(CommandChange::OutcomeSummaryChanged {
                        outcome: (*name).to_owned(),
                        before: old.summary.clone(),
                        after: new.summary.clone(),
                    });
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }

    // Order over the outcomes both sides declare, for the reason a field list's order is: a
    // conditional outcome is decided in declaration order, so two `when:` branches swapped is a
    // real difference — and inserting one necessarily moves the rest, which the addition already
    // reports.
    let common = |outcomes: &[ResolvedOutcome], other: &BTreeMap<&str, &ResolvedOutcome>| {
        outcomes
            .iter()
            .filter(|outcome| other.contains_key(outcome.name.as_str()))
            .map(|outcome| outcome.name.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let (was_order, is_order) = (common(was, &now), common(is, &declared));
    if was_order != is_order {
        push(CommandChange::OutcomeOrderChanged {
            before: was_order,
            after: is_order,
        });
    }
}

/// Every difference between the two revisions' views.
fn view_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.views(), after.views()) {
        let subject = ViewRef::new(name.clone());
        let mut push = |changed: ViewChange| {
            changes.push(SemanticChange::View {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.views().get(name), after.views().get(name)) {
            (None, Some(_)) => push(ViewChange::Added),
            (Some(_), None) => push(ViewChange::Removed),
            (Some(was), Some(is)) => compare_views(was, is, name, &mut push),
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// One view against its counterpart.
///
/// `assertion_style` is not compared: it is a pure function of the consistency
/// ([`Consistency::assertion_style`](ess_domain::view::Consistency::assertion_style), applied once
/// by the resolver), so a style that moved is a consistency that moved, already reported.
fn compare_views(
    was: &ResolvedView,
    is: &ResolvedView,
    name: &QualifiedName,
    push: &mut impl FnMut(ViewChange),
) {
    let (owned, owns) = (DomainRef::from(&was.domain), DomainRef::from(&is.domain));
    if owned != owns {
        push(ViewChange::DomainChanged {
            before: owned,
            after: owns,
        });
    }
    let (projected, projects) = (EntityRef::from(&was.source), EntityRef::from(&is.source));
    if projected != projects {
        push(ViewChange::SourceChanged {
            before: projected,
            after: projects,
        });
    }

    field_deltas(&was.fields, &is.fields, |delta| match delta {
        FieldDelta::Added(field, type_ref) => push(ViewChange::FieldAdded { field, type_ref }),
        FieldDelta::Removed(field) => push(ViewChange::FieldRemoved { field }),
        FieldDelta::TypeChanged(field, a, b) => push(ViewChange::FieldTypeChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Wire(field, a, b) => push(ViewChange::FieldWireNameChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Display(field, a, b) => push(ViewChange::FieldDisplayNameChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Summary(field, a, b) => push(ViewChange::FieldSummaryChanged {
            field,
            before: a,
            after: b,
        }),
        FieldDelta::Reordered(a, b) => push(ViewChange::FieldOrderChanged {
            before: a,
            after: b,
        }),
    });

    compare_field_sources(was, is, push);

    let (old_params, new_params) = (
        parameter_contracts(&was.params),
        parameter_contracts(&is.params),
    );
    if old_params != new_params {
        push(ViewChange::ParamsChanged {
            before: old_params,
            after: new_params,
        });
    }
    if was.order_by != is.order_by {
        push(ViewChange::RankingChanged {
            before: ranking_contracts(&was.order_by),
            after: ranking_contracts(&is.order_by),
        });
    }
    if was.paging != is.paging {
        push(ViewChange::PagingChanged {
            before: was.paging.as_ref().map(paging_contract),
            after: is.paging.as_ref().map(paging_contract),
        });
    }
    compare_absent(was, is, push);

    // Canonical equality over the parsed filters, `None` meaning every instance. D-1's rule again:
    // equal is silence, different is *changed*, and nothing reads the predicates further.
    if was.filter != is.filter {
        push(ViewChange::FilterChanged {
            before: was.filter.as_ref().map(ToString::to_string),
            after: is.filter.as_ref().map(ToString::to_string),
        });
    }
    compare_aggregations(was, is, push);
    if was.consistency != is.consistency {
        push(ViewChange::ConsistencyChanged {
            before: was.consistency.as_str().to_owned(),
            after: is.consistency.as_str().to_owned(),
        });
    }

    for delta in naming_deltas(&was.naming, &is.naming, name.local()) {
        match delta {
            NamingDelta::Wire(a, b) => push(ViewChange::WireNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Display(a, b) => push(ViewChange::DisplayNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Summary(a, b) => push(ViewChange::SummaryChanged {
                before: a,
                after: b,
            }),
        }
    }
}

/// What the field `field` of `view` computes, where it is an aggregate.
fn computes<'v>(
    view: &'v ResolvedView,
    field: &str,
) -> Option<&'v ess_compiler::ir::ResolvedAggregate> {
    view.aggregation
        .as_ref()
        .and_then(|aggregation| aggregation.functions.get(field))
}

/// Where each field present on both sides reads its value (ess/28, beyond10x/ess#564): its source's own
/// field, or `<reference>.<field>` of the row a reference names. A view reading through no reference
/// on either side reports nothing here, so its delta keeps its format.
fn compare_field_sources(was: &ResolvedView, is: &ResolvedView, push: &mut impl FnMut(ViewChange)) {
    let read = |view: &ResolvedView, field: &str| {
        view.related_read(field)
            .map(|(reference, read)| format!("{}.{read}", reference.via))
    };
    for field in &is.fields {
        if was.field(&field.name).is_none() {
            continue;
        }
        let (before, after) = (read(was, &field.name), read(is, &field.name));
        if before != after {
            push(ViewChange::FieldSourceChanged {
                field: field.name.clone(),
                before,
                after,
            });
        }
    }
}

/// A view's answer for an identity no row carries (`absent:`, ess/25): the default row only, since
/// its parameter is read off the filter, whose change is reported on its own. A view with
/// `absent:` on neither side reports nothing here, so its delta keeps its format.
fn compare_absent(was: &ResolvedView, is: &ResolvedView, push: &mut impl FnMut(ViewChange)) {
    let (was_absent, is_absent) = (
        was.absent.as_ref().map(|absent| absent.row.clone()),
        is.absent.as_ref().map(|absent| absent.row.clone()),
    );
    if was_absent != is_absent {
        push(ViewChange::AbsentChanged {
            before: was_absent,
            after: is_absent,
        });
    }
}

/// Aggregate views (`docs/design/aggregate-views.md`): the grouping, then what each field
/// computes, over the union of field names. A view with no aggregation on either side reports
/// nothing here, so its delta keeps its format.
fn compare_aggregations(was: &ResolvedView, is: &ResolvedView, push: &mut impl FnMut(ViewChange)) {
    let grouping = |view: &ResolvedView| {
        view.aggregation
            .as_ref()
            .map(|aggregation| aggregation.group_by.clone())
            .unwrap_or_default()
    };
    if grouping(was) != grouping(is) {
        push(ViewChange::GroupingChanged {
            before: grouping(was),
            after: grouping(is),
        });
    }
    // Compared as typed values — the function, the input field's name, `skip_absent` and the
    // resolved condition (beyond10x/ess#363) — and rendered only to report the change: two
    // spellings of one resolved condition are one aggregate, an explicit `where: true` is not an
    // omitted one, and how the source field is shown or described is no computation at all.
    let identity = |aggregate: Option<&ess_compiler::ir::ResolvedAggregate>| {
        aggregate.map(|aggregate| {
            (
                aggregate.function,
                aggregate.input.as_ref().map(|input| input.name.clone()),
                aggregate.skip_absent,
                aggregate.r#where.clone(),
                // An expression measure (ess/36) is compared as its parsed tree.
                aggregate
                    .expr
                    .as_ref()
                    .map(|measured| measured.expr.clone()),
            )
        })
    };
    let names: std::collections::BTreeSet<&str> = was
        .fields
        .iter()
        .chain(&is.fields)
        .map(|field| field.name.as_str())
        .collect();
    for field in names {
        let (before, after) = (computes(was, field), computes(is, field));
        if identity(before) != identity(after) {
            push(ViewChange::FieldAggregateChanged {
                field: field.to_owned(),
                before: before.map(ToString::to_string),
                after: after.map(ToString::to_string),
            });
        }
        // A field computed from one row (`expr:`, ess/27, beyond10x/ess#560) is what the field
        // computes too, reported under the same kind, its expression compared as a typed tree.
        let (before, after) = (was.computed.get(field), is.computed.get(field));
        if before != after {
            push(ViewChange::FieldAggregateChanged {
                field: field.to_owned(),
                before: before.map(|expr| format!("expr: {expr}")),
                after: after.map(|expr| format!("expr: {expr}")),
            });
        }
    }
}

/// Every difference between the two revisions' bindings.
fn binding_changes(before: &EssIr, after: &EssIr, changes: &mut Vec<SemanticChange>) {
    for name in keys(before.bindings(), after.bindings()) {
        let subject = BindingRef::new(name.clone());
        let mut push = |changed: BindingChange| {
            changes.push(SemanticChange::Binding {
                subject: subject.clone(),
                changed,
            });
        };
        match (before.bindings().get(name), after.bindings().get(name)) {
            (None, Some(_)) => push(BindingChange::Added),
            (Some(_), None) => push(BindingChange::Removed),
            (Some(was), Some(is)) => compare_bindings(was, is, &mut push),
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }
}

/// A binding's cause, and its delivery context, against its counterpart's.
///
/// The context is compared as the cause carries it ([`written_context`]): a documentation-only
/// edit to a context field is not a cause change, and is reported by its own kind.
fn compare_causes(
    was: &ResolvedBinding,
    is: &ResolvedBinding,
    push: &mut impl FnMut(BindingChange),
) {
    let (was_context, is_context) = (written_context(was), written_context(is));
    if was.cause != is.cause || was_context != is_context {
        match (&was.cause, &is.cause) {
            (
                ess_compiler::ir::ResolvedBindingCause::Event(before),
                ess_compiler::ir::ResolvedBindingCause::Event(after),
            ) if was_context == is_context => push(BindingChange::EventChanged {
                before: EventRef::from(before),
                after: EventRef::from(after),
            }),
            _ => push(BindingChange::CauseChanged {
                before: Box::new(written_cause(was)),
                after: Box::new(written_cause(is)),
            }),
        }
    }
    if let (Some(was_context), Some(is_context)) = (&was.context, &is.context) {
        for field in &was_context.fields {
            let Some(now) = is_context.field(&field.name) else {
                continue;
            };
            for delta in naming_deltas(&field.naming, &now.naming, &field.name) {
                match delta {
                    // In the cause, compared above.
                    NamingDelta::Wire(..) => {}
                    NamingDelta::Display(before, after) => {
                        push(BindingChange::ContextFieldDisplayChanged {
                            field: field.name.clone(),
                            before,
                            after,
                        });
                    }
                    NamingDelta::Summary(before, after) => {
                        push(BindingChange::ContextFieldSummaryChanged {
                            field: field.name.clone(),
                            before,
                            after,
                        });
                    }
                }
            }
        }
    }
}

/// One binding against its counterpart.
///
/// `delivery` is not compared, because [`Delivery`](ess_domain::binding::Delivery) has one
/// inhabitant and a change kind nothing can produce is a refusal that cannot fire —
/// `a_binding_still_has_one_delivery_a_document_can_write` in `tests/canonical.rs` asserts the gap
/// is still there. The mapping's *order* is the invoked command's declaration order by
/// construction, so it is not compared either: a mapping reordered without an entry changing is a
/// command input reordered, reported on the command.
#[allow(clippy::too_many_lines)]
fn compare_bindings(
    was: &ResolvedBinding,
    is: &ResolvedBinding,
    push: &mut impl FnMut(BindingChange),
) {
    compare_causes(was, is, push);
    // The event-payload condition (ess/22, beyond10x/ess#268), compared as written: the paths it
    // reads and what it proves present are derived from it and the event's declared types, which
    // are compared where they are declared.
    let (was_condition, is_condition) = (
        was.condition
            .as_ref()
            .map(|condition| &condition.plan.predicate),
        is.condition
            .as_ref()
            .map(|condition| &condition.plan.predicate),
    );
    if was_condition != is_condition {
        push(BindingChange::PredicateChanged {
            before: was_condition.cloned(),
            after: is_condition.cloned(),
        });
    }
    let (was_invoked, is_invoked) = (
        CommandRef::from(&was.command),
        CommandRef::from(&is.command),
    );
    if was_invoked != is_invoked {
        push(BindingChange::CommandChanged {
            before: was_invoked,
            after: is_invoked,
        });
    }

    let previous_selection = was.selection.as_ref().map(|selection| &selection.plan);
    let next_selection = is.selection.as_ref().map(|selection| &selection.plan);
    if previous_selection != next_selection {
        push(BindingChange::SelectionPlanChanged {
            before: previous_selection.cloned(),
            after: next_selection.cloned(),
        });
    }

    let declared: BTreeMap<&str, &ess_compiler::ir::ResolvedMapping> = was
        .mapping
        .iter()
        .map(|mapping| (mapping.target.as_str(), mapping))
        .collect();
    let now: BTreeMap<&str, &ess_compiler::ir::ResolvedMapping> = is
        .mapping
        .iter()
        .map(|mapping| (mapping.target.as_str(), mapping))
        .collect();
    for target in keys(&declared, &now) {
        match (declared.get(target), now.get(target)) {
            (None, Some(new)) => push(BindingChange::MappingAdded {
                target: (*target).to_owned(),
                value: written_mapping(new),
            }),
            (Some(_), None) => push(BindingChange::MappingRemoved {
                target: (*target).to_owned(),
            }),
            (Some(old), Some(new)) => {
                // The whole resolved entry, not the source name alone: a narrower comparison would
                // have to decide which differences count, and deciding that wrongly is silence
                // about a model that moved.
                if old != new {
                    push(BindingChange::MappingValueChanged {
                        target: (*target).to_owned(),
                        before: written_mapping(old),
                        after: written_mapping(new),
                    });
                }
            }
            (None, None) => unreachable!("a key came from one of the two maps"),
        }
    }

    if was.delivery != is.delivery {
        push(BindingChange::DeliveryChanged {
            before: ess_gen::graph::delivery_word(was.delivery).to_owned(),
            after: ess_gen::graph::delivery_word(is.delivery).to_owned(),
        });
    }

    // A policy selected per refusal (ess/22, beyond10x/ess#269) is compared as its complete
    // resolved table, whose universal fields are only a view of it; a universal policy keeps its
    // own kind, reported beside the table where one side is universal.
    let tables = (
        was.refusal_policy
            .as_ref()
            .map(crate::refusal_policy::RefusalPolicyContent::of),
        is.refusal_policy
            .as_ref()
            .map(crate::refusal_policy::RefusalPolicyContent::of),
    );
    let universal_moved =
        was.failure != is.failure || was.escalation != is.escalation || was.retry != is.retry;
    let both_universal = tables.0.is_none() && tables.1.is_none();
    let one_side_universal = tables.0.is_none() || tables.1.is_none();
    // Two universal policies compare exactly as they always did.
    if universal_moved
        && (both_universal || (one_side_universal && written_failure(was) != written_failure(is)))
    {
        push(BindingChange::FailureChanged {
            before: written_failure(was),
            after: written_failure(is),
        });
    }
    if tables.0 != tables.1 {
        push(BindingChange::RefusalPolicyChanged {
            before: tables.0,
            after: tables.1,
        });
    }

    for delta in naming_deltas(&was.naming, &is.naming, was.name.as_str()) {
        match delta {
            NamingDelta::Wire(a, b) => push(BindingChange::WireNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Display(a, b) => push(BindingChange::DisplayNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Summary(a, b) => push(BindingChange::SummaryChanged {
                before: a,
                after: b,
            }),
        }
    }
}

/// Relations retain declaration order and both ends without reusing either IR's handles.
fn relation_contracts(
    relations: &[ess_compiler::ir::ResolvedRelation],
) -> Vec<crate::change::RelationContract> {
    relations
        .iter()
        .map(|relation| crate::change::RelationContract {
            name: relation.name.clone(),
            kind: relation.kind.as_str().to_owned(),
            target: EntityRef::from(&relation.target),
            cardinality: relation.cardinality.as_str().to_owned(),
            via: relation.via.clone(),
        })
        .collect()
}

fn cli_contract(cli: &ess_compiler::ir::ResolvedCommandLineSurface) -> crate::change::CliContract {
    crate::change::CliContract {
        binary: cli.binary.to_string(),
        commands: cli.commands.iter().map(CommandRef::from).collect(),
        views: cli.views.iter().map(ViewRef::from).collect(),
        groups: cli
            .groups
            .iter()
            .map(|group| crate::change::CliGroupContract {
                name: group.name.to_string(),
                summary: group.summary.clone(),
                commands: group.commands.iter().map(CommandRef::from).collect(),
                views: group.views.iter().map(ViewRef::from).collect(),
            })
            .collect(),
    }
}

fn parameter_contracts(fields: &[ResolvedField]) -> Vec<crate::change::ParameterContract> {
    fields
        .iter()
        .map(|field| crate::change::ParameterContract {
            name: field.name.clone(),
            type_ref: field.type_ref.to_string(),
            wire: wire_name(&field.naming, &field.name).to_owned(),
            display: display_name(&field.naming, &field.name).to_owned(),
            summary: field.naming.summary.clone(),
        })
        .collect()
}

fn ranking_contracts(
    rankings: &[ess_domain::view::Ranking],
) -> Vec<crate::change::RankingContract> {
    rankings
        .iter()
        .map(|ranking| crate::change::RankingContract {
            field: ranking.field.clone(),
            direction: ranking.direction.as_str().to_owned(),
        })
        .collect()
}

/// One `<target> <- <source>` entry per field a branch writes; the entry writing the identity of a
/// row an `updates:` re-keys (`rekey`, ess/23, beyond10x/ess#429) says so.
fn written_sets(
    fields: &[ess_compiler::ir::ResolvedPayloadField],
    rekey: Option<&ess_compiler::ir::ResolvedPayloadField>,
) -> Vec<String> {
    fields
        .iter()
        .map(|field| {
            let source = match &field.value {
                ess_compiler::ir::ResolvedPayloadValue::ResponseField { field, .. } => {
                    format!("response field `{field}`")
                }
                ess_compiler::ir::ResolvedPayloadValue::InputField { field, .. } => {
                    format!("input.{field}")
                }
                ess_compiler::ir::ResolvedPayloadValue::Literal { value } => {
                    format!("literal `{value}`")
                }
                ess_compiler::ir::ResolvedPayloadValue::Cleared => "cleared".to_owned(),
                ess_compiler::ir::ResolvedPayloadValue::EmptyList => "the empty list `[]`".to_owned(),
                other @ (ess_compiler::ir::ResolvedPayloadValue::SubjectField { .. }
                | ess_compiler::ir::ResolvedPayloadValue::SubjectState { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Increment { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Append { .. }
                | ess_compiler::ir::ResolvedPayloadValue::InputOrGenerated { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Struct { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedField { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedState { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedSelection { .. }
                | ess_compiler::ir::ResolvedPayloadValue::RelatedHead { .. }
                | ess_compiler::ir::ResolvedPayloadValue::CallerAttribute { .. }
                // `implementation-generated`, and `…, present` for an ess/27 present mint.
                | ess_compiler::ir::ResolvedPayloadValue::Generated { .. }
                | ess_compiler::ir::ResolvedPayloadValue::PayloadRead { .. }
                | ess_compiler::ir::ResolvedPayloadValue::Expression { .. }
                | ess_compiler::ir::ResolvedPayloadValue::ChangedField { .. }
                | ess_compiler::ir::ResolvedPayloadValue::ChangedState { .. }
                | ess_compiler::ir::ResolvedPayloadValue::MissingElement { .. }
                | ess_compiler::ir::ResolvedPayloadValue::ChangedCount) => other.describe(),
            };
            let conversion = field
                .conversion
                .as_ref()
                .map(|reason| format!(" via `{reason}`"))
                .unwrap_or_default();
            let rekeying = if rekey.is_some_and(|write| write.target == field.target) {
                crate::change::REKEYING
            } else {
                ""
            };
            format!("{} <- {source}{conversion}{rekeying}", field.target)
        })
        .collect()
}

/// The serialized declaration families, each keyed by declaration name.
const RESIDUAL_FAMILIES: [&str; 9] = [
    "types",
    "entities",
    "commands",
    "events",
    "errors",
    "views",
    "actors",
    "bindings",
    "components",
];

/// Whether the two revisions differ in content no typed comparison accounts for.
///
/// Only declarations both revisions carry are compared. A declaration in one revision only is
/// already `<family>/<name>/added|removed`, and that change stands for all of its content; leaving
/// it in the residual raised `unclassified-changed` for whatever the typed comparisons of a
/// two-sided declaration would have named (beyond10x/ess#276). A domain in one revision only is
/// `domain/<name>/added|removed` on the same terms (beyond10x/ess#469).
fn residual_differs(before: &EssIr, after: &EssIr) -> bool {
    let mut was = serde_json::to_value(before).expect("the canonical IR serializes");
    let mut is = serde_json::to_value(after).expect("the canonical IR serializes");
    for family in RESIDUAL_FAMILIES.into_iter().chain(["domains"]) {
        let shared: BTreeSet<String> = match (declarations(&was, family), declarations(&is, family))
        {
            (Some(old), Some(new)) => old
                .keys()
                .filter(|name| new.contains_key(*name))
                .cloned()
                .collect(),
            _ => BTreeSet::new(),
        };
        for value in [&mut was, &mut is] {
            if let Some(declarations) = value
                .get_mut(family)
                .and_then(serde_json::Value::as_object_mut)
            {
                declarations.retain(|name, _| shared.contains(name));
            }
        }
    }
    residual(was) != residual(is)
}

fn declarations<'a>(
    value: &'a serde_json::Value,
    family: &str,
) -> Option<&'a serde_json::Map<String, serde_json::Value>> {
    value.get(family).and_then(serde_json::Value::as_object)
}

/// Content not accounted for by the typed comparisons. Removing named coverage leaves newly
/// introduced serialized fields visible by default, even beside an already classified edit.
/// This value is internal equality evidence; it is never persisted as a change/property bag.
fn residual(mut value: serde_json::Value) -> serde_json::Value {
    // `undeclared_fields_ignored` (`ess/24`) and `shorthands` (`ess/27`) are compared per type both
    // revisions declare, as `undeclared-fields-changed` and `shorthand-changed`; a type in one
    // revision only is its own `added` or `removed`.
    remove_keys(
        &mut value,
        &[
            "system",
            "version",
            "summary",
            "undeclared_fields_ignored",
            "shorthands",
        ],
    );
    for family in RESIDUAL_FAMILIES {
        if let Some(declarations) = value
            .get_mut(family)
            .and_then(serde_json::Value::as_object_mut)
        {
            for declaration in declarations.values_mut() {
                remove_keys(declaration, &["name", "domain"]);
                if let Some(naming) = declaration.get_mut("naming") {
                    remove_keys(naming, &["wire", "display", "summary"]);
                }
                residual_construct(declaration, family);
            }
        }
    }
    if let Some(domains) = value
        .get_mut("domains")
        .and_then(serde_json::Value::as_object_mut)
    {
        for (name, domain) in domains {
            // Membership is derived from each construct's owner and already compared there.
            remove_keys(
                domain,
                &[
                    "types", "entities", "commands", "events", "errors", "views", "actors",
                ],
            );
            if let Some(naming) = domain
                .get_mut("naming")
                .and_then(serde_json::Value::as_object_mut)
            {
                // Its display name and summary are compared as `domain/<name>/…` (ess-diff/20).
                naming.remove("display");
                naming.remove("summary");
                let fallback = name.rsplit('.').next().unwrap_or(name);
                if naming
                    .get("wire")
                    .is_some_and(|value| value.is_null() || value.as_str() == Some(fallback))
                {
                    naming.remove("wire");
                }
            }
        }
    }
    prune_empty(&mut value);
    value
}

fn remove_keys(value: &mut serde_json::Value, keys: &[&str]) {
    if let Some(object) = value.as_object_mut() {
        for key in keys {
            object.remove(*key);
        }
    }
}

fn residual_fields(value: &mut serde_json::Value, key: &str) {
    if let Some(fields) = value.get_mut(key).and_then(serde_json::Value::as_array_mut) {
        for field in fields {
            residual_field(field);
        }
    }
}

fn residual_field(field: &mut serde_json::Value) {
    retain_residual_owner(field, |field| {
        remove_keys(field, &["name", "type_ref"]);
        if let Some(naming) = field.get_mut("naming") {
            remove_keys(naming, &["wire", "display", "summary"]);
        }
    });
}

/// A named list member can disappear only when all its content is accounted for. Otherwise
/// retain the owner alongside its residual content, even after empty siblings are pruned.
fn retain_residual_owner(
    value: &mut serde_json::Value,
    remove_covered: impl FnOnce(&mut serde_json::Value),
) {
    let name = value.get("name").cloned();
    remove_covered(value);
    if prune_empty(value) {
        return;
    }
    if let (Some(name), Some(object)) = (name, value.as_object_mut()) {
        object.insert("name".to_owned(), name);
    }
}

/// Empty covered containers carry no residual information. Scalars (including null and false)
/// remain: deleting an unknown field with such a value is still unexplained content.
fn prune_empty(value: &mut serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(object) => {
            object.retain(|_, value| !prune_empty(value));
            object.is_empty()
        }
        serde_json::Value::Array(array) => {
            array.retain_mut(|value| !prune_empty(value));
            array.is_empty()
        }
        _ => false,
    }
}

/// Route comparison keys transitions by name. Their authored order remains observable in
/// projections, so a reorder of common transitions is residual information. Additions/removals
/// alone are already named and must not fabricate an extra whole-model change.
fn unclassified_order_moved(before: &EssIr, after: &EssIr) -> bool {
    before.entities().iter().any(|(name, was)| {
        let Some(is) = after.entities().get(name) else {
            return false;
        };
        let old_names: BTreeSet<_> = was
            .lifecycle
            .transitions
            .iter()
            .map(|transition| &transition.name)
            .collect();
        let new_names: BTreeSet<_> = is
            .lifecycle
            .transitions
            .iter()
            .map(|transition| &transition.name)
            .collect();
        let old_order: Vec<_> = was
            .lifecycle
            .transitions
            .iter()
            .map(|transition| &transition.name)
            .filter(|name| new_names.contains(name))
            .collect();
        let new_order: Vec<_> = is
            .lifecycle
            .transitions
            .iter()
            .map(|transition| &transition.name)
            .filter(|name| old_names.contains(name))
            .collect();
        old_order != new_order
    })
}

fn compare_identity(was: &ResolvedField, is: &ResolvedField, push: &mut impl FnMut(EntityChange)) {
    // The identity is one field, not a member of `fields`, so it is compared by position rather
    // than by name — which is why a renamed identity is the one rename this crate reports.
    if was.name != is.name {
        push(EntityChange::IdentityRenamed {
            before: was.name.clone(),
            after: is.name.clone(),
        });
    }
    if was.type_ref != is.type_ref {
        push(EntityChange::IdentityTypeChanged {
            before: was.type_ref.to_string(),
            after: is.type_ref.to_string(),
        });
    }
    for delta in naming_deltas_between(&was.naming, &is.naming, &was.name, &is.name) {
        match delta {
            NamingDelta::Wire(a, b) => push(EntityChange::IdentityWireNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Display(a, b) => push(EntityChange::IdentityDisplayNameChanged {
                before: a,
                after: b,
            }),
            NamingDelta::Summary(a, b) => push(EntityChange::IdentitySummaryChanged {
                before: a,
                after: b,
            }),
        }
    }
}

fn outcome_state_changes(
    old: &ResolvedOutcome,
    new: &ResolvedOutcome,
    name: &str,
    (before, after): (&EssIr, &EssIr),
    push: &mut impl FnMut(CommandChange),
) {
    if old.sets != new.sets {
        // A re-key (ess/23, beyond10x/ess#429) is named in the entry that writes the identity.
        push(CommandChange::OutcomeSetsChanged {
            outcome: name.to_owned(),
            before: written_sets(&old.sets, old.identity_write(before)),
            after: written_sets(&new.sets, new.identity_write(after)),
        });
    }
    if summary_blind_set_effects(old) != summary_blind_set_effects(new) {
        push(CommandChange::OutcomeSetEffectChanged {
            outcome: name.to_owned(),
            before: written_set_effects(old),
            after: written_set_effects(new),
        });
    }
    if old.refuses != new.refuses {
        push(CommandChange::OutcomeRefusesChanged {
            outcome: name.to_owned(),
            before: old.refuses,
            after: new.refuses,
        });
    }
    if old.accepts_nothing != new.accepts_nothing {
        push(CommandChange::OutcomeAcceptsNothingChanged {
            outcome: name.to_owned(),
            before: old.accepts_nothing,
            after: new.accepts_nothing,
        });
    }
    if old.returns != new.returns {
        push(CommandChange::OutcomeReturnsChanged {
            outcome: name.to_owned(),
            before: old.returns,
            after: new.returns,
        });
    }
    if old.compensates != new.compensates {
        push(CommandChange::OutcomeCompensatesChanged {
            outcome: name.to_owned(),
            before: old.compensates,
            after: new.compensates,
        });
    }
    let mut before = old.one_time_response.clone();
    let mut after = new.one_time_response.clone();
    before.sort();
    after.sort();
    if before != after {
        push(CommandChange::OutcomeOneTimeResponseChanged {
            outcome: name.to_owned(),
            before,
            after,
        });
    }
    if old.decided_by_caller != new.decided_by_caller {
        push(CommandChange::OutcomeDecidedByCallerChanged {
            outcome: name.to_owned(),
            before: old.decided_by_caller,
            after: new.decided_by_caller,
        });
    }
}

fn residual_construct(declaration: &mut serde_json::Value, family: &str) {
    match family {
        "types" => {
            // `reading` is `reading-contract-changed`; leaving it here reported one change twice.
            // `ordered` (ess/36) is `ordered-changed`, for the same reason.
            remove_keys(declaration, &["reading", "ordered"]);
            if let Some(body) = declaration.get_mut("body") {
                // An enum's typed variant attributes (ess/23, beyond10x/ess#450) have no typed
                // comparison in any released delta format, so they stay in the residual: an
                // attribute declared, removed or revalued is `unclassified-changed`, never no
                // change. A guard they move is the guard's own change.
                let attributes: Vec<serde_json::Value> = body
                    .get("variants")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|variant| {
                        let attributes = variant.get("attributes")?;
                        Some(serde_json::json!([variant.get("name")?, attributes]))
                    })
                    .collect();
                if !attributes.is_empty() {
                    body["variant_attributes"] = serde_json::Value::Array(attributes);
                }
                residual_fields(body, "fields");
                remove_keys(
                    body,
                    &[
                        "kind",
                        "of",
                        "alphabet",
                        "prefix",
                        "invariants",
                        "variants",
                        "tag",
                    ],
                );
            }
        }
        "entities" => residual_entity(declaration),
        "commands" => residual_command(declaration),
        "events" => residual_fields(declaration, "fields"),
        "errors" => {
            residual_fields(declaration, "fields");
            remove_keys(declaration, &["summary"]);
        }
        "views" => {
            residual_fields(declaration, "fields");
            residual_fields(declaration, "params");
            remove_keys(
                declaration,
                // `aggregation` is `grouping-changed` / `field-aggregate-changed` (ess#256), and so
                // is `computed` (ess/27, beyond10x/ess#560).
                &[
                    "source",
                    "filter",
                    "order_by",
                    "paging",
                    "absent",
                    "consistency",
                    "assertion_style",
                    "aggregation",
                    "computed",
                    // `field-source-changed` and `filter-changed` (ess/28, beyond10x/ess#564); the
                    // entity each reference names is the source entity's relation.
                    "references",
                ],
            );
        }
        // `system` is `system-changed` (ess/27, beyond10x/ess#542).
        "actors" => remove_keys(declaration, &["may", "system"]),
        "bindings" => {
            remove_keys(
                declaration,
                &[
                    "event",
                    "command",
                    "mapping",
                    "delivery",
                    "failure",
                    "escalation",
                    "retry",
                    // `refusal-policy-changed` (ess/22, beyond10x/ess#269).
                    "on_refusal",
                    "where",
                ],
            );
            // The delivery context's channel and fields are compared by the cause and by the
            // context-field naming kinds; anything else a context carries stays residual.
            if let Some(context) = declaration.get_mut("context") {
                remove_keys(context, &["authority"]);
                residual_fields(context, "fields");
            }
        }
        "components" => remove_keys(
            declaration,
            &["owns", "accepts", "publishes", "reached_by", "cli", "steps"],
        ),
        _ => unreachable!("closed coverage family list"),
    }
}

fn residual_entity(declaration: &mut serde_json::Value) {
    if let Some(identity) = declaration.get_mut("identity") {
        residual_field(identity);
    }
    residual_fields(declaration, "fields");
    remove_keys(declaration, &["state_type", "invariants", "relations"]);
    if let Some(lifecycle) = declaration.get_mut("lifecycle") {
        // A state's wire spelling (`ess/32`, beyond10x/ess#639) and its summary (`ess/33`) are the
        // spelling and the summary of its variant of `<Entity>.State`, compared there as
        // `variant-wire-name-changed` and `variant-summary-changed`.
        remove_keys(lifecycle, &["initial", "states", "terminal", "naming"]);
        if let Some(transitions) = lifecycle
            .get_mut("transitions")
            .and_then(serde_json::Value::as_array_mut)
        {
            for transition in transitions {
                retain_residual_owner(transition, |transition| {
                    // `summary` is `transition-summary-changed` (`ess-diff/22`).
                    remove_keys(transition, &["name", "from", "to", "summary"]);
                });
            }
        }
    }
}

fn residual_command(declaration: &mut serde_json::Value) {
    residual_fields(declaration, "input");
    // Compared as `ResponseUndeclaredFieldsChanged` (`ess/24`).
    remove_keys(declaration, &["undeclared_fields"]);
    // `await_within` is `await-within-changed`; `system_issued` is a pure function of the grants
    // and the actors' `system`, both compared on the actor (ess/27, beyond10x/ess#542).
    remove_keys(declaration, &["await_within", "system_issued"]);
    // Compared as `InputExampleChanged`, input by input.
    remove_keys(declaration, &["examples"]);
    if let Some(outcomes) = declaration
        .get_mut("outcomes")
        .and_then(serde_json::Value::as_array_mut)
    {
        for outcome in outcomes {
            retain_residual_owner(outcome, |outcome| {
                remove_keys(outcome, &OUTCOME_KEYS_ACCOUNTED);
            });
        }
    }
}

/// The `ResolvedOutcome` keys the residual leaves out, because a typed comparison reports them or
/// they are a pure function of one that does. `refs` is deliberately absent: it stays residual.
///
/// [`outcome_keys_accounted`] names every field of the struct, so the two cannot drift silently.
const OUTCOME_KEYS_ACCOUNTED: [&str; 22] = [
    "name",
    "condition",
    "subject",
    "test_strategy",
    "complete_refusal",
    "replays",
    "retains_result",
    "emits",
    "payload",
    "error",
    "error_payload",
    "refuses",
    "accepts_nothing",
    "returns",
    "compensates",
    "before_row",
    "one_time_response",
    "summary",
    "sets",
    "decided_by_caller",
    "instances",
    "affects",
];

/// How each field of an outcome reaches the delta, by exhaustive destructuring: a field added to
/// [`ResolvedOutcome`] fails to compile here until it is given a typed comparison (and a key in
/// [`OUTCOME_KEYS_ACCOUNTED`]) or is deliberately left to the residual, so `cargo test` fails
/// first. Returns the fields left to the residual;
/// `tests::every_outcome_key_is_accounted_or_residual` holds the two lists together.
#[cfg(test)]
fn outcome_keys_accounted(outcome: &ResolvedOutcome) -> &'static [&'static str] {
    let ResolvedOutcome {
        name: _,              // the key outcomes are matched by
        condition: _,         // OutcomeConditionChanged
        subject: _,           // OutcomeSubjectChanged
        replays: _,           // OutcomeReplayChanged
        retains_result: _, // derived from every outcome's `replays`: reported by OutcomeReplayChanged / OutcomeAdded / OutcomeRemoved
        complete_refusal: _, // OutcomeObservationChanged
        test_strategy: _,  // a pure function of the condition
        emits: _,          // OutcomeEmitsChanged
        payload: _,        // OutcomePayloadChanged / OutcomeResponsePayloadChanged
        error: _,          // OutcomeErrorChanged
        error_payload: _,  // OutcomeErrorPayload{Added,Removed,Changed}
        refuses: _,        // OutcomeRefusesChanged
        accepts_nothing: _, // OutcomeAcceptsNothingChanged
        returns: _,        // OutcomeReturnsChanged
        compensates: _,    // OutcomeCompensatesChanged
        before_row: _,     // OutcomeConditionChanged: the step the branch answers at
        one_time_response: _, // Accounted by the one-time contract comparison below.
        summary: _,        // OutcomeSummaryChanged
        refs: _,           // residual, deliberately
        sets: _,           // OutcomeSetsChanged
        decided_by_caller: _, // OutcomeDecidedByCallerChanged
        instances: _,      // OutcomeSetEffectChanged
        affects: _,        // OutcomeSetEffectChanged
    } = outcome;
    &["refs"]
}

fn outcome_observations(
    old: &ResolvedOutcome,
    new: &ResolvedOutcome,
    name: &str,
    push: &mut impl FnMut(CommandChange),
) {
    if old.complete_refusal != new.complete_refusal {
        push(CommandChange::OutcomeObservationChanged {
            outcome: name.to_owned(),
            before: old.complete_refusal,
            after: new.complete_refusal,
        });
    }
    let before = old.replays.as_ref().map(|r| r.origin.to_string());
    let after = new.replays.as_ref().map(|r| r.origin.to_string());
    if before != after {
        push(CommandChange::OutcomeReplayChanged {
            outcome: name.to_owned(),
            before,
            after,
        });
    }
}

fn outcome_payload_change(
    old: &ResolvedOutcome,
    new: &ResolvedOutcome,
    name: &str,
) -> CommandChange {
    let response = old
        .payload
        .iter()
        .chain(&new.payload)
        .flat_map(|p| &p.fields)
        .any(|f| {
            matches!(
                f.value,
                ess_compiler::ir::ResolvedPayloadValue::ResponseField { .. }
                    | ess_compiler::ir::ResolvedPayloadValue::Generated { .. }
            )
        });
    let outcome = name.to_owned();
    let before = written_payload(&old.payload);
    let after = written_payload(&new.payload);
    if response {
        CommandChange::OutcomeResponsePayloadChanged {
            outcome,
            before,
            after,
        }
    } else {
        CommandChange::OutcomePayloadChanged {
            outcome,
            before,
            after,
        }
    }
}

/// An outcome's error payload sources (ess/19) declared, dropped or replaced (beyond10x/ess#253):
/// one change per outcome, as [`outcome_payload_change`] reports an event payload.
fn outcome_error_payload_change(
    old: &ResolvedOutcome,
    new: &ResolvedOutcome,
    name: &str,
) -> Option<CommandChange> {
    if old.error_payload == new.error_payload {
        return None;
    }
    let written = |outcome: &ResolvedOutcome| {
        let error = outcome
            .error
            .as_ref()
            .map(|handle| ErrorRef::from(handle).to_string())
            .unwrap_or_default();
        written_fields(&error, &outcome.error_payload)
    };
    let outcome = name.to_owned();
    Some(
        match (old.error_payload.is_empty(), new.error_payload.is_empty()) {
            (true, _) => CommandChange::OutcomeErrorPayloadAdded {
                outcome,
                after: written(new),
            },
            (_, true) => CommandChange::OutcomeErrorPayloadRemoved {
                outcome,
                before: written(old),
            },
            _ => CommandChange::OutcomeErrorPayloadChanged {
                outcome,
                before: written(old),
                after: written(new),
            },
        },
    )
}

fn paging_contract(paging: &ess_domain::view::Paging) -> crate::change::PagingContract {
    crate::change::PagingContract {
        page: paging.page.clone(),
        size: paging.size.clone(),
        first_page: paging.first_page,
        total: paging.total,
    }
}

/// A branch's set effects (ess/16), one line per construct: `instances:` with its verb and filter,
/// then each `affects:` entry with its filter, its move where it takes one (ess/22), and what it
/// sets.
fn written_set_effects(outcome: &ResolvedOutcome) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(set) = &outcome.instances {
        lines.push(format!(
            "{} every `{}` where `{}`",
            set.effect.verb(),
            set.entity.name(),
            set.filter
        ));
        // From ess/25 an event may be published once per changed row, for the rows that were in
        // named states (beyond10x/ess#531); a set effect without one reads as it always did.
        for entry in &set.events {
            let states = entry
                .when_state
                .iter()
                .map(|state| format!("`{state}`"))
                .collect::<Vec<_>>();
            let filter = if states.is_empty() {
                String::new()
            } else {
                format!(" that was {}", states.join(" or "))
            };
            lines.push(format!(
                "publishes `{}` once per changed row{filter}",
                entry.event.name()
            ));
        }
    }
    for affect in &outcome.affects {
        let filter = affect
            .filter
            .as_ref()
            .map_or_else(String::new, ToString::to_string);
        // From ess/23 an entry may write one row per element of an input list
        // (beyond10x/ess#459): the line names the list, the member naming each row, and every
        // field with its source, an element read as `<as>.<member>`.
        if let Some(each) = &affect.each {
            let reads = each
                .reads
                .iter()
                .map(|read| format!("{} <- {}.{}", read.target, each.binder, read.member));
            let sets: Vec<String> = written_sets(&affect.sets, None)
                .into_iter()
                .chain(reads)
                .collect();
            // From ess/27 (beyond10x/ess#596) the line also names the elements the entry acts on
            // and what it does to a held row; an entry without either reads as it always did.
            let mut selected = each
                .filter
                .as_ref()
                .map_or_else(String::new, |filter| format!(" where `{filter}`"));
            // From ess/35 (beyond10x/ess#748) the line names a list that may repeat a row; the
            // clause alone between two revisions is a widening or a narrowing
            // (`CommandChange::relation`).
            if each.repeated.is_some() {
                selected.push_str(crate::change::REPEATED_CLAUSE);
            }
            let done = match (&affect.moves, affect.deletes) {
                (_, true) => "deletes the row if held".to_owned(),
                (Some(transition), false) => format!(
                    "moves the row if held along `{}`, a row outside its `from` states skipped",
                    transition.name
                ),
                (None, false) => "updated if held and created if not".to_owned(),
            };
            lines.push(format!(
                "affects one `{}` per element (each) of `input.{}` as `{}`{selected}, named by \
                 `{}.{}`, {done}: {}",
                affect.entity.name(),
                each.list,
                each.binder,
                each.binder,
                each.member,
                sets.join(", ")
            ));
            continue;
        }
        // From ess/23 an entry may remove its rows (beyond10x/ess#452).
        if affect.deletes {
            lines.push(format!(
                "affects every `{}` where `{filter}`: deletes them",
                affect.entity.name(),
            ));
            continue;
        }
        // From ess/22 an entry may move its rows (beyond10x/ess#229); a line without one reads as
        // it always did.
        let moves = affect
            .moves
            .as_ref()
            .map_or_else(String::new, |transition| {
                format!(", moves along `{}` to `{}`", transition.name, transition.to)
            });
        lines.push(format!(
            "affects every `{}` where `{filter}`{moves}: {}",
            affect.entity.name(),
            written_sets(&affect.sets, None).join(", ")
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{outcome_keys_accounted, OUTCOME_KEYS_ACCOUNTED};
    use std::collections::BTreeSet;

    /// Specifications whose outcomes, together, write every optional `ResolvedOutcome` key.
    const MODELS: [&str; 9] = [
        include_str!("../../../../docs/design/one-time-response-values.example.yaml"),
        include_str!("../../../specify/ess-compiler/tests/fixtures/outcome-shapes.yaml"),
        include_str!("../../../specify/ess-compiler/tests/fixtures/set-effects.yaml"),
        // `compensates` (ess/22, beyond10x/ess#197).
        include_str!("../../../specify/ess-compiler/tests/fixtures/refusal-with-effect.yaml"),
        // `before_row` (ess/25, beyond10x/ess#534).
        include_str!("../../../specify/ess-compiler/tests/fixtures/external-before-row.yaml"),
        include_str!("../../ess-conformance/tests/fixtures/error-payload-sources.yaml"),
        include_str!("../../ess-conformance/tests/fixtures/retained-replay.yaml"),
        "format: ess/17\nsystem: library\nversion: v1\ndomain: library.api\ncommands:\n  \
         - name: library.api.Read\n    response:\n      - {name: value, type: Integer}\n    \
         outcomes:\n      - {name: returned, returns: true}\n",
        "format: ess/16\nsystem: demo\nversion: v1\ndomain: demo.order\nactors:\n  \
         - name: demo.order.Clerk\n    attributes:\n      - {name: limit, type: Integer}\n    \
         may: [demo.order.Check]\nerrors:\n  - name: demo.order.TooMany\ncommands:\n  \
         - name: demo.order.Check\n    input:\n      - {name: quantity, type: Integer}\n    \
         outcomes:\n      - name: too-many\n        when: quantity != caller.limit\n        \
         error: demo.order.TooMany\n        summary: refused\n      - name: checked\n        \
         accepts: nothing\n",
    ];

    /// Every key a compiled outcome writes is compared by a typed change or left to the residual
    /// on purpose; a key in neither is a change the diff would drop silently.
    #[test]
    fn every_outcome_key_is_accounted_or_residual() {
        let mut seen = BTreeSet::new();
        for model in MODELS {
            let raw = ess_domain::spec::RawSpecFile::parse(model).unwrap();
            let spec = ess_domain::Specification::assemble([(
                ess_domain::system::Source::new("model.yaml"),
                raw,
            )])
            .unwrap_or_else(|errors| panic!("{errors}\n{model}"));
            let ir = ess_compiler::resolve::compile(&spec, &ess_compiler::source::SourceMap::new())
                .unwrap();
            for command in ir.commands().values() {
                for outcome in &command.outcomes {
                    let residual = outcome_keys_accounted(outcome);
                    let written = serde_json::to_value(outcome).unwrap();
                    for key in written.as_object().unwrap().keys() {
                        assert!(
                            OUTCOME_KEYS_ACCOUNTED.contains(&key.as_str())
                                || residual.contains(&key.as_str()),
                            "outcome key `{key}` is neither compared nor residual"
                        );
                        seen.insert(key.clone());
                    }
                }
            }
        }
        // The models exercise every key, so a key that moves out of both lists is caught here.
        let expected: BTreeSet<String> = OUTCOME_KEYS_ACCOUNTED
            .iter()
            .map(|key| (*key).to_owned())
            .collect();
        let missing: Vec<_> = expected.difference(&seen).collect();
        assert!(missing.is_empty(), "no model writes {missing:?}");
    }
}
