//! Generated Rust and Go behaviour for a command reading a row set (`docs/design/filtered-related-reads.md`;
//! beyond10x/ess#228, #299): generated storage enumerates no rows by a selector in this cut, so
//! such a command stays an obligation, and the plan names the construct that keeps it owed — the
//! row-set guard, or the read of the one row a selector selects — rather than generating a
//! behaviour that drops the guard or copies some row. A command of the same model that reads no
//! row set is generated as before.

use ess_compiler::ir::EssIr;
use ess_compiler::resolve::compile_locating;
use ess_compiler::source::SourceMap;
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use ess_synth::{CapabilityKind, SynthesisDisposition, SynthesisPlan};

const READS: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/filtered-related-reads.yaml");
const UNIQUE: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/unique-within-scope.yaml");

fn compile_text(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("well formed: {error}"));
    let specification = Specification::assemble([(Source::new("model.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("validates:\n{errors}"));
    let mut sources = SourceMap::new();
    sources.insert("model.yaml".to_owned(), text.to_owned());
    compile_locating(&specification, &sources, &["model.yaml".to_owned()])
        .unwrap_or_else(|diagnostics| panic!("resolves:\n{diagnostics}"))
}

/// Why the plan keeps `command` owed, or a panic where it does not.
fn owed(plan: &SynthesisPlan, command: &str) -> String {
    match plan.disposition_of(CapabilityKind::CommandBehavior, command) {
        Some(SynthesisDisposition::Obligation(obligation)) => obligation.reason.describes(),
        other => panic!("`{command}` stays an obligation, not {other:?}"),
    }
}

#[test]
fn a_row_set_command_stays_an_obligation_naming_the_row_set() {
    let reads = SynthesisPlan::of(&compile_text(READS));
    for (command, names) in [
        (
            "demo.jobs.Retry",
            "a guard over the rows a selector selects",
        ),
        (
            "demo.jobs.CheckLimit",
            "a guard over the rows a selector selects",
        ),
        (
            "demo.jobs.Close",
            "a guard over the rows a selector selects",
        ),
    ] {
        let why = owed(&reads, command);
        assert!(
            why.contains(names),
            "`{command}` is owed for {names}, not: {why}"
        );
    }
    let markdown = reads.to_markdown();
    assert!(
        markdown.contains("a guard over the rows a selector selects"),
        "{markdown}"
    );
    // The command that reads no row set is generated.
    assert_eq!(
        reads.disposition_of(CapabilityKind::CommandBehavior, "demo.jobs.Record"),
        Some(&SynthesisDisposition::Generated)
    );
    let unique = SynthesisPlan::of(&compile_text(UNIQUE));
    let why = owed(&unique, "demo.binding.BindIdentity");
    assert!(
        why.contains("a guard over the rows a selector selects"),
        "{why}"
    );
}

#[test]
fn a_filtered_read_alone_keeps_its_command_owed_by_name() {
    // `Retry` with its guards taken away: only the read of the selected row is left.
    let (head, tail) = READS.split_once("      - name: ambiguous").unwrap();
    let (_, rest) = tail.split_once("      - name: retried").unwrap();
    let plan = SynthesisPlan::of(&compile_text(&format!("{head}      - name: retried{rest}")));
    let why = owed(&plan, "demo.jobs.Retry");
    assert!(
        why.contains("a read of the one row a selector selects"),
        "the read is named: {why}"
    );
}

/// The smallest row-set guard: a refusal while any row of the entity carries the input's owner.
const OWNER_HOLDS_A_ROW: &str = "format: ess/38
system: demo
version: v1
domain: demo.items
types:
  - {name: demo.items.ItemId, kind: newtype, of: Uuid}
  - {name: demo.items.OwnerId, kind: newtype, of: Uuid}
entities:
  - name: demo.items.Item
    identity: {name: item_id, type: demo.items.ItemId}
    fields:
      - {name: owner_id, type: demo.items.OwnerId}
    lifecycle: {initial: Open, states: [Open], terminal: [Open], transitions: []}
actors:
  - {name: demo.items.Service, may: [demo.items.CreateItem]}
errors:
  - {name: demo.items.OwnerFull, summary: The owner already holds an item., fields: []}
commands:
  - name: demo.items.CreateItem
    input:
      - {name: owner_id, type: demo.items.OwnerId}
    outcomes:
      - name: owner-full
        when_related:
          entity: demo.items.Item
          where: owner_id == input.owner_id
          exists: true
        error: demo.items.OwnerFull
      - name: created
        creates: demo.items.Item
        instance: item_id
        sets: {owner_id: input.owner_id}
        emits: [demo.items.ItemCreated]
        payload:
          demo.items.ItemCreated: {item_id: {generated: true}, owner_id: input.owner_id}
events:
  - name: demo.items.ItemCreated
    fields:
      - {name: item_id, type: demo.items.ItemId}
      - {name: owner_id, type: demo.items.OwnerId}
components:
  - component: items-service
    owns: {domains: [demo.items]}
    accepts: {commands: [demo.items.CreateItem]}
    publishes: {events: [demo.items.ItemCreated]}
    reached_by: network
";

/// What an adopter asks of a row-set guard: the command generated and its served entry point
/// started. Fails today: generated storage enumerates no rows by a selector, so `determined.rs`
/// (`outcome`, the `ResolvedCondition::RelatedSet` arm) keeps the command owed, and the Rust and Go
/// behaviours have no row-set evaluation to emit.
#[test]
#[ignore = "diagnosed, not fixed: generated Rust and Go behaviours evaluate no row-set guard (determined.rs `outcome`, `ResolvedCondition::RelatedSet`); the guard's reads are being extended on another branch"]
fn a_row_set_guard_over_rows_an_input_selects_is_generated() {
    let plan = SynthesisPlan::of(&compile_text(OWNER_HOLDS_A_ROW));
    assert_eq!(
        plan.disposition_of(CapabilityKind::CommandBehavior, "demo.items.CreateItem"),
        Some(&SynthesisDisposition::Generated),
        "{}",
        plan.to_markdown()
    );
    assert_eq!(plan.counts().obligations, 0, "{}", plan.to_markdown());
}
