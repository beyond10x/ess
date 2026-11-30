//! A fully declared view's query is generated over the storage port
//! (`story:generated-view-queries`).
//!
//! The fixture `tests/fixtures/generated-views.yaml` declares every view construct the story names
//! as expressible: a projection of an entity's own fields and `state`, `filter:` views (over the
//! state, and over an `Optional` field whose absent value the filter cannot decide), an
//! `order_by:` view, and `aggregation:` views — grouped by an `Optional` key with rows lacking it,
//! grouped by two keys under a filter, grouped over a `Timestamp` input, and ungrouped — computing
//! `count`, `count_distinct` (over a value some rows lack, and over `state`), `sum`, `avg`, `min`
//! and `max`. Its Rust tree is synthesized in both layouts, the in-memory storage port in
//! `tests/fixtures/generated-views-harness/` is placed beside it (it holds no query and no
//! behaviour), and the suite the same specification synthesizes runs against the generated queries.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ess_compiler::ir::EssIr;
use ess_compiler::resolve::compile_locating;
use ess_compiler::source::SourceMap;
use ess_conformance::report::Status;
use ess_conformance::scenario::{ActorRef, CommandRef, ErrorRef, EventRef, OutcomeRef};
use ess_conformance::target::{
    ConformanceTarget, DeclaredErrorValue, EventObservationRequest, ExternalOutcomeControl,
    ImplementationIdentity, ObservedEvent, RedeliveryRequest, ScenarioContext,
    SemanticCommandRequest, SemanticCommandResult, SemanticViewRequest, SemanticViewResult,
    TargetError, ViewRow,
};
use ess_conformance::{AdmittedSuite, ConformanceSuite, Runner};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use ess_primitives::consistency::ConsistencyToken;
use ess_primitives::facts::FactValue;
use ess_primitives::node::Node;
use ess_synth::{
    synthesize_for, synthesize_laid_out, CapabilityKind, OutputLayout, SynthesisDisposition,
    SynthesisPlan, Target,
};

/// The fixture's text.
fn fixture() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generated-views.yaml"),
    )
    .expect("the fixture is readable")
}

/// One YAML document, compiled.
fn compile_text(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("well formed: {error}"));
    let specification = Specification::assemble([(Source::new("model.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("validates:\n{errors}"));
    let mut sources = SourceMap::new();
    sources.insert("model.yaml".to_owned(), text.to_owned());
    compile_locating(&specification, &sources, &["model.yaml".to_owned()])
        .unwrap_or_else(|diagnostics| panic!("resolves:\n{diagnostics}"))
}

/// Every view the fixture declares.
const VIEWS: [&str; 8] = [
    "ledger.work.Tasks",
    "ledger.work.DoneTasks",
    "ledger.work.LongTasks",
    "ledger.work.TasksByOwner",
    "ledger.work.HoursByTeam",
    "ledger.work.DueByOwner",
    "ledger.work.CostByOwner",
    "ledger.work.Totals",
];

#[test]
fn every_fully_declared_view_query_is_generated_over_a_listing_storage_port() {
    let ir = compile_text(&fixture());
    let synthesis = synthesize_for(&ir, Target::Rust).expect("the fixture synthesizes");
    for view in VIEWS {
        assert_eq!(
            synthesis
                .plan
                .disposition_of(CapabilityKind::ViewQuery, view),
            Some(&SynthesisDisposition::Generated),
            "`{view}` is fully declared, so its query is generated"
        );
    }
    let behaviour = &synthesis.artifacts["crates/ledger-types/src/behaviour.rs"].contents;
    assert!(
        behaviour.contains("fn list(&self) -> Vec<crate::work::TaskSnapshot>;"),
        "the storage port lists an entity's rows:\n{behaviour}"
    );
    for query in [
        "crate::work::obligations::TasksQuery for Generated<P>",
        "crate::work::obligations::TotalsQuery for Generated<P>",
    ] {
        assert!(behaviour.contains(query), "`{query}` missing:\n{behaviour}");
    }
    let domain = &synthesis.artifacts["crates/ledger-types/src/work.rs"].contents;
    assert!(domain.contains("pub trait TasksQuery"), "{domain}");
    assert!(
        !domain.contains("impl TasksQuery for Unimplemented"),
        "a generated query is not stubbed as owed:\n{domain}"
    );
    let markdown = &synthesis.artifacts["PLAN.md"].contents;
    assert!(
        !markdown.contains("how the projection is kept current"),
        "no view query is owed:\n{markdown}"
    );
}

/// A model whose one view uses a construct the generated query does not reproduce, and the phrase
/// its obligation must name.
struct Kept {
    view: &'static str,
    names: &'static str,
}

/// The fixture's entity and commands, with one further view appended per case.
fn with_view(view: &str) -> String {
    let base = fixture();
    let (head, _) = base
        .split_once("views:\n")
        .expect("the fixture declares views");
    let (_, components) = base
        .split_once("components:\n")
        .expect("the fixture declares components");
    format!("{head}views:\n{view}\ncomponents:\n{components}")
}

#[test]
fn a_view_construct_the_generated_query_does_not_reproduce_keeps_the_query_owed() {
    let cases = [
        Kept {
            view: "  - name: ledger.work.KindsFor
    source: ledger.work.Task
    params: [{name: owner, type: String}]
    filter: owner == param.owner
    group_by: [kind]
    fields:
      - {name: kind, type: ledger.work.Kind}
      - {name: tasks, type: Integer, aggregate: {count: {}}}
",
            names: "a view parameter (`params:`)",
        },
        Kept {
            view: "  - name: ledger.work.ForOwner
    source: ledger.work.Task
    params: [{name: owner, type: Optional<String>}]
    filter: owner == param.owner
    fields:
      - {name: task_id, type: ledger.work.TaskId}
",
            names: "a comparison with the optional view parameter `owner`",
        },
        Kept {
            view: "  - name: ledger.work.LateOwners
    source: ledger.work.Task
    filter: owner > \"m\"
    fields:
      - {name: task_id, type: ledger.work.TaskId}
",
            names: "an ordering over text",
        },
    ];
    for case in cases {
        let ir = compile_text(&with_view(case.view));
        let view = ir
            .views()
            .keys()
            .next()
            .expect("the case declares one view")
            .to_string();
        let plan = SynthesisPlan::of(&ir);
        match plan.disposition_of(CapabilityKind::ViewQuery, &view) {
            Some(SynthesisDisposition::Obligation(obligation)) => {
                let why = obligation.reason.describes();
                assert!(
                    why.contains(case.names),
                    "`{view}` names `{}` as what kept it owed, not: {why}",
                    case.names
                );
            }
            other => panic!("`{view}` stays an obligation, not {other:?}"),
        }
        assert!(plan.to_markdown().contains(case.names));
        // An owed query keeps its stub, and nothing lists rows for a view nothing generates.
        let synthesis = synthesize_for(&ir, Target::Rust).expect("the case synthesizes");
        let behaviour = &synthesis.artifacts["crates/ledger-types/src/behaviour.rs"].contents;
        assert!(!behaviour.contains("fn list("), "{behaviour}");
        let domain = &synthesis.artifacts["crates/ledger-types/src/work.rs"].contents;
        assert!(domain.contains("for Unimplemented"), "{domain}");
    }
}

#[test]
fn a_paged_view_is_an_obligation_in_the_plan() {
    let ir = compile_text(&with_view(
        "  - name: ledger.work.Page
    source: ledger.work.Task
    params:
      - {name: page, type: Integer}
      - {name: size, type: Integer}
    order_by: [task_id asc]
    paging: {page: page, size: size}
    fields:
      - {name: task_id, type: ledger.work.TaskId}
",
    ));
    let plan = SynthesisPlan::of(&ir);
    match plan.disposition_of(CapabilityKind::ViewQuery, "ledger.work.Page") {
        Some(SynthesisDisposition::Obligation(obligation)) => {
            assert!(
                obligation
                    .reason
                    .describes()
                    .contains("a paged view (`paging:`)"),
                "{obligation:?}"
            );
        }
        other => panic!("a paged view stays owed, not {other:?}"),
    }
}

/// A view declaring its answer for an identity no row carries (`absent:`, ess/25,
/// beyond10x/ess#533) keeps its query owed, naming the key: no generated query answers the default
/// row.
#[test]
fn a_view_with_a_default_row_for_an_unknown_identity_is_an_obligation_in_the_plan() {
    let text = with_view(
        "  - name: ledger.work.TaskById
    source: ledger.work.Task
    params: [{name: task_id, type: ledger.work.TaskId}]
    filter: task_id == param.task_id
    absent:
      row: {owner: nobody}
    fields:
      - {name: task_id, type: ledger.work.TaskId}
      - {name: owner, type: String}
",
    )
    .replacen("format: ess/18", "format: ess/25", 1);
    let ir = compile_text(&text);
    let plan = SynthesisPlan::of(&ir);
    match plan.disposition_of(CapabilityKind::ViewQuery, "ledger.work.TaskById") {
        Some(SynthesisDisposition::Obligation(obligation)) => {
            assert!(
                obligation
                    .reason
                    .describes()
                    .contains("a view's answer for an identity no row carries (`absent:`)"),
                "{obligation:?}"
            );
        }
        other => panic!("a view with a default row stays owed, not {other:?}"),
    }
}

// ---- the generated tree, built and run against its own suite ----------------------------------

/// A scratch directory under this test binary's target, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes every artifact of a synthesis under `root`.
fn write_tree(root: &Path, synthesis: &ess_synth::Synthesis) {
    for artifact in synthesis.artifacts.values() {
        let path = root.join(&artifact.path);
        std::fs::create_dir_all(path.parent().expect("a file has a parent")).expect("mkdir");
        std::fs::write(&path, &artifact.contents).expect("write");
    }
}

/// Runs cargo offline in `directory`, with warnings denied, returning its combined output.
fn cargo(directory: &Path, target: &Path, arguments: &[&str]) -> (bool, String) {
    let output = Command::new(std::env::var_os("CARGO").expect("Cargo supplies its executable"))
        .args(arguments)
        .arg("--offline")
        .current_dir(directory)
        .env("CARGO_TARGET_DIR", target)
        .env("RUSTFLAGS", "-D warnings")
        .env("CARGO_INCREMENTAL", "0")
        .env_remove("RUSTC_WRAPPER")
        .output()
        .expect("cargo runs");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// The harness crate's manifest, without its dependencies: those depend on the layout.
const HARNESS_MANIFEST: &str = "[package]
name = \"generated-views-harness\"
version = \"0.0.0\"
edition = \"2021\"
publish = false

[workspace]

[[bin]]
name = \"harness\"
path = \"src/main.rs\"

[dependencies]
";

/// The workspace layout's dependencies: three of its crates, by path.
const WORKSPACE_DEPENDENCIES: &str = "ledger-types = { path = \"../ledger/crates/ledger-types\" }
ledger-server = { path = \"../ledger/crates/ledger-server\" }
ledger-service = { path = \"../ledger/crates/ledger-service\" }
";

/// The single-crate layout's one dependency, with its HTTP surface switched on.
const CRATE_DEPENDENCIES: &str = "ledger = { path = \"../ledger\", features = [\"server\"] }\n";

/// The harness source, as committed.
fn harness_source() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/generated-views-harness/main.rs"),
    )
    .expect("the harness is readable")
}

#[test]
#[ignore = "slow lane: builds the generated Rust queries with cargo and runs their suite"]
fn the_generated_queries_build_with_warnings_denied_and_pass_their_own_suite() {
    let ir = compile_text(&fixture());
    let synthesis = synthesize_for(&ir, Target::Rust).expect("the fixture synthesizes");
    run_suite(
        &ir,
        &synthesis,
        "workspace",
        WORKSPACE_DEPENDENCIES,
        &harness_source(),
        &["check", "--workspace", "--all-targets"],
        &VIEWS,
        &ess_conformance::synthesize(&ir).suite,
    );
}

#[test]
#[ignore = "slow lane: builds the single-crate layout with cargo and runs its suite"]
fn the_single_crate_layout_passes_the_same_suite_with_its_server_feature() {
    let ir = compile_text(&fixture());
    let synthesis = synthesize_laid_out(&ir, Target::Rust, OutputLayout::Crate)
        .expect("the fixture synthesizes as one crate");
    let harness = harness_source()
        .replace("ledger_server::", "ledger::server::")
        .replace("ledger_service::", "ledger::ports::ledger_service::")
        .replace("ledger_types::", "ledger::");
    run_suite(
        &ir,
        &synthesis,
        "crate",
        CRATE_DEPENDENCIES,
        &harness,
        &["check", "--all-targets", "--features", "server"],
        &VIEWS,
        &ess_conformance::synthesize(&ir).suite,
    );
}

/// Writes the synthesis and the harness beside it, builds both with warnings denied, and runs
/// `suite`, which the specification synthesizes, against the harness.
#[allow(clippy::too_many_arguments)]
fn run_suite(
    ir: &EssIr,
    synthesis: &ess_synth::Synthesis,
    label: &str,
    dependencies: &str,
    harness_source: &str,
    check: &[&str],
    views: &[&str],
    suite: &ConformanceSuite,
) {
    let scratch = Scratch(
        Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("generated-views-{label}-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    let tree = scratch.0.join("ledger");
    write_tree(&tree, synthesis);
    let harness = scratch.0.join("harness");
    std::fs::create_dir_all(harness.join("src")).expect("mkdir");
    std::fs::write(
        harness.join("Cargo.toml"),
        format!("{HARNESS_MANIFEST}{dependencies}"),
    )
    .expect("write");
    std::fs::write(harness.join("src/main.rs"), harness_source).expect("write the harness");
    let target = scratch.0.join("target");

    let (built, log) = cargo(&tree, &target, check);
    assert!(
        built,
        "the generated {label} builds with -D warnings:\n{log}"
    );
    let (built, log) = cargo(&harness, &target, &["build"]);
    assert!(
        built,
        "the harness builds against the generated ports:\n{log}"
    );

    assert_suite_passes(suite, ir, &target.join("debug/harness"), &[], views);
    drop(scratch);
}

/// Runs `suite`, which the specification synthesizes, against one harness process, which every
/// scenario must pass, and which must read every view.
fn assert_suite_passes(
    suite: &ConformanceSuite,
    ir: &EssIr,
    binary: &Path,
    arguments: &[String],
    views: &[&str],
) {
    let admitted = AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}"));
    let target = Harnessed::start(binary, arguments, ir);
    let report = Runner::for_suite(suite)
        .run_admitted(&admitted, &target)
        .into_report();
    let failed: Vec<String> = report
        .scenarios
        .iter()
        .filter(|scenario| scenario.status != Status::Passed)
        .map(|scenario| format!("{scenario:#?}"))
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {} scenarios did not pass:\n{}",
        failed.len(),
        report.scenarios.len(),
        failed.join("\n")
    );
    // Every view reaches the suite: a view the suite synthesizes nothing for proves nothing about
    // its generated query.
    let mut read = std::collections::BTreeSet::new();
    views_read(
        &serde_json::to_value(suite).expect("a suite serializes"),
        &mut read,
    );
    for view in views {
        assert!(
            read.contains(*view),
            "the suite reads `{view}` in some scenario; it reads {read:?}"
        );
    }
    eprintln!(
        "{} of {} scenarios passed against the generated queries",
        report.scenarios.len(),
        suite.scenarios.len()
    );
    assert_eq!(report.scenarios.len(), suite.scenarios.len());
    if views.contains(&"ledger.work.TasksByOwner") {
        assert_ties_rank_by_the_next_key(&target);
    }
    drop(target);
}

/// `order_by: [owner desc, kind]` ranks rows that tie on `owner` by `kind`. The synthesized suite
/// gives every row its own owner, so its `ranked` check never reaches the second key; these rows
/// tie, and arrive in the order the second key must reverse.
fn assert_ties_rank_by_the_next_key(target: &Harnessed) {
    let answer = target.ask(&serde_json::json!({"op": "reset"}));
    assert_eq!(answer["ok"], serde_json::json!(true), "{answer}");
    for (owner, kind) in [("same", "Fix"), ("other", "Build"), ("same", "Build")] {
        let answer = target.ask(&serde_json::json!({
            "op": "command",
            "command": "ledger.work.CreateTask",
            "input": {"owner": owner, "kind": kind},
        }));
        assert_eq!(answer["outcome"], "created", "{answer}");
    }
    let answer = target.ask(&serde_json::json!({"op": "view", "view": "ledger.work.TasksByOwner"}));
    let ranked: Vec<(String, String)> = answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("rows: {answer}"))
        .iter()
        .map(|row| {
            (
                row["owner"].as_str().unwrap_or_default().to_owned(),
                row["kind"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    let expected = [("same", "Build"), ("same", "Fix"), ("other", "Build")]
        .map(|(owner, kind)| (owner.to_owned(), kind.to_owned()));
    assert_eq!(
        ranked, expected,
        "owner descending, then kind ascending among equal owners"
    );
}

/// `story:go-generated-behaviour`: the generated Go queries — projections, filters, an order and
/// every aggregate — over an in-memory storage port that holds no query
/// (`tests/fixtures/generated-views-go-harness/main.go`), are gofmt-clean, vet clean and build, and
/// pass the suite the specification synthesizes through the generated HTTP surface over a real
/// socket.
#[test]
#[ignore = "slow lane: builds the generated Go queries and runs their suite"]
fn the_go_queries_build_and_pass_their_own_suite() {
    let Some(go) = go() else {
        eprintln!("no Go toolchain on this machine; the generated Go queries are unchecked here");
        return;
    };
    go_suite(&go, &fixture(), "generated-views", &VIEWS, None);
}

/// Synthesizes `text` to Go, checks every view in `views` is generated, and builds and runs the
/// generated surface against its own suite through the Go harness.
fn go_suite(go: &str, text: &str, label: &str, views: &[&str], suite: Option<&ConformanceSuite>) {
    let ir = compile_text(text);
    let synthesis = synthesize_for(&ir, Target::Go).expect("the fixture synthesizes to Go");
    for view in views {
        assert_eq!(
            synthesis
                .plan
                .disposition_of(CapabilityKind::ViewQuery, view),
            Some(&SynthesisDisposition::Generated),
            "`{view}`"
        );
    }
    let behaviour = &synthesis.artifacts["types/behaviour/behaviour.go"].contents;
    for view in views {
        let method = view.rsplit('.').next().unwrap_or_default();
        let signature = format!(
            "func (b *Generated) {method}() ([]work.{method}, *obligation.UnmetObligation) {{"
        );
        assert!(
            behaviour.contains(&signature),
            "`{signature}` missing:\n{behaviour}"
        );
    }
    let scratch = Scratch(
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{label}-go-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    let tree = scratch.0.join("ledger");
    write_tree(&tree, &synthesis);
    let harness = scratch.0.join("harness");
    std::fs::create_dir_all(&harness).expect("mkdir");
    std::fs::write(
        harness.join("go.mod"),
        "module ledgerharness\n\ngo 1.21\n\nrequire example.invalid/ledger v0.0.0\n\nreplace \
         example.invalid/ledger => ../ledger\n",
    )
    .expect("write");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/generated-views-go-harness/main.go"),
        harness.join("main.go"),
    )
    .expect("the harness copies");

    let (formatted, unformatted) = go_tool(&tree, "gofmt", &["-d", "."]);
    assert!(
        formatted && unformatted.trim().is_empty(),
        "the generated Go is gofmt-clean:\n{unformatted}"
    );
    let (vetted, log) = go_tool(&tree, go, &["vet", "./..."]);
    assert!(vetted, "the generated Go is vet clean:\n{log}");
    let binary = scratch.0.join("harness-bin");
    let (built, log) = go_tool(
        &harness,
        go,
        &["build", "-o", binary.to_str().expect("a UTF-8 path"), "."],
    );
    assert!(
        built,
        "the harness builds against the generated ports:\n{log}"
    );

    let mut routes = Vec::new();
    for component in ir.components().values() {
        for route in ess_gen::http::routes(&ir, component) {
            let name = match route.serves {
                ess_gen::http::Served::Command(handle) => ir.command(handle).name.to_string(),
                ess_gen::http::Served::View(handle) => ir.view(handle).name.to_string(),
            };
            routes.extend([name, route.method.as_str().to_owned(), route.path]);
        }
    }
    let synthesized;
    let suite = if let Some(suite) = suite {
        suite
    } else {
        synthesized = ess_conformance::synthesize(&ir).suite;
        &synthesized
    };
    assert_suite_passes(suite, &ir, &binary, &routes, views);
    drop(scratch);
}

// ---- conditional aggregate measures (beyond10x/ess#363) -----------------------------------------

/// `tests/fixtures/conditional-measures-generated.yaml`: the ledger with one aggregate view whose
/// measures each read their own subset of an owner's tasks — all six functions, a composite
/// condition, and conditions over the lifecycle state and an enum.
fn conditional_fixture() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/conditional-measures-generated.yaml"),
    )
    .expect("the fixture is readable")
}

/// The conditioned fixture's one view.
const CONDITIONAL_VIEWS: [&str; 1] = ["ledger.work.Scorecard"];

/// The harness for the conditioned fixture, as committed.
fn conditional_harness_source() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/conditional-measures-harness/main.rs"),
    )
    .expect("the harness is readable")
}

#[test]
#[ignore = "slow lane: builds the generated Rust queries and runs the six measure functions"]
fn conditional_measure_all_six_functions_execute_in_the_generated_rust_queries() {
    let ir = compile_text(&conditional_fixture());
    let synthesis = synthesize_for(&ir, Target::Rust).expect("the fixture synthesizes");
    assert_eq!(
        synthesis
            .plan
            .disposition_of(CapabilityKind::ViewQuery, CONDITIONAL_VIEWS[0]),
        Some(&SynthesisDisposition::Generated)
    );
    run_suite(
        &ir,
        &synthesis,
        "conditional",
        WORKSPACE_DEPENDENCIES,
        &conditional_harness_source(),
        &["check", "--workspace", "--all-targets"],
        &CONDITIONAL_VIEWS,
        &conditional_suite(),
    );
}

#[test]
#[ignore = "slow lane: builds the generated Go queries and runs the six measure functions"]
fn conditional_measure_all_six_functions_execute_in_the_generated_go_queries() {
    let Some(go) = go() else {
        eprintln!("no Go toolchain on this machine; the generated Go queries are unchecked here");
        return;
    };
    go_suite(
        &go,
        &conditional_fixture(),
        "conditional",
        &CONDITIONAL_VIEWS,
        Some(&conditional_suite()),
    );
}

/// The suite synthesis writes for the conditioned fixture, as committed: synthesizing it took 65 s
/// of a debug build (2026-11-29), so the two tests above read it, and
/// [`the_committed_conditional_suite_is_the_one_synthesis_pins`] holds it to synthesis.
const CONDITIONAL_SUITE: &str = "tests/fixtures/conditional-measures-generated.suite.json";

/// [`CONDITIONAL_SUITE`], read.
fn conditional_suite() -> ConformanceSuite {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(CONDITIONAL_SUITE))
            .expect("the committed suite is readable");
    ConformanceSuite::from_json(&text).expect("the committed suite reads")
}

/// The digest `adversary_244b_window_free_bytes` pins for the conditioned fixture's suite: its
/// intended move where it names one, else its base table's line. That probe (ess-conformance, slow
/// lane) synthesizes the fixture again and compares the digest with the suite it gets.
fn pinned_conditional_suite_digest() -> String {
    const PROBE: &str =
        include_str!("../../../verify/ess-conformance/tests/adversary_244b_window_free_bytes.rs");
    const BASE: &str = include_str!(
        "../../../verify/ess-conformance/tests/fixtures/adversary-244b-base-digests.tsv"
    );
    const LABEL: &str =
        "crates/generate/ess-synth/tests/fixtures/conditional-measures-generated.yaml";
    let intended = PROBE
        .split_once(&format!("\"{LABEL}\",\n"))
        .and_then(|(_, after)| after.split_once('"'))
        .and_then(|(_, value)| value.split_once('"'))
        .map(|(value, _)| value);
    let base = BASE
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{LABEL}\t")));
    let digests = intended
        .or(base)
        .expect("adversary_244b_window_free_bytes pins the conditioned fixture");
    digests
        .split(' ')
        .find_map(|column| column.strip_prefix("suite="))
        .expect("a suite column")
        .to_owned()
}

/// The committed suite of the conditioned fixture is the one synthesis writes: its digest, in the
/// form `adversary_244b_window_free_bytes` writes (the first ten bytes of the SHA-256 in hex, and
/// the length), is the one that probe pins and compares with a fresh synthesis. With
/// `CONDITIONAL_SUITE_WRITE=<path>` it synthesizes the suite and writes it to `<path>` instead, a
/// relative path read from this crate's directory, where Cargo runs the test:
/// `CONDITIONAL_SUITE_WRITE=tests/fixtures/conditional-measures-generated.suite.json cargo test -p
/// ess-synth --locked --test generated_view_queries
/// the_committed_conditional_suite_is_the_one_synthesis_pins`.
#[test]
fn the_committed_conditional_suite_is_the_one_synthesis_pins() {
    if let Some(path) = std::env::var_os("CONDITIONAL_SUITE_WRITE") {
        let suite = ess_conformance::synthesize(&compile_text(&conditional_fixture())).suite;
        std::fs::write(
            path,
            suite.to_canonical_json().expect("the suite serializes"),
        )
        .expect("the suite writes");
        return;
    }
    let committed =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(CONDITIONAL_SUITE))
            .expect("the committed suite is readable");
    let sha256 = ess_conformance::known_failures::sha256(committed.as_bytes());
    let digest = format!("{}:{}", &sha256["sha256:".len()..][..20], committed.len());
    assert_eq!(
        digest,
        pinned_conditional_suite_digest(),
        "{CONDITIONAL_SUITE} is not the suite adversary_244b_window_free_bytes pins; write it again \
         with CONDITIONAL_SUITE_WRITE (this test's documentation)"
    );
    assert_eq!(
        conditional_suite()
            .to_canonical_json()
            .expect("the suite serializes"),
        committed,
        "the committed suite reads back to its own bytes"
    );
}

/// A condition the generated query does not reproduce — a quantifier — keeps that view's query an
/// obligation that names it, and leaves every other conditioned view generated.
#[test]
fn a_measure_condition_the_generated_query_does_not_reproduce_keeps_the_query_owed() {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../verify/ess-conformance/tests/fixtures/conditional-aggregate-measures.yaml",
        ))
        .expect("the fixture is readable");
    let ir = compile_text(&text);
    let plan = SynthesisPlan::of(&ir);
    for view in [
        "demo.cases.Scorecard",
        "demo.cases.Escalations",
        "demo.cases.Urgent",
    ] {
        assert_eq!(
            plan.disposition_of(CapabilityKind::ViewQuery, view),
            Some(&SynthesisDisposition::Generated),
            "`{view}`"
        );
    }
    match plan.disposition_of(CapabilityKind::ViewQuery, "demo.cases.Tagged") {
        Some(SynthesisDisposition::Obligation(obligation)) => {
            let why = obligation.reason.describes();
            assert!(
                why.contains("in the condition of the field `rushed`"),
                "{why}"
            );
        }
        other => panic!("a quantified condition stays owed, not {other:?}"),
    }
}

// ---- view parameters and orders over absent and instant values (workbench items 25 and 26) -----

/// One of the workbench report's examples: the files of its specification, and the views whose
/// queries a generated server must answer.
struct Example {
    label: &'static str,
    files: Vec<(String, String)>,
    views: &'static [&'static str],
    /// What the example's own views must answer over the rows `behave` stores.
    behave: fn(&Harnessed),
}

/// One example's files, as `.engineering/repro/workbench-2026-11-09/examples/<n>/spec` holds them.
fn workbench_files(example: &str) -> Vec<(String, String)> {
    let spec = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.engineering/repro/workbench-2026-11-09/examples")
        .join(example)
        .join("spec");
    ["system.yaml", "components.yaml", "demo.yaml"]
        .into_iter()
        .map(|name| {
            let text = std::fs::read_to_string(spec.join(name))
                .unwrap_or_else(|error| panic!("`{}` reads: {error}", spec.join(name).display()));
            (name.to_owned(), text)
        })
        .collect()
}

/// `files` with their component accepting the commands and publishing the events of the examples'
/// domain, so the generated surface serves a command a scenario stores its rows through. The
/// examples as filed accept none.
fn accepting_commands(files: &[(String, String)]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|(name, text)| {
            let text = if name == "components.yaml" {
                text.replace(
                    "    reached_by: network",
                    "    accepts:\n      commands:\n        - gap.demo.CreateParent\n        - gap.demo.CreateItem\n        - gap.demo.FinishItem\n    publishes:\n      events:\n        - gap.demo.ParentCreated\n        - gap.demo.ItemCreated\n        - gap.demo.ItemFinished\n    reached_by: network",
                )
            } else {
                text.clone()
            };
            (name.clone(), text)
        })
        .collect()
}

/// A specification of several files, compiled.
fn compile_files(files: &[(String, String)]) -> EssIr {
    let mut sources = SourceMap::new();
    let mut labels = Vec::new();
    let mut parsed = Vec::new();
    for (label, text) in files {
        let raw = RawSpecFile::parse(text)
            .unwrap_or_else(|error| panic!("`{label}` is well formed: {error}"));
        sources.insert(label.clone(), text.clone());
        labels.push(label.clone());
        parsed.push((Source::new(label.clone()), raw));
    }
    let specification =
        Specification::assemble(parsed).unwrap_or_else(|errors| panic!("validates:\n{errors}"));
    compile_locating(&specification, &sources, &labels)
        .unwrap_or_else(|diagnostics| panic!("resolves:\n{diagnostics}"))
}

/// Example `26` with one more field, `m`, an `Optional<Integer>`, and two views ordered by it, so
/// the order over an absent number is run as well as planned.
fn example_with_an_optional_number() -> Vec<(String, String)> {
    let mut files = workbench_files("26");
    let demo = &mut files
        .iter_mut()
        .find(|(name, _)| name == "demo.yaml")
        .expect("the example has its demo file")
        .1;
    for (from, to) in [
        (
            "  - name: note\n    type: Optional<String>\n  relations:",
            "  - name: note\n    type: Optional<String>\n  - name: m\n    type: Optional<Integer>\n  relations:",
        ),
        (
            "  - name: note\n    type: Optional<String>\n  outcomes:",
            "  - name: note\n    type: Optional<String>\n  - name: m\n    type: Optional<Integer>\n  outcomes:",
        ),
        (
            "      note: input.note\n    emits:",
            "      note: input.note\n      m: input.m\n    emits:",
        ),
        (
            "actors:\n",
            "- name: gap.demo.ByMost\n  source: gap.demo.Item\n  consistency: read_your_writes\n  order_by:\n  - m desc\n  fields:\n  - name: id\n    type: String\n  - name: m\n    type: Optional<Integer>\n- name: gap.demo.ByLeast\n  source: gap.demo.Item\n  consistency: read_your_writes\n  order_by:\n  - m asc\n  fields:\n  - name: id\n    type: String\n  - name: m\n    type: Optional<Integer>\nactors:\n",
        ),
        (
            "  - gap.demo.ByNote\n",
            "  - gap.demo.ByNote\n  - gap.demo.ByMost\n  - gap.demo.ByLeast\n",
        ),
    ] {
        assert_eq!(demo.matches(from).count(), 1, "`{from}` is in the example");
        *demo = demo.replacen(from, to, 1);
    }
    files
}

#[allow(clippy::too_many_lines)]
fn examples() -> Vec<Example> {
    vec![
        Example {
            label: "25",
            files: workbench_files("25"),
            views: &["gap.demo.Items", "gap.demo.ByTitle"],
            behave: |target| {
                for (id, title) in [("i1", "a"), ("i2", "b"), ("i3", "a")] {
                    create_item(target, id, serde_json::json!({"title": title}));
                }
                assert_eq!(
                    read_ids(target, "gap.demo.ByTitle", "title=a"),
                    ["i1", "i3"],
                    "`ByTitle` with `title=a` answers the two rows whose title is `a`"
                );
                assert_eq!(read_ids(target, "gap.demo.ByTitle", "title=b"), ["i2"]);
                assert_eq!(
                    read_ids(target, "gap.demo.ByTitle", "title=c"),
                    Vec::<String>::new()
                );
            },
        },
        Example {
            label: "26",
            files: workbench_files("26"),
            views: &["gap.demo.Items", "gap.demo.ByDue", "gap.demo.ByNote"],
            behave: |target| {
                create_item(target, "p1", serde_json::json!({"note": "x"}));
                create_item(
                    target,
                    "p2",
                    serde_json::json!({"due": "2026-01-01T00:00:00Z"}),
                );
                create_item(
                    target,
                    "p3",
                    serde_json::json!({"note": "y", "due": "2026-02-01T00:00:00Z"}),
                );
                assert_eq!(
                    read_ids(target, "gap.demo.ByNote", ""),
                    ["p2", "p1", "p3"],
                    "`note asc` answers the row lacking a note first"
                );
                assert_eq!(
                    read_ids(target, "gap.demo.ByDue", ""),
                    ["p3", "p2", "p1"],
                    "`due desc` answers the row lacking a due last"
                );
            },
        },
        Example {
            label: "26b",
            files: workbench_files("26b"),
            views: &["gap.demo.Items", "gap.demo.Newest"],
            behave: |target| {
                // `q1` and `q3` name one instant in two offsets, and the text order disagrees with
                // the instant order on every pair.
                for (id, created) in [
                    ("q3", "2026-01-01T00:00:00Z"),
                    ("q1", "2026-01-01T01:00:00+01:00"),
                    ("q2", "2026-01-01T00:30:00Z"),
                ] {
                    create_item(target, id, serde_json::json!({"created": created}));
                }
                assert_eq!(
                    read_ids(target, "gap.demo.Newest", ""),
                    ["q2", "q3", "q1"],
                    "`created desc` ranks by instant, and equal instants keep the port's order"
                );
            },
        },
        Example {
            label: "26-number",
            files: example_with_an_optional_number(),
            views: &[
                "gap.demo.Items",
                "gap.demo.ByDue",
                "gap.demo.ByNote",
                "gap.demo.ByMost",
                "gap.demo.ByLeast",
            ],
            behave: |target| {
                for (id, m) in [
                    ("r1", Some(5)),
                    ("r2", None),
                    ("r3", Some(-3)),
                    ("r4", Some(12)),
                ] {
                    create_item(
                        target,
                        id,
                        m.map_or_else(|| serde_json::json!({}), |m| serde_json::json!({"m": m})),
                    );
                }
                assert_eq!(
                    read_ids(target, "gap.demo.ByMost", ""),
                    ["r4", "r1", "r3", "r2"]
                );
                assert_eq!(
                    read_ids(target, "gap.demo.ByLeast", ""),
                    ["r2", "r3", "r1", "r4"]
                );
            },
        },
    ]
}

/// Stores one `gap.demo.Item` through the generated surface, `fields` over a row of plain defaults.
#[allow(clippy::needless_pass_by_value)]
fn create_item(target: &Harnessed, id: &str, fields: serde_json::Value) {
    let mut input = serde_json::json!({
        "id": id,
        "title": "t",
        "parent_id": "p",
        "n": 1,
        "tags": [],
    });
    for (name, value) in fields.as_object().expect("fields are an object") {
        input[name] = value.clone();
    }
    let answer = target.ask(&serde_json::json!({
        "op": "command",
        "command": "gap.demo.CreateItem",
        "body": input.to_string(),
        "input": input,
        "actor": ANYONE,
    }));
    assert_eq!(answer["outcome"], "created", "{answer}");
}

/// The identities one view answers, in order, for the query string `query`.
fn read_ids(target: &Harnessed, view: &str, query: &str) -> Vec<String> {
    let answer = target.ask(&serde_json::json!({
        "op": "view", "view": view, "query": query, "actor": ANYONE,
    }));
    answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("`{view}` answers rows: {answer}"))
        .iter()
        .map(|row| row["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn every_query_of_the_workbench_views_is_generated_for_rust_and_go() {
    for example in examples() {
        let ir = compile_files(&example.files);
        for target in [Target::Rust, Target::Go] {
            let synthesis = synthesize_for(&ir, target).expect("the example synthesizes");
            for view in example.views {
                assert_eq!(
                    synthesis
                        .plan
                        .disposition_of(CapabilityKind::ViewQuery, view),
                    Some(&SynthesisDisposition::Generated),
                    "example {}, {target:?}: `{view}`",
                    example.label
                );
            }
            let owed: Vec<String> = synthesis
                .plan
                .obligations()
                .map(|(capability, obligation)| {
                    format!("{}: {}", capability.source, obligation.reason.describes())
                })
                .collect();
            assert!(
                owed.is_empty(),
                "example {}, {target:?} owes nothing:\n{}",
                example.label,
                owed.join("\n")
            );
        }
    }
}

/// The route table of the model's components, as `name method path` triples.
fn route_table(ir: &EssIr) -> Vec<String> {
    let mut routes = Vec::new();
    for component in ir.components().values() {
        for route in ess_gen::http::routes(ir, component) {
            let name = match route.serves {
                ess_gen::http::Served::Command(handle) => ir.command(handle).name.to_string(),
                ess_gen::http::Served::View(handle) => ir.view(handle).name.to_string(),
            };
            routes.extend([name, route.method.as_str().to_owned(), route.path]);
        }
    }
    routes
}

/// The Rust harness's dependencies for the examples' workspace: four of its crates, by path.
const EXAMPLE_DEPENDENCIES: &str = "gap-types = { path = \"../gap/crates/gap-types\" }
gap-server = { path = \"../gap/crates/gap-server\" }
gap-service = { path = \"../gap/crates/gap-service\" }
gap-system = { path = \"../gap/crates/gap-system\" }
";

#[test]
#[ignore = "slow lane: builds and runs the Rust workbench servers"]
fn the_rust_servers_of_the_workbench_views_answer_their_parameters_and_orders() {
    // One target for every example: their third-party dependencies compile once, not once each.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("workbench-rust-target-{}", std::process::id()));
    for example in examples() {
        let ir = compile_files(&accepting_commands(&example.files));
        let synthesis = synthesize_for(&ir, Target::Rust).expect("the example synthesizes");
        let scratch = Scratch(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "workbench-{}-rust-{}",
            example.label,
            std::process::id()
        )));
        let _ = std::fs::remove_dir_all(&scratch.0);
        let tree = scratch.0.join("gap");
        write_tree(&tree, &synthesis);
        let harness = scratch.0.join("harness");
        std::fs::create_dir_all(harness.join("src")).expect("mkdir");
        std::fs::write(
            harness.join("Cargo.toml"),
            format!("{HARNESS_MANIFEST}{EXAMPLE_DEPENDENCIES}"),
        )
        .expect("write");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/workbench-views-harness/main.rs"),
            harness.join("src/main.rs"),
        )
        .expect("the harness copies");
        clear_path_packages(&harness, &target);
        let (built, log) = cargo(&tree, &target, &["check", "--workspace", "--all-targets"]);
        assert!(
            built,
            "example {}: the generated workspace builds with -D warnings:\n{log}",
            example.label
        );
        let (built, log) = cargo(&harness, &target, &["build"]);
        assert!(
            built,
            "example {}: the harness builds against the generated ports:\n{log}",
            example.label
        );
        let binary = target.join("debug/harness");
        let routes = route_table(&ir);
        let suite = ess_conformance::synthesize(&ir).suite;
        assert_suite_passes(&suite, &ir, &binary, &routes, example.views);
        let served = Harnessed::start(&binary, &routes, &ir);
        (example.behave)(&served);
        drop(served);
        drop(scratch);
    }
    let _ = std::fs::remove_dir_all(&target);
}

/// Cleans every path package `directory`'s build reaches out of `target`, keeping the third-party
/// dependencies: generated trees reuse package names and relative layouts, so Cargo would take
/// the last tree's artifacts as fresh for the next.
fn clear_path_packages(directory: &Path, target: &Path) {
    let cargo = std::env::var_os("CARGO").expect("Cargo supplies its executable");
    let metadata = Command::new(&cargo)
        .args(["metadata", "--offline", "--format-version", "1"])
        .current_dir(directory)
        .output()
        .expect("cargo metadata runs");
    assert!(
        metadata.status.success(),
        "{}",
        String::from_utf8_lossy(&metadata.stderr)
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&metadata.stdout).expect("metadata JSON");
    let mut clean = Command::new(&cargo);
    clean
        .args(["clean", "--offline", "--target-dir"])
        .arg(target)
        .current_dir(directory);
    for package in metadata["packages"].as_array().expect("packages") {
        if package["source"].is_null() {
            clean
                .arg("--package")
                .arg(package["name"].as_str().expect("a name"));
        }
    }
    let cleaned = clean.output().expect("cargo clean runs");
    assert!(
        cleaned.status.success(),
        "{}",
        String::from_utf8_lossy(&cleaned.stderr)
    );
}

#[test]
#[ignore = "slow lane: builds and runs the Go workbench servers"]
fn the_go_servers_of_the_workbench_views_answer_their_parameters_and_orders() {
    let Some(go) = go() else {
        eprintln!("no Go toolchain on this machine; the generated Go queries are unchecked here");
        return;
    };
    for example in examples() {
        let ir = compile_files(&accepting_commands(&example.files));
        let synthesis = synthesize_for(&ir, Target::Go).expect("the example synthesizes to Go");
        let scratch = Scratch(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "workbench-{}-go-{}",
            example.label,
            std::process::id()
        )));
        let _ = std::fs::remove_dir_all(&scratch.0);
        let tree = scratch.0.join("gap");
        write_tree(&tree, &synthesis);
        let harness = scratch.0.join("harness");
        std::fs::create_dir_all(&harness).expect("mkdir");
        std::fs::write(
            harness.join("go.mod"),
            "module gapharness\n\ngo 1.21\n\nrequire example.invalid/gap v0.0.0\n\nreplace \
             example.invalid/gap => ../gap\n",
        )
        .expect("write");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/workbench-views-go-harness/main.go"),
            harness.join("main.go"),
        )
        .expect("the harness copies");
        let (formatted, unformatted) = go_tool(&tree, "gofmt", &["-d", "."]);
        assert!(
            formatted && unformatted.trim().is_empty(),
            "example {}: the generated Go is gofmt-clean:\n{unformatted}",
            example.label
        );
        let (vetted, log) = go_tool(&tree, &go, &["vet", "./..."]);
        assert!(
            vetted,
            "example {}: the generated Go is vet clean:\n{log}",
            example.label
        );
        let binary = scratch.0.join("harness-bin");
        let (built, log) = go_tool(
            &harness,
            &go,
            &["build", "-o", binary.to_str().expect("a UTF-8 path"), "."],
        );
        assert!(
            built,
            "example {}: the harness builds against the generated ports:\n{log}",
            example.label
        );
        let routes = route_table(&ir);
        let suite = ess_conformance::synthesize(&ir).suite;
        assert_suite_passes(&suite, &ir, &binary, &routes, example.views);
        let served = Harnessed::start(&binary, &routes, &ir);
        (example.behave)(&served);
        drop(served);
        drop(scratch);
    }
}

/// Where Go is, or `None` when this machine has none — said out loud, never passed silently.
fn go() -> Option<String> {
    let output = Command::new("go").arg("version").output().ok()?;
    output.status.success().then(|| "go".to_owned())
}

/// Runs a Go tool in `directory` with nothing fetched from a network, returning its output.
fn go_tool(directory: &Path, tool: &str, arguments: &[&str]) -> (bool, String) {
    let output = Command::new(tool)
        .args(arguments)
        .current_dir(directory)
        .env("GOFLAGS", "-mod=mod -buildvcs=false")
        .env("GOPROXY", "off")
        .env("GOWORK", "off")
        .output()
        .expect("the Go tool runs");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// Every view some step of a serialized suite names.
fn views_read(value: &serde_json::Value, read: &mut std::collections::BTreeSet<String>) {
    match value {
        serde_json::Value::Object(members) => {
            for (key, member) in members {
                if let (true, serde_json::Value::String(view)) = (key == "view", member) {
                    read.insert(view.clone());
                }
                views_read(member, read);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                views_read(item, read);
            }
        }
        _ => {}
    }
}

// ---- the adapter: the suite's requests, over the harness's line protocol ----------------------

/// The harness process and one scenario's published events.
struct Harnessed {
    child: RefCell<Child>,
    stdin: RefCell<ChildStdin>,
    stdout: RefCell<BufReader<ChildStdout>>,
    published: RefCell<Vec<ObservedEvent>>,
    sequence: RefCell<u64>,
    optional_fields: BTreeMap<String, Vec<String>>,
    /// The `Decimal` fields of each command's input and each view's row: the suite carries a
    /// decimal as a number, and the wire as its decimal string.
    decimal_fields: BTreeMap<String, Vec<String>>,
}

/// The names of `fields` whose type is a `Decimal`, optional or not.
fn decimals(fields: &[ess_compiler::ir::ResolvedField]) -> Vec<String> {
    fields
        .iter()
        .filter(|field| {
            field.type_ref.required()
                == &ess_compiler::ir::ResolvedTypeRef::Primitive {
                    name: ess_domain::types::Primitive::Decimal,
                }
        })
        .map(|field| field.name.clone())
        .collect()
}

impl Harnessed {
    fn start(binary: &Path, arguments: &[String], ir: &EssIr) -> Self {
        let mut child = Command::new(binary)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the harness starts");
        let stdin = child.stdin.take().expect("piped");
        let stdout = BufReader::new(child.stdout.take().expect("piped"));
        let optional = |fields: &[ess_compiler::ir::ResolvedField]| -> Vec<String> {
            fields
                .iter()
                .filter(|field| field.type_ref.is_optional())
                .map(|field| field.name.clone())
                .collect()
        };
        let optional_fields = ir
            .events()
            .values()
            .map(|event| (event.name.to_string(), optional(&event.fields)))
            .chain(
                ir.views()
                    .values()
                    .map(|view| (view.name.to_string(), optional(&view.fields))),
            )
            .collect();
        let decimal_fields = ir
            .commands()
            .values()
            .map(|command| (command.name.to_string(), decimals(&command.input)))
            .chain(
                ir.views()
                    .values()
                    .map(|view| (view.name.to_string(), decimals(&view.fields))),
            )
            .collect();
        Self {
            child: RefCell::new(child),
            stdin: RefCell::new(stdin),
            stdout: RefCell::new(stdout),
            published: RefCell::default(),
            sequence: RefCell::new(0),
            optional_fields,
            decimal_fields,
        }
    }

    /// One request line out, one answer line back.
    fn ask(&self, request: &serde_json::Value) -> serde_json::Value {
        let mut stdin = self.stdin.borrow_mut();
        writeln!(stdin, "{request}").expect("the harness reads");
        stdin.flush().expect("the harness reads");
        let mut line = String::new();
        self.stdout
            .borrow_mut()
            .read_line(&mut line)
            .expect("the harness answers");
        if std::env::var_os("GENERATED_VIEWS_TRACE").is_some() {
            eprintln!("> {request}\n< {}", line.trim_end());
        }
        served(serde_json::from_str(&line).unwrap_or_else(|error| panic!("`{line}`: {error}")))
    }

    fn tick(&self) -> u64 {
        let mut sequence = self.sequence.borrow_mut();
        *sequence += 1;
        *sequence
    }
}

impl Drop for Harnessed {
    fn drop(&mut self) {
        let _ = self.child.borrow_mut().kill();
        let _ = self.child.borrow_mut().wait();
    }
}

/// A suite value as JSON, a number in its exact spelling (`1`, never `1.0`).
fn json_of(node: &Node) -> serde_json::Value {
    match node {
        Node::Null => serde_json::Value::Null,
        Node::Bool(value) => serde_json::Value::Bool(*value),
        Node::Number(number) => {
            serde_json::from_str(&number.to_string()).expect("a number's spelling is JSON")
        }
        Node::Text(text) => serde_json::Value::String(text.clone()),
        Node::Seq(items) => serde_json::Value::Array(items.iter().map(json_of).collect()),
        Node::Map(members) => serde_json::Value::Object(
            members
                .iter()
                .map(|(name, value)| (name.clone(), json_of(value)))
                .collect(),
        ),
    }
}

/// A wire value as a suite value.
fn node_of(value: &serde_json::Value) -> Node {
    serde_json::from_value(value.clone()).expect("the wire writes JSON a node reads")
}

/// An answer a harness wrote as the served status and body, `{"status":…,"body":…}`, read as the
/// answer the line protocol carries: a reset is `{"ok":true}`, an unserved command
/// `{"undeclared":…}`, a command's declared error is its `refusal`, and a view's body is its
/// rows. Any other answer is the protocol's own.
fn served(answer: serde_json::Value) -> serde_json::Value {
    let (Some(status), Some(body)) = (answer["status"].as_u64(), answer.get("body")) else {
        return answer;
    };
    if status == 0 {
        return serde_json::json!({"ok": true});
    }
    if status == 501 {
        return serde_json::json!({"undeclared": body["refused"]});
    }
    let mut read = body.clone();
    if let Some(error) = body.get("error") {
        read["refusal"] = serde_json::json!({"error": error, "payload": body["payload"]});
    }
    read
}

/// One query-string component, form-encoded: unreserved bytes as they are, every other byte as
/// `%XX`.
fn form_encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The query string a view read carries its parameters in; empty for a view without any.
fn query_string(params: &BTreeMap<String, Node>) -> String {
    params
        .iter()
        .map(|(name, value)| {
            let text = match value {
                Node::Text(text) => text.clone(),
                other => json_of(other).to_string(),
            };
            format!("{}={}", form_encoded(name), form_encoded(&text))
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn failure(observation: &str, answer: &serde_json::Value) -> TargetError {
    TargetError::unavailable(observation, answer.to_string())
}

impl ConformanceTarget for Harnessed {
    fn identity(&self) -> Result<ImplementationIdentity, TargetError> {
        Ok(ImplementationIdentity::new(
            "generated-views",
            env!("CARGO_PKG_VERSION"),
        ))
    }

    fn begin_scenario(&self, _scenario: &ScenarioContext) -> Result<(), TargetError> {
        let answer = self.ask(&serde_json::json!({"op": "reset"}));
        if answer["ok"] != serde_json::json!(true) {
            return Err(failure("opening a scenario", &answer));
        }
        self.published.borrow_mut().clear();
        *self.sequence.borrow_mut() = 0;
        Ok(())
    }

    fn execute_command(
        &self,
        request: SemanticCommandRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        let observation = format!("invoking `{}`", request.command);
        let decimal = self
            .decimal_fields
            .get(&request.command.to_string())
            .cloned()
            .unwrap_or_default();
        let input: serde_json::Map<String, serde_json::Value> = request
            .input
            .iter()
            .map(|(name, value)| match value {
                Node::Number(number) if decimal.contains(name) => {
                    (name.clone(), serde_json::Value::String(number.to_string()))
                }
                _ => (name.clone(), json_of(value)),
            })
            .collect();
        let answer = self.ask(&serde_json::json!({
            "op": "command",
            "command": request.command.to_string(),
            "body": serde_json::Value::Object(input.clone()).to_string(),
            "input": input,
            "actor": request.actor.as_ref().map_or(ANYONE.to_owned(), ToString::to_string),
        }));
        if answer["refused"] == "not granted" {
            return Err(TargetError::not_granted(answer["actor"].as_str()));
        }
        if answer.get("undeclared").is_some() {
            return Ok(SemanticCommandResult::undeclared());
        }
        let Some(outcome) = answer["outcome"].as_str() else {
            return Err(failure(&observation, &answer));
        };
        let outcome = OutcomeRef::new(
            CommandRef::new(request.command.name().clone()),
            outcome
                .parse()
                .map_err(|_| failure(&observation, &answer))?,
        );
        let error = match answer.get("refusal") {
            Some(refusal) => {
                let name: ErrorRef = refusal["error"]
                    .as_str()
                    .and_then(|name| name.parse().ok())
                    .ok_or_else(|| failure(&observation, &answer))?;
                let mut declared = DeclaredErrorValue::new(name);
                if let Some(serde_json::Value::Object(payload)) = refusal.get("payload") {
                    for (field, value) in payload {
                        if !value.is_null() {
                            declared = declared.with(field.clone(), node_of(value));
                        }
                    }
                }
                Some(declared)
            }
            None => None,
        };
        let mut direct_events = Vec::new();
        for published in answer["published"].as_array().into_iter().flatten() {
            let name = published["event"]
                .as_str()
                .ok_or_else(|| failure(&observation, &answer))?;
            let reference: EventRef = name.parse().map_err(|_| failure(&observation, &answer))?;
            let mut event = ObservedEvent::new(reference);
            if let Some(serde_json::Value::Object(payload)) = published.get("payload") {
                for (field, value) in payload {
                    let optional = self
                        .optional_fields
                        .get(name)
                        .is_some_and(|fields| fields.contains(field));
                    if value.is_null() && optional {
                        continue;
                    }
                    event = event.with(field.clone(), node_of(value));
                }
            }
            let event = event
                .in_activity(request.correlation.clone())
                .at(self.tick());
            self.published.borrow_mut().push(event.clone());
            direct_events.push(event);
        }
        let consistency = Some(
            ConsistencyToken::new(format!("seq:{}", self.tick()))
                .map_err(|why| TargetError::unavailable(observation.clone(), why.to_string()))?,
        );
        Ok(SemanticCommandResult {
            outcome: Some(outcome),
            error,
            consistency,
            direct_events,
            response: None,
        })
    }

    fn query_view(&self, request: SemanticViewRequest) -> Result<SemanticViewResult, TargetError> {
        self.read(&request, &serde_json::json!(ANYONE))
    }

    fn query_view_as(
        &self,
        request: SemanticViewRequest,
        reader: &ActorRef,
    ) -> Result<SemanticViewResult, TargetError> {
        self.read(&request, &serde_json::json!(reader.to_string()))
    }

    fn query_view_anonymous(
        &self,
        request: SemanticViewRequest,
    ) -> Result<SemanticViewResult, TargetError> {
        self.read(&request, &serde_json::Value::Null)
    }

    fn observe_events(
        &self,
        request: EventObservationRequest,
    ) -> Result<Vec<ObservedEvent>, TargetError> {
        Ok(self
            .published
            .borrow()
            .iter()
            .filter(|event| event.event == request.event)
            .cloned()
            .collect())
    }

    fn configure_external_outcome(
        &self,
        request: ExternalOutcomeControl,
    ) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            format!("forcing `{}`", request.force),
            "the fixture declares no external branch",
        ))
    }

    fn redeliver_event(&self, request: RedeliveryRequest) -> Result<(), TargetError> {
        Err(TargetError::unsupported(
            format!("delivering `{}` again", request.event),
            "the fixture declares no binding",
        ))
    }

    fn end_scenario(&self, _scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.published.borrow_mut().clear();
        Ok(())
    }
}

/// The actor the examples declare, and the one every read the suite does not send as another is
/// sent as.
const ANYONE: &str = "gap.demo.Anyone";

impl Harnessed {
    /// One view read as `actor`: a name, or `null` for a request with no caller.
    fn read(
        &self,
        request: &SemanticViewRequest,
        actor: &serde_json::Value,
    ) -> Result<SemanticViewResult, TargetError> {
        let observation = format!("reading `{}`", request.view);
        let answer = self.ask(&serde_json::json!({
            "op": "view",
            "view": request.view.to_string(),
            "query": query_string(&request.params),
            "actor": actor.clone(),
        }));
        if answer["refused"] == "not granted" {
            return Err(TargetError::not_granted(answer["actor"].as_str()));
        }
        let Some(rows) = answer["rows"].as_array() else {
            return Err(failure(&observation, &answer));
        };
        let optional = self
            .optional_fields
            .get(&request.view.to_string())
            .cloned()
            .unwrap_or_default();
        let decimal = self
            .decimal_fields
            .get(&request.view.to_string())
            .cloned()
            .unwrap_or_default();
        Ok(SemanticViewResult::of(rows.iter().map(|row| {
            // The wire leaves an absent optional field out; the row holds it as `null`.
            let mut read: ViewRow = row
                .as_object()
                .into_iter()
                .flatten()
                .map(|(field, value)| match value {
                    serde_json::Value::String(text) if decimal.contains(field) => {
                        match FactValue::parse_literal(text) {
                            FactValue::Number(number) => (field.clone(), Node::Number(number)),
                            _ => (field.clone(), node_of(value)),
                        }
                    }
                    _ => (field.clone(), node_of(value)),
                })
                .collect();
            for field in &optional {
                read.entry(field.clone()).or_insert(Node::Null);
            }
            read
        })))
    }
}

// ---- adversary: typed parameters, comparisons other than `==`, and mixed orders -----------------
//
// The generated queries are driven through the same requests as the interpreted target and must
// answer what it answers: the same rows in the same order, or a refusal where it refuses.

/// The views the adversary probes, beside example `26b`'s own.
const ADVERSARY_VIEWS: &str = "- name: gap.demo.TitleIs
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: title
    type: String
  filter: title == param.title
  fields:
  - name: id
    type: String
- name: gap.demo.TitleIsNot
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: title
    type: String
  filter: title != param.title
  fields:
  - name: id
    type: String
- name: gap.demo.NIs
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: k
    type: Integer
  filter: n == param.k
  fields:
  - name: id
    type: String
- name: gap.demo.NBelow
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: k
    type: Integer
  filter: n < param.k
  fields:
  - name: id
    type: String
- name: gap.demo.CreatedAt
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: at
    type: Timestamp
  filter: created == param.at
  fields:
  - name: id
    type: String
- name: gap.demo.CreatedBefore
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: at
    type: Timestamp
  filter: created < param.at
  fields:
  - name: id
    type: String
- name: gap.demo.NoteIs
  source: gap.demo.Item
  consistency: read_your_writes
  params:
  - name: note
    type: String
  filter: note == param.note
  fields:
  - name: id
    type: String
- name: gap.demo.NoteDesc
  source: gap.demo.Item
  consistency: read_your_writes
  order_by:
  - note desc
  - created asc
  fields:
  - name: id
    type: String
  - name: note
    type: Optional<String>
  - name: created
    type: Timestamp
- name: gap.demo.DueAsc
  source: gap.demo.Item
  consistency: read_your_writes
  order_by:
  - due asc
  - title desc
  fields:
  - name: id
    type: String
  - name: due
    type: Optional<Timestamp>
  - name: title
    type: String
- name: gap.demo.CreatedAsc
  source: gap.demo.Item
  consistency: read_your_writes
  order_by:
  - created asc
  fields:
  - name: id
    type: String
  - name: created
    type: Timestamp
- name: gap.demo.NoteIsX
  source: gap.demo.Item
  consistency: read_your_writes
  filter: note == \"x\"
  fields:
  - name: id
    type: String
";

/// The probed views, by name.
const ADVERSARY_VIEW_NAMES: [&str; 11] = [
    "gap.demo.NoteIsX",
    "gap.demo.TitleIs",
    "gap.demo.TitleIsNot",
    "gap.demo.NIs",
    "gap.demo.NBelow",
    "gap.demo.CreatedAt",
    "gap.demo.CreatedBefore",
    "gap.demo.NoteIs",
    "gap.demo.NoteDesc",
    "gap.demo.DueAsc",
    "gap.demo.CreatedAsc",
];

/// Example `26b` accepting its commands, with the probed views.
fn adversary_files() -> Vec<(String, String)> {
    let mut files = accepting_commands(&workbench_files("26b"));
    let demo = &mut files
        .iter_mut()
        .find(|(name, _)| name == "demo.yaml")
        .expect("the example has its demo file")
        .1;
    let grants = ADVERSARY_VIEW_NAMES.join("\n  - ");
    let grants = format!("  - {grants}\n");
    for (from, to) in [
        (
            "actors:\n".to_owned(),
            format!("{ADVERSARY_VIEWS}actors:\n"),
        ),
        (
            "  - gap.demo.Newest\n".to_owned(),
            format!("  - gap.demo.Newest\n{grants}"),
        ),
    ] {
        assert_eq!(demo.matches(&from).count(), 1, "`{from}` is in the example");
        *demo = demo.replacen(&from, &to, 1);
    }
    files
}

/// The rows stored: identity, title, `n`, `created`, `note`, `due`. `a1`, `a2` and `a5` name one
/// instant in three spellings; `a4`'s `due` is earlier than `a5`'s by instant and later by text.
#[allow(clippy::type_complexity)]
const ADVERSARY_ROWS: [(&str, &str, i64, &str, Option<&str>, Option<&str>); 6] = [
    (
        "a1",
        "a",
        5,
        "2026-01-01T00:00:00Z",
        Some("x"),
        Some("2026-03-01T00:00:00Z"),
    ),
    ("a2", "a b", -2, "2026-01-01T01:00:00+01:00", None, None),
    ("a3", "", 12, "2026-01-01T00:30:00Z", Some("y"), None),
    (
        "a4",
        "a&b=c+d%",
        5,
        "2025-12-31T23:59:59.5-00:30",
        Some("x"),
        Some("2026-02-01T04:00:00+05:00"),
    ),
    (
        "a5",
        "é",
        0,
        "2026-01-01T00:00:00.000Z",
        None,
        Some("2026-02-01T00:00:00Z"),
    ),
    ("a6", "a", 7, "2026-01-01T00:00:00.5Z", None, None),
];

/// The reads: a view and its parameters, each value as JSON. `NoteIs` and `NoteIsX` (a comparison
/// with an optional stored field) are not read: the interpreted target refuses that read while the
/// generated query answers it, a gap older than this probe that the backlog holds
/// (story:a-filter-on-an-optional-stored-field-is-owed-or-answered-as-the-interpreted-target).
const ADVERSARY_READS: [(&str, &[(&str, &str)]); 21] = [
    ("gap.demo.TitleIs", &[("title", "\"a\"")]),
    ("gap.demo.TitleIs", &[("title", "\"a b\"")]),
    ("gap.demo.TitleIs", &[("title", "\"\"")]),
    ("gap.demo.TitleIs", &[("title", "\"a&b=c+d%\"")]),
    ("gap.demo.TitleIs", &[("title", "\"é\"")]),
    ("gap.demo.TitleIs", &[("title", "\"zzz\"")]),
    ("gap.demo.TitleIsNot", &[("title", "\"a\"")]),
    ("gap.demo.NIs", &[("k", "5")]),
    ("gap.demo.NIs", &[("k", "-2")]),
    ("gap.demo.NIs", &[("k", "99")]),
    ("gap.demo.NBelow", &[("k", "5")]),
    ("gap.demo.NBelow", &[("k", "0")]),
    ("gap.demo.NBelow", &[("k", "-100")]),
    (
        "gap.demo.CreatedAt",
        &[("at", "\"2026-01-01T00:00:00+00:00\"")],
    ),
    (
        "gap.demo.CreatedAt",
        &[("at", "\"2026-01-01T00:29:59.500Z\"")],
    ),
    (
        "gap.demo.CreatedBefore",
        &[("at", "\"2026-01-01T00:30:00+00:00\"")],
    ),
    ("gap.demo.NoteDesc", &[]),
    ("gap.demo.DueAsc", &[]),
    ("gap.demo.CreatedAsc", &[]),
    ("gap.demo.Newest", &[]),
    (
        "gap.demo.CreatedAt",
        &[("at", "\"2026-01-01T00:00:00.5+00:00\"")],
    ),
];

/// What `target` answers to the probe: per step, what it is, what is compared, and the detail.
fn adversary_transcript<T: ConformanceTarget>(target: &T) -> Vec<(String, String, String)> {
    let correlation =
        ess_primitives::ids::CorrelationId::new("adversary-probe").expect("a correlation");
    let context = ScenarioContext::new(
        "gap.demo/authored/adversary-probe"
            .parse()
            .expect("a scenario id"),
        correlation.clone(),
    );
    let actor: ActorRef = ANYONE.parse().expect("an actor");
    let mut lines = Vec::new();
    if let Err(error) = target.begin_scenario(&context) {
        return vec![("begin".into(), "refused".into(), error.to_string())];
    }
    let mut commands = vec![(
        "gap.demo.CreateParent",
        serde_json::json!({"id": "p", "name": "p"}),
    )];
    for (id, title, n, created, note, due) in ADVERSARY_ROWS {
        let mut input = serde_json::json!({
            "id": id, "title": title, "parent_id": "p", "n": n, "tags": [], "created": created,
        });
        if let Some(note) = note {
            input["note"] = note.into();
        }
        if let Some(due) = due {
            input["due"] = due.into();
        }
        commands.push(("gap.demo.CreateItem", input));
    }
    for (command, input) in commands {
        let input: BTreeMap<String, Node> = input
            .as_object()
            .expect("an object")
            .iter()
            .map(|(name, value)| (name.clone(), node_of(value)))
            .collect();
        let answer = target.execute_command(SemanticCommandRequest {
            command: command.parse().expect("a command"),
            actor: Some(actor.clone()),
            caller: None,
            input: input.clone(),
            correlation: correlation.clone(),
        });
        let (compared, detail) = match answer {
            Ok(result) => {
                let outcome = format!("{:?}", result.outcome.map(|outcome| outcome.to_string()));
                (outcome.clone(), outcome)
            }
            Err(error) => ("refused".to_owned(), error.to_string()),
        };
        lines.push((format!("{command} {input:?}"), compared, detail));
    }
    for (view, params) in ADVERSARY_READS {
        let params: BTreeMap<String, Node> = params
            .iter()
            .map(|(name, value)| {
                (
                    (*name).to_owned(),
                    node_of(&serde_json::from_str(value).expect("JSON")),
                )
            })
            .collect();
        let request = SemanticViewRequest {
            view: view.parse().expect("a view"),
            caller: None,
            params: params.clone(),
            consistency: ess_primitives::consistency::QueryConsistency::Current,
            correlation: correlation.clone(),
            deadline: ess_conformance::target::Deadline::at(
                ess_primitives::time::Timestamp::from_epoch_millis(4_102_444_800_000),
            ),
        };
        let (compared, detail) = match target.query_view_as(request, &actor) {
            Ok(result) => {
                let ids: Vec<&str> = result
                    .rows
                    .iter()
                    .map(|row| row.get("id").and_then(Node::as_text).unwrap_or("?"))
                    .collect();
                let ids = format!("{ids:?}");
                (ids.clone(), ids)
            }
            Err(error) => ("refused".to_owned(), error.to_string()),
        };
        lines.push((format!("{view} {params:?}"), compared, detail));
    }
    lines
}

/// `served` answers every probe as the interpreted target answers it.
fn assert_agrees_with_the_interpreted_target(served: &Harnessed, owed: &[String], label: &str) {
    let interpreted =
        ess_conformance::interpret::Interpreted::for_model(compile_files(&adversary_files()));
    let expected = adversary_transcript(&interpreted);
    let observed = adversary_transcript(served);
    assert_eq!(
        expected.len(),
        observed.len(),
        "{label}: one answer per probe"
    );
    eprintln!("{label} transcript (step | interpreted | generated):");
    for (expected, observed) in expected.iter().zip(&observed) {
        eprintln!("  {} | {} | {}", expected.0, expected.2, observed.2);
    }
    let differences: Vec<String> = expected
        .iter()
        .zip(&observed)
        .filter(|(expected, observed)| expected.1 != observed.1)
        .map(|(expected, observed)| {
            format!(
                "{}: interpreted {} | {label} {}",
                expected.0, expected.2, observed.2
            )
        })
        .collect();
    assert!(
        differences.is_empty(),
        "{label} answers {} of {} probes as the interpreted target does not (owed: {owed:?}):\n{}",
        differences.len(),
        expected.len(),
        differences.join("\n")
    );
}

#[test]
fn adversary_an_optional_parameter_any_comparison_reads_keeps_the_query_owed() {
    let variants = [
        ("Optional<Integer>", "n < param.k"),
        ("Optional<Integer>", "param.k == n"),
        ("Optional<Integer>", "n != param.k"),
        ("Optional<Integer>", "{any: [n == param.k, title == \"a\"]}"),
        ("Optional<Timestamp>", "created >= param.k"),
        (
            "Optional<String>",
            "{all: [{title: {starts_with: {param: k}}}, title != param.k]}",
        ),
    ];
    let mut generated = Vec::new();
    for (type_name, filter) in variants {
        let mut files = adversary_files();
        let demo = &mut files
            .iter_mut()
            .find(|(name, _)| name == "demo.yaml")
            .expect("the example has its demo file")
            .1;
        *demo = demo.replacen(
            "actors:\n",
            &format!(
                "- name: gap.demo.OptionalProbe\n  source: gap.demo.Item\n  consistency: \
                 read_your_writes\n  params:\n  - name: k\n    type: {type_name}\n  filter: \
                 {filter}\n  fields:\n  - name: id\n    type: String\nactors:\n"
            ),
            1,
        );
        *demo = demo.replacen(
            "  - gap.demo.Newest\n",
            "  - gap.demo.Newest\n  - gap.demo.OptionalProbe\n",
            1,
        );
        let ir = compile_files(&files);
        for target in [Target::Rust, Target::Go] {
            let synthesis = synthesize_for(&ir, target).expect("the probe synthesizes");
            if !matches!(
                synthesis
                    .plan
                    .disposition_of(CapabilityKind::ViewQuery, "gap.demo.OptionalProbe"),
                Some(SynthesisDisposition::Obligation { .. })
            ) {
                generated.push(format!(
                    "{target:?}: `{filter}` over a `{type_name}` parameter"
                ));
            }
        }
    }
    assert!(
        generated.is_empty(),
        "an optional parameter a comparison reads is generated:\n{}",
        generated.join("\n")
    );
}

/// The probed views each plan owes, with why.
fn adversary_owed(synthesis: &ess_synth::Synthesis) -> Vec<String> {
    synthesis
        .plan
        .obligations()
        .map(|(capability, obligation)| {
            format!("{}: {}", capability.source, obligation.reason.describes())
        })
        .collect()
}

#[test]
#[ignore = "slow lane: builds the generated Rust queries for typed parameters and compares with the interpreted target"]
fn adversary_rust_typed_parameters_and_orders_answer_as_the_interpreted_target() {
    let ir = compile_files(&adversary_files());
    let synthesis = synthesize_for(&ir, Target::Rust).expect("the probe synthesizes");
    let owed = adversary_owed(&synthesis);
    let scratch = Scratch(
        Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("adversary-rust-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    let tree = scratch.0.join("gap");
    write_tree(&tree, &synthesis);
    let harness = scratch.0.join("harness");
    std::fs::create_dir_all(harness.join("src")).expect("mkdir");
    std::fs::write(
        harness.join("Cargo.toml"),
        format!("{HARNESS_MANIFEST}{EXAMPLE_DEPENDENCIES}"),
    )
    .expect("write");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/workbench-views-harness/main.rs"),
        harness.join("src/main.rs"),
    )
    .expect("the harness copies");
    let target = scratch.0.join("target");
    let (built, log) = cargo(&harness, &target, &["build"]);
    assert!(
        built,
        "the harness builds against the generated ports:\n{log}"
    );
    let served = Harnessed::start(&target.join("debug/harness"), &route_table(&ir), &ir);
    assert_agrees_with_the_interpreted_target(&served, &owed, "rust");
    drop(served);
    drop(scratch);
}

#[test]
#[ignore = "slow lane: builds the generated Go queries for typed parameters and compares with the interpreted target"]
fn adversary_go_typed_parameters_and_orders_answer_as_the_interpreted_target() {
    let Some(go) = go() else {
        eprintln!("no Go toolchain on this machine; the generated Go queries are unchecked here");
        return;
    };
    let ir = compile_files(&adversary_files());
    let synthesis = synthesize_for(&ir, Target::Go).expect("the probe synthesizes to Go");
    let owed = adversary_owed(&synthesis);
    let scratch = Scratch(
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("adversary-go-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    let tree = scratch.0.join("gap");
    write_tree(&tree, &synthesis);
    let harness = scratch.0.join("harness");
    std::fs::create_dir_all(&harness).expect("mkdir");
    std::fs::write(
        harness.join("go.mod"),
        "module gapharness\n\ngo 1.21\n\nrequire example.invalid/gap v0.0.0\n\nreplace \
         example.invalid/gap => ../gap\n",
    )
    .expect("write");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/workbench-views-go-harness/main.go"),
        harness.join("main.go"),
    )
    .expect("the harness copies");
    let binary = scratch.0.join("harness-bin");
    let (built, log) = go_tool(
        &harness,
        &go,
        &["build", "-o", binary.to_str().expect("a UTF-8 path"), "."],
    );
    assert!(
        built,
        "the harness builds against the generated ports:\n{log}"
    );
    let served = Harnessed::start(&binary, &route_table(&ir), &ir);
    assert_agrees_with_the_interpreted_target(&served, &owed, "go");
    drop(served);
    drop(scratch);
}

// ---- a view that selects rows by a caller attribute (ess/39) -----------------------------------

/// A view answering each caller its own account's notes: `filter: account_id ==
/// caller.account_id`, over notes whose account the writing caller's is.
const CALLER_VIEW: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/caller-view-rows.yaml");

/// The reads the harnesses answer, one request per line, tab-separated: `write`, the caller's
/// account and the note's text; or `read` and the caller's account. `-` is a read sent as no
/// caller that states an account.
const CALLER_READS: [(&str, &str, &str); 7] = [
    ("write", "a", "a1"),
    ("write", "b", "b1"),
    ("write", "a", "a2"),
    ("read", "a", ""),
    ("read", "b", ""),
    ("read", "c", ""),
    ("read", "-", ""),
];

/// What the generated query answers each of [`CALLER_READS`]: each caller its own notes, in the
/// order the port lists them, none to a caller with none, and a read sent as no caller refused,
/// named by the attribute and the view, as the interpreted target refuses it.
fn assert_each_caller_reads_its_own_rows(answers: &[String], label: &str) {
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    assert_eq!(
        answers[..6],
        [
            "written",
            "written",
            "written",
            "rows: a1,a2",
            "rows: b1",
            "rows:"
        ],
        "{label}: {answers:?}"
    );
    assert!(
        answers[6].starts_with("none: ")
            && answers[6].contains("account_id")
            && answers[6].contains("example.v.MyNotes"),
        "{label}: a read with no caller is refused by name, not {:?}",
        answers[6]
    );
}

/// Starts `binary` and sends it [`CALLER_READS`], returning its answers.
fn caller_answers(binary: &Path) -> Vec<String> {
    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the harness starts");
    let mut stdin = child.stdin.take().expect("piped");
    let mut stdout = BufReader::new(child.stdout.take().expect("piped"));
    let answers = CALLER_READS
        .iter()
        .map(|(request, account, text)| {
            writeln!(stdin, "{request}\t{account}\t{text}").expect("the harness reads");
            stdin.flush().expect("the harness reads");
            let mut answer = String::new();
            stdout.read_line(&mut answer).expect("the harness answers");
            answer.trim_end().to_owned()
        })
        .collect();
    let _ = child.kill();
    let _ = child.wait();
    answers
}

/// The query of a view whose filter reads the caller is generated: it reads the attribute once,
/// through the context port, before it lists the rows.
#[test]
fn a_view_query_reading_the_caller_is_generated_over_the_context_port() {
    let ir = compile_text(CALLER_VIEW);
    let plan = SynthesisPlan::of(&ir);
    assert!(
        matches!(
            plan.disposition_of(CapabilityKind::ViewQuery, "example.v.MyNotes"),
            Some(SynthesisDisposition::Generated)
        ),
        "{}",
        plan.to_markdown()
    );
    let owed: Vec<_> = plan
        .obligations()
        .filter(|(capability, _)| capability.kind != CapabilityKind::CallerAttribute)
        .collect();
    assert!(
        owed.is_empty(),
        "only the caller's attribute a served command reads is owed: {}",
        plan.to_markdown()
    );
    assert_eq!(
        plan.counts().obligations,
        1,
        "the caller attribute `Write` reads is the one obligation: {}",
        plan.to_markdown()
    );
    let rust = synthesize_for(&ir, Target::Rust).expect("Rust");
    let behaviour = &rust.artifacts["crates/example-types/src/behaviour.rs"].contents;
    let query = &behaviour[behaviour
        .find("impl<P> crate::v::obligations::MyNotesQuery for Generated<P>")
        .expect("MyNotes's query")..];
    assert!(
        query.contains("P: TryContext + NoteStorage")
            && query.contains("self.ports.try_caller_account_id()?")
            && query.contains("caller attribute: account_id, read by example.v.MyNotes"),
        "{query}"
    );
    let go = synthesize_for(&ir, Target::Go).expect("Go");
    let behaviour = &go.artifacts["types/behaviour/behaviour.go"].contents;
    let query = &behaviour[behaviour
        .find("func (b *Generated) MyNotes(")
        .expect("MyNotes's query")..];
    assert!(
        query.contains("readCallerAccountId()")
            && query.contains("caller attribute: account_id, read by example.v.MyNotes"),
        "{query}"
    );
}

/// The variable naming the Rust harness `task caller-view-harness` built.
const CALLER_HARNESS: &str = "ESS_CALLER_VIEW_HARNESS";

/// The harness `task caller-view-harness` built against the Rust query generated from
/// [`CALLER_VIEW`], from the path [`CALLER_HARNESS`] names: a test that runs cargo compiles a crate
/// graph inside its lane (`crates/edge/ess-xtask/tests/no_test_builds.rs`), so it is built once,
/// before the test binaries run. A file that is not executable is made so: an uploaded CI artifact
/// loses its mode bits.
fn caller_harness() -> PathBuf {
    let Some(path) = std::env::var_os(CALLER_HARNESS).map(PathBuf::from) else {
        panic!(
            "{CALLER_HARNESS} is not set: run `task caller-view-harness` and set it to the binary \
             that task names, or run the tests through `task test`, which does both"
        );
    };
    let metadata = std::fs::metadata(&path).unwrap_or_else(|error| {
        panic!(
            "{CALLER_HARNESS}={} names no harness ({error}): run `task caller-view-harness`",
            path.display()
        )
    });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut permissions = metadata.permissions();
        if permissions.mode() & 0o111 == 0 {
            permissions.set_mode(permissions.mode() | 0o755);
            std::fs::set_permissions(&path, permissions).expect("the harness is made executable");
        }
    }
    #[cfg(not(unix))]
    let _ = metadata;
    path
}

#[test]
fn the_generated_rust_query_answers_each_caller_its_own_rows() {
    assert_each_caller_reads_its_own_rows(&caller_answers(&caller_harness()), "rust");
}

#[test]
#[ignore = "slow lane: builds the generated Go query that reads the caller and runs it for two callers"]
fn the_generated_go_query_answers_each_caller_its_own_rows() {
    let Some(go) = go() else {
        eprintln!("no Go toolchain on this machine; the generated Go query is unchecked here");
        return;
    };
    let ir = compile_text(CALLER_VIEW);
    let synthesis = synthesize_for(&ir, Target::Go).expect("the model synthesizes to Go");
    let scratch = Scratch(
        Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("caller-view-go-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    write_tree(&scratch.0.join("example"), &synthesis);
    let harness = scratch.0.join("harness");
    std::fs::create_dir_all(&harness).expect("mkdir");
    std::fs::write(
        harness.join("go.mod"),
        "module callerharness\n\ngo 1.21\n\nrequire example.invalid/example v0.0.0\n\nreplace \
         example.invalid/example => ../example\n",
    )
    .expect("write");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/caller-view-go-harness/main.go"),
        harness.join("main.go"),
    )
    .expect("the harness copies");
    let binary = scratch.0.join("harness-bin");
    let (built, log) = go_tool(
        &harness,
        &go,
        &["build", "-o", binary.to_str().expect("a UTF-8 path"), "."],
    );
    assert!(
        built,
        "the harness builds against the generated query:\n{log}"
    );
    assert_each_caller_reads_its_own_rows(&caller_answers(&binary), "go");
    drop(scratch);
}
