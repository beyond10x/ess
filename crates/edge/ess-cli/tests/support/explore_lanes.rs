#![allow(dead_code)]

//! Each package of a concurrent-explorer lane compiled once before the tests, and each case of a
//! lane run once per test run, not once per test.
//!
//! Nextest runs every test in its own process, so a lane built behind a `OnceLock` was built again
//! by every test that read it: each of `explore_concurrent`'s tests emitted, compiled and ran all
//! eight lanes, 150 s on an idle build host and up to 316 s on CI, where each test only read one or
//! a few cases (the organization rule `Tests stay fast`).
//!
//! The packages are compiled by `task explore-lanes`, before the tests: each test binary's ignored
//! `write_the_explore_lanes` emits its packages ([`write`]), and the task compiles each into the
//! directory `ESS_EXPLORE_LANES` names, under the digest of its emitted files. Compiled by the first
//! test that needed one, on a CI shard whose cache is always cold, a test paid up to eight package
//! builds inside its 60 s and was killed beside two others doing the same (2026-11-29).
//!
//! Each case's output is a directory under `CARGO_TARGET_TMPDIR`, keyed by the package, the
//! specification, the `ess` binary and this test binary (path, length and modification time) and
//! the case. The first test that needs one runs it under an exclusive `flock`; a test beside it
//! waits on the lock and then reads it, and a later test reads it at once. A lock dies with its
//! process, so a killed runner leaves no lock behind, and a directory without its `done` marker is
//! run again. A test asks only for the cases it reads, and the cases it asks for run side by side.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The `pathEnv` of a case that runs with no `ess` on `PATH`: replaced by an empty directory of
/// the lane's own, so the case and its digest do not name a directory of one process.
pub const EMPTY_PATH: &str = "<an empty directory>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Go,
    TypeScript,
}

impl Language {
    fn name(self) -> &'static str {
        match self {
            Language::Go => "go",
            Language::TypeScript => "typescript",
        }
    }
}

/// The `ess` a lane's explorer finds on `PATH` to judge each history it wrote.
///
/// A history does not depend on its verdict: each seed's history is recorded and written before
/// `ess verify conform check-history` judges it, and the next seed starts from a fresh target either
/// way. A test that reads only histories (their spelling, what each operation records, Go against
/// TypeScript) runs its lane with [`Checker::True`], an `ess` that is `true`, and spends no time on
/// the about 200 `ess` processes each case otherwise starts; `explore_concurrent.rs`'s
/// `every_written_history_is_admitted_and_is_the_readers_own_spelling` holds the two to the same
/// bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checker {
    /// This tree's `ess`: every verdict is a real one.
    Ess,
    /// `true` named `ess`: every history judged linearizable, so a result's counts mean nothing.
    True,
}

impl Checker {
    fn suffix(self) -> &'static str {
        match self {
            Checker::Ess => "",
            Checker::True => "-histories",
        }
    }
}

/// `PATH` with a directory of the lane's own in front, whose `ess` is `true`.
fn path_with_true(lane: &Path) -> String {
    let directory = lane.join("true-ess");
    let ess = directory.join("ess");
    if !ess.exists() {
        let found = std::env::var_os("PATH")
            .iter()
            .flat_map(std::env::split_paths)
            .map(|directory| directory.join("true"))
            .find(|path| path.is_file())
            .expect("`true` is on PATH");
        fs::create_dir_all(&directory).unwrap();
        match std::os::unix::fs::symlink(found, &ess) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("{}: {error}", ess.display()),
        }
    }
    match std::env::var("PATH") {
        Ok(path) => format!("{}:{path}", directory.display()),
        Err(_) => directory.display().to_string(),
    }
}

/// A file placed into the emitted package: a fixture of `ess-conformance`, or text of the test.
pub enum Source {
    Fixture(&'static str),
    Text(&'static str),
}

/// How one test binary drives the emitted package: what it places into it, the driver it runs, and
/// the names of the variables that hand the driver its cases, its output directory and the
/// specification.
pub struct Runner {
    /// The cache's directory name, one per test binary.
    pub name: &'static str,
    pub go_module: &'static str,
    /// Each file by its name in the Go package.
    pub go_files: &'static [(&'static str, Source)],
    /// The `-test.run` pattern of the Go driver.
    pub go_run: &'static str,
    /// Each file by its name in the TypeScript package.
    pub ts_files: &'static [(&'static str, Source)],
    /// The file `node --test` runs.
    pub ts_driver: &'static str,
    pub env_cases: &'static str,
    pub env_out: &'static str,
    pub env_spec: &'static str,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("the workspace root exists")
}

fn fixture(name: &str) -> PathBuf {
    root()
        .join("crates/verify/ess-conformance/tests/fixtures")
        .join(name)
}

fn printed(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `PATH` with this tree's `ess` in front of whatever is installed.
fn path_with_ess() -> String {
    let ess = Path::new(env!("CARGO_BIN_EXE_ess"));
    let directory = ess.parent().expect("the binary has a directory");
    match std::env::var("PATH") {
        Ok(path) => format!("{}:{path}", directory.display()),
        Err(_) => directory.display().to_string(),
    }
}

fn source_bytes(source: &Source) -> Vec<u8> {
    match source {
        Source::Fixture(name) => fs::read(fixture(name))
            .unwrap_or_else(|error| panic!("the fixture {name} reads: {error}")),
        Source::Text(text) => text.as_bytes().to_vec(),
    }
}

/// A build's identity: its path, length and modification time.
fn identity(path: &Path) -> String {
    let meta = fs::metadata(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    format!(
        "{} {} {:?}",
        path.display(),
        meta.len(),
        meta.modified().ok()
    )
}

/// Every file under `path` (or `path` itself), by name relative to it, with its bytes.
fn digest_tree(hasher: &mut Sha256, path: &Path) {
    if path.is_file() {
        hasher.update(fs::read(path).expect("the specification reads"));
        return;
    }
    let mut files = Vec::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).expect("the specification directory reads") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    for file in files {
        hasher.update(
            file.strip_prefix(path)
                .unwrap()
                .to_string_lossy()
                .as_bytes(),
        );
        hasher.update([0]);
        hasher.update(fs::read(&file).expect("the specification reads"));
        hasher.update([0]);
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            write!(out, "{byte:02x}").unwrap();
            out
        })
}

/// Runs `build` once for `done`, under the exclusive lock `lock`; returns when `done` exists.
fn once(lock: &Path, done: &Path, build: impl FnOnce()) {
    if done.exists() {
        return;
    }
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)
        .unwrap_or_else(|error| panic!("{}: {error}", lock.display()));
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)
        .unwrap_or_else(|error| panic!("{}: {error}", lock.display()));
    if !done.exists() {
        build();
        let written = done.with_extension("writing");
        fs::write(&written, "").unwrap();
        fs::rename(&written, done).unwrap();
    }
}

/// The variable that names the directory `task explore-lanes` compiles every package into.
const BUILT: &str = "ESS_EXPLORE_LANES";

/// The variable `task explore-lanes` sets for [`write`]: where each package's sources go before the
/// task compiles them.
const SOURCES: &str = "ESS_EXPLORE_LANES_SOURCES";

/// How `task explore-lanes` compiles a package; part of every key, so a change to the task's
/// commands names a change here.
const RECIPE: &str = "explore-lanes/1: go: `GOWORK=off go test -c -o essconform.test .`; \
typescript: `tsc --project runtime-test.tsconfig.json`; both in `<module>/essconform`";

/// Emits the package `runner` runs for `spec` in `language` into the module directory `module`,
/// with every file of the runner placed into it and what its compile reads beside it, and returns
/// its name under [`BUILT`]: the runner, the language and the digest of every file of the module.
///
/// The name follows from the bytes `ess` emits, so a package emitted by another `ess` (another
/// tree, or the feature-off build when its bytes differ) has another name, and a test never runs a
/// package compiled from sources other than its own.
fn emit_module(runner: &Runner, spec: &Path, language: Language, module: &Path) -> String {
    if module.exists() {
        fs::remove_dir_all(module).unwrap();
    }
    let emitted = Command::new(env!("CARGO_BIN_EXE_ess"))
        .current_dir(root())
        .args(["verify", "conform", "synthesize", "--path"])
        .arg(spec)
        .args(["--target", language.name(), "--out"])
        .arg(module)
        .output()
        .expect("the `ess` binary runs");
    assert!(emitted.status.success(), "{}", printed(&emitted));
    // The output-ownership record `ess` keeps beside what it wrote names a fresh anchor on every
    // run; no compile and no run reads it, and the name follows the package's bytes alone.
    fs::remove_dir_all(module.join(".ess-output")).expect("`ess` records the output it owns");
    let package = module.join("essconform");
    let files = match language {
        Language::Go => runner.go_files,
        Language::TypeScript => runner.ts_files,
    };
    for (name, source) in files {
        fs::write(package.join(name), source_bytes(source)).unwrap();
    }
    match language {
        Language::Go => fs::write(
            module.join("go.mod"),
            format!("module {}\n\ngo 1.24\n", runner.go_module),
        )
        .unwrap(),
        Language::TypeScript => fs::write(
            package.join("runtime-test.tsconfig.json"),
            r#"{"extends":"./tsconfig.json","compilerOptions":{"types":[],"noCheck":true}}"#,
        )
        .unwrap(),
    }
    let mut hasher = Sha256::new();
    hasher.update(RECIPE.as_bytes());
    hasher.update([0]);
    digest_tree(&mut hasher, module);
    let key = hex(&hasher.finalize());
    format!("{}-{}-{}", runner.name, language.name(), &key[..32])
}

/// A directory of this process's own under `CARGO_TARGET_TMPDIR`, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        Self::new_in(
            &Path::new(env!("CARGO_TARGET_TMPDIR")).join("explore-lanes/emitted"),
            label,
        )
    }

    /// A directory in `parent`, so what is emitted into it moves out with a rename.
    fn new_in(parent: &Path, label: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = parent.join(format!(
            "{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The generator `task explore-lanes` runs through each test binary's ignored
/// `write_the_explore_lanes`: emits the package of `runner` for every one of `specs` in both
/// languages under [`SOURCES`], each in the directory named as [`BUILT`] will hold it compiled, for
/// the task to compile. Never a test of the suite.
pub fn write(runner: &Runner, specs: &[PathBuf]) {
    let sources = std::env::var_os(SOURCES).unwrap_or_else(|| {
        panic!("{SOURCES} is unset: `task explore-lanes` runs this generator and sets it")
    });
    let sources = PathBuf::from(sources);
    fs::create_dir_all(&sources).unwrap();
    std::thread::scope(|scope| {
        for spec in specs {
            for language in [Language::Go, Language::TypeScript] {
                let sources = &sources;
                scope.spawn(move || {
                    let scratch = Scratch::new_in(sources, &format!(".{}", runner.name));
                    let module = scratch.0.join("module");
                    let name = emit_module(runner, spec, language, &module);
                    let at = sources.join(&name);
                    if at.exists() {
                        return;
                    }
                    fs::create_dir_all(&at).unwrap();
                    fs::rename(&module, at.join("module")).unwrap();
                    fs::write(at.join("language"), language.name()).unwrap();
                    println!("{name}: {}", spec.display());
                });
            }
        }
    });
}

/// The compiled package of `runner` for `spec` in `language`, as `task explore-lanes` built it
/// (its module directory), and the lane directory under `CARGO_TARGET_TMPDIR` its cases write
/// into.
///
/// The test emits the package again (about 0.1 s) and reads the compiled copy of exactly those
/// bytes; no test compiles one. A package that is missing — the task did not run, or ran for
/// another tree — fails naming the task, and one the task could not compile fails with the
/// compiler's output.
fn package(runner: &Runner, spec: &Path, language: Language) -> (PathBuf, PathBuf) {
    let scratch = Scratch::new(runner.name);
    let name = emit_module(runner, spec, language, &scratch.0.join("module"));
    drop(scratch);
    let built = std::env::var_os(BUILT).unwrap_or_else(|| {
        panic!(
            "{BUILT} is unset: run `task explore-lanes` and point {BUILT} at the directory it \
             builds (`task test` and the CI shards set it)"
        )
    });
    let module = Path::new(&built).join(&name);
    if !module.join("built").is_file() {
        let failed = Path::new(&built).join(format!("{name}.failed"));
        match fs::read_to_string(&failed) {
            Ok(log) => panic!(
                "`task explore-lanes` could not compile {name} ({} in {language:?}):\n{log}",
                spec.display()
            ),
            Err(_) => panic!(
                "{} holds no package {name} ({} in {language:?}): run `task explore-lanes` \
                 after building this tree's `ess`",
                Path::new(&built).display(),
                spec.display()
            ),
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(name.as_bytes());
    hasher.update(spec.to_string_lossy().as_bytes());
    digest_tree(&mut hasher, spec);
    hasher.update(identity(Path::new(env!("CARGO_BIN_EXE_ess"))).as_bytes());
    hasher.update(identity(&std::env::current_exe().expect("this test binary")).as_bytes());
    let key = hex(&hasher.finalize());
    let lane = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("explore-lanes")
        .join(runner.name)
        .join(format!("{}-{}", &key[..20], language.name()));
    (module, lane)
}

/// Runs `case` in the compiled package `module` under `checker` unless an earlier test did; leaves what the
/// driver wrote in the lane's `out` (`out-histories` under [`Checker::True`]) and returns the
/// driver's log.
fn case(
    runner: &Runner,
    spec: &Path,
    language: Language,
    module: &Path,
    lane: &Path,
    case: &Value,
    checker: Checker,
) -> String {
    let suffix = checker.suffix();
    let name = case["name"].as_str().expect("a case name").to_owned();
    let text = case.to_string();
    let cases = lane.join(format!("cases{suffix}"));
    let done = cases.join(format!("{name}.done"));
    let log = cases.join(format!("{name}.log"));
    let given = cases.join(format!("{name}.case"));
    once(&cases.join(format!("{name}.lock")), &done, || {
        let work = lane.join(format!("work{suffix}")).join(&name);
        if work.exists() {
            fs::remove_dir_all(&work).unwrap();
        }
        fs::create_dir_all(&work).unwrap();
        let mut sent = case.clone();
        if sent["pathEnv"] == EMPTY_PATH {
            let empty = lane.join("empty-path");
            fs::create_dir_all(&empty).unwrap();
            sent["pathEnv"] = Value::String(empty.display().to_string());
        }
        let package = module.join("essconform");
        let mut command = match language {
            Language::Go => {
                let mut command = Command::new(package.join("essconform.test"));
                command
                    .args(["-test.run", runner.go_run])
                    .args(["-test.count=1", "-test.v", "-test.timeout", "30m"])
                    .env("GOWORK", "off");
                command
            }
            Language::TypeScript => {
                let mut command = Command::new("node");
                command.args(["--test", runner.ts_driver]);
                command
            }
        };
        let run = command
            .env(runner.env_cases, Value::Array(vec![sent]).to_string())
            .env(runner.env_out, &work)
            .env(runner.env_spec, spec)
            .env(
                "PATH",
                match checker {
                    Checker::Ess => path_with_ess(),
                    Checker::True => path_with_true(lane),
                },
            )
            .env_remove("ESS_EXPLORE_MUTANT")
            .env_remove("ESS_EXPLORE_GRADE")
            .current_dir(&package)
            .output()
            .expect("the driver runs: the concurrent lane does not skip");
        let printed = printed(&run);
        assert!(run.status.success(), "{printed}");
        let out = lane.join(format!("out{suffix}"));
        fs::create_dir_all(&out).unwrap();
        for entry in fs::read_dir(&work).unwrap() {
            let from = entry.unwrap().path();
            let to = out.join(from.file_name().unwrap());
            if to.is_dir() {
                fs::remove_dir_all(&to).unwrap();
            }
            fs::rename(&from, &to).unwrap();
        }
        fs::write(&log, printed).unwrap();
        fs::write(&given, &text).unwrap();
    });
    let recorded = fs::read_to_string(&given).unwrap();
    assert_eq!(
        recorded, text,
        "two cases named `{name}` differ in one lane of {}",
        runner.name
    );
    fs::read_to_string(&log).unwrap()
}

/// A specification a test writes, as the file `name` in a directory named by the digest of `text`,
/// so every test process that writes the same text runs the same lane.
pub fn spec_file(name: &str, text: &str) -> PathBuf {
    let key = hex(&Sha256::digest(text.as_bytes()));
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("explore-lanes/specs")
        .join(&key[..20]);
    let path = directory.join(name);
    if !path.exists() {
        fs::create_dir_all(&directory).unwrap();
        let written = directory.join(format!(
            ".{name}.{}.{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::write(&written, text).unwrap();
        fs::rename(&written, &path).unwrap();
    }
    path
}

/// What one lane wrote for `cases`: the directory its driver wrote into, and each case's log in
/// the order of `cases`.
pub struct Ran {
    pub out: PathBuf,
    pub logs: Vec<String>,
}

impl Ran {
    pub fn log(&self) -> String {
        self.logs.join("\n")
    }
}

/// Runs each of `cases` (side by side, each once per test run) against the package `runner` emits
/// for `spec` in `language`, under this tree's `ess`.
pub fn run(runner: &Runner, spec: &Path, language: Language, cases: &[Value]) -> Ran {
    run_with(runner, spec, language, cases, Checker::Ess)
}

/// [`run`] under `checker`.
pub fn run_with(
    runner: &Runner,
    spec: &Path,
    language: Language,
    cases: &[Value],
    checker: Checker,
) -> Ran {
    let (module, lane) = package(runner, spec, language);
    let logs = std::thread::scope(|scope| {
        let handles: Vec<_> = cases
            .iter()
            .map(|one| {
                let lane = &lane;
                let module = &module;
                scope.spawn(move || case(runner, spec, language, module, lane, one, checker))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    Ran {
        out: lane.join(format!("out{}", checker.suffix())),
        logs,
    }
}

/// [`run`] in TypeScript and in Go side by side: (TypeScript, Go).
pub fn both(runner: &Runner, spec: &Path, cases: &[Value]) -> (Ran, Ran) {
    both_with(runner, spec, cases, Checker::Ess)
}

/// [`both`] under `checker`.
pub fn both_with(runner: &Runner, spec: &Path, cases: &[Value], checker: Checker) -> (Ran, Ran) {
    std::thread::scope(|scope| {
        let typescript =
            scope.spawn(|| run_with(runner, spec, Language::TypeScript, cases, checker));
        let go = run_with(runner, spec, Language::Go, cases, checker);
        (
            typescript
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            go,
        )
    })
}
