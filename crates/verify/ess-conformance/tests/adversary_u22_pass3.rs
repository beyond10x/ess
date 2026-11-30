//! Adversary pass 3 on `story:a-first-match-chain-is-synthesized-within-a-work-bound`.
//!
//! Attacks what pass 2's fixes added: an atom the goal already decides joins no part
//! (`Directed::determined`), and guards that still share an input are searched once per value of
//! it (`Directed::cases`). Reachability is decided here by trying inputs through `flatten` and
//! `decide`, never by the search under test; an input counts as reaching a branch only where every
//! guard declared before it is decided `false` and its own `true`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ess_compiler::ir::{EssIr, ResolvedCommand};
use ess_compiler::source::SourceMap;
use ess_conformance::mutate;
use ess_conformance::synthesize::{synthesize, Synthesis};
use ess_conformance::witness::directed_steps;
use ess_conformance::{flatten, when, Decision};
use ess_domain::name::QualifiedName;
use ess_domain::spec::RawSpecFile;
use ess_domain::system::Source;
use ess_primitives::node::Node;
use ess_primitives::Number;

/// What one input may hold.
#[derive(Clone)]
enum Kind {
    Boolean,
    /// An enum type and its variants.
    Enum(&'static str, &'static [&'static str]),
    /// `demo.adv.Window`, a struct of two `Integer` members `a` and `b`, each tried at these values.
    Window(&'static [i64]),
}

struct Chain {
    inputs: Vec<(String, Kind)>,
    /// Refusals in declaration order: name and the YAML of its `when:`.
    refusals: Vec<(String, String)>,
}

fn model_text(chain: &Chain) -> String {
    let mut text =
        String::from("format: ess/19\nsystem: demo\nversion: v1\ndomain: demo.adv\ntypes:\n");
    let mut enums = BTreeSet::new();
    for (_, kind) in &chain.inputs {
        if let Kind::Enum(name, variants) = kind {
            if enums.insert(*name) {
                writeln!(
                    text,
                    "  - {{name: demo.adv.{name}, kind: enum, variants: [{}]}}",
                    variants.join(", ")
                )
                .unwrap();
            }
        }
    }
    if chain
        .inputs
        .iter()
        .any(|(_, kind)| matches!(kind, Kind::Window(_)))
    {
        text.push_str("  - name: demo.adv.Window\n    kind: struct\n    fields:\n      - {name: a, type: Integer}\n      - {name: b, type: Integer}\n");
    }
    text.push_str("entities:\n  - name: demo.adv.Request\n    identity: {name: request_id, type: Uuid}\n    fields:\n      - {name: note, type: Boolean}\n    lifecycle: {initial: Open, states: [Open], terminal: [Open]}\nevents:\n  - name: demo.adv.Submitted\n    fields: [{name: request_id, type: Uuid}]\nerrors:\n");
    for at in 0..chain.refusals.len() {
        writeln!(
            text,
            "  - {{name: demo.adv.Refused{at}, summary: Refused., fields: []}}"
        )
        .unwrap();
    }
    text.push_str("commands:\n  - name: demo.adv.Submit\n    input:\n");
    for (name, kind) in &chain.inputs {
        let type_ref = match kind {
            Kind::Boolean => "Boolean".to_owned(),
            Kind::Enum(type_name, _) => format!("demo.adv.{type_name}"),
            Kind::Window(_) => "demo.adv.Window".to_owned(),
        };
        writeln!(text, "      - {{name: {name}, type: {type_ref}}}").unwrap();
    }
    text.push_str("    outcomes:\n");
    for (at, (name, guard)) in chain.refusals.iter().enumerate() {
        writeln!(
            text,
            "      - name: {name}\n        when: {guard}\n        error: demo.adv.Refused{at}"
        )
        .unwrap();
    }
    text.push_str("      - name: created\n        creates: demo.adv.Request\n        instance: request_id\n        sets: {note: true}\n        emits: [demo.adv.Submitted]\n        payload:\n          demo.adv.Submitted: {request_id: {generated: true}}\n");
    text
}

fn model(chain: &Chain) -> EssIr {
    let text = model_text(chain);
    let raw = RawSpecFile::parse(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let mut texts = SourceMap::new();
    texts.insert("adv.yaml".to_owned(), text.clone());
    mutate::compile(vec![(Source::new("adv.yaml"), raw)], &texts).unwrap_or_else(|stillborn| {
        panic!(
            "the model compiles: {} {}\n{text}",
            stillborn.code, stillborn.cause
        )
    })
}

fn command(ir: &EssIr) -> &ResolvedCommand {
    ir.commands()
        .get(&QualifiedName::new("demo.adv.Submit").expect("a valid name"))
        .expect("the command is declared")
}

fn number(value: i64) -> Node {
    Node::Number(Number::from(value))
}

/// The constants the chain's literals compare `subject` with, each literal a quoted
/// `"<subject> <op> <constant>"`. Panics on a literal over `subject` with an operator outside
/// `ops`, so a literal form the reduction below does not know cannot pass it silently.
fn constants<'a>(chain: &'a Chain, subject: &str, ops: &[&str]) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    for (_, guard) in &chain.refusals {
        for literal in guard.split('"').skip(1).step_by(2) {
            let words: Vec<&str> = literal.split_whitespace().collect();
            if words.first() != Some(&subject) {
                continue;
            }
            assert!(
                words.len() == 3 && ops.contains(&words[1]),
                "a literal over `{subject}` the reduction does not know: {literal}"
            );
            found.insert(words[2]);
        }
    }
    found
}

/// Of `values`, one per class of values every literal over `subject` decides alike: a literal
/// compares it with a constant by `>`, `<=` or `!=`, so its truth is a function of the value's
/// order against each constant.
fn integer_classes(chain: &Chain, subject: &str, values: &[i64]) -> Vec<i64> {
    let bounds: Vec<i64> = constants(chain, subject, &[">", "<=", "!="])
        .into_iter()
        .map(|it| it.parse().expect("an integer constant"))
        .collect();
    let mut seen = BTreeSet::new();
    values
        .iter()
        .copied()
        .filter(|value| seen.insert(bounds.iter().map(|it| value.cmp(it)).collect::<Vec<_>>()))
        .collect()
}

/// The values input `name` of `kind` takes in the chain's space, up to values no literal tells
/// apart: every variant of an enum a literal names and one it names not (literals over an enum are
/// `==` and `!=` with a variant), and of each `Integer` member one value of each
/// [`integer_classes`]. Two inputs that differ only within a class decide every guard alike, so
/// they select the same branch: the branches reached are those of the whole space.
fn domain(chain: &Chain, name: &str, kind: &Kind) -> Vec<Node> {
    match kind {
        Kind::Boolean => vec![Node::Bool(false), Node::Bool(true)],
        Kind::Enum(_, variants) => {
            let named = constants(chain, name, &["==", "!="]);
            let mut unnamed = false;
            variants
                .iter()
                .filter(|v| named.contains(*v) || !std::mem::replace(&mut unnamed, true))
                .map(|v| Node::Text((*v).to_owned()))
                .collect()
        }
        Kind::Window(values) => {
            let mut pairs = Vec::new();
            for a in &integer_classes(chain, &format!("{name}.a"), values) {
                for b in &integer_classes(chain, &format!("{name}.b"), values) {
                    pairs.push(Node::Map(BTreeMap::from([
                        ("a".to_owned(), number(*a)),
                        ("b".to_owned(), number(*b)),
                    ])));
                }
            }
            pairs
        }
    }
}

/// The branch `input` selects where every guard before it is decided, `None` where an earlier
/// guard is unknown for it.
fn selected(ir: &EssIr, input: &BTreeMap<String, Node>) -> Option<String> {
    let command = command(ir);
    let facts = flatten(ir, command, input).ok()?;
    for outcome in &command.outcomes {
        let Some(guard) = when(outcome) else {
            return Some(outcome.name.to_string());
        };
        match facts.decide(guard) {
            Decision::Satisfied => return Some(outcome.name.to_string()),
            Decision::Refuted(_) => {}
            Decision::Unevaluable(_) => return None,
        }
    }
    Some("created".to_owned())
}

/// The positions in `chain.inputs` of the inputs `guard` reads: each input whose name is a word of
/// the guard's text. A guard names every input it reads, so its decision is a function of these.
fn read_by(chain: &Chain, guard: &str) -> Vec<usize> {
    let words: BTreeSet<&str> = guard
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    (0..chain.inputs.len())
        .filter(|at| words.contains(chain.inputs[*at].0.as_str()))
        .collect()
}

/// The input that takes, of each input of `chain`, the value at its position in `at`.
fn input_at(chain: &Chain, domains: &[Vec<Node>], at: &[usize]) -> BTreeMap<String, Node> {
    chain
        .inputs
        .iter()
        .zip(domains)
        .zip(at)
        .map(|(((name, _), values), at)| (name.clone(), values[*at].clone()))
        .collect()
}

/// Moves `at` to the next combination of values of the inputs at `positions`, the last fastest;
/// `false` after the last combination, with those positions back at the first value.
fn advance(at: &mut [usize], positions: &[usize], domains: &[Vec<Node>]) -> bool {
    for &position in positions.iter().rev() {
        at[position] += 1;
        if at[position] < domains[position].len() {
            return true;
        }
        at[position] = 0;
    }
    false
}

/// Where the combination `at` of the inputs at `positions` stands in the order [`advance`] walks.
fn index(at: &[usize], positions: &[usize], domains: &[Vec<Node>]) -> usize {
    positions.iter().fold(0, |index, &position| {
        index * domains[position].len() + at[position]
    })
}

/// Every branch some input of the chain's space ([`domain`]) selects, as [`selected`] decides it,
/// each with the first input in the space's order that selects it. Each guard is decided once per
/// combination of the values of the inputs it reads ([`read_by`]), every other input at its first
/// value, and the space is walked over those decisions rather than flattening and deciding every
/// input (on 2026-11-29 the same branches as flattening all 32,000 inputs of the whole space,
/// for each of seeds 0 to 23).
fn reachable(ir: &EssIr, chain: &Chain) -> BTreeMap<String, BTreeMap<String, Node>> {
    let command = command(ir);
    let domains: Vec<Vec<Node>> = chain
        .inputs
        .iter()
        .map(|(name, kind)| domain(chain, name, kind))
        .collect();
    let mut at = vec![0; domains.len()];
    let mut tables = Vec::new();
    for ((name, text), outcome) in chain.refusals.iter().zip(&command.outcomes) {
        assert_eq!(
            outcome.name.to_string(),
            *name,
            "outcomes in declaration order"
        );
        let guard = when(outcome).expect("a refusal is guarded");
        let reads = read_by(chain, text);
        let mut decided = Vec::new();
        loop {
            let facts = flatten(ir, command, &input_at(chain, &domains, &at))
                .expect("an input of the declared types");
            decided.push(match facts.decide(guard) {
                Decision::Satisfied => Some(true),
                Decision::Refuted(_) => Some(false),
                Decision::Unevaluable(_) => None,
            });
            if !advance(&mut at, &reads, &domains) {
                break;
            }
        }
        tables.push((outcome.name.to_string(), reads, decided));
    }
    assert_eq!(
        command.outcomes.len(),
        tables.len() + 1,
        "every outcome but `created` is a refusal of the chain"
    );
    let every: Vec<usize> = (0..domains.len()).collect();
    let mut reached = BTreeMap::new();
    loop {
        let mut chosen = Some("created");
        for (name, reads, decided) in &tables {
            match decided[index(&at, reads, &domains)] {
                Some(true) => {
                    chosen = Some(name.as_str());
                    break;
                }
                Some(false) => {}
                None => {
                    chosen = None;
                    break;
                }
            }
        }
        if let Some(name) = chosen {
            reached
                .entry(name.to_owned())
                .or_insert_with(|| input_at(chain, &domains, &at));
        }
        if !advance(&mut at, &every, &domains) {
            break;
        }
    }
    reached
}

/// Of `reached`, the branches with no scenario, each with a witness and what it was refused as.
fn missing_of(
    reached: &BTreeMap<String, BTreeMap<String, Node>>,
    synthesis: &Synthesis,
) -> Vec<(String, String, Vec<String>)> {
    let mut missing = Vec::new();
    for (name, witness) in reached {
        let id = format!("demo.adv.Submit/outcome/{name}");
        let present = synthesis
            .suite
            .scenarios
            .keys()
            .any(|key| key.to_string() == id);
        if !present {
            let refused = synthesis
                .refusals
                .iter()
                .filter(|refusal| {
                    refusal
                        .scenario
                        .as_ref()
                        .is_some_and(|s| s.to_string() == id)
                })
                .map(|refusal| refusal.cause.to_string())
                .collect();
            missing.push((name.clone(), format!("{witness:?}"), refused));
        }
    }
    missing
}

/// splitmix64, so the chains below are the same on every host.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("fits")
    }
}

const SMALL: &[&str] = &[
    "V0", "V1", "V2", "V3", "V4", "V5", "V6", "V7", "V8", "V9", "V10", "V11", "V12", "V13", "V14",
    "V15", "V16", "V17", "V18", "V19",
];
const NUMBERS: &[i64] = &[-1, 0, 1, 2, 3, 4, 5, 6, 7, 8];

/// Four Booleans, a twenty-variant enum `e` and a struct `w` of two `Integer`s `a` and `b`.
fn wide_inputs() -> Vec<(String, Kind)> {
    vec![
        ("b1".to_owned(), Kind::Boolean),
        ("b2".to_owned(), Kind::Boolean),
        ("b3".to_owned(), Kind::Boolean),
        ("b4".to_owned(), Kind::Boolean),
        ("e".to_owned(), Kind::Enum("Small", SMALL)),
        ("w".to_owned(), Kind::Window(NUMBERS)),
    ]
}

/// A literal over input `input` of [`wide_inputs`]; the shared inputs (`e`, `a`, `b`) are read with
/// a literal of their own each time, so the guards sharing them have many cases between them.
fn wide_literal(random: &mut Seeded, input: usize) -> String {
    let plain = match input {
        0..=3 => format!("\"b{} == {}\"", input + 1, random.below(2) == 1),
        4 => match random.below(2) {
            0 => format!("\"e != {}\"", SMALL[random.below(SMALL.len())]),
            _ => format!("\"e == {}\"", SMALL[random.below(SMALL.len())]),
        },
        5 => match random.below(3) {
            0 => format!("\"w.a > {}\"", random.below(8)),
            1 => format!("\"w.a <= {}\"", random.below(8)),
            _ => format!("\"w.a != {}\"", random.below(8)),
        },
        _ => match random.below(3) {
            0 => format!("\"w.b <= {}\"", random.below(8)),
            1 => format!("\"w.b > {}\"", random.below(8)),
            _ => format!("\"w.b != {}\"", random.below(8)),
        },
    };
    if random.below(6) == 0 {
        format!("{{not: {plain}}}")
    } else {
        plain
    }
}

fn wide_guard(random: &mut Seeded) -> String {
    let size = 2 + random.below(3);
    let mut picked: Vec<usize> = Vec::new();
    // Most guards read a shared input.
    if random.below(4) != 0 {
        picked.push(4 + random.below(3));
    }
    while picked.len() < size {
        let input = random.below(7);
        if !picked.contains(&input) {
            picked.push(input);
        }
    }
    let children: Vec<String> = picked
        .iter()
        .map(|input| wide_literal(random, *input))
        .collect();
    format!("{{all: [{}]}}", children.join(", "))
}

fn wide_chain(seed: u64, length: usize) -> Chain {
    let mut random = Seeded(seed);
    Chain {
        inputs: wide_inputs(),
        refusals: (0..length)
            .map(|at| (format!("refuse-{at}"), wide_guard(&mut random)))
            .collect(),
    }
}

/// Attack on `cases` and `determined` where the shared inputs have more values than a case split
/// takes: a twenty-variant enum and two `Integer` members, each read with a literal of its own by
/// most guards. Every branch some input reaches has its scenario, for every chain of `seeds`.
fn wide_sweep(seeds: std::ops::Range<u64>) {
    let mut failures = Vec::new();
    for seed in seeds {
        let chain = wide_chain(seed, 16);
        let ir = model(&chain);
        let reached = reachable(&ir, &chain);
        let started = std::time::Instant::now();
        let (synthesis, steps) = directed_steps(|| synthesize(&ir));
        let took = started.elapsed();
        eprintln!("seed {seed}: {steps} steps, {took:?}");
        let missing = missing_of(&reached, &synthesis);
        if !missing.is_empty() {
            failures.push((seed, steps, missing, model_text(&chain)));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failing seeds; seed, steps, missing, model: {failures:#?}",
        failures.len()
    );
}

/// The seeds of the wide sweep: the step's twin and the slow lane's slices together.
const WIDE_SEEDS: std::ops::Range<u64> = 0..24;

/// Seeds swept of the wide chains by the short twin: 6 to 18 s of synthesis per seed on the build
/// node under load.
const STEP_SEEDS_WIDE: u64 = 1;

/// The slow lane's slices of the wide sweep after the twin's seeds, one test each, so no test
/// runs past the 60 s bound. [`the_wide_sweep_covers_every_seed_once`] holds the partition.
const WIDE_SLICES: [std::ops::Range<u64>; 8] =
    [1..4, 4..7, 7..10, 10..13, 13..16, 16..19, 19..22, 22..24];

/// The first seeds of the wide sweep, the same assertions as its slices.
#[test]
fn the_first_seeds_of_the_wide_chains_have_their_scenario_in_the_step() {
    let first = WIDE_SEEDS.start;
    wide_sweep(first..first + STEP_SEEDS_WIDE);
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_1() {
    wide_sweep(WIDE_SLICES[0].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_2() {
    wide_sweep(WIDE_SLICES[1].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_3() {
    wide_sweep(WIDE_SLICES[2].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_4() {
    wide_sweep(WIDE_SLICES[3].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_5() {
    wide_sweep(WIDE_SLICES[4].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_6() {
    wide_sweep(WIDE_SLICES[5].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_7() {
    wide_sweep(WIDE_SLICES[6].clone());
}

#[test]
#[ignore = "slow lane: synthesis sweep: sweeps seeded chains over wide shared inputs"]
fn every_reachable_branch_of_seeded_chains_over_wide_shared_inputs_has_its_scenario_slice_8() {
    wide_sweep(WIDE_SLICES[7].clone());
}

/// The short twin and the slow lane's slices of the wide sweep cover its seeds in order, each seed
/// once.
#[test]
fn the_wide_sweep_covers_every_seed_once() {
    let twin = WIDE_SEEDS.start..WIDE_SEEDS.start + STEP_SEEDS_WIDE;
    let mut next = WIDE_SEEDS.start;
    for range in std::iter::once(&twin).chain(&WIDE_SLICES) {
        assert_eq!(range.start, next, "{range:?} starts away from {next}");
        assert!(range.end > range.start, "{range:?} is empty");
        next = range.end;
    }
    assert_eq!(next, WIDE_SEEDS.end, "the slices end at {next}");
}

/// Determinism: the same wide chain synthesized twice on one thread and once on another gives the
/// same suite bytes and the same refusals.
#[test]
fn a_wide_chain_synthesizes_the_same_suite_every_time() {
    let chain = wide_chain(5, 14);
    let ir = model(&chain);
    let render = |synthesis: &Synthesis| {
        (
            serde_json::to_string(&synthesis.suite).expect("serializes"),
            synthesis
                .refusals
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
        )
    };
    let first = render(&synthesize(&ir));
    let second = render(&synthesize(&ir));
    let third = std::thread::scope(|scope| {
        scope
            .spawn(|| render(&synthesize(&ir)))
            .join()
            .expect("the thread finishes")
    });
    assert_eq!(first, second);
    assert_eq!(first, third);
}

/// The unit's own `shared_input_model` shape (four cores over `c1`, `c2` and `s`, six decoys, a
/// wrong-first guard, then the target `t == true and m == false`), where every guard but the target
/// also reads an enum `k` through `{any: [k == V0, ...]}` over all of its variants. That glue is
/// true for every `k`, so the target is reached by `t` and `s` true and everything else false.
fn every_variant_glue_chain(variants: usize) -> Chain {
    let (big, _) = SMALL.split_at(variants);
    let glue = big
        .iter()
        .map(|v| format!("\"k == {v}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let glue = format!("{{any: [{glue}]}}");
    let mut inputs = Vec::new();
    for i in 1..=6 {
        inputs.push((format!("d{i}"), Kind::Boolean));
        inputs.push((format!("x{i}"), Kind::Boolean));
    }
    for name in ["c1", "c2", "s", "z", "t", "m"] {
        inputs.push((name.to_owned(), Kind::Boolean));
    }
    inputs.push(("k".to_owned(), Kind::Enum("Big", big)));
    let not = |atom: &str| format!("{{not: \"{atom} == true\"}}");
    let is = |atom: &str| format!("\"{atom} == true\"");
    let mut refusals = Vec::new();
    for (at, (c1, c2)) in [
        (not("c1"), not("c2")),
        (not("c1"), is("c2")),
        (is("c1"), not("c2")),
        (is("c1"), is("c2")),
    ]
    .into_iter()
    .enumerate()
    {
        refusals.push((
            format!("core-{at}"),
            format!("{{all: [{c1}, {c2}, {}, {glue}]}}", not("s")),
        ));
    }
    for i in 1..=6 {
        refusals.push((
            format!("decoy-{i}"),
            format!("{{all: [\"d{i} == true\", \"x{i} == true\", {glue}]}}"),
        ));
    }
    refusals.push((
        "wrong-first".to_owned(),
        format!("{{all: [\"s == true\", \"z == true\", {glue}]}}"),
    ));
    refusals.push((
        "target".to_owned(),
        "{all: [\"t == true\", \"m == false\"]}".to_owned(),
    ));
    Chain { inputs, refusals }
}

/// `cases` takes a shared input only when it has between two and sixteen cases. With sixteen
/// variants the target and `created` both get their scenario, although every guard but the target
/// reads `k`: the witness below reaches the target and all-false-but-`s` reaches `created`. With
/// seventeen the split is refused, every guard joins one group over `k`, and the search gives both
/// up at its 1024-step bound. 0.68.0 refuses the same two branches there (not a regression; the
/// unit's mechanism stops at a cliff), and 0.69.0 keeps that as a known limit: at seventeen both
/// are refused, each refusal naming the bound, so an adopter is not sent to rewrite a guard some
/// input meets. That half synthesizes the same chain until the bound cuts it short and is held in
/// the slow lane by `adversary_u22_pass1.rs` (`a_refusal_the_step_bound_cut_short_names_the_bound`).
#[test]
fn guards_sharing_an_enum_of_sixteen_variants_have_their_scenarios() {
    let chain = every_variant_glue_chain(16);
    let ir = model(&chain);
    let mut target = BTreeMap::new();
    let mut created = BTreeMap::new();
    for (name, kind) in &chain.inputs {
        let value = match kind {
            Kind::Enum(..) => Node::Text("V0".to_owned()),
            _ => Node::Bool(name == "t" || name == "s"),
        };
        target.insert(name.clone(), value.clone());
        created.insert(
            name.clone(),
            match kind {
                Kind::Enum(..) => value,
                _ => Node::Bool(name == "s"),
            },
        );
    }
    assert_eq!(selected(&ir, &target).as_deref(), Some("target"));
    assert_eq!(selected(&ir, &created).as_deref(), Some("created"));
    let reached = BTreeMap::from([
        ("target".to_owned(), target),
        ("created".to_owned(), created),
    ]);
    let (synthesis, steps) = directed_steps(|| synthesize(&ir));
    let missing = missing_of(&reached, &synthesis);
    assert!(
        missing.is_empty(),
        "at sixteen variants, after {steps} steps: {missing:#?}"
    );
}
