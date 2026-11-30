//! A row created inside a search is made once for every context that can change it, not once for
//! every search open around it.
//!
//! A chain of rows, each naming the one before it and a unit defined on a pool, arranges a unit
//! for every row it creates. Each unit's creation was kept under a key holding every search for a
//! row beside that was open on the thread, though a unit's creation sends no command those
//! searches are for and can cut none of them. Each row of the chain searched under its own open
//! searches, so the same unit was created again for every row above it, and a downstream model in
//! which such a creation became arrangeable grew past 12 GiB before it wrote a suite. The key now
//! holds only the open searches of a command the creation can send, and only the entities being
//! arranged that it can reach.
//!
//! Synthesis of the chain is held to a bound on the creations it makes, a work bound rather than a
//! clock.

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::synthesize::{created_rows_made, synthesize, Synthesis};
use ess_domain::{
    spec::{RawSpecFile, Specification},
    system::Source,
};

const MODEL: &str = include_str!("fixtures/a-chain-of-rows-on-units.yaml");

/// The creations the synthesis may make rather than answer from memory: 542 before, 344
/// with the key reading only what the creation can meet.
const BOUND: u64 = 440;

fn ir(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let spec = Specification::assemble([(Source::new("depot.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}\n{text}"));
    compile(&spec, &SourceMap::new()).unwrap_or_else(|error| panic!("{error:?}"))
}

fn ids(synthesis: &Synthesis) -> Vec<String> {
    synthesis
        .suite
        .scenarios
        .keys()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_unit_is_created_once_whatever_row_of_the_chain_needs_it() {
    let ir = ir(MODEL);
    let (synthesis, asked, made) = created_rows_made(|| synthesize(&ir));
    let ids = ids(&synthesis);
    for placed in ["Place1", "Place2", "Place4"] {
        assert!(
            ids.iter()
                .any(|id| id == &format!("demo.depot.{placed}/outcome/placed")),
            "{placed} places a row: {ids:#?}"
        );
    }
    eprintln!("creations asked {asked}, made {made}");
    assert!(
        made <= BOUND,
        "{made} of {asked} creations were made rather than answered from memory, more than {BOUND}"
    );
}
