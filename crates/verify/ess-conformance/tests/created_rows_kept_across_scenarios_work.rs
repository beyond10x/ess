//! The row a creating branch makes is made once per synthesis and context, not once per scenario
//! or once per synthesis of a caller reading.
//!
//! Every scenario marks its own branch as the one under test, and a search reads that mark only
//! for the `Optional` inputs the branch copies (`docs/design/unread-optional-inputs.md`). The
//! memories of synthesis keyed on the whole mark, so the first row every scenario creates was
//! created again for each scenario, though no branch of these models copies an `Optional` input
//! and the mark changes nothing any search decides.
//!
//! A model whose actors carry attributes is read once per caller assignment, and a reading is
//! synthesized whole and again for each command focused on. What the stored-row searches made was
//! kept from one synthesis of a reading to the next; the rows created and the branches prepared
//! were dropped with each synthesis and made again by the next.
//!
//! On a downstream specification of 782 scenarios, 187,725 rows were created, of 51,091 distinct
//! creations. The synthesis of each model here keeps its suite, made from memory and made afresh,
//! and the rows it makes are held to a bound, a work bound rather than a clock.

use std::num::NonZeroUsize;

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::synthesize::{
    created_rows_made, created_rows_unkept, synthesize, with_jobs, Synthesis,
};
use ess_domain::{
    spec::{RawSpecFile, Specification},
    system::Source,
};

/// The shelves, with the store a shelf belongs to sent as an input, or taken from the caller that
/// mounts it and compared with the caller that retires it.
const MODEL: &str = r"format: ess/37
system: demo
version: v1
domain: demo.shelf
summary: Shelves mounted in a store, labelled, locked and retired.
types:
  - {name: demo.shelf.ShelfId, kind: newtype, of: Uuid}
  - {name: demo.shelf.StoreId, kind: newtype, of: String}
  - {name: demo.shelf.Width, kind: enum, variants: [Narrow, Wide]}
entities:
  - name: demo.shelf.Shelf
    identity: {name: shelf_id, type: demo.shelf.ShelfId}
    fields:
      - {name: label, type: String}
      - {name: width, type: demo.shelf.Width}
      - {name: store, type: demo.shelf.StoreId}
    lifecycle:
      initial: Open
      states: [Open, Locked, Retired]
      terminal: [Retired]
      transitions:
        - {name: lock, from: [Open], to: Locked}
        - {name: unlock, from: [Locked], to: Open}
        - {name: retire, from: [Open, Locked], to: Retired}
errors:
  - {name: demo.shelf.Narrow, summary: The shelf is too narrow., fields: []}
  - {name: demo.shelf.Foreign, summary: The shelf belongs to another store., fields: []}
events:
  - name: demo.shelf.Mounted
    fields: [{name: shelf_id, type: demo.shelf.ShelfId}]
  - name: demo.shelf.Changed
    fields: [{name: shelf_id, type: demo.shelf.ShelfId}]
actors:
  - name: demo.shelf.Clerk
ATTRIBUTES    may: [demo.shelf.Mount, demo.shelf.Relabel, demo.shelf.Lock, demo.shelf.Unlock, demo.shelf.Retire]
commands:
  - name: demo.shelf.Mount
    input:
      - {name: label, type: String}
      - {name: width, type: demo.shelf.Width}
STORE_INPUT    outcomes:
      - name: mounted
        creates: demo.shelf.Shelf
        instance: shelf_id
        sets: {label: input.label, width: input.width, store: STORE}
        emits: [demo.shelf.Mounted]
        payload: {demo.shelf.Mounted: {shelf_id: {generated: true}}}
  - name: demo.shelf.Relabel
    input:
      - {name: shelf_id, type: demo.shelf.ShelfId}
      - {name: label, type: String}
    outcomes:
      - name: too-narrow
        when_subject: {predicate: width == Narrow}
        error: demo.shelf.Narrow
      - name: relabelled
        updates: demo.shelf.Shelf
        instance: shelf_id
        sets: {label: input.label}
        emits: [demo.shelf.Changed]
        payload: {demo.shelf.Changed: {shelf_id: input.shelf_id}}
  - name: demo.shelf.Lock
    input:
      - {name: shelf_id, type: demo.shelf.ShelfId}
    outcomes:
      - name: locked
        moves: demo.shelf.Shelf.lock
        instance: shelf_id
        emits: [demo.shelf.Changed]
        payload: {demo.shelf.Changed: {shelf_id: input.shelf_id}}
  - name: demo.shelf.Unlock
    input:
      - {name: shelf_id, type: demo.shelf.ShelfId}
    outcomes:
      - name: unlocked
        moves: demo.shelf.Shelf.unlock
        instance: shelf_id
        emits: [demo.shelf.Changed]
        payload: {demo.shelf.Changed: {shelf_id: input.shelf_id}}
  - name: demo.shelf.Retire
    input:
      - {name: shelf_id, type: demo.shelf.ShelfId}
STORE_INPUT    outcomes:
      - name: foreign
        when_subject: {predicate: store != OWN}
        error: demo.shelf.Foreign
      - name: retired
        moves: demo.shelf.Shelf.retire
        instance: shelf_id
        emits: [demo.shelf.Changed]
        payload: {demo.shelf.Changed: {shelf_id: input.shelf_id}}
";

fn model(caller: bool) -> String {
    let attribute = "    attributes:\n      - {name: store, type: demo.shelf.StoreId}\n";
    let input = "      - {name: store, type: demo.shelf.StoreId}\n";
    if caller {
        MODEL
            .replace("ATTRIBUTES", attribute)
            .replace("STORE_INPUT", "")
            .replace("STORE", "{caller: store}")
            .replace("OWN", "caller.store")
    } else {
        MODEL
            .replace("ATTRIBUTES", "")
            .replace("STORE_INPUT", input)
            .replace("STORE", "input.store")
            .replace("OWN", "input.store")
    }
}

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("shelf.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}\n{text}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

fn bytes(synthesis: &Synthesis) -> String {
    serde_json::to_string(&synthesis.suite).expect("the suite serializes")
}

/// Every scenario of both models, the same with and without the attributes.
const IDS: [&str; 15] = [
    "demo.shelf.Lock/outcome/locked",
    "demo.shelf.Mount/outcome/mounted",
    "demo.shelf.Relabel/outcome/relabelled",
    "demo.shelf.Relabel/outcome/too-narrow",
    "demo.shelf.Retire/outcome/foreign",
    "demo.shelf.Retire/outcome/retired",
    "demo.shelf.Shelf/state/Locked/refuses/demo.shelf.Lock",
    "demo.shelf.Shelf/state/Open/refuses/demo.shelf.Unlock",
    "demo.shelf.Shelf/state/Retired/refuses/demo.shelf.Lock",
    "demo.shelf.Shelf/state/Retired/refuses/demo.shelf.Retire",
    "demo.shelf.Shelf/state/Retired/refuses/demo.shelf.Unlock",
    "demo.shelf.Shelf/transition/lock/by/demo.shelf.Lock/locked",
    "demo.shelf.Shelf/transition/retire/by/demo.shelf.Retire/retired",
    "demo.shelf.Shelf/transition/unlock/by/demo.shelf.Unlock/unlocked",
    "demo.shelf.Unlock/outcome/unlocked",
];

/// Synthesizes the model on one thread from memory and with every row made afresh, requires both
/// suites to be equal and to hold [`IDS`], and answers how many rows were asked for and made.
fn made(caller: bool) -> (u64, u64) {
    let ir = ir(&model(caller));
    let one = NonZeroUsize::new(1).expect("one");
    let (kept, asked, made) = created_rows_made(|| with_jobs(one, || synthesize(&ir)));
    let unkept = created_rows_unkept(|| with_jobs(one, || synthesize(&ir)));
    assert_eq!(bytes(&kept), bytes(&unkept), "the suite bytes");
    assert_eq!(kept, unkept, "the suite, refusals and notes");
    let ids: Vec<String> = kept
        .suite
        .scenarios
        .keys()
        .map(ToString::to_string)
        .collect();
    assert_eq!(ids, IDS, "the scenarios");
    eprintln!("{asked} rows of creating branches asked for, {made} made");
    (asked, made)
}

/// 12 rows were made of 18 asked for while the keys held the branch under test whole; 7 are made
/// once only the copied `Optional` inputs of that branch are a part of them.
#[test]
fn rows_are_made_once_whichever_branch_is_under_test() {
    let (asked, made) = made(false);
    assert!(made <= 7, "{made} rows of {asked} asked for were made");
}

/// 60 rows were made of 92 asked for while each synthesis of a reading dropped the rows the one
/// before made; 20 are made once they are kept with the reading.
#[test]
fn rows_are_made_once_across_the_syntheses_of_a_caller_reading() {
    let (asked, made) = made(true);
    assert!(made <= 20, "{made} rows of {asked} asked for were made");
}
