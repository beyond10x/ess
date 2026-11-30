//! The Rust emitter: the first target behind the plan seam, and everything Rust-shaped in this
//! crate.
//!
//! # The seam
//!
//! The planner knows no language; this module knows exactly one. [`workspace`] consumes a finished
//! [`SynthesisPlan`] and the [`EssIr`] — the same two inputs any later target's emitter would take —
//! and everything downstream of that signature is Rust: file layout (`layout`), identifier
//! derivation (`name`), representation choices, and the rendered source itself. There is no
//! target registry and no abstraction over languages, deliberately: one seam, one target behind
//! it, and a second target is a second sibling module when it exists rather than a framework
//! before it does.
//!
//! # The plan is the gate
//!
//! Nothing is emitted unless the plan marks it generated, and everything the plan marks generated
//! must be emitted: [`workspace`] tracks coverage and refuses to finish on a mismatch. That keeps
//! the plan and the code the same claim in two renderings — the failure it prevents is a plan that
//! promises a type the workspace does not contain, which a reader has no way to notice.
//!
//! # What the generated workspace is
//!
//! A standalone Cargo workspace with its own `[workspace]` root: one types crate with a module per bounded context, one crate per component
//! holding its port, and one system crate holding the bindings and the transport — the transport
//! itself standard-library only, because an in-process delivery does not need a crate. Network
//! entries additionally use clap, uuid and time. The test crate admits those same dependencies
//! so generated builds remain offline on a freshly populated gate cache.

mod accessor;
mod actor;
pub(crate) mod behaviour;
pub(crate) mod binary64;
mod condition;
mod context;
mod entity;
mod entry;
pub(crate) mod feasibility;
pub(crate) mod http;
mod invariant;
pub(crate) mod items;
pub(crate) mod json;
pub(crate) mod layout;
pub(crate) mod name;
mod obligation;
pub(crate) mod port;
mod reading;
mod selection;
pub(crate) mod single;
mod store;
pub(crate) mod system;
pub(crate) mod wire;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ess_compiler::ir::{EssIr, EventHandle};
use ess_domain::name::QualifiedName;
use ess_gen::{Artifact, Provenance};

use crate::plan::{Capability, CapabilityKind, SynthesisPlan, REGENERATE};

use self::layout::Layout;

/// The Rust edition every generated crate declares.
///
/// Pinned here rather than inherited from anything, because the generated workspace inherits
/// nothing: it must build outside this repository, from exactly the bytes committed.
const EDITION: &str = "2021";

/// Keeps authored prose inside its Rust line comment. Rust admits CRLF but rejects a bare CR,
/// which is rendered visibly as `\r`; the authored semantic text is never changed.
fn doc_text(text: &str, marker: &str) -> String {
    let mut out = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\n' => {
                out.push('\n');
                out.push_str(marker);
                out.push(' ');
            }
            '\r' if characters.peek() != Some(&'\n') => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// Everything the generated module renderers need to agree on, carried once.
pub(crate) struct Emit<'a> {
    /// The resolved model.
    pub ir: &'a EssIr,
    /// Where everything lands and what it is called.
    pub layout: &'a Layout,
    /// The bounded context whose module is being rendered.
    pub domain: &'a QualifiedName,
}

impl Emit<'_> {
    /// A resolved type reference as Rust, from inside this module.
    pub fn rust_type(&self, type_ref: &ess_compiler::ir::ResolvedTypeRef) -> String {
        self.layout.rust_type(type_ref, self.domain)
    }

    /// A declared type as Rust, from inside this module.
    pub fn reference(&self, declared: &ess_compiler::ir::TypeHandle) -> String {
        self.reference_name(declared.name())
    }

    /// Any declaration as Rust, from inside this module — events and errors reach here, whose
    /// handles are not `TypeHandle`s.
    pub fn reference_name(&self, declared: &QualifiedName) -> String {
        self.layout.reference(declared, self.domain)
    }
}

/// Emits the generated workspace a plan determines: manifests, the primitives module, and one
/// module per bounded context.
///
/// # Errors
///
/// Returns [`crate::TargetFailure`] before rendering when the existing Rust allocation or
/// representation cannot carry the compiler-admitted source. No artifacts accompany the failure.
///
/// # Panics
///
/// If what was emitted is not exactly what the plan marks generated — a defect in this crate, and
/// the one lie the plan document must never be allowed to tell.
pub fn workspace(ir: &EssIr, plan: &SynthesisPlan) -> Result<Vec<Artifact>, crate::TargetFailure> {
    workspace_bound(ir, plan, None)
}

/// [`workspace`], its server serving an `ess-http/1` binding's routes where one is given
/// ([`crate::synthesize_bound`]). Without one it is [`workspace`], byte for byte.
///
/// # Errors
///
/// As [`workspace`].
///
/// # Panics
///
/// As [`workspace`].
pub fn workspace_bound(
    ir: &EssIr,
    plan: &SynthesisPlan,
    http: Option<&ess_gen::http::Binding>,
) -> Result<Vec<Artifact>, crate::TargetFailure> {
    Ok(emitted(ir, plan, false, http)?.1)
}

/// The same code as [`workspace`], laid out as one crate at the generated root
/// (`--layout crate`); the folding is in the private `single` module.
///
/// # Errors
///
/// As [`workspace`].
///
/// # Panics
///
/// As [`workspace`], and if a workspace file has no place in the single crate.
pub fn single_crate(
    ir: &EssIr,
    plan: &SynthesisPlan,
) -> Result<Vec<Artifact>, crate::TargetFailure> {
    single_crate_bound(ir, plan, None)
}

/// [`single_crate`], its server serving an `ess-http/1` binding's routes where one is given.
///
/// # Errors
///
/// As [`workspace`].
///
/// # Panics
///
/// As [`single_crate`].
pub fn single_crate_bound(
    ir: &EssIr,
    plan: &SynthesisPlan,
    http: Option<&ess_gen::http::Binding>,
) -> Result<Vec<Artifact>, crate::TargetFailure> {
    let (layout, artifacts) = emitted(ir, plan, true, http)?;
    Ok(single::relayout(ir, plan, &layout, artifacts))
}

/// The workspace's artifacts, from the allocation for the layout they will land in.
fn emitted(
    ir: &EssIr,
    plan: &SynthesisPlan,
    single_crate: bool,
    http: Option<&ess_gen::http::Binding>,
) -> Result<(Layout, Vec<Artifact>), crate::TargetFailure> {
    crate::failure::binary64(ir, plan, crate::Target::Rust)?;
    crate::failure::input_absent(ir, plan, crate::Target::Rust)?;
    crate::failure::one_time_response(ir, plan, crate::Target::Rust)?;
    crate::set_effects::refuse(ir, plan, crate::Target::Rust)?;
    crate::paging::refuse(ir, plan, crate::Target::Rust)?;
    crate::view_query::refuse_unqueryable(ir, plan, crate::Target::Rust)?;
    crate::view_query::refuse_colliding_params(ir, plan, crate::Target::Rust, name::value_ident)?;
    crate::failure::binding_policies(ir, plan, crate::Target::Rust)?;
    let layout = feasibility::checked_shaped(ir, plan, crate::Target::Rust, single_crate)?;
    accessor::preflight(ir, plan, &layout)?;
    invariant::preflight(ir, plan, &layout)?;
    let provenance = &plan.provenance;

    let mut covered: BTreeSet<Capability> = BTreeSet::new();
    let mut stubbed: BTreeSet<Capability> = BTreeSet::new();
    let obligation_module =
        obligation::obligation_module(ir, plan, &layout, provenance, &mut stubbed);
    let mut artifacts = vec![
        workspace_manifest(ir, &layout, provenance),
        crate_manifest(ir, &layout, provenance),
        lib_module(ir, &layout, provenance, obligation_module.is_some()),
        primitives_module(ir, &layout, provenance),
    ];
    artifacts.extend(codec_modules(ir, plan, &layout, provenance));
    artifacts.extend(obligation_module);
    artifacts.extend(actor::module(ir, &layout, provenance));
    artifacts.extend(behaviour::module(
        ir,
        plan,
        &layout,
        provenance,
        &mut covered,
    ));
    let domains: Vec<QualifiedName> = layout.modules().map(|(domain, _)| domain.clone()).collect();
    for domain in &domains {
        artifacts.push(domain_module(
            ir,
            plan,
            &layout,
            domain,
            &mut covered,
            &mut stubbed,
        ));
    }
    for component in ir.components().values() {
        artifacts.extend(port::component_crate(
            ir,
            plan,
            &layout,
            component,
            &mut covered,
        ));
    }
    artifacts.extend(system::system_crate(
        ir,
        plan,
        &layout,
        &mut covered,
        &mut stubbed,
    ));
    artifacts.extend(http::server_crate(
        ir,
        plan,
        &layout,
        http,
        &mut covered,
        &mut stubbed,
    ));

    let planned: BTreeSet<Capability> = plan.generated().cloned().collect();
    assert_eq!(
        covered, planned,
        "the Rust emitter emitted a different set of capabilities than the plan marks generated; \
         that is a defect in ess-synth, and shipping it would make PLAN.md a lie about the workspace"
    );
    let owed: BTreeSet<Capability> = plan
        .obligations()
        .map(|(capability, _)| capability.clone())
        .collect();
    assert_eq!(
        stubbed, owed,
        "the Rust emitter's stubs are not exactly the plan's obligations; that is a defect in \
         ess-synth, and shipping it would break the promise that every owed capability is visible \
         twice — in the plan, and as a typed refusal in the workspace"
    );
    Ok((layout, artifacts))
}

/// The types crate's `json` and `wire` modules.
///
/// See `json`'s module docs for why the types crate of the workspace carries `json` only when
/// `Json` is used. The single crate carries it, and the `wire` module beside it, whether or not a
/// server is generated: its own types are read and written without the `server` feature.
fn codec_modules(
    ir: &EssIr,
    plan: &SynthesisPlan,
    layout: &Layout,
    provenance: &Provenance,
) -> Vec<Artifact> {
    let mut artifacts = Vec::new();
    if json::used(ir) || layout.single_crate() {
        artifacts.push(Artifact::new(
            format!("crates/{}/src/json.rs", layout.package()),
            format!(
                "{}{}",
                provenance.commented_for("//", REGENERATE),
                if json::used(ir) {
                    json::types_module()
                } else {
                    json::JSON.to_owned()
                }
            ),
        ));
    }
    if layout.single_crate() {
        let library = Library {
            ir,
            plan,
            layout,
            served: !http::served(ir).is_empty(),
        };
        artifacts.push(Artifact::new(
            format!("crates/{}/src/wire.rs", layout.package()),
            format!(
                "{}{}",
                provenance.commented_for("//", REGENERATE),
                wire::module(&library)
            ),
        ));
    }
    artifacts
}

/// The single crate's own wire seam: what the crate root's `wire` module reads and writes.
///
/// Every declared type, event payload and error the plan generates, as the server presents them,
/// and every entity's snapshot, which only this module reads and writes. Command and view codecs stay with a server, as they always were: with one, this module is the
/// server's whole wire module, moved to the root and re-exported where the server named it, so a
/// served crate keeps one module and not two.
struct Library<'a> {
    ir: &'a EssIr,
    plan: &'a SynthesisPlan,
    layout: &'a Layout,
    /// Whether any component is reached over a network, so a server is generated.
    served: bool,
}

impl wire::Surface for Library<'_> {
    fn ir(&self) -> &EssIr {
        self.ir
    }

    fn layout(&self) -> &Layout {
        self.layout
    }

    fn types(&self) -> &'static str {
        "crate"
    }

    fn presents_type(&self, declared: &QualifiedName) -> bool {
        self.plan
            .is_generated(CapabilityKind::DomainType, &declared.to_string())
    }

    fn presents_event(&self, declared: &QualifiedName) -> bool {
        self.plan
            .is_generated(CapabilityKind::EventType, &declared.to_string())
    }

    fn presents_error(&self, declared: &QualifiedName) -> bool {
        self.plan
            .is_generated(CapabilityKind::ErrorType, &declared.to_string())
    }

    fn presents_view(&self, declared: &QualifiedName) -> bool {
        self.served
            && self
                .plan
                .is_generated(CapabilityKind::ViewType, &declared.to_string())
    }

    fn presents_command(&self, declared: &QualifiedName) -> bool {
        self.served
            && self
                .plan
                .is_generated(CapabilityKind::CommandContract, &declared.to_string())
    }

    fn presents_entity(&self, declared: &QualifiedName) -> bool {
        self.plan
            .is_generated(CapabilityKind::EntityLifecycle, &declared.to_string())
    }
}

/// One enum variant name per event of a set, collision-free by rule rather than by luck.
///
/// The candidate is the event's own type name, which is domain-relative. When two domains of one
/// set declare same-named events, **every** variant switches to the event's full name (minus the
/// system prefix every event carries), pascal-joined — all of them, not just the colliding pair,
/// on the same reasoning as the module-identifier rule: adding one event must not silently rename
/// an unrelated variant another crate matches on.
pub(crate) fn event_variants<'a>(
    ir: &EssIr,
    layout: &Layout,
    events: &BTreeSet<&'a EventHandle>,
) -> BTreeMap<&'a EventHandle, String> {
    let mut candidates: BTreeMap<&EventHandle, String> = events
        .iter()
        .map(|event| (*event, layout.type_name(event.name())))
        .collect();
    let distinct: BTreeSet<&String> = candidates.values().collect();
    if distinct.len() != candidates.len() {
        let prefix = ir.system().segments().len();
        candidates = events
            .iter()
            .map(|event| {
                let segments = event.name().segments();
                let full: String = segments
                    .get(prefix..)
                    .unwrap_or(segments)
                    .iter()
                    .map(|segment| name::spell(segment))
                    .collect();
                (*event, full)
            })
            .collect();
    }
    candidates
}

/// The `[workspace]` manifest at the generated root.
///
/// Its own workspace root, always: it is what stops `cargo` inside the generated tree from walking
/// up into this repository's workspace, and it is what a consumer who vendors the directory gets.
fn workspace_manifest(ir: &EssIr, layout: &Layout, provenance: &Provenance) -> Artifact {
    let mut members = vec![layout.package().to_owned()];
    for component in ir.components().keys() {
        members.push(layout.component_package(component).to_owned());
    }
    if !ir.components().is_empty() || !ir.bindings().is_empty() {
        members.push(layout.system_package().to_owned());
    }
    if !http::served(ir).is_empty() {
        members.push(layout.server_package().to_owned());
    }
    members.sort();
    let mut out = provenance.commented_for("#", REGENERATE);
    let _ = write!(
        out,
        "\n[workspace]\nresolver = \"2\"\nmembers = [{}]\n",
        members
            .iter()
            .map(|member| format!("\"crates/{member}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Artifact::new("Cargo.toml", out)
}

/// The types crate's manifest. `[dependencies]` is present and empty on purpose: zero dependencies
/// is a stated property here, not an accident a later edit can quietly end without a diff line.
fn crate_manifest(ir: &EssIr, layout: &Layout, provenance: &Provenance) -> Artifact {
    let mut out = provenance.commented_for("#", REGENERATE);
    let _ = write!(
        out,
        "\n[package]\nname = \"{}\"\ndescription = \"Semantic types synthesised from the `{}` \
         specification, {}.\"\nversion = \"{}.0.0\"\nedition = \"{EDITION}\"\n\n[dependencies]\n",
        layout.package(),
        ir.system(),
        ir.version(),
        ir.version().get()
    );
    Artifact::new(format!("crates/{}/Cargo.toml", layout.package()), out)
}

/// The crate root: docs, the two lints the generated code holds itself to, and the module list.
fn lib_module(
    ir: &EssIr,
    layout: &Layout,
    provenance: &Provenance,
    with_obligation_module: bool,
) -> Artifact {
    let mut out = provenance.commented_for("//", REGENERATE);
    out.push('\n');
    let _ = writeln!(
        out,
        "//! Semantic types synthesised from the `{}` specification, {}.",
        ir.system(),
        ir.version()
    );
    if let Some(summary) = ir.summary() {
        out.push_str("//!\n");
        let _ = writeln!(out, "//! {}", doc_text(summary.trim(), "//!"));
    }
    out.push_str(
        "//!\n//! Generated, not written: the specification is the source of truth, and the door \
         to changing\n//! anything here is `",
    );
    out.push_str(REGENERATE);
    out.push_str(
        "`. What is deliberately absent — behaviour, queries,\n//! escalations — is listed with \
         reasons in the `PLAN.md` beside this workspace, and every entry\n//! there is owed \
         through a typed seam in an `obligations` module here.\n\n// `deny`, not the source \
         workspace's lint \
         set: this crate must hold on its own, and an undocumented\n// public item here is an \
         emitter defect worth failing the gate over.\n#![forbid(unsafe_code)]\n#![deny(missing_docs)]\n\n",
    );
    let mut modules: Vec<String> = layout
        .modules()
        .map(|(_, module)| module.to_owned())
        .collect();
    modules.push("primitives".to_owned());
    if json::used(ir) || layout.single_crate() {
        modules.push("json".to_owned());
    }
    if layout.single_crate() {
        modules.push("wire".to_owned());
    }
    if with_obligation_module {
        modules.push("obligation".to_owned());
    }
    if actor::used(ir) {
        modules.push(actor::MODULE.to_owned());
    }
    if behaviour::used(ir) {
        modules.push("behaviour".to_owned());
    }
    modules.sort();
    for module in modules {
        let _ = writeln!(out, "pub mod {module};");
    }
    Artifact::new(format!("crates/{}/src/lib.rs", layout.package()), out)
}

/// The `primitives` module: the representation each specification primitive gets in this target.
///
/// The content is fixed per emitter version rather than derived from the specification, because it
/// is a fact about the *target*: the same eight primitives get the same eight spellings whatever
/// the system. The wrappers carry their value in the rendering the published wire contracts fix —
/// the JSON Schema projection writes `Decimal` as a decimal string, `Timestamp` as `date-time`,
/// `Duration` as an ISO 8601 duration and `Uuid` as a UUID string — so two projections of one
/// model cannot disagree about what a value looks like.
fn primitives_module(ir: &EssIr, layout: &Layout, provenance: &Provenance) -> Artifact {
    let mut out = provenance.commented_for("//", REGENERATE);
    out.push_str(PRIMITIVES);
    if binary64::used(ir) {
        out.push_str(binary64::PRIMITIVE);
    }
    out.push_str(&reading::helpers(ir));
    out.push_str(&invariant::runtime(ir));
    Artifact::new(
        format!("crates/{}/src/primitives.rs", layout.package()),
        out,
    )
}

/// The body of the generated `primitives` module.
const PRIMITIVES: &str = r"
//! How the specification's primitives are spelled in this workspace.
//!
//! Four map onto types that already mean exactly the same thing: `String` stays `String`,
//! `Boolean` is `bool`, `Integer` is `i64`, `Bytes` is `Vec<u8>`. The four below have no `std`
//! equivalent, and no dependency is taken for them — this workspace builds from exactly its
//! committed bytes. Each is a transparent wrapper over its wire rendering, distinct from `String`
//! and from each other for the same reason the specification's own newtypes are distinct from
//! their representations: a value's meaning is not its shape.

/// An exact decimal, carried as its wire rendering — a decimal string such as `10.50`.
///
/// Never a float: money does not round the way a float does. Equality and order are over the
/// rendering, so `1.5` and `1.50` are different values here; arithmetic is deliberately absent,
/// because the specification declares no operation on a decimal, so there is none to generate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Decimal(pub String);

/// An instant, carried as its wire rendering — RFC 3339, such as `2026-01-01T00:00:00Z`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp(pub String);

/// A length of time, carried as its wire rendering — an ISO 8601 duration such as `P30D`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Duration(pub String);

/// A UUID, carried as its canonical textual rendering.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Uuid(pub String);
";

/// One bounded context's module: every declaration the plan marks generated, in a fixed order —
/// types, entities, commands, events, errors, views, then the conversions that land here.
fn domain_module(
    ir: &EssIr,
    plan: &SynthesisPlan,
    layout: &Layout,
    domain: &QualifiedName,
    covered: &mut BTreeSet<Capability>,
    stubbed: &mut BTreeSet<Capability>,
) -> Artifact {
    let emit = Emit { ir, layout, domain };
    let resolved = ir
        .domains()
        .get(domain)
        .expect("the layout only knows domains the IR declares");

    let mut out = plan.provenance.commented_for("//", REGENERATE);
    out.push('\n');
    let _ = writeln!(
        out,
        "//! {} — `{domain}`.",
        doc_text(resolved.naming.display_or(domain), "//!")
    );
    if let Some(summary) = &resolved.naming.summary {
        out.push_str("//!\n");
        let _ = writeln!(out, "//! {}", doc_text(summary.trim(), "//!"));
    }
    out.push_str(
        "//!\n//! Everything this bounded context declares that the synthesis plan marks \
         generated.\n",
    );

    render_declarations(&mut out, &emit, plan, covered);
    render_conversions(&mut out, &emit, plan, covered);
    obligation::domain_obligations(&mut out, &emit, plan, stubbed);

    Artifact::new(layout.module_path(domain), out)
}

/// The declarations of one domain, each behind the plan's gate.
fn render_declarations(
    out: &mut String,
    emit: &Emit<'_>,
    plan: &SynthesisPlan,
    covered: &mut BTreeSet<Capability>,
) {
    for declared in emit.ir.types().values() {
        if owned(emit, &declared.name)
            && cover(
                plan,
                covered,
                CapabilityKind::DomainType,
                &declared.name.to_string(),
            )
        {
            items::named_type(out, emit, declared);
        }
    }
    for spec in emit.ir.entities().values() {
        if owned(emit, &spec.name)
            && cover(
                plan,
                covered,
                CapabilityKind::EntityLifecycle,
                &spec.name.to_string(),
            )
        {
            entity::lifecycle(out, emit, spec);
        }
    }
    for command in emit.ir.commands().values() {
        if owned(emit, &command.name)
            && cover(
                plan,
                covered,
                CapabilityKind::CommandContract,
                &command.name.to_string(),
            )
        {
            items::command_contract(out, emit, command);
        }
    }
    for event in emit.ir.events().values() {
        if owned(emit, &event.name)
            && cover(
                plan,
                covered,
                CapabilityKind::EventType,
                &event.name.to_string(),
            )
        {
            items::event(out, emit, event);
        }
    }
    for error in emit.ir.errors().values() {
        if owned(emit, &error.name)
            && cover(
                plan,
                covered,
                CapabilityKind::ErrorType,
                &error.name.to_string(),
            )
        {
            items::error(out, emit, error);
        }
    }
    for view in emit.ir.views().values() {
        if owned(emit, &view.name)
            && cover(
                plan,
                covered,
                CapabilityKind::ViewType,
                &view.name.to_string(),
            )
        {
            items::view(out, emit, view);
        }
    }
}

/// The mechanical conversions whose destination newtype this domain owns, and those into a
/// representation whose source newtype it owns.
///
/// Filed with the destination because that is whose meaning is being produced — and because an
/// `impl From` has to live beside one of its two types, which makes "where" a decision to take
/// once, here, rather than per conversion. A representation is declared by no domain, so a
/// crossing into one is filed with its source ([`MechanicalConversion::owner`]).
///
/// [`MechanicalConversion::owner`]: crate::plan::MechanicalConversion::owner
fn render_conversions(
    out: &mut String,
    emit: &Emit<'_>,
    plan: &SynthesisPlan,
    covered: &mut BTreeSet<Capability>,
) {
    for conversion in emit.ir.conversions() {
        let Some(mechanical) = crate::plan::mechanical_conversion(emit.ir, conversion) else {
            continue;
        };
        if owned(emit, mechanical.owner().name())
            && cover(
                plan,
                covered,
                CapabilityKind::Conversion,
                &crate::plan::conversion_source(conversion),
            )
        {
            items::conversion(out, emit, conversion, mechanical);
        }
    }
}

/// `true` when this module's domain owns the declaration.
fn owned(emit: &Emit<'_>, declared: &QualifiedName) -> bool {
    emit.layout.owner(declared) == emit.domain
}

/// The plan's gate: emit only what it marks generated, and record what was emitted so
/// [`workspace`] can hold the emitter to the whole list.
fn cover(
    plan: &SynthesisPlan,
    covered: &mut BTreeSet<Capability>,
    kind: CapabilityKind,
    source: &str,
) -> bool {
    if plan.is_generated(kind, source) {
        covered.insert(Capability {
            kind,
            source: source.to_owned(),
        });
        true
    } else {
        false
    }
}
