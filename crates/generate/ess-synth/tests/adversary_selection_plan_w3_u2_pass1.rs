//! Adversary pass 1 against wave 3 unit U2 of `epic:one-selection-plan`
//! (`story:generated-behaviour-reads-selection-plan`): the Rust and Go emitters writing their `if`
//! blocks in `PrecedencePlan` order.
//!
//! The story's acceptance rests byte identity on the slow per-model probes
//! (`adversary_e_u2_bytes`, `adversary_e_u6_bytes`): every repository YAML model whose first line
//! is `format: ess/<n>`, as written and relabelled `ess/22`, hashed base against unit. The unit
//! reports 309 of 309 lines identical. That comparison is evidence only for a reorder some probe
//! model can see.
//!
//! These cases take that probe's model set and reorder two phases with the wave-2 seam
//! (`with_phase_order`, the one override every "phases exchanged" test uses), which is exactly the
//! reorder a defect in either emitter or in the plan would make. A swap is a real reorder when a
//! model that validates and that the target generates changes its generated behaviour under it:
//! each case first shows that on an inline witness, then asks whether any probe model changes too.
//! Where none does, an identical probe listing says nothing about that reorder.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ess_compiler::ir::EssIr;
use ess_compiler::resolve::compile;
use ess_compiler::source::SourceMap;
use ess_domain::command::precedence::{with_phase_order, Phase};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use ess_synth::{synthesize_for, Target};

/// One witness model (`ess/22`): every command validates and the Rust and Go targets generate it.
///
/// * `RushOrder`: a related row the input names, an input refusal, a present-related refusal
///   ordered by `wrong_state:` (beyond10x/ess#282), an accepting `when:` and a default.
/// * `CompleteTask`: a stored reference (beyond10x/ess#304), an input refusal, its refusals, an
///   accepting `when:` and a default.
/// * `PlaceDirect`: `existing_instance:` on a command that only creates, an input refusal, an
///   accepting creation and a default.
/// * `NoteOrder`: an input refusal, a held-state refusal, an accepting `when:` and a default.
const WITNESS: &str = r#"format: ess/22
system: kept
version: v1
domain: kept.shop
types:
  - {name: kept.shop.ShopId, kind: newtype, of: Uuid}
  - {name: kept.shop.OrderId, kind: newtype, of: Uuid}
entities:
  - name: kept.shop.Shop
    identity: {name: shop_id, type: kept.shop.ShopId}
    fields:
      - {name: region, type: String}
    lifecycle: {initial: Open, states: [Open], terminal: [Open], transitions: []}
  - name: kept.shop.Order
    identity: {name: order_id, type: kept.shop.OrderId}
    fields:
      - {name: quantity, type: Integer}
      - {name: blocked_by, type: Optional<kept.shop.OrderId>}
    lifecycle:
      initial: Placed
      states: [Placed, Shipped]
      terminal: [Shipped]
      transitions:
        - {name: ship, from: [Placed], to: Shipped}
events:
  - name: kept.shop.ShopOpened
    fields: [{name: shop_id, type: kept.shop.ShopId}]
  - name: kept.shop.OrderPlaced
    fields: [{name: order_id, type: kept.shop.OrderId}]
  - name: kept.shop.OrderShipped
    fields: [{name: order_id, type: kept.shop.OrderId}]
errors:
  - name: kept.shop.NoShop
  - name: kept.shop.Refused
  - name: kept.shop.Conflict
  - name: kept.shop.Blocked
  - name: kept.shop.BlockerMissing
actors:
  - name: kept.shop.Clerk
    may: [kept.shop.OpenShop, kept.shop.RushOrder, kept.shop.CompleteTask, kept.shop.PlaceDirect, kept.shop.NoteOrder]
commands:
  - name: kept.shop.OpenShop
    input: [{name: region, type: String}]
    outcomes:
      - name: opened
        creates: kept.shop.Shop
        instance: shop_id
        sets: {region: input.region}
        emits: [kept.shop.ShopOpened]
        payload:
          kept.shop.ShopOpened: {shop_id: {generated: true}}
  - name: kept.shop.RushOrder
    input:
      - {name: order_id, type: kept.shop.OrderId}
      - {name: shop_id, type: kept.shop.ShopId}
      - {name: quantity, type: Integer}
    outcomes:
      - {name: invalid-quantity, when: 'quantity < 0', error: kept.shop.Refused}
      - name: no-shop
        when_related: {via: input.shop_id, exists: false}
        error: kept.shop.NoShop
      - name: wrong-region
        when_related: {via: input.shop_id, predicate: 'region != "EU"'}
        error: kept.shop.Refused
      - name: rushed
        when: 'quantity > 5'
        moves: kept.shop.Order.ship
        instance: order_id
        emits: [kept.shop.OrderShipped]
        payload:
          kept.shop.OrderShipped: {order_id: input.order_id}
      - name: shipped
        moves: kept.shop.Order.ship
        instance: order_id
        emits: [kept.shop.OrderShipped]
        payload:
          kept.shop.OrderShipped: {order_id: input.order_id}
      - {name: already-shipped, wrong_state: true, error: kept.shop.Conflict}
  - name: kept.shop.CompleteTask
    input:
      - {name: order_id, type: kept.shop.OrderId}
      - {name: quantity, type: Integer}
    outcomes:
      - {name: invalid-quantity, when: 'quantity < 0', error: kept.shop.Refused}
      - name: blocker-missing
        when_related: {via: blocked_by, exists: false}
        error: kept.shop.BlockerMissing
      - name: blocked
        when_related: {via: blocked_by, predicate: state != Shipped}
        error: kept.shop.Blocked
      - name: rushed
        when: 'quantity > 5'
        moves: kept.shop.Order.ship
        instance: order_id
        emits: [kept.shop.OrderShipped]
        payload:
          kept.shop.OrderShipped: {order_id: input.order_id}
      - name: shipped
        moves: kept.shop.Order.ship
        instance: order_id
        emits: [kept.shop.OrderShipped]
        payload:
          kept.shop.OrderShipped: {order_id: input.order_id}
      - {name: already-shipped, wrong_state: true, error: kept.shop.Conflict}
  - name: kept.shop.PlaceDirect
    input:
      - {name: order_id, type: kept.shop.OrderId}
      - {name: quantity, type: Integer}
    outcomes:
      - {name: invalid-quantity, when: 'quantity < 0', error: kept.shop.Refused}
      - name: bulk
        when: 'quantity > 5'
        creates: kept.shop.Order
        instance: order_id
        sets: {quantity: input.quantity}
        emits: [kept.shop.OrderPlaced]
        payload:
          kept.shop.OrderPlaced: {order_id: input.order_id}
      - name: placed
        creates: kept.shop.Order
        instance: order_id
        sets: {quantity: input.quantity}
        emits: [kept.shop.OrderPlaced]
        payload:
          kept.shop.OrderPlaced: {order_id: input.order_id}
      - {name: already-placed, existing_instance: true, error: kept.shop.Conflict}
  - name: kept.shop.NoteOrder
    input:
      - {name: order_id, type: kept.shop.OrderId}
      - {name: quantity, type: Integer}
    outcomes:
      - {name: invalid-quantity, when: 'quantity < 0', error: kept.shop.Refused}
      - name: shipped-already
        when_subject_state: Shipped
        error: kept.shop.Conflict
      - name: bulk
        when: 'quantity > 5'
        updates: kept.shop.Order
        instance: order_id
        sets: {quantity: input.quantity}
        emits: [kept.shop.OrderPlaced]
        payload:
          kept.shop.OrderPlaced: {order_id: input.order_id}
      - name: noted
        updates: kept.shop.Order
        instance: order_id
        sets: {quantity: input.quantity}
        emits: [kept.shop.OrderPlaced]
        payload:
          kept.shop.OrderPlaced: {order_id: input.order_id}
      - {name: no-such-order, unknown_instance: true, error: kept.shop.Conflict}
components:
  - component: shop
    reached_by: network
    owns: {domains: [kept.shop]}
    accepts: {commands: [kept.shop.OpenShop, kept.shop.RushOrder, kept.shop.CompleteTask, kept.shop.PlaceDirect, kept.shop.NoteOrder]}
    publishes: {events: [kept.shop.ShopOpened, kept.shop.OrderPlaced, kept.shop.OrderShipped]}
"#;

/// The witness commands, each of which the Rust and the Go targets must generate.
const WITNESS_COMMANDS: [&str; 4] = [
    "kept.shop.RushOrder",
    "kept.shop.CompleteTask",
    "kept.shop.PlaceDirect",
    "kept.shop.NoteOrder",
];

/// `Phase::PRECEDENCE` with `first` and `second` exchanged.
fn swapped(first: Phase, second: Phase) -> [Phase; 8] {
    let mut order = Phase::PRECEDENCE;
    let at = |phase| order.iter().position(|held| *held == phase).unwrap();
    let (i, j) = (at(first), at(second));
    order.swap(i, j);
    order
}

/// A YAML document, compiled; `None` where it does not parse, validate or compile.
fn compiled(text: &str) -> Option<EssIr> {
    let raw = RawSpecFile::parse(text).ok()?;
    let specification = Specification::assemble([(Source::new("model.yaml"), raw)]).ok()?;
    compile(&specification, &SourceMap::new()).ok()
}

/// Every generated behaviour artifact of `ir` in `target` (`behaviour.rs`, `behaviour.go`),
/// concatenated with its path; `None` where the target refuses the model or panics, or writes none.
fn behaviour(ir: &EssIr, target: Target) -> Option<String> {
    let suffix = match target {
        Target::Rust => "behaviour.rs",
        Target::Go => "behaviour.go",
        _ => unreachable!("Rust and Go only"),
    };
    let synthesis =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| synthesize_for(ir, target)))
            .ok()?
            .ok()?;
    let mut all = String::new();
    for (path, artifact) in &synthesis.artifacts {
        if path.ends_with(suffix) {
            all.push_str(path);
            all.push('\n');
            all.push_str(&artifact.contents);
        }
    }
    (!all.is_empty()).then_some(all)
}

fn walk(directory: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(name, "node_modules" | "target" | ".git" | ".engineering") {
            continue;
        }
        if path.is_dir() {
            walk(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "yaml")
        {
            found.push(path);
        }
    }
}

/// The byte probes' model set (`adversary_e_u2_bytes`, `adversary_e_u6_bytes`): every repository
/// YAML file whose first line is `format: ess/<n>`, as written and relabelled `ess/22`, kept where
/// it compiles and some target writes a generated behaviour for it.
fn probe_models() -> Vec<(String, EssIr)> {
    let root = root();
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut models = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        if !text.starts_with("format: ess/") {
            continue;
        }
        let name = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string();
        let mut variants = vec![(name.clone(), text.clone())];
        let header = text.lines().next().unwrap_or("");
        if header != "format: ess/22" {
            variants.push((
                format!("{name}@ess22"),
                text.replacen(header, "format: ess/22", 1),
            ));
        }
        for (name, text) in variants {
            if let Some(ir) = compiled(&text) {
                models.push((name, ir));
            }
        }
    }
    models
}

/// The generated behaviour of every model, per target, in the current phase order.
fn behaviours(models: &[(String, EssIr)]) -> Vec<[Option<String>; 2]> {
    models
        .iter()
        .map(|(_, ir)| [behaviour(ir, Target::Rust), behaviour(ir, Target::Go)])
        .collect()
}

/// The reorders the emitters write differently for some model that validates, each named.
const SWAPS: [(Phase, Phase); 6] = [
    (Phase::RelatedRow, Phase::InputRefusal),
    (Phase::InputRefusal, Phase::Existence),
    (Phase::InputRefusal, Phase::PresentRelated),
    (Phase::PresentRelated, Phase::Accepting),
    (Phase::Existence, Phase::Accepting),
    (Phase::HeldState, Phase::Accepting),
];

/// Where the committed witnesses are, from `CARGO_MANIFEST_DIR`: for each swap of [`SWAPS`], in
/// that order, the first probe model, in the order [`probe_models`] reads them, whose generated
/// Rust or Go behaviour changes under the swap. One line each: `<first> <-> <second>`, a tab, the
/// model's name.
const WITNESSES: &str = "tests/fixtures/selection-plan-reorder-witnesses.txt";

/// How to write [`WITNESSES`] again, from the probe model set.
const WITNESSES_REPIN: &str = "write it with \
     REORDER_WITNESSES_WRITE=\"$PWD/crates/generate/ess-synth/tests/fixtures/\
     selection-plan-reorder-witnesses.txt\" cargo test -p ess-synth --locked --test \
     adversary_selection_plan_w3_u2_pass1 -- --ignored \
     adv_w3u2_p1_the_committed_witnesses_are_the_first_probe_models_each_swap_changes";

/// The repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("the workspace root")
}

/// The witness model, compiled, after showing that the Rust and Go targets generate every one of
/// its commands.
fn witness() -> EssIr {
    let witness = compiled(WITNESS).unwrap_or_else(|| {
        let raw = RawSpecFile::parse(WITNESS).expect("the witness parses");
        let errors = Specification::assemble([(Source::new("model.yaml"), raw)])
            .err()
            .map(|errors| errors.to_string())
            .unwrap_or_default();
        panic!("the witness validates and compiles:\n{errors}")
    });
    for target in [Target::Rust, Target::Go] {
        let text =
            behaviour(&witness, target).unwrap_or_else(|| panic!("{target:?} emits the witness"));
        for command in WITNESS_COMMANDS {
            assert!(
                text.contains(&format!(
                    "`{command}`, generated: every outcome is one the specification fully"
                )),
                "{target:?} generates `{command}` rather than owing it:\n{text}"
            );
        }
    }
    witness
}

/// The generated Rust and Go behaviour of `ir` in the current phase order.
fn both(ir: &EssIr) -> [Option<String>; 2] {
    [behaviour(ir, Target::Rust), behaviour(ir, Target::Go)]
}

/// The probe model `name` names, as [`probe_models`] reads it: a repository file whose first line
/// is `format: ess/<n>`, relabelled `ess/22` where the name ends `@ess22`, compiled.
fn probe_model(root: &Path, name: &str) -> EssIr {
    let (path, relabelled) = name
        .strip_suffix("@ess22")
        .map_or((name, false), |path| (path, true));
    assert!(
        !path
            .split('/')
            .any(|part| { matches!(part, "node_modules" | "target" | ".git" | ".engineering") }),
        "{name} lies where the probes do not walk; {WITNESSES_REPIN}"
    );
    let text = std::fs::read_to_string(root.join(path))
        .unwrap_or_else(|error| panic!("{name} reads ({error}); {WITNESSES_REPIN}"));
    let header = text.lines().next().unwrap_or("");
    assert!(
        header.starts_with("format: ess/"),
        "{name} is not a probe model: its first line is `{header}`; {WITNESSES_REPIN}"
    );
    let text = if relabelled {
        assert_ne!(
            header, "format: ess/22",
            "{name}: the probes relabel only a model of another format; {WITNESSES_REPIN}"
        );
        text.replacen(header, "format: ess/22", 1)
    } else {
        text
    };
    compiled(&text).unwrap_or_else(|| panic!("{name} compiles; {WITNESSES_REPIN}"))
}

/// The lines of [`WITNESSES`] for `witnesses`, one per swap.
fn rendered(witnesses: &[((Phase, Phase), String)]) -> String {
    witnesses
        .iter()
        .fold(String::new(), |mut out, ((first, second), name)| {
            writeln!(out, "{first} <-> {second}\t{name}")
                .expect("writing to a String does not fail");
            out
        })
}

/// The committed witnesses, in the order of [`SWAPS`], each swap named once.
fn committed_witnesses() -> Vec<((Phase, Phase), String)> {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(WITNESSES))
        .unwrap_or_else(|error| panic!("{WITNESSES} reads ({error}); {WITNESSES_REPIN}"));
    let witnesses: Vec<((Phase, Phase), String)> = text
        .lines()
        .map(|line| {
            let (swap, name) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("{WITNESSES}: `{line}` is a swap, a tab, a model"));
            let swap = SWAPS
                .iter()
                .find(|(first, second)| format!("{first} <-> {second}") == swap)
                .unwrap_or_else(|| panic!("{WITNESSES}: `{swap}` is no swap of SWAPS"));
            (*swap, name.to_owned())
        })
        .collect();
    assert_eq!(
        witnesses.iter().map(|(swap, _)| *swap).collect::<Vec<_>>(),
        SWAPS,
        "{WITNESSES} names one witness for each swap, in order; {WITNESSES_REPIN}"
    );
    witnesses
}

/// Every swap is a real reorder (the witness changes under it) and some probe model's generated
/// Rust or Go behaviour sees it: the committed witness of the swap changes under it.
///
/// Which probe model that is comes from [`WITNESSES`], written and compared byte for byte by
/// [`adv_w3u2_p1_the_committed_witnesses_are_the_first_probe_models_each_swap_changes`] in the
/// slow lane. Synthesizing the whole probe set under every swap, 6,552 syntheses of 468 models,
/// ran here before and reached the 60 s bound on a CI shard (0.99.23's release run); a witness
/// that still changes shows the same thing.
#[test]
fn adv_w3u2_p1_the_byte_probes_see_the_pinned_set_of_reorders() {
    let witness = witness();
    let witness_default = both(&witness);
    let root = root();
    for ((first, second), name) in committed_witnesses() {
        let model = probe_model(&root, &name);
        let default = both(&model);
        assert!(
            default.iter().any(Option::is_some),
            "{name} generates a behaviour in Rust or Go; {WITNESSES_REPIN}"
        );
        let (witnessed, seen) = with_phase_order(swapped(first, second), || {
            (both(&witness) != witness_default, both(&model) != default)
        });
        assert!(
            witnessed,
            "the witness changes under {first} <-> {second}: the swap is a real reorder"
        );
        // Every pair is covered since 0.73.0 (coordinator decision,
        // story:generated-behaviour-reads-selection-plan): `present_related <-> accepting`, the
        // last, by the conformance fixture `affects-past-predicate-guard.yaml`.
        assert!(
            seen,
            "{name} no longer changes under {first} <-> {second}, so the byte probes \
             (adversary_e_u2_bytes, adversary_e_u6_bytes) may no longer see that reorder; \
             {WITNESSES_REPIN}"
        );
    }
}

/// [`WITNESSES`] is, for each swap, the first probe model whose generated Rust or Go behaviour
/// changes under it, and no swap leaves every probe model unchanged.
#[test]
#[ignore = "slow lane: synthesizes every repository model in Rust and Go under each of six phase orders"]
fn adv_w3u2_p1_the_committed_witnesses_are_the_first_probe_models_each_swap_changes() {
    let models = probe_models();
    assert!(models.len() > 50, "{} probe models compile", models.len());
    let default = behaviours(&models);
    let generating = default
        .iter()
        .filter(|both| both.iter().any(Option::is_some))
        .count();

    let results: Vec<((Phase, Phase), Vec<String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = SWAPS
            .iter()
            .map(|&(first, second)| {
                let models = &models;
                let default = &default;
                scope.spawn(move || {
                    with_phase_order(swapped(first, second), || {
                        let seen: Vec<String> = behaviours(models)
                            .iter()
                            .zip(default)
                            .zip(models)
                            .filter(|((swapped, default), _)| swapped != default)
                            .map(|(_, (name, _))| name.clone())
                            .collect();
                        ((first, second), seen)
                    })
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut report = String::new();
    let mut blind = Vec::new();
    let mut witnesses = Vec::new();
    for ((first, second), seen) in &results {
        writeln!(
            report,
            "{first} <-> {second}: {} of {} probe models change ({} generate a behaviour){}",
            seen.len(),
            models.len(),
            generating,
            seen.first()
                .map(|name| format!(", e.g. {name}"))
                .unwrap_or_default()
        )
        .expect("writing to a String does not fail");
        match seen.first() {
            Some(name) => witnesses.push(((*first, *second), name.clone())),
            None => blind.push(format!("{first} <-> {second}")),
        }
    }
    eprintln!("{report}");
    assert_eq!(
        blind,
        Vec::<String>::new(),
        "the byte probes (adversary_e_u2_bytes, adversary_e_u6_bytes) see no reorder of these \
         pairs: no probe model changes under them.\n{report}"
    );
    let written = rendered(&witnesses);
    if let Some(path) = std::env::var_os("REORDER_WITNESSES_WRITE") {
        std::fs::write(&path, &written).expect("the witnesses are written");
        return;
    }
    let committed = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(WITNESSES))
        .unwrap_or_default();
    assert_eq!(
        committed, written,
        "{WITNESSES} is not the first probe model each swap changes; {WITNESSES_REPIN}\n{report}"
    );
}

// ---- `precheck` reads the phases after step 5 ------------------------------------------------

/// The `precheck` block of the witness's stored-reference command `CompleteTask` in `target`: the
/// addressed row's existence and held state for the branch selected without the present-related
/// refusals, from its comment to the stored row's read.
fn precheck_block(target: Target) -> String {
    let witness = compiled(WITNESS).expect("the witness compiles");
    let text = behaviour(&witness, target).expect("the target emits the witness");
    let method = &text[text
        .find("`kept.shop.CompleteTask`, generated: every outcome")
        .expect("CompleteTask is generated")..];
    let start = method
        .find("// The addressed row's existence and held state, for the branch the request selects")
        .expect("CompleteTask writes the precheck");
    let end = method[start..]
        .find("// `when_related:` reads")
        .expect("the stored row is read after the precheck");
    method[start..start + end].to_owned()
}

/// The unit's decision 2 (`story:generated-behaviour-reads-selection-plan` Scope): `precheck`
/// reads the same phases as `body`, the phases after step 5 in the plan's order. With the
/// accepting phase and the default exchanged, the precheck looks at the default before the
/// accepting branch; a precheck that read the declared branches in declaration order, the default
/// last, writes the same block in both orders.
fn precheck_follows_the_phase_order(target: Target) {
    let declared = precheck_block(target);
    let exchanged = with_phase_order(swapped(Phase::Accepting, Phase::Default), || {
        precheck_block(target)
    });
    assert_ne!(
        declared, exchanged,
        "{target:?}: the precheck reads the phases after step 5 in the plan's order, so \
         exchanging the accepting phase and the default reorders its arms"
    );
}

#[test]
fn adv_w3u2_p1_precheck_follows_the_phase_order_rust() {
    precheck_follows_the_phase_order(Target::Rust);
}

#[test]
fn adv_w3u2_p1_precheck_follows_the_phase_order_go() {
    precheck_follows_the_phase_order(Target::Go);
}
