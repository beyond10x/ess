//! Every repository model synthesized once per run, for the tests that walk them all.
//!
//! Synthesizing the repository's 400-odd models takes about a minute in a test build, and several
//! tests read every model's suite or refusals: each one synthesizing them all again is the cost the
//! organization rule `Tests stay fast` names (an expensive product is made once, never per test).
//! `task synthesized-corpus` runs the ignored `write_the_synthesized_corpus`
//! (`tests/synthesized_corpus.rs`), which writes one [`Entry`] per model of [`models`] to
//! `corpus.jsonl` under `ESS_SYNTHESIZED_CORPUS_WRITE` and one [`AtJobs`] per model to
//! `jobs-1.jsonl`, and last a `key` naming the tree and the build it was written from ([`key`]);
//! then one generator per other job count of [`JOBS`] adds `jobs-<n>.jsonl` ([`write_at`]), each a
//! test of its own under the 60 s a test may take. A test reads it through [`entries`] and
//! [`lines_at`] where `ESS_SYNTHESIZED_CORPUS` names the directory (`task test-slow` sets it),
//! refuses one whose key is not this tree's, and makes the entries itself where the variable is
//! unset, so a bare `cargo test` still runs.
//!
//! The walker is the one `synthesis_suite_bytes_table.rs` pins every model's bytes with: each ESS
//! source file alone, and each directory holding a `system.yaml` as one system, as the `ess` CLI
//! reads a specification directory.
#![allow(dead_code)]

use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ess_compiler::ir::EssIr;
use ess_compiler::{resolve::compile, source::SourceMap};
use ess_conformance::synthesize::{synthesize, with_jobs};
use ess_conformance::ConformanceSuite;
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The directory of a written corpus, for the tests that read it.
pub const CORPUS: &str = "ESS_SYNTHESIZED_CORPUS";

/// Where `write_the_synthesized_corpus` writes the corpus.
pub const CORPUS_WRITE: &str = "ESS_SYNTHESIZED_CORPUS_WRITE";

/// The models no walk synthesizes, each pinned as `EXCLUDED` in the whole-suite table:
/// `conditional-measures-generated.yaml` is the most costly to synthesize (about 224 s in a debug
/// build once, 55 to 60 s on 2026-11-29, about 20 s since the arrangement search decides each row
/// once, 2026-11-30). Its suite bytes are pinned by the slow probe
/// `adversary_244b_window_free_bytes` (`#[ignore = "slow lane: ..."]`, run by `task test-slow`), as
/// `external_beside_held_guard.rs` excludes it.
pub const UNAFFORDABLE: &[&str] =
    &["crates/generate/ess-synth/tests/fixtures/conditional-measures-generated.yaml"];

/// The crates whose `src/` synthesis runs through: `ess-conformance` and what it depends on
/// (`ess-gen` through `ess-transport` and `ess-http`, `ess-compiler`, `ess-domain`,
/// `ess-primitives`, `ess-yaml`). `ess-synth` depends on `ess-conformance`, so it is not here.
pub const SYNTHESIS_CRATES: &[&str] = &[
    "ess-compiler",
    "ess-conformance",
    "ess-domain",
    "ess-gen",
    "ess-http",
    "ess-primitives",
    "ess-transport",
    "ess-yaml",
];

/// The repository root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

/// `count:sha256` of `bytes`, as the tables print a digest.
pub fn digest(bytes: &[u8]) -> String {
    let hex = Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        });
    format!("{hex}:{}", bytes.len())
}

/// Every YAML file under `dir`, recursively, leaving out build, dependency, Git and plan-store
/// directories.
pub fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if !["target", "node_modules", ".git", ".engineering"].contains(&name.as_str()) {
                walk(&path, out);
            }
        } else if path
            .extension()
            .is_some_and(|ext| ext == "yaml" || ext == "yml")
        {
            out.push(path);
        }
    }
}

/// Whether a YAML file is an ESS source: a line starts `format: ess/`.
pub fn is_ess_source(text: &str) -> bool {
    text.lines().any(|line| line.starts_with("format: ess/"))
}

/// The documents and sources of one model; `None` for one that does not parse.
pub type Model = Option<(Vec<(Source, RawSpecFile)>, SourceMap)>;

/// Every model this tree holds, by label: each ESS source file alone, and each directory holding a
/// `system.yaml` as one system of every YAML file under it, as the `ess` CLI reads a specification
/// directory.
pub fn models(root: &Path) -> Vec<(String, Model)> {
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort();
    let mut found = Vec::new();
    let mut systems = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        if !is_ess_source(&text) {
            continue;
        }
        if path.file_name().is_some_and(|name| name == "system.yaml") {
            systems.push(path.parent().unwrap().to_path_buf());
        }
        let label = path.strip_prefix(root).unwrap().display().to_string();
        let model = RawSpecFile::parse(&text).ok().map(|raw| {
            let mut sources = SourceMap::new();
            sources.insert(label.clone(), text.clone());
            (vec![(Source::new(label.clone()), raw)], sources)
        });
        found.push((label, model));
    }
    for dir in systems {
        let mut members = Vec::new();
        walk(&dir, &mut members);
        members.sort();
        let mut sources = SourceMap::new();
        let mut documents = Vec::new();
        let mut unparsed = false;
        for path in members {
            let text = std::fs::read_to_string(&path).unwrap();
            let label = path.strip_prefix(&dir).unwrap().display().to_string();
            match RawSpecFile::parse(&text) {
                Ok(raw) => {
                    sources.insert(label.clone(), text);
                    documents.push((Source::new(label), raw));
                }
                Err(_) => unparsed = true,
            }
        }
        let name = dir.strip_prefix(root).unwrap().display().to_string();
        found.push((
            format!("system-dir:{name}"),
            (!unparsed).then_some((documents, sources)),
        ));
    }
    found
}

/// A model compiled, or the stage it stopped at.
pub fn compiled(model: Model) -> Result<EssIr, &'static str> {
    let (documents, sources) = model.ok_or("PARSE")?;
    let spec = Specification::assemble(documents).map_err(|_| "ASSEMBLE")?;
    compile(&spec, &sources).map_err(|_| "COMPILE")
}

/// The count and digest of `items` as each prints, one per line, in synthesis order.
pub fn listed<T: ToString>(items: &[T]) -> String {
    let printed: Vec<String> = items.iter().map(ToString::to_string).collect();
    format!(
        "{} {}",
        printed.len(),
        digest(printed.join("\n").as_bytes())
    )
}

/// Every file under `dir`, recursively, in no order.
fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// The SHA-256 of the sources of synthesis, the crate count and the model count. It hashes, as
/// sorted records, every file under `src/` of each crate of [`SYNTHESIS_CRATES`] found under
/// `crates/<area>/<crate>/` (`S`, by path) and every model file [`walk`] finds (`M`, by label).
/// Manifests, lock files and `.tsv` tables are not hashed, so a version bump re-stamps nothing.
pub fn sources_digest(root: &Path) -> (String, usize, usize) {
    let mut records: Vec<(u8, String, Vec<u8>)> = Vec::new();
    let mut crates = 0;
    for area in std::fs::read_dir(root.join("crates")).unwrap() {
        let area = area.unwrap().path();
        let Ok(members) = std::fs::read_dir(&area) else {
            continue;
        };
        for member in members {
            let member = member.unwrap().path();
            let name = member.file_name().unwrap().to_string_lossy().to_string();
            if !SYNTHESIS_CRATES.contains(&name.as_str()) || !member.join("src").is_dir() {
                continue;
            }
            crates += 1;
            let mut files = Vec::new();
            files_under(&member.join("src"), &mut files);
            for file in files {
                let label = file
                    .strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                records.push((b'S', label, std::fs::read(&file).unwrap()));
            }
        }
    }
    let mut yaml = Vec::new();
    walk(root, &mut yaml);
    let mut models = 0;
    for path in yaml {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !is_ess_source(&text) {
            continue;
        }
        models += 1;
        let label = path.strip_prefix(root).unwrap().display().to_string();
        records.push((b'M', label, text.into_bytes()));
    }
    records.sort_by(|a, b| (a.0, a.1.as_bytes()).cmp(&(b.0, b.1.as_bytes())));
    let mut hasher = Sha256::new();
    for (kind, label, bytes) in &records {
        hasher.update([*kind, 0]);
        hasher.update(label.as_bytes());
        hasher.update([0]);
        hasher.update(bytes.len().to_string().as_bytes());
        hasher.update([0]);
        hasher.update(bytes);
    }
    let hex = hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        });
    (hex, crates, models)
}

/// How this build reads a JSON number: `serde_json`'s `arbitrary_precision`, which the workspace
/// build has on and the feature-off build off, keeps every digit of one.
fn numbers() -> &'static str {
    let wide = "100000000000000000001";
    let read: serde_json::Value = serde_json::from_str(wide).unwrap();
    let text = read.to_string();
    if text == wide {
        "arbitrary-precision"
    } else {
        "binary64"
    }
}

/// What a corpus was written from: the sources of synthesis and every model ([`sources_digest`]),
/// the crate version, and how the build reads numbers. A corpus whose key is not the reader's is
/// another tree's or another build's.
pub fn key(root: &Path) -> String {
    let (sources, crates, models) = sources_digest(root);
    format!(
        "sources={sources}\tcrates={crates}\tmodels={models}\tversion={}\tnumbers={}\n",
        env!("CARGO_PKG_VERSION"),
        numbers()
    )
}

/// One refusal of a synthesis, as the tests read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalText {
    /// The scenario refused, where one is.
    pub scenario: Option<String>,
    /// The refusal's code (`Refusal::code`).
    pub code: String,
    /// Its cause's code (`RefusalCause::code`).
    pub cause_code: String,
    /// Its cause, as it prints.
    pub cause: String,
    /// The whole refusal, as it prints.
    pub text: String,
}

/// One model of [`models`] and what synthesis made of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The model's label.
    pub label: String,
    /// `SYNTHESIZED`, or where it stopped: `PARSE`, `ASSEMBLE`, `COMPILE`, `EXCLUDED` (one of
    /// [`UNAFFORDABLE`]) or `PANIC` (synthesis panicked, the message in `panic`).
    pub stage: String,
    /// The panic message of a synthesis that panicked.
    pub panic: Option<String>,
    /// The suite, as `serde_json` writes a [`ConformanceSuite`].
    pub suite: Option<String>,
    /// The refusals, in synthesis order.
    pub refusals: Vec<RefusalText>,
    /// The model's line of `tests/fixtures/synthesis-suite-bytes-table.tsv`.
    pub line: String,
}

impl Entry {
    /// The suite, where synthesis made one.
    pub fn suite(&self) -> Option<ConformanceSuite> {
        self.suite.as_ref().map(|json| {
            serde_json::from_str(json)
                .unwrap_or_else(|error| panic!("{}: the stored suite reads: {error}", self.label))
        })
    }
}

/// The entry of the model `label`: compiled, then synthesized at the job count of the thread
/// (`with_jobs`).
pub fn entry(label: &str, model: Model) -> Entry {
    entry_of(label, &compiled(model))
}

/// [`entry`], of the model `label` as [`compiled`] compiled it.
pub fn entry_of(label: &str, ir: &Result<EssIr, &'static str>) -> Entry {
    let stopped = |stage: &str| Entry {
        label: label.to_owned(),
        stage: stage.to_owned(),
        panic: None,
        suite: None,
        refusals: Vec::new(),
        line: format!("{label}\t{stage}"),
    };
    if UNAFFORDABLE.contains(&label) {
        return stopped("EXCLUDED");
    }
    let ir = match ir {
        Ok(ir) => ir,
        Err(stage) => return stopped(stage),
    };
    let synthesis = match catch_unwind(AssertUnwindSafe(|| synthesize(ir))) {
        Ok(synthesis) => synthesis,
        Err(panic) => {
            let mut entry = stopped("PANIC");
            entry.panic = Some(panic_message(&*panic));
            return entry;
        }
    };
    let canonical = synthesis
        .suite
        .to_canonical_json()
        .unwrap_or_else(|error| format!("SUITE-ERROR {error:?}"));
    let line = format!(
        "{label}\tsuite={} {}\trefusals={}\tnotes={}\toutside={}",
        synthesis.suite.scenarios.len(),
        digest(canonical.as_bytes()),
        listed(&synthesis.refusals),
        listed(&synthesis.notes),
        listed(&synthesis.outside),
    );
    Entry {
        label: label.to_owned(),
        stage: "SYNTHESIZED".to_owned(),
        panic: None,
        suite: Some(serde_json::to_string(&synthesis.suite).expect("a suite serializes")),
        refusals: synthesis
            .refusals
            .iter()
            .map(|refusal| RefusalText {
                scenario: refusal.scenario.as_ref().map(ToString::to_string),
                code: refusal.code().to_string(),
                cause_code: refusal.cause.code().to_string(),
                cause: refusal.cause.to_string(),
                text: refusal.to_string(),
            })
            .collect(),
        line,
    }
}

/// The job counts the corpus synthesizes every model and component at: one, which the tables pin,
/// and two and seven, for the check that synthesis writes the same bytes at any job count
/// (`synthesis_suite_bytes_table.rs`).
pub const JOBS: [usize; 3] = [1, 2, 7];

/// What one model writes at one job count: its line of the whole-suite table and one line per
/// component it declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtJobs {
    /// The model's label.
    pub label: String,
    /// The job count.
    pub jobs: usize,
    /// Its line of `tests/fixtures/synthesis-suite-bytes-table.tsv`, as [`Entry::line`].
    pub line: String,
    /// Its lines of `tests/fixtures/synthesis-component-suites-table.tsv` ([`component_lines`]).
    pub components: Vec<String>,
}

/// The file of the corpus that holds every model's [`AtJobs`] at `jobs` jobs.
pub fn jobs_file(jobs: usize) -> String {
    format!("jobs-{jobs}.jsonl")
}

/// The message a panic carried.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|it| (*it).to_owned()))
        .unwrap_or_default()
}

/// One line per component of a model that compiles and declares one, synthesized at the job count
/// of the thread: the component's suite and the scenarios it leaves to another component. A
/// component whose synthesis panics has a `PANIC` line naming the message. None for any other model.
pub fn component_lines(label: &str, ir: &Result<EssIr, &'static str>) -> Vec<String> {
    if UNAFFORDABLE.contains(&label) {
        return Vec::new();
    }
    let Ok(ir) = ir else {
        return Vec::new();
    };
    ir.components()
        .keys()
        .map(|component| {
            let made = catch_unwind(AssertUnwindSafe(|| {
                ess_conformance::synthesize::synthesize_for(ir, component.as_str())
                    .expect("a component the model declares is synthesized")
            }));
            let synthesis = match made {
                Ok(synthesis) => synthesis,
                Err(panic) => {
                    return format!("{label}\t{component}\tPANIC {}", panic_message(&*panic));
                }
            };
            let suite = synthesis
                .suite
                .to_canonical_json()
                .unwrap_or_else(|error| format!("SUITE-ERROR {error:?}"));
            format!(
                "{label}\t{component}\tsuite={} {}\toutside={}",
                synthesis.suite.scenarios.len(),
                digest(suite.as_bytes()),
                listed(&synthesis.outside),
            )
        })
        .collect()
}

/// `jobs` as a job count.
fn job_count(jobs: usize) -> NonZeroUsize {
    NonZeroUsize::new(jobs).expect("a job count is positive")
}

/// What the model `label` writes at `jobs` jobs ([`AtJobs`]).
pub fn at_jobs(label: &str, model: Model, jobs: usize) -> AtJobs {
    let ir = compiled(model);
    with_jobs(job_count(jobs), || AtJobs {
        label: label.to_owned(),
        jobs,
        line: entry_of(label, &ir).line,
        components: component_lines(label, &ir),
    })
}

/// `make` of every model of `models` whose label `keep` takes, on as many threads as the machine
/// has, in walk order; with each one's time.
fn spread<T: Send>(
    models: Vec<(String, Model)>,
    keep: &dyn Fn(&str) -> bool,
    make: &(dyn Fn(&str, Model) -> T + Sync),
) -> Vec<(T, Duration)> {
    let work: Vec<Mutex<Option<(String, Model)>>> = models
        .into_iter()
        .filter(|(label, _)| keep(label))
        .map(|model| Mutex::new(Some(model)))
        .collect();
    let done: Vec<Mutex<Option<(T, Duration)>>> = work.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    std::thread::scope(|scope| {
        for _ in 0..threads.min(work.len()) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(slot) = work.get(at) else {
                    return;
                };
                let (label, model) = slot.lock().unwrap().take().expect("each model once");
                let started = Instant::now();
                let product = make(&label, model);
                *done[at].lock().unwrap() = Some((product, started.elapsed()));
            });
        }
    });
    done.into_iter()
        .map(|slot| slot.into_inner().unwrap().expect("every model made"))
        .collect()
}

/// The entries of the models of `models` whose label `keep` takes, each synthesized at one job, made
/// on as many threads as the machine has, in walk order; with each one's time.
pub fn made(models: Vec<(String, Model)>, keep: &dyn Fn(&str) -> bool) -> Vec<(Entry, Duration)> {
    spread(models, keep, &|label, model| {
        with_jobs(job_count(1), || entry(label, model))
    })
}

/// What the models of `models` whose label `keep` takes write at `jobs` jobs, made as [`made`]
/// makes the entries.
pub fn made_at(
    models: Vec<(String, Model)>,
    keep: &dyn Fn(&str) -> bool,
    jobs: usize,
) -> Vec<(AtJobs, Duration)> {
    spread(models, keep, &|label, model| at_jobs(label, model, jobs))
}

/// Prints the ten slowest of `made`, by label.
fn print_slowest<T>(made: &[(T, Duration)], label: impl Fn(&T) -> &str) {
    let mut slowest: Vec<(Duration, &str)> = made
        .iter()
        .map(|(entry, took)| (*took, label(entry)))
        .collect();
    slowest.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (took, label) in slowest.iter().take(10) {
        eprintln!("{:>9.3}s\t{label}", took.as_secs_f64());
    }
}

/// `items`, one JSON line each.
fn json_lines<'i, T: Serialize + 'i>(items: impl IntoIterator<Item = &'i T>) -> String {
    let mut lines = String::new();
    for item in items {
        lines.push_str(&serde_json::to_string(item).expect("an entry serializes"));
        lines.push('\n');
    }
    lines
}

/// Writes the corpus of every model of this tree at one job to `out`: `corpus.jsonl` ([`Entry`])
/// and `jobs-1.jsonl` ([`AtJobs`]), made of one synthesis of each model, then `key`, so a corpus cut
/// short has no key and is refused. [`write_at`] adds the other job counts. Returns how many
/// entries it wrote.
pub fn write(out: &Path) -> usize {
    let root = root();
    let started = Instant::now();
    let made = spread(models(&root), &|_| true, &|label, model| {
        let ir = compiled(model);
        with_jobs(job_count(1), || {
            let entry = entry_of(label, &ir);
            let at = AtJobs {
                label: label.to_owned(),
                jobs: 1,
                line: entry.line.clone(),
                components: component_lines(label, &ir),
            };
            (entry, at)
        })
    });
    print_slowest(&made, |(entry, _)| entry.label.as_str());
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).unwrap();
    std::fs::write(
        out.join("corpus.jsonl"),
        json_lines(made.iter().map(|((entry, _), _)| entry)),
    )
    .unwrap();
    std::fs::write(
        out.join(jobs_file(1)),
        json_lines(made.iter().map(|((_, at), _)| at)),
    )
    .unwrap();
    std::fs::write(out.join("key"), key(&root)).unwrap();
    eprintln!(
        "wrote {} entries to {} in {:.1} s",
        made.len(),
        out.display(),
        started.elapsed().as_secs_f64()
    );
    made.len()
}

/// Adds to the corpus [`write`] wrote to `out` what every model writes at `jobs` jobs:
/// `jobs-<jobs>.jsonl`, written whole or not at all. Refused where `out` holds no corpus of this
/// tree. Returns how many models it wrote.
pub fn write_at(out: &Path, jobs: usize) -> usize {
    assert!(
        JOBS.contains(&jobs) && jobs != 1,
        "{jobs} jobs: the corpus holds one job, written by `write`, and {:?}",
        &JOBS[1..]
    );
    let root = root();
    let stored = std::fs::read_to_string(out.join("key")).unwrap_or_default();
    assert_eq!(
        stored,
        key(&root),
        "{} holds no corpus of this tree at one job: write it first \
         (`write_the_synthesized_corpus`, `task synthesized-corpus`)",
        out.display()
    );
    let started = Instant::now();
    let made = made_at(models(&root), &|_| true, jobs);
    print_slowest(&made, |at| at.label.as_str());
    let file = jobs_file(jobs);
    let part = out.join(format!("{file}.part"));
    std::fs::write(&part, json_lines(made.iter().map(|(at, _)| at))).unwrap();
    std::fs::rename(&part, out.join(&file)).unwrap();
    eprintln!(
        "wrote {} models at {jobs} jobs to {} in {:.1} s",
        made.len(),
        out.join(&file).display(),
        started.elapsed().as_secs_f64()
    );
    made.len()
}

/// The lines of `file` in the corpus at `corpus`, each read as a `T`, whose label `keep` takes, in
/// walk order; refused, naming the task that writes it, where the corpus or the file is missing or
/// its key is not this tree's.
fn read_file<T: serde::de::DeserializeOwned>(
    corpus: &Path,
    file: &str,
    keep: &dyn Fn(&str) -> bool,
    label: impl Fn(&T) -> &str,
) -> Vec<T> {
    let rewrite = "write it again with `task synthesized-corpus`, or unset ESS_SYNTHESIZED_CORPUS \
                   to synthesize every model in the test";
    let stored = std::fs::read_to_string(corpus.join("key")).unwrap_or_else(|error| {
        panic!(
            "the synthesized corpus at {} has no key ({error}): it was not written to the end; \
             {rewrite}",
            corpus.display()
        )
    });
    let here = key(&root());
    assert_eq!(
        stored,
        here,
        "the synthesized corpus at {} was written from another tree or build than this one; \
         {rewrite}",
        corpus.display()
    );
    let text = std::fs::read_to_string(corpus.join(file)).unwrap_or_else(|error| {
        panic!(
            "the synthesized corpus at {} has no {file} ({error}); {rewrite}",
            corpus.display()
        )
    });
    text.lines()
        .map(|line| serde_json::from_str::<T>(line).expect("a corpus line reads"))
        .filter(|entry| keep(label(entry)))
        .collect()
}

/// The entries of the corpus at `corpus` whose label `keep` takes, in walk order; refused, naming
/// the task that writes it, where it is missing or its key is not this tree's.
pub fn read(corpus: &Path, keep: &dyn Fn(&str) -> bool) -> Vec<Entry> {
    read_file(corpus, "corpus.jsonl", keep, |entry: &Entry| &entry.label)
}

/// What the models of the corpus at `corpus` whose label `keep` takes write at `jobs` jobs, in
/// walk order; refused as [`read`] refuses.
pub fn read_at(corpus: &Path, jobs: usize, keep: &dyn Fn(&str) -> bool) -> Vec<AtJobs> {
    read_file(corpus, &jobs_file(jobs), keep, |at: &AtJobs| &at.label)
}

/// The entries of every model of this tree whose label `keep` takes, in walk order: read from the
/// corpus `ESS_SYNTHESIZED_CORPUS` names, else made here.
pub fn entries(keep: &dyn Fn(&str) -> bool) -> Vec<Entry> {
    match std::env::var_os(CORPUS) {
        Some(corpus) => read(Path::new(&corpus), keep),
        None => made(models(&root()), keep)
            .into_iter()
            .map(|(entry, _)| entry)
            .collect(),
    }
}

/// What every model of this tree whose label `keep` takes writes at `jobs` jobs, in walk order:
/// read from the corpus `ESS_SYNTHESIZED_CORPUS` names, else made here.
pub fn lines_at(jobs: usize, keep: &dyn Fn(&str) -> bool) -> Vec<AtJobs> {
    match std::env::var_os(CORPUS) {
        Some(corpus) => read_at(Path::new(&corpus), jobs, keep),
        None => made_at(models(&root()), keep, jobs)
            .into_iter()
            .map(|(at, _)| at)
            .collect(),
    }
}

/// The entries `keep` takes beside each model compiled, for a test that reads the model too; a
/// model that does not compile is left out.
pub fn compiled_entries(keep: &dyn Fn(&str) -> bool) -> Vec<(Entry, EssIr)> {
    let mut irs: std::collections::BTreeMap<String, EssIr> = models(&root())
        .into_iter()
        .filter(|(label, _)| keep(label))
        .filter_map(|(label, model)| compiled(model).ok().map(|ir| (label, ir)))
        .collect();
    entries(keep)
        .into_iter()
        .filter_map(|entry| irs.remove(&entry.label).map(|ir| (entry, ir)))
        .collect()
}
