//! Generated Rust and Go behaviour for a command guarded by a row set
//! (`docs/design/filtered-related-reads.md`; beyond10x/ess#228, #299): the behaviour lists the
//! selector's entity through its storage port, keeps every row whose membership is unknown as a
//! possible member, and decides `exists`, `count` and `forall` by the three-valued table the
//! interpreted target reads, so a test the unknown rows leave undecided selects no branch. The
//! selector reads a candidate row, the input and, from ess/39, the caller.
//!
//! What stays owed is named: a row-set command that acts on a row the input names, and the read of
//! the one row a selector selects.
//!
//! The Rust harness is not built here: a test that runs cargo compiles a crate graph inside its
//! lane (`crates/edge/ess-xtask/tests/no_test_builds.rs`). `task row-sets-harness` generates the
//! Rust behaviour from `fixtures/row-sets/model.yaml.in` and builds the harness once, before the
//! test binaries run, and the Rust case runs the binary `ESS_ROW_SETS_HARNESS` names. Without it
//! that case fails, naming the task.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ess_compiler::ir::{EssIr, ResolvedTypeRef};
use ess_compiler::resolve::compile_locating;
use ess_compiler::source::SourceMap;
use ess_conformance::target::{ConformanceTarget, ScenarioContext, SemanticCommandRequest};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use ess_primitives::node::Node;
use ess_synth::{synthesize_for, CapabilityKind, SynthesisDisposition, SynthesisPlan, Target};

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

/// Of the fixtures' row-set commands, those reading nothing else owed are generated; one reading
/// the one row a selector selects, and one acting on a row the input names, stay owed, named.
#[test]
fn a_row_set_command_is_generated_unless_it_reads_something_else_owed() {
    let reads = SynthesisPlan::of(&compile_text(READS));
    for command in ["demo.jobs.CheckLimit", "demo.jobs.Record"] {
        assert_eq!(
            reads.disposition_of(CapabilityKind::CommandBehavior, command),
            Some(&SynthesisDisposition::Generated),
            "{}",
            reads.to_markdown()
        );
    }
    for (command, names) in [
        (
            "demo.jobs.Retry",
            "a read of the one row a selector selects",
        ),
        (
            "demo.jobs.Close",
            "a guard over the rows a selector selects on a command acting on a row the input names",
        ),
    ] {
        let why = owed(&reads, command);
        assert!(
            why.contains(names),
            "`{command}` is owed for {names}, not: {why}"
        );
    }
    let unique = SynthesisPlan::of(&compile_text(UNIQUE));
    assert_eq!(
        unique.disposition_of(CapabilityKind::CommandBehavior, "demo.binding.BindIdentity"),
        Some(&SynthesisDisposition::Generated),
        "{}",
        unique.to_markdown()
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

/// What an adopter asks of a row-set guard: the command generated, so its served entry point
/// starts with no unmet obligation, and the Rust and Go behaviours list the entity's rows.
#[test]
fn a_row_set_guard_over_rows_an_input_selects_is_generated() {
    let ir = compile_text(OWNER_HOLDS_A_ROW);
    let plan = SynthesisPlan::of(&ir);
    assert_eq!(
        plan.disposition_of(CapabilityKind::CommandBehavior, "demo.items.CreateItem"),
        Some(&SynthesisDisposition::Generated),
        "{}",
        plan.to_markdown()
    );
    assert_eq!(plan.counts().obligations, 0, "{}", plan.to_markdown());
    let rust = synthesize_for(&ir, Target::Rust).expect("Rust");
    let behaviour = &rust.artifacts["crates/demo-types/src/behaviour.rs"].contents;
    assert!(
        behaviour.contains("fn list(&self) -> Vec<crate::items::ItemSnapshot>;")
            && behaviour.contains("ItemStorage::list(&self.ports)"),
        "{behaviour}"
    );
    let go = synthesize_for(&ir, Target::Go).expect("Go");
    let behaviour = &go.artifacts["types/behaviour/behaviour.go"].contents;
    assert!(behaviour.contains(".ItemStorage.List()"), "{behaviour}");
}

// ---- the generated behaviours answer as the interpreted target ----------------------------------

/// A shelf of items, and one command per row-set test: `Claim` refuses while the caller's account
/// holds an item of the owner (`exists`, a selector reading the input and the caller), `Crowd`
/// while the owner holds more than one (`count`), `Fit` accepts while every item of the owner fits
/// the limit (`forall`), and `Unlabelled` accepts while no item carries the label (`exists:
/// false`, over an `Optional` field read where it is defined).
const ROW_SETS: &str = include_str!("fixtures/row-sets/model.yaml.in");

/// The probe, one request per row: the command, the account of the caller it is sent as (`-`: a
/// caller whose credential states none), and its input as `field=value` pairs. Every set is empty
/// at first; then the shelf holds one item of `a` labelled `x`, then a second of `a` with no label.
/// Sent as no account, `Claim`'s selector is unknown of every item: over no item it is decided,
/// over one it selects no branch.
const PROBE: &[(&str, &str, &[&str])] = &[
    ("rows.shelf.Claim", "-", &["owner=a"]),
    ("rows.shelf.Claim", "acct-1", &["owner=a"]),
    ("rows.shelf.Crowd", "acct-1", &["owner=a"]),
    ("rows.shelf.Fit", "acct-1", &["owner=a", "limit=0"]),
    ("rows.shelf.Unlabelled", "acct-1", &["label=x"]),
    (
        "rows.shelf.Shelve",
        "acct-1",
        &["owner=a", "account_id=acct-1", "size=2", "label=x"],
    ),
    ("rows.shelf.Claim", "acct-1", &["owner=a"]),
    ("rows.shelf.Claim", "acct-2", &["owner=a"]),
    ("rows.shelf.Claim", "acct-1", &["owner=b"]),
    ("rows.shelf.Claim", "-", &["owner=a"]),
    ("rows.shelf.Crowd", "acct-1", &["owner=a"]),
    ("rows.shelf.Fit", "acct-1", &["owner=a", "limit=1"]),
    ("rows.shelf.Fit", "acct-1", &["owner=a", "limit=2"]),
    ("rows.shelf.Unlabelled", "acct-1", &["label=x"]),
    ("rows.shelf.Unlabelled", "acct-1", &["label=y"]),
    (
        "rows.shelf.Shelve",
        "acct-2",
        &["owner=a", "account_id=acct-2", "size=1"],
    ),
    ("rows.shelf.Crowd", "acct-1", &["owner=a"]),
    ("rows.shelf.Crowd", "acct-1", &["owner=b"]),
    ("rows.shelf.Claim", "acct-2", &["owner=a"]),
    ("rows.shelf.Claim", "acct-3", &["owner=a"]),
    ("rows.shelf.Fit", "acct-1", &["owner=a", "limit=2"]),
    ("rows.shelf.Fit", "acct-1", &["owner=a", "limit=1"]),
    ("rows.shelf.Unlabelled", "acct-1", &["label=x"]),
    ("rows.shelf.Unlabelled", "acct-1", &["label=y"]),
];

/// What one probe request was answered: the declared outcome, or `none` — a typed refusal of a
/// request no declared branch answers, which is what a test the unknown rows leave undecided
/// selects.
fn interpreted_answers(ir: &EssIr) -> Vec<String> {
    let target = ess_conformance::interpret::Interpreted::for_model(ir.clone());
    let correlation =
        ess_primitives::ids::CorrelationId::new("row-set-probe").expect("a correlation");
    target
        .begin_scenario(&ScenarioContext::new(
            "rows.shelf/authored/row-set-probe"
                .parse()
                .expect("a scenario id"),
            correlation.clone(),
        ))
        .expect("the scenario opens");
    PROBE
        .iter()
        .map(|(command, account, pairs)| {
            let declared = ir
                .commands()
                .values()
                .find(|declared| declared.name.to_string() == *command)
                .expect("a probed command is declared");
            let mut input = BTreeMap::new();
            for pair in *pairs {
                let (field, value) = pair.split_once('=').expect("field=value");
                let declared = declared
                    .input
                    .iter()
                    .find(|declared| declared.name == field)
                    .expect("a probed field is declared");
                let value = match declared.type_ref.required() {
                    ResolvedTypeRef::Primitive {
                        name: ess_domain::types::Primitive::Integer,
                    } => serde_json::from_str(value).expect("an integer"),
                    _ => Node::Text((*value).to_owned()),
                };
                input.insert(field.to_owned(), value);
            }
            let answer = target.execute_command(SemanticCommandRequest {
                command: command.parse().expect("a command"),
                actor: Some("rows.shelf.User".parse().expect("an actor")),
                caller: (*account != "-").then(|| {
                    BTreeMap::from([("account_id".to_owned(), Node::Text((*account).to_owned()))])
                }),
                input,
                correlation: correlation.clone(),
            });
            match answer {
                Ok(result) => result
                    .outcome
                    .map_or_else(|| "none".to_owned(), |outcome| outcome.outcome.to_string()),
                Err(_) => "none".to_owned(),
            }
        })
        .collect()
}

/// A scratch directory, removed on drop.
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

/// Runs `program` with `arguments` in `directory`, returning whether it succeeded and its output.
fn run(
    directory: &Path,
    program: &str,
    arguments: &[&str],
    env: &[(&str, &str)],
) -> (bool, String) {
    let mut command = Command::new(program);
    command.args(arguments).current_dir(directory);
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command.output().expect("the tool runs");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// A harness process speaking the probe's line protocol: one request line out, one answer back.
struct Harness {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Harness {
    fn start(binary: &Path) -> Self {
        let mut child = Command::new(binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the harness starts");
        let stdin = child.stdin.take().expect("piped");
        let stdout = BufReader::new(child.stdout.take().expect("piped"));
        Self {
            child,
            stdin,
            stdout,
        }
    }

    /// Every probe request's answer: an outcome name, or `none` with why.
    fn answers(&mut self) -> Vec<String> {
        PROBE
            .iter()
            .map(|(command, account, pairs)| {
                let mut line = format!("{command}\t{account}");
                for pair in *pairs {
                    line.push('\t');
                    line.push_str(pair);
                }
                writeln!(self.stdin, "{line}").expect("the harness reads");
                self.stdin.flush().expect("the harness reads");
                let mut answer = String::new();
                self.stdout
                    .read_line(&mut answer)
                    .expect("the harness answers");
                answer.trim_end().to_owned()
            })
            .collect()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `observed` answers every probe request as the interpreted target does, a refusal of an
/// undecided request as one too.
fn assert_answers_as_the_interpreted_target(ir: &EssIr, observed: &[String], label: &str) {
    let expected = interpreted_answers(ir);
    assert_eq!(
        expected.len(),
        observed.len(),
        "{label}: one answer per request"
    );
    let differences: Vec<String> = PROBE
        .iter()
        .zip(expected.iter().zip(observed))
        .filter(|(_, (expected, observed))| {
            observed.split(':').next().unwrap_or_default() != expected.as_str()
        })
        .map(|((command, account, pairs), (expected, observed))| {
            format!("{command} as {account} {pairs:?}: interpreted {expected} | {label} {observed}")
        })
        .collect();
    assert!(
        differences.is_empty(),
        "{label} answers {} of {} requests otherwise:\n{}",
        differences.len(),
        PROBE.len(),
        differences.join("\n")
    );
    // The probe reaches every outcome and the undecided answer, so agreeing is not vacuous.
    for answer in [
        "claimed",
        "free",
        "crowded",
        "roomy",
        "fits",
        "too-big",
        "unlabelled",
        "labelled",
        "none",
    ] {
        assert!(
            expected.iter().any(|expected| expected == answer),
            "the probe reaches `{answer}`"
        );
    }
}

/// The fixture harnesses, as committed.
fn harness(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .expect("the harness is readable")
}

#[test]
fn every_row_set_command_of_the_probe_is_generated() {
    let ir = compile_text(ROW_SETS);
    let plan = SynthesisPlan::of(&ir);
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
        "the caller attribute `Claim` reads is the one obligation: {}",
        plan.to_markdown()
    );
}

/// The variable naming the Rust harness `task row-sets-harness` built.
const HARNESS: &str = "ESS_ROW_SETS_HARNESS";

/// The harness `task row-sets-harness` built against the Rust behaviour generated from
/// `fixtures/row-sets/model.yaml.in`, from the path [`HARNESS`] names. A file that is not
/// executable is made so: an uploaded CI artifact loses its mode bits.
fn rust_harness() -> PathBuf {
    let Some(path) = std::env::var_os(HARNESS).map(PathBuf::from) else {
        panic!(
            "{HARNESS} is not set: run `task row-sets-harness` and set it to the binary that \
             task names, or run the tests through `task test`, which does both"
        );
    };
    let metadata = std::fs::metadata(&path).unwrap_or_else(|error| {
        panic!(
            "{HARNESS}={} names no harness ({error}): run `task row-sets-harness`",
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
fn the_generated_rust_row_set_guards_answer_as_the_interpreted_target() {
    let ir = compile_text(ROW_SETS);
    let observed = Harness::start(&rust_harness()).answers();
    assert_answers_as_the_interpreted_target(&ir, &observed, "rust");
}

#[test]
#[ignore = "slow lane: builds the generated Go row-set guards and compares them with the interpreted target"]
fn the_generated_go_row_set_guards_answer_as_the_interpreted_target() {
    if !run(Path::new("."), "go", &["version"], &[]).0 {
        eprintln!(
            "no Go toolchain on this machine; the generated Go row-set guards are unchecked here"
        );
        return;
    }
    let ir = compile_text(ROW_SETS);
    let synthesis = synthesize_for(&ir, Target::Go).expect("the probe synthesizes to Go");
    let scratch = Scratch(
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("row-sets-go-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    write_tree(&scratch.0.join("rows"), &synthesis);
    let module = scratch.0.join("harness");
    std::fs::create_dir_all(&module).expect("mkdir");
    std::fs::write(
        module.join("go.mod"),
        "module rowsharness\n\ngo 1.21\n\nrequire example.invalid/rows v0.0.0\n\nreplace \
         example.invalid/rows => ../rows\n",
    )
    .expect("write");
    std::fs::write(
        module.join("main.go"),
        harness("row-sets-go-harness/main.go"),
    )
    .expect("write the harness");
    let binary = scratch.0.join("harness-bin");
    let (built, log) = run(
        &module,
        "go",
        &["build", "-o", binary.to_str().expect("a UTF-8 path"), "."],
        &[
            ("GOFLAGS", "-mod=mod -buildvcs=false"),
            ("GOPROXY", "off"),
            ("GOWORK", "off"),
        ],
    );
    assert!(
        built,
        "the generated behaviour and its harness build:\n{log}"
    );
    let observed = Harness::start(&binary).answers();
    assert_answers_as_the_interpreted_target(&ir, &observed, "go");
}
