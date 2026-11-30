//! A related row is searched for only with the inputs no input-guarded refusal answers first.
//!
//! A creating branch guarded by a refusal over its input alone — the caller's scope compared with
//! the scope sent — and by refusals over a related row is arranged by searching the related row's
//! rows, each tried with every candidate input. A candidate the input refusal claims selects that
//! refusal on every row, whatever the row holds, yet each row decided it again through every
//! branch the command declares, and kept each decision for the rest of the synthesis. A
//! downstream model in which such a creating branch became arrangeable decided most of 3,680
//! inputs per related-row search this way, once for every row it created, and grew past 12 GiB
//! before it wrote a suite.
//! Synthesis of a creator whose row several commands need is held to a bound on the related rows
//! and inputs it decides, a work bound rather than a clock.

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_conformance::synthesize::{related_selections_tried, synthesize, Synthesis};
use ess_domain::{
    spec::{RawSpecFile, Specification},
    system::Source,
};

const MODEL: &str = include_str!("fixtures/units-on-pools-in-the-callers-scope.yaml");

/// The related rows and inputs the synthesis may decide for the branch they select: 8,448 when an
/// input the scope refusal claims is decided once, 15,578 when every row decides it again.
const BOUND: u64 = 10_000;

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
fn a_related_row_is_decided_only_for_inputs_no_input_refusal_claims() {
    let ir = ir(MODEL);
    let (synthesis, decided) = related_selections_tried(|| synthesize(&ir));
    let ids = ids(&synthesis);
    for placed in ["Place1", "Place2", "Place3"] {
        assert!(
            ids.iter()
                .any(|id| id == &format!("demo.depot.{placed}/outcome/placed")),
            "{placed} arranges a unit: {ids:#?}"
        );
    }
    assert!(
        decided <= BOUND,
        "related rows and inputs were decided {decided} times for the branch they select, more \
         than {BOUND}"
    );
}
