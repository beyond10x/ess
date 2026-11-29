//! Fresh coverage inventory from the actual synthesis and authored compiler results.
use crate::{
    coverage::{
        self, AdmittedInput, AuthoredSource, Counts, Disposition, Effect, Filter, Inventory,
        Knowledge, Origin, Origins, Outside, OutsideReason, Refusal, RefusalScope, Retained, Scope,
        Selection, SourceIdentity,
    },
    AdmissionError, AdmittedSuite, ConformanceSuite, EssSemanticRef, ScenarioId,
};
use ess_compiler::EssIr;
use std::collections::BTreeMap;

/// One explicitly identified original UTF-8 authored input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageSource {
    identity: SourceIdentity,
    text: String,
}
type Candidate = Result<(ScenarioId, crate::ConformanceScenario), Vec<crate::authored::Refusal>>;

/// An independently compiled batch, bound to its model and every original source.
#[derive(Debug, Clone)]
pub struct AuthoredBatch {
    provenance: crate::SuiteProvenance,
    sources: Vec<CoverageSource>,
    candidates: Vec<Candidate>,
    /// The generated refusals each accepted candidate's `covers:` names, beside it; read with the
    /// candidate, so no source is read again for them.
    covers: Vec<Vec<ScenarioId>>,
}
impl AuthoredBatch {
    /// Number of candidates this compilation accepted, before later final merging.
    pub fn accepted(&self) -> usize {
        self.candidates.iter().filter(|c| c.is_ok()).count()
    }
    /// Every original occurrence from this compilation, before later final merging.
    pub fn refusals(&self) -> impl Iterator<Item = &crate::authored::Refusal> {
        self.candidates
            .iter()
            .filter_map(|c| c.as_ref().err())
            .flatten()
    }
    /// Exact sources this independent compilation consumed.
    pub fn sources(&self) -> &[CoverageSource] {
        &self.sources
    }
}
/// Compile one closed input set independently. Final merging is a separate operation.
pub fn compile_sources(
    ir: &EssIr,
    sources: &[CoverageSource],
) -> Result<AuthoredBatch, AdmissionError> {
    crate::admission::model(ir)?;
    let mut ordered = BTreeMap::new();
    for source in sources {
        if ordered.insert(&source.identity, source).is_some() {
            return Err(coverage::error("repeated authored input identity"));
        }
    }
    let mut seen = BTreeMap::new();
    let mut candidates = Vec::new();
    let mut covers = Vec::new();
    let mut sources = Vec::new();
    for source in ordered.values() {
        let raw = crate::authored::Source::new(source.identity.as_str(), &source.text);
        let (candidate, covered) = match crate::authored::compile_covering(ir, &raw, &seen) {
            Ok((id, scenario, covered)) => (Ok((id, scenario)), covered),
            Err(refusals) => (Err(refusals), Vec::new()),
        };
        if let Ok((id, _)) = &candidate {
            seen.insert(id.clone(), source.identity.as_str().into());
        }
        sources.push((*source).clone());
        candidates.push(candidate);
        covers.push(covered);
    }
    Ok(AuthoredBatch {
        provenance: crate::SuiteProvenance::of(ir),
        sources,
        candidates,
        covers,
    })
}
/// Merge separately compiled batches, retaining first ownership by checked source identity.
pub fn merge_batches(
    ir: &EssIr,
    batches: &[AuthoredBatch],
    scope: Scope,
    origins: Origins,
) -> Result<AdmittedInput, AdmissionError> {
    merge_inventory(ir, batches, scope, origins, false)
}
impl CoverageSource {
    /// Check the supplied identity; retain every original text byte.
    pub fn new(
        identity: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<Self, AdmissionError> {
        Ok(Self {
            identity: SourceIdentity::new(identity)?,
            text: text.into(),
        })
    }
    /// Checked input-root-relative identity.
    pub fn identity(&self) -> &SourceIdentity {
        &self.identity
    }
    /// Original UTF-8 source bytes represented as a string.
    pub fn text(&self) -> &str {
        &self.text
    }
}
/// Build an opt-in known inventory from a model and the complete explicitly supplied source set.
pub fn build(
    ir: &EssIr,
    sources: &[CoverageSource],
    scope: Scope,
    origins: Origins,
) -> Result<AdmittedInput, AdmissionError> {
    merge_batches(ir, &[compile_sources(ir, sources)?], scope, origins)
}
/// Enumerate known generated obligations even when a fresh origin selection excludes them.
///
/// This differs from authored-only acquisition: every generated candidate and refusal is retained.
pub fn build_with_known_generated(
    ir: &EssIr,
    sources: &[CoverageSource],
    scope: Scope,
    origins: Origins,
) -> Result<AdmittedInput, AdmissionError> {
    merge_inventory(ir, &[compile_sources(ir, sources)?], scope, origins, true)
}
fn merge_inventory(
    ir: &EssIr,
    batches: &[AuthoredBatch],
    scope: Scope,
    origins: Origins,
    known_generated: bool,
) -> Result<AdmittedInput, AdmissionError> {
    merge_seeded(
        ir,
        batches,
        (scope, origins),
        known_generated,
        &crate::synthesize::AdmittedSeeds::empty(),
    )
}
/// [`build`], with explicitly admitted synthesis seeds (beyond10x/ess#413,
/// `docs/design/synthesis-seeds.md`): the generated half is synthesized with them, and the suite
/// records their sources, selections and the uses its emitted generated scenarios hold, as
/// coverage suite/43. A seed source is not an authored input: it adds nothing to
/// `authored_sources`, and the same file passed in `sources` as well keeps both roles apart.
///
/// # Errors
///
/// An [`AdmissionError`] for authored-only acquisition, which generates nothing a seed could
/// serve, and for seeds the model refuses, besides every refusal of [`build`].
pub fn build_with_seeds(
    ir: &EssIr,
    sources: &[CoverageSource],
    scope: Scope,
    origins: Origins,
    seeds: &crate::synthesize::AdmittedSeeds,
) -> Result<AdmittedInput, AdmissionError> {
    if !seeds.is_empty() && !origins.includes(Origin::Generated) {
        return Err(seed_error(
            &crate::synthesize::SeedAdmissionError::AuthoredOnly,
        ));
    }
    seeds.bound_to(ir).map_err(|error| seed_error(&error))?;
    merge_seeded(
        ir,
        &[compile_sources(ir, sources)?],
        (scope, origins),
        false,
        seeds,
    )
}
fn seed_error(error: &crate::synthesize::SeedAdmissionError) -> AdmissionError {
    AdmissionError::new("InvalidSynthesisSeeds", "$seeds", error.to_string())
}
fn merge_seeded(
    ir: &EssIr,
    batches: &[AuthoredBatch],
    (scope, origins): (Scope, Origins),
    known_generated: bool,
    seeds: &crate::synthesize::AdmittedSeeds,
) -> Result<AdmittedInput, AdmissionError> {
    crate::admission::model(ir)?;
    let synthesis = if known_generated || origins.includes(Origin::Generated) {
        crate::synthesize::synthesize_with_seeds(ir, seeds).map_err(|error| seed_error(&error))?
    } else {
        crate::Synthesis {
            suite: ConformanceSuite::new(crate::SuiteProvenance::of(ir)),
            refusals: Vec::new(),
            outside: Vec::new(),
            notes: Vec::new(),
        }
    };
    finish_inventory(ir, batches, scope, origins, (synthesis, seeds))
}
fn finish_inventory(
    ir: &EssIr,
    batches: &[AuthoredBatch],
    scope: Scope,
    origins: Origins,
    (synthesis, seeds): (crate::Synthesis, &crate::synthesize::AdmittedSeeds),
) -> Result<AdmittedInput, AdmissionError> {
    crate::admission::model(ir)?;
    let component = match &scope {
        Scope::System => None,
        Scope::Component { component } => Some(
            ir.components()
                .get(component)
                .ok_or_else(|| coverage::error(format!("unknown component {component}")))?,
        ),
    };
    let mut ordered = BTreeMap::new();
    let mut covered = BTreeMap::new();
    for batch in batches {
        if batch.provenance != crate::SuiteProvenance::of(ir) {
            return Err(coverage::error(
                "authored batch belongs to a different model",
            ));
        }
        for ((source, candidate), covers) in batch
            .sources
            .iter()
            .zip(&batch.candidates)
            .zip(&batch.covers)
        {
            if ordered
                .insert(&source.identity, (source, candidate))
                .is_some()
            {
                return Err(coverage::error("repeated authored input identity"));
            }
            covered.insert(&source.identity, covers);
        }
    }
    let covering: Vec<(SourceIdentity, ScenarioId, Vec<ScenarioId>)> = ordered
        .iter()
        .filter_map(|(identity, (_, candidate))| {
            let (id, _) = candidate.as_ref().ok()?;
            Some(((*identity).clone(), id.clone(), covered[identity].clone()))
        })
        .filter(|(_, _, covers)| !covers.is_empty())
        .collect();
    let mut suite = synthesis.suite;
    suite.provenance.component = component.map(|c| c.name.to_string());
    let mut owners: BTreeMap<ScenarioId, Retained> = suite
        .scenarios
        .keys()
        .map(|id| {
            (
                id.clone(),
                Retained {
                    origin: Origin::Generated,
                    source: None,
                },
            )
        })
        .collect();
    let mut inventory = Inventory {
        selection: Selection {
            scope,
            origins,
            filter: Filter::All,
        },
        knowledge: Knowledge::CompleteInventory,
        generated: Vec::new(),
        authored: Vec::new(),
        outside: Vec::new(),
        refused: Vec::new(),
        authored_sources: BTreeMap::new(),
        counts: Counts {
            generated: 0,
            authored: 0,
            outside: 0,
            refused: 0,
        },
    };
    let rejected_needs = append_authored(
        ir,
        component,
        ordered,
        &mut suite,
        &mut inventory,
        &mut owners,
    )?;
    append_generated(ir, synthesis.refusals, &suite, &mut inventory, &owners);
    // An authored-only selection synthesizes nothing, so there is nothing a `covers:` could name.
    if origins.includes(Origin::Generated) {
        apply_covers(covering, &owners, &mut inventory)?;
    }
    partition(
        &mut suite,
        &mut inventory,
        &owners,
        component.map(|c| (ir, c)),
    );
    // Uses are read off the scenarios this inventory emits, after scope and origin selection.
    seeds.attach(ir, &mut suite);
    classify(&mut inventory, &owners, &rejected_needs);
    inventory.sort_and_count()?;
    suite.select_fresh_format_for(ir);
    suite.provenance.suite_version = coverage_version(ir, &suite, &inventory);
    let original = coverage::suite_document(&suite, &inventory)?;
    AdmittedInput::from_suite(AdmittedSuite::produced(original, suite, inventory)?)
}

/// Files synthesis's refusals in the inventory, after the authored scenarios are merged.
///
/// A connective's child an admitted authored scenario witnesses is not refused
/// (<https://github.com/beyond10x/ess/issues/619>); the refusal list, its counts and the
/// inventory's completeness all read this one withdrawal.
fn append_generated(
    ir: &EssIr,
    mut refusals: Vec<crate::Refusal>,
    suite: &ConformanceSuite,
    inventory: &mut Inventory,
    owners: &BTreeMap<ScenarioId, Retained>,
) {
    crate::synthesize::withdraw_witnessed_children(
        ir,
        &mut refusals,
        suite
            .scenarios
            .iter()
            .filter(|(id, _)| owners[*id].origin == Origin::Authored)
            .map(|(_, scenario)| scenario),
    );
    for refusal in refusals {
        let message = refusal.to_string();
        inventory.refused.push(Refusal {
            origin: Origin::Generated,
            scenario: refusal.scenario,
            subject: Some(refusal.subject),
            source: None,
            code: refusal.cause.code().to_string(),
            message,
            effect: generated_effect(&refusal.cause),
            retained: None,
            scope: RefusalScope::InScope,
            needs: Vec::new(),
            covered_by: None,
        });
    }
}

/// Marks each generated refusal an accepted authored scenario's `covers:` names (beyond10x/ess#735).
///
/// The occurrence is kept with its multiplicity; only `covered_by` is set. An id no generated
/// refusal carries, and an id two scenarios claim, are refused before anything is written.
fn apply_covers(
    covering: Vec<(SourceIdentity, ScenarioId, Vec<ScenarioId>)>,
    owners: &BTreeMap<ScenarioId, Retained>,
    inventory: &mut Inventory,
) -> Result<(), AdmissionError> {
    let mut claimed: BTreeMap<ScenarioId, ScenarioId> = BTreeMap::new();
    for (identity, id, covers) in covering {
        let accepted = owners
            .get(&id)
            .and_then(|owner| owner.source.as_ref())
            .is_some_and(|source| *source == identity);
        if !accepted {
            continue;
        }
        for target in covers {
            let mut found = false;
            for refusal in inventory
                .refused
                .iter_mut()
                .filter(|r| r.origin == Origin::Generated && r.scenario.as_ref() == Some(&target))
            {
                refusal.covered_by = Some(id.clone());
                found = true;
            }
            if !found {
                return Err(AdmissionError::new(
                    "covers.unknown-scenario",
                    "$coverage",
                    format!(
                        "`{identity}` covers `{target}`, which synthesis did not refuse",
                        identity = identity.as_str()
                    ),
                ));
            }
            if let Some(first) = claimed.insert(target.clone(), id.clone()) {
                return Err(AdmissionError::new(
                    "covers.repeated-scenario",
                    "$coverage",
                    format!("`{target}` is covered by both `{first}` and `{id}`"),
                ));
            }
        }
    }
    Ok(())
}

fn append_authored(
    ir: &EssIr,
    component: Option<&ess_compiler::ir::ResolvedComponent>,
    ordered: BTreeMap<&SourceIdentity, (&CoverageSource, &Candidate)>,
    suite: &mut ConformanceSuite,
    inventory: &mut Inventory,
    owners: &mut BTreeMap<ScenarioId, Retained>,
) -> Result<BTreeMap<SourceIdentity, Vec<EssSemanticRef>>, AdmissionError> {
    let mut rejected_needs = BTreeMap::new();
    for (identity, (source, compiled)) in ordered {
        let raw = crate::authored::Source::new(identity.as_str(), &source.text);
        let (scenario, disposition) = match compiled.clone() {
            Ok((id, scenario)) => {
                if suite.scenarios.contains_key(&id) {
                    let needs = component
                        .map_or_else(Vec::new, |c| crate::synthesize::needs_of(ir, c, &scenario));
                    rejected_needs.insert(identity.clone(), needs);
                    let first = owners
                        .get(&id)
                        .and_then(|r| r.source.as_ref())
                        .map_or_else(|| "generated scenario".into(), |s| s.as_str().into());
                    inventory.refused.push(authored_refusal(
                        &crate::authored::Refusal {
                            origin: identity.as_str().into(),
                            scenario: Some(id.clone()),
                            cause: crate::authored::Cause::Duplicate { first },
                        },
                        identity,
                    )?);
                    (Some(id), Disposition::Refused)
                } else {
                    owners.insert(
                        id.clone(),
                        Retained {
                            origin: Origin::Authored,
                            source: Some(identity.clone()),
                        },
                    );
                    suite.scenarios.insert(id.clone(), scenario);
                    (Some(id), Disposition::Accepted)
                }
            }
            Err(refusals) => {
                // A duplicate's survivor cannot prove its rejected candidate's dependencies.
                // Compile that candidate independently when possible; otherwise stay in scope.
                if let (Some(component), Ok((_, candidate))) = (
                    component,
                    crate::authored::compile_one(ir, &raw, &BTreeMap::new()),
                ) {
                    rejected_needs.insert(
                        identity.clone(),
                        crate::synthesize::needs_of(ir, component, &candidate),
                    );
                }
                let scenario = refusals.first().and_then(|r| r.scenario.clone());
                for refusal in refusals {
                    inventory
                        .refused
                        .push(authored_refusal(&refusal, identity)?);
                }
                (scenario, Disposition::Refused)
            }
        };
        inventory.authored_sources.insert(
            identity.clone(),
            AuthoredSource {
                digest: coverage::digest(&source.text),
                scenario,
                disposition,
            },
        );
    }
    Ok(rejected_needs)
}

fn partition(
    suite: &mut ConformanceSuite,
    inventory: &mut Inventory,
    owners: &BTreeMap<ScenarioId, Retained>,
    component: Option<(&EssIr, &ess_compiler::ir::ResolvedComponent)>,
) {
    suite.scenarios.retain(|id, scenario| {
        let origin = owners[id].origin;
        let needs = component.map_or_else(Vec::new, |(ir, c)| {
            crate::synthesize::needs_of(ir, c, scenario)
        });
        let reason = if !inventory.selection.origins.includes(origin) {
            Some(OutsideReason::OriginSelection)
        } else if needs.is_empty() {
            None
        } else {
            Some(OutsideReason::OtherComponent)
        };
        if let Some(reason) = reason {
            inventory.outside.push(Outside {
                scenario: id.clone(),
                origin,
                reason,
                needs: if reason == OutsideReason::OtherComponent {
                    needs
                } else {
                    Vec::new()
                },
            });
            false
        } else {
            match origin {
                Origin::Generated => inventory.generated.push(id.clone()),
                Origin::Authored => inventory.authored.push(id.clone()),
            }
            true
        }
    });
}
fn classify(
    inventory: &mut Inventory,
    owners: &BTreeMap<ScenarioId, Retained>,
    rejected_needs: &BTreeMap<SourceIdentity, Vec<EssSemanticRef>>,
) {
    for refusal in &mut inventory.refused {
        refusal.retained = refusal
            .scenario
            .as_ref()
            .and_then(|id| owners.get(id))
            .cloned();
        if !inventory.selection.origins.includes(refusal.origin) {
            refusal.scope = RefusalScope::OutsideOrigin;
            continue;
        }
        let proof = if refusal.effect == Effect::CheckNotEmitted {
            inventory
                .outside
                .iter()
                .find(|o| {
                    Some(&o.scenario) == refusal.scenario.as_ref()
                        && o.reason == OutsideReason::OtherComponent
                })
                .map(|o| &o.needs)
        } else {
            refusal.source.as_ref().and_then(|s| rejected_needs.get(s))
        };
        if let Some(needs) = proof.filter(|n| !n.is_empty()) {
            refusal.scope = RefusalScope::OutsideComponent;
            refusal.needs.clone_from(needs);
        }
    }
}
/// What a generated refusal omitted. The match decides it for each cause, so a new cause cannot
/// compile without a decision; every reader reads the same decision by code from
/// [`CHECK_NOT_EMITTED`](crate::synthesize::CHECK_NOT_EMITTED), and every refusal written here is
/// held to that list.
fn generated_effect(cause: &crate::RefusalCause) -> Effect {
    let effect = decided_effect(cause);
    debug_assert_eq!(
        effect,
        crate::coverage::generated_refusal_effect(cause.catalogue_entry().key)
            .expect("every catalogued code has an effect"),
        "{} disagrees with CHECK_NOT_EMITTED",
        cause.code()
    );
    effect
}

fn decided_effect(cause: &crate::RefusalCause) -> Effect {
    use crate::RefusalCause;
    match cause {
        RefusalCause::ViewUndecidable { .. }
        | RefusalCause::OrderUnwitnessed { .. }
        | RefusalCause::AggregateUnscoped { .. }
        | RefusalCause::AggregateUnwitnessed { .. }
        | RefusalCause::InvariantUnobservable { .. }
        | RefusalCause::RefusalUndeclared { .. }
        | RefusalCause::InstantComparisonUntagged { .. }
        | RefusalCause::AbsenceUnwitnessed { .. }
        | RefusalCause::ChildUnwitnessed { .. } => Effect::CheckNotEmitted,
        RefusalCause::NoWitness(_)
        | RefusalCause::GuardUnevaluable(_)
        | RefusalCause::GuardUnsatisfiable { .. }
        | RefusalCause::CountUnwitnessed { .. }
        | RefusalCause::InstanceRequired { .. }
        | RefusalCause::NotSynthesisedYet { .. }
        | RefusalCause::DuplicateScenario
        | RefusalCause::StrategyWithoutGuard { .. }
        | RefusalCause::WitnessRejected(_)
        | RefusalCause::PrecedenceContradicted { .. }
        | RefusalCause::BindingUnobservable { .. }
        | RefusalCause::ValueInvariantUnwitnessed { .. }
        | RefusalCause::SystemIssuedUnaddressed { .. }
        | RefusalCause::SystemDecidedRefusal { .. }
        | RefusalCause::InvariantInputUnanswered { .. }
        | RefusalCause::MintedIdentityCompared { .. } => Effect::CandidateNotEmitted,
    }
}
fn authored_refusal(
    refusal: &crate::authored::Refusal,
    source: &SourceIdentity,
) -> Result<Refusal, AdmissionError> {
    use crate::authored::Cause;
    // Exhaustive producer mapping: a new cause requires an explicit wire decision.
    let effect = match &refusal.cause {
        Cause::UnsupportedBinary64 { .. } => {
            return Err(coverage::error(
                "Binary64 model refusal is not authored coverage",
            ))
        }
        Cause::Unreadable { .. }
        | Cause::UnsupportedFormat { .. }
        | Cause::Duplicate { .. }
        | Cause::UndeclaredDomain { .. }
        | Cause::UndeclaredEntity { .. }
        | Cause::UndeclaredCommand { .. }
        | Cause::UndeclaredOutcome { .. }
        | Cause::UndeclaredActor { .. }
        | Cause::ActorMayNot { .. }
        | Cause::ActorGranted { .. }
        | Cause::RefusalContradicted { .. }
        | Cause::UngrantedOnServedSurface { .. }
        | Cause::UndeclaredEvent { .. }
        | Cause::UndeclaredError { .. }
        | Cause::UndeclaredView { .. }
        | Cause::UndeclaredField { .. }
        | Cause::MissingField { .. }
        | Cause::ValueRejected { .. }
        | Cause::UndeclaredVariant { .. }
        | Cause::UndeclaredState { .. }
        | Cause::UnarrangedInstance { .. }
        | Cause::UnboundInstance { .. }
        | Cause::Unobserved { .. }
        | Cause::NotComparable { .. }
        | Cause::InstanceMistyped { .. }
        | Cause::UnorderedTimeline { .. }
        | Cause::Unordered { .. }
        | Cause::AmbiguousClaim { .. }
        | Cause::UnreadablePredicate { .. }
        | Cause::NothingHappens
        | Cause::UnmarkedInstant { .. }
        | Cause::DuplicateInstant { .. }
        | Cause::VacuousWindow { .. }
        | Cause::QuietAboutNothing { .. }
        | Cause::WindowContradictsTimeline { .. }
        | Cause::AmbiguousWindow { .. }
        | Cause::HaltsAtNothing { .. }
        | Cause::InvalidPredicate { .. }
        | Cause::ExternalAnswerUnstated { .. }
        | Cause::GuardsContradictOutcome { .. }
        | Cause::GeneratedValuePinned { .. }
        | Cause::UnorderedTie { .. }
        | Cause::SystemActorSends { .. }
        | Cause::AwaitedWithoutInstance { .. }
        | Cause::NotIssuedClaims { .. }
        | Cause::RepeatedKey { .. } => Effect::CandidateNotEmitted,
    };
    Ok(Refusal {
        origin: Origin::Authored,
        scenario: refusal.scenario.clone(),
        subject: None,
        source: Some(source.clone()),
        code: refusal.code().to_string(),
        message: refusal.to_string(),
        effect,
        retained: None,
        scope: RefusalScope::InScope,
        needs: Vec::new(),
        covered_by: None,
    })
}

#[allow(clippy::too_many_lines)] // One ladder from the newest coverage major down; split, it reorders.
fn coverage_version(
    ir: &EssIr,
    suite: &crate::ConformanceSuite,
    inventory: &Inventory,
) -> crate::scenario::SuiteFormat {
    // The round-3 pair: per-leaf struct values, and presence of an `Optional` aggregate, which only
    // the model can recognise.
    let round_three = crate::leaf_payloads::used_by(suite)
        || crate::defined_aggregates::used_by(ir, suite)
        || crate::absent_input::used_by(suite)
        || crate::aggregate_delta::used_by(suite)
        || crate::now_offset::used_by(suite)
        || crate::caller_values::used_by(suite)
        || crate::view_paging::used_by(suite)
        || crate::bounded_retry::used_by(suite)
        || crate::grant::used_by(suite)
        || crate::bounded_retry::refused_in(inventory);
    // Counted event claims (beyond10x/ess#427) are cumulative over every pair below, seeds included.
    // String-newtype constraints on response observations (beyond10x/ess#499) are cumulative over
    // every pair below, the counted one included.
    // Ignored undeclared response fields (beyond10x/ess#500) are cumulative over every pair below,
    // the constrained one included.
    // A held `now` (beyond10x/ess#586) is cumulative over every pair below, the opened one included.
    // A wrapped value-invariant observation (downstream report, 2026-10-18) is cumulative over
    // every pair below, the held one included.
    let observed = crate::value_invariant::coverage_floor(suite).is_some()
        || crate::one_time_response::compact::coverage_floor(suite).is_some();
    // A view read through a reference of its source (beyond10x/ess#564) is cumulative over every
    // pair below, the observed one included.
    let referenced = crate::view_reference::coverage_floor(suite).is_some();
    // A one-time read cell that names its reader (beyond10x/ess#614) is cumulative over every pair
    // below, the referenced one included.
    let reader = crate::one_time_reader::coverage_floor(suite).is_some();
    // A `Decimal` in an exact observer is cumulative over every pair below, the reader one included.
    let decimal = crate::exact_decimal::coverage_floor(suite).is_some();
    // A row the deployment provides is cumulative over every pair below, the decimal one included,
    // and a response member path over every pair below it, the provided one included.
    let provided = crate::entity_fixtures::coverage_floor(suite).is_some();
    let held = crate::hold_now::coverage_floor(suite).is_some();
    // A system-issued command's await vocabulary (beyond10x/ess#542) is cumulative over every
    // pair below, the held one included.
    let awaited = crate::system_issued::coverage_floor(suite).is_some()
        || crate::system_issued::refused_in(inventory);
    let opened = crate::undeclared_fields::coverage_floor(suite).is_some();
    let constrained = crate::direct_response::constrained_coverage_floor(suite).is_some();
    let counted = crate::event_multiplicity::coverage_floor(suite).is_some();
    // A carried `Binary64` (suite/62, `crate::binary64_values`) shares the member-path pair.
    crate::scenario::SuiteFormat::parse(
        if inventory.refused.iter().any(|r| {
            r.covered_by.is_some()
                || crate::coverage::OPENED_AT_COVERED_BY
                    .iter()
                    .any(|code| r.code == format!("ESS-SYNTH-{code:03}"))
        }) {
            crate::coverage::COVERED_BY_FORMAT
        } else if crate::member_paths::coverage_floor(suite).is_some()
            || crate::binary64_values::coverage_floor(ir).is_some()
        {
            "ess-conformance/63"
        } else if provided {
            "ess-conformance/61"
        } else if decimal {
            "ess-conformance/59"
        } else if reader {
            "ess-conformance/57"
        } else if referenced {
            "ess-conformance/55"
        } else if observed || awaited {
            "ess-conformance/53"
        } else if held {
            "ess-conformance/51"
        } else if opened {
            "ess-conformance/49"
        } else if constrained {
            "ess-conformance/47"
        } else if counted {
            "ess-conformance/45"
        } else if crate::synthesis_seeds::used_by(suite) {
            "ess-conformance/43"
        } else if crate::expression_format::coverage_floor(suite).is_some()
            || crate::expression_format::text_lengths_used_by(ir, suite)
        {
            "ess-conformance/41"
        } else if crate::conditional_measures::coverage_floor(ir, suite).is_some() {
            "ess-conformance/39"
        } else if crate::no_invocation::used_by(suite)
            || crate::no_invocation::refused_in(inventory)
            || crate::refusal_policy::used_by(suite)
            || crate::refusal_policy::refused_in(inventory)
        {
            "ess-conformance/37"
        } else if suite.provenance.scenario_initial_state.is_some()
            || crate::one_time_response::used_by(suite)
            || crate::view_grant::used_by(suite)
        {
            "ess-conformance/35"
        } else if crate::structured_values::used_by(suite) {
            "ess-conformance/33"
        } else if crate::delivery_context::used_by(suite) {
            "ess-conformance/31"
        } else if crate::direct_response::used_by(suite) {
            "ess-conformance/29"
        } else if round_three {
            "ess-conformance/27"
        } else if crate::presence::used_by(suite) {
            "ess-conformance/25"
        } else if crate::outcome_shapes::used_by(suite) {
            "ess-conformance/23"
        } else if crate::text_match_format::case_fold_used_by(suite) {
            "ess-conformance/21"
        } else if crate::fixtures::used_by(suite) {
            "ess-conformance/19"
        } else if crate::aggregate::used_by(suite)
            || inventory
                .refused
                .iter()
                .any(|r| crate::aggregate::is_aggregate_refusal(&r.code))
        {
            "ess-conformance/17"
        } else if crate::text_match_format::used_by(suite) {
            "ess-conformance/15"
        } else if crate::replay::used_by(suite) {
            "ess-conformance/13"
        } else if suite.requires_preservation_format() {
            "ess-conformance/11"
        } else if crate::response::used_by(suite) || crate::quoted_predicate_format::used_by(suite)
        {
            "ess-conformance/9"
        } else if suite.requires_extended_format()
            || inventory.refused.iter().any(|r| r.code == "ESS-SYNTH-015")
        {
            "ess-conformance/7"
        } else {
            coverage::COVERAGE_SUITE_FORMAT
        },
    )
    .expect("constant suite version")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn billing() -> EssIr {
        use ess_compiler::{resolve::compile, source::SourceMap};
        use ess_domain::{
            spec::{RawSpecFile, Specification},
            system::Source,
        };
        let originals = [
            (
                "system.yaml",
                include_str!("../../../../examples/billing/system.yaml"),
            ),
            (
                "components.yaml",
                include_str!("../../../../examples/billing/components.yaml"),
            ),
            (
                "topology.yaml",
                include_str!("../../../../examples/billing/topology.yaml"),
            ),
            (
                "domains/invoice.yaml",
                include_str!("../../../../examples/billing/domains/invoice.yaml"),
            ),
            (
                "domains/email.yaml",
                include_str!("../../../../examples/billing/domains/email.yaml"),
            ),
        ];
        let mut sources = SourceMap::new();
        let parsed: Vec<_> = originals
            .iter()
            .map(|(name, text)| {
                sources.insert(*name, *text);
                (Source::new(*name), RawSpecFile::parse(text).unwrap())
            })
            .collect();
        compile(&Specification::assemble(parsed).unwrap(), &sources).unwrap()
    }
    #[test]
    fn actual_duplicate_insertion_keeps_the_generated_survivor_and_refusal_through_execution() {
        let ir = billing();
        let mut synthesis = crate::synthesize(&ir);
        let id = ScenarioId::parse("billing.invoice.CreateInvoice/outcome/accepted").unwrap();
        let first = synthesis.suite.scenarios[&id].clone();
        assert_eq!(synthesis.refusals.len(), 0, "{:?}", synthesis.refusals);
        crate::synthesize::insert(
            &mut synthesis.suite,
            id.clone(),
            first.clone(),
            &mut synthesis.refusals,
        );
        assert_eq!(synthesis.suite.scenarios[&id], first);
        assert_eq!(synthesis.refusals.len(), 1);
        assert_eq!(
            synthesis.refusals[0].cause,
            crate::RefusalCause::DuplicateScenario
        );
        let original_message = synthesis.refusals[0].to_string();
        let input = finish_inventory(
            &ir,
            &[],
            Scope::System,
            Origins::Generated,
            (synthesis, &crate::synthesize::AdmittedSeeds::empty()),
        )
        .unwrap();
        let inventory = input.selected().coverage().unwrap();
        assert_eq!(inventory.counts.generated, 32);
        assert_eq!(inventory.counts.refused, 1);
        let refusal = &inventory.refused[0];
        assert_eq!(refusal.scenario.as_ref(), Some(&id));
        assert_eq!(refusal.code, "ESS-SYNTH-007");
        assert_eq!(refusal.message, original_message);
        assert_eq!(refusal.effect, Effect::CandidateNotEmitted);
        assert_eq!(
            refusal.retained,
            Some(Retained {
                origin: Origin::Generated,
                source: None
            })
        );
        assert_eq!(refusal.scope, RefusalScope::InScope);
        let selected = input.select(&[id]).unwrap();
        let run = crate::Runner::for_suite(selected.selected().suite())
            .run_admitted(selected.selected(), &crate::reference::Billing::new());
        let report = crate::CountReport::from_run(&run, selected.selected()).unwrap();
        assert_eq!(report.counts().passed, 1);
        assert_eq!(report.counts().total, 1);
        assert_eq!(report.execution_status(), crate::CountStatus::Passed);
        assert_eq!(
            report.conformance_status(),
            crate::CountStatus::Inconclusive
        );
        let json = report.to_canonical_json().unwrap();
        assert_eq!(
            crate::CountReport::from_json(&json, selected.selected()).unwrap(),
            report
        );
    }
}
